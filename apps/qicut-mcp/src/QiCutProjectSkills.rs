//! Bounded Agent Skill discovery and constrained project-local lifecycle operations.

use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const QICUT_PROJECT_SKILLS_DIRECTORY: &str = "skills";
const QICUT_PROJECT_SKILL_FILE: &str = "SKILL.md";
const QICUT_PROJECT_SKILL_NAME_MAX_BYTES: usize = 64;
const QICUT_PROJECT_SKILL_FILE_MAX_BYTES: u64 = 512 * 1024;
const QICUT_PROJECT_SKILLS_MAX_COUNT: usize = 64;
const QICUT_PROJECT_SKILLS_MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024;
const QICUT_PROJECT_SKILLS_MAX_ENTRIES: usize = 256;
const QICUT_PROJECT_SKILL_ARCHIVE_MAX_ENTRIES: usize = 256;
const QICUT_PROJECT_SKILL_SOURCE_FILE: &str = "QiCut-SKILL-SOURCE.json";
const QICUT_PROJECT_SKILL_SOURCE_MAX_BYTES: u64 = 16 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutProjectSkillSource {
    pub repo: String,
    pub path: String,
    pub version: String,
    pub commit: String,
    pub content_sha256: String,
}

#[derive(Clone, Debug)]
pub struct QiCutProjectSkillSummary {
    pub name: String,
    pub directory: String,
    pub description: String,
    pub content_sha256: String,
    pub source: Option<QiCutProjectSkillSource>,
    pub source_content_matches: bool,
}

#[derive(Clone, Debug)]
pub struct QiCutProjectSkillListing {
    pub skills: Vec<QiCutProjectSkillSummary>,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct QiCutProjectSkill {
    pub summary: QiCutProjectSkillSummary,
    pub content: String,
}

/// Find valid project-local skills in `skills/<name>/SKILL.md` without following links.
/// Invalid entries are skipped so one malformed directory cannot hide other project resources.
pub fn qicut_list_project_skills(project_root: &Path) -> Result<QiCutProjectSkillListing, String> {
    let Some(skills_root) = qicut_project_skills_root(project_root) else {
        return Ok(QiCutProjectSkillListing {
            skills: Vec::new(),
            truncated: false,
        });
    };
    let entries = fs::read_dir(&skills_root).map_err(|error| error.to_string())?;
    let mut directories = entries
        .filter_map(Result::ok)
        .take(QICUT_PROJECT_SKILLS_MAX_ENTRIES + 1)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    let mut truncated = directories.len() > QICUT_PROJECT_SKILLS_MAX_ENTRIES;
    directories.truncate(QICUT_PROJECT_SKILLS_MAX_ENTRIES);
    directories.sort();

    let mut summaries = Vec::new();
    let mut names = BTreeSet::new();
    let mut total_bytes = 0_u64;
    for directory in directories {
        if summaries.len() >= QICUT_PROJECT_SKILLS_MAX_COUNT
            || total_bytes >= QICUT_PROJECT_SKILLS_MAX_TOTAL_BYTES
        {
            truncated = true;
            break;
        }
        let Some(folder_name) = directory.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !qicut_skill_name_is_valid(folder_name) {
            continue;
        }
        if fs::symlink_metadata(directory.join("openfilm.json")).is_ok() {
            continue;
        }
        let Some(skill) = qicut_load_project_skill(&skills_root, folder_name) else {
            continue;
        };
        let content_bytes = skill.content.len() as u64;
        if total_bytes.saturating_add(content_bytes) > QICUT_PROJECT_SKILLS_MAX_TOTAL_BYTES {
            truncated = true;
            continue;
        }
        if names.insert(skill.summary.name.clone()) {
            total_bytes += content_bytes;
            summaries.push(skill.summary);
        }
    }
    Ok(QiCutProjectSkillListing {
        skills: summaries,
        truncated,
    })
}

/// Read one skill by its safe project-relative name. Only its `SKILL.md` is exposed; companion files never execute.
pub fn qicut_read_project_skill(
    project_root: &Path,
    name: &str,
) -> Result<Option<QiCutProjectSkill>, String> {
    if !qicut_skill_name_is_valid(name) {
        return Ok(None);
    }
    let listing = qicut_list_project_skills(project_root)?;
    let Some(skill) = listing.skills.iter().find(|skill| skill.name == name) else {
        return Ok(None);
    };
    let Some(skills_root) = qicut_project_skills_root(project_root) else {
        return Ok(None);
    };
    Ok(qicut_load_project_skill(&skills_root, &skill.directory))
}

/// Install one project-local Agent Skill containing only a validated `SKILL.md` file.
pub fn qicut_install_project_skill(
    project_root: &Path,
    name: &str,
    content: &str,
) -> Result<Value, String> {
    qicut_install_project_skill_inner(project_root, name, content, None)
}

pub fn qicut_install_community_project_skill(
    project_root: &Path,
    name: &str,
    content: &str,
    source: &QiCutProjectSkillSource,
) -> Result<Value, String> {
    qicut_validate_project_skill_source(name, content, source)?;
    let source_bytes = serde_json::to_vec_pretty(source).map_err(|error| error.to_string())?;
    qicut_install_project_skill_inner(project_root, name, content, Some(&source_bytes))
}

fn qicut_install_project_skill_inner(
    project_root: &Path,
    name: &str,
    content: &str,
    source_json: Option<&[u8]>,
) -> Result<Value, String> {
    qicut_validate_project_skill_content(name, content)?;
    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_skills_root_for_write(&project_root)?;
    let entry_count = fs::read_dir(&skills_root)
        .map_err(|error| error.to_string())?
        .take(QICUT_PROJECT_SKILLS_MAX_ENTRIES + 1)
        .count();
    if entry_count >= QICUT_PROJECT_SKILLS_MAX_ENTRIES {
        return Err("project skills directory is at its 256-entry limit".to_owned());
    }

    let destination = skills_root.join(name);
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(format!("project skill directory '{name}' already exists")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let stamp = qicut_skill_timestamp()?;
    let staging = skills_root.join(format!(".qicut-{name}-install-{stamp}"));
    fs::create_dir(&staging).map_err(|error| error.to_string())?;
    let staged_file = staging.join(QICUT_PROJECT_SKILL_FILE);
    if let Err(error) = qicut_write_new_skill_file(&staged_file, content.as_bytes()) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Some(source_json) = source_json
        && let Err(error) =
            qicut_write_new_skill_file(&staging.join(QICUT_PROJECT_SKILL_SOURCE_FILE), source_json)
    {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = fs::rename(&staging, &destination) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error.to_string());
    }

    Ok(json!({
        "name": name,
        "directory": format!("skills/{name}"),
        "content_sha256": qicut_skill_sha256(content.as_bytes()),
        "source_recorded": source_json.is_some(),
        "installed": true,
        "companion_files_installed": false,
        "arbitrary_code_executed": false
    }))
}

/// Replace one skill's Markdown only when its currently installed digest matches the caller's snapshot.
pub fn qicut_update_project_skill(
    project_root: &Path,
    name: &str,
    expected_sha256: &str,
    content: &str,
) -> Result<Value, String> {
    qicut_update_project_skill_inner(project_root, name, expected_sha256, content, None)
}

pub fn qicut_update_community_project_skill(
    project_root: &Path,
    name: &str,
    expected_sha256: &str,
    content: &str,
    source: &QiCutProjectSkillSource,
) -> Result<Value, String> {
    qicut_validate_project_skill_source(name, content, source)?;
    let source_json = serde_json::to_vec_pretty(source).map_err(|error| error.to_string())?;
    qicut_update_project_skill_inner(
        project_root,
        name,
        expected_sha256,
        content,
        Some(&source_json),
    )
}

fn qicut_update_project_skill_inner(
    project_root: &Path,
    name: &str,
    expected_sha256: &str,
    content: &str,
    source_json: Option<&[u8]>,
) -> Result<Value, String> {
    qicut_validate_project_skill_content(name, content)?;
    if !qicut_sha256_is_valid(expected_sha256) {
        return Err("expected_skill_sha256 must be a 64-character lowercase SHA-256".to_owned());
    }
    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_skills_root(&project_root)
        .ok_or_else(|| "project skills directory does not exist or is unsafe".to_owned())?;
    let directory = qicut_project_skill_directory_for_name(&project_root, name)?;
    let skill_folder = qicut_safe_project_skill_directory(&skills_root, &directory)?;
    qicut_reject_plugin_root_skill(&skill_folder, name)?;
    let current = qicut_load_project_skill(&skills_root, &directory)
        .filter(|skill| skill.summary.name == name)
        .ok_or_else(|| format!("project skill '{name}' was not found or is invalid"))?;
    let current_sha256 = current.summary.content_sha256;
    if current_sha256 != expected_sha256 {
        return Err(format!(
            "project skill '{name}' changed since it was read; expected_skill_sha256 does not match"
        ));
    }
    if let Some(source_bytes) = source_json {
        let installed_source = current
            .summary
            .source
            .as_ref()
            .filter(|_| current.summary.source_content_matches)
            .ok_or_else(|| "only an unchanged catalog-installed skill can be updated from the community catalog".to_owned())?;
        let requested_source: QiCutProjectSkillSource = serde_json::from_slice(source_bytes)
            .map_err(|error| format!("community source metadata is invalid: {error}"))?;
        if installed_source.repo != requested_source.repo
            || installed_source.path != requested_source.path
        {
            return Err(
                "community updates must use the skill's original repository and path".to_owned(),
            );
        }
    }

    let target = qicut_safe_project_skill_file(&skill_folder)?;
    let source_path = skill_folder.join(QICUT_PROJECT_SKILL_SOURCE_FILE);
    let previous_source = qicut_read_skill_source_file(&skill_folder)?;
    let archive_root = qicut_skill_archive_root(&project_root)?;
    let archive = qicut_create_skill_archive(&archive_root, name, "update")?;
    let archive_file = archive.join("QiCut-Previous-SKILL.md");
    if let Err(error) = qicut_write_new_skill_file(&archive_file, current.content.as_bytes()) {
        let _ = fs::remove_dir(&archive);
        return Err(error);
    }
    if let Some(previous_source) = &previous_source
        && let Err(error) = qicut_write_new_skill_file(
            &archive.join("QiCut-Previous-SKILL-SOURCE.json"),
            previous_source,
        )
    {
        let _ = fs::remove_dir_all(&archive);
        return Err(error);
    }
    let archive_metadata = json!({
        "name": name,
        "operation": "update",
        "previous_content_sha256": current_sha256,
        "replacement_content_sha256": qicut_skill_sha256(content.as_bytes()),
        "archive_id": archive.file_name().and_then(|value| value.to_str()).unwrap_or_default()
    });
    let metadata_path = archive.join("QiCut-SKILL-ARCHIVE.json");
    let archive_metadata = match serde_json::to_vec_pretty(&archive_metadata) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_dir_all(&archive);
            return Err(error.to_string());
        }
    };
    if let Err(error) = qicut_write_new_skill_file(&metadata_path, &archive_metadata) {
        let _ = fs::remove_dir_all(&archive);
        return Err(error);
    }

    let mut temporary = match tempfile::NamedTempFile::new_in(&skill_folder) {
        Ok(file) => file,
        Err(error) => {
            let _ = fs::remove_dir_all(&archive);
            return Err(error.to_string());
        }
    };
    if let Err(error) = temporary
        .write_all(content.as_bytes())
        .and_then(|()| temporary.as_file().sync_all())
    {
        let _ = fs::remove_dir_all(&archive);
        return Err(error.to_string());
    }
    if let Err(error) = temporary.persist(&target) {
        let _ = fs::remove_dir_all(&archive);
        return Err(error.error.to_string());
    }
    if let Some(source_json) = source_json
        && let Err(error) = qicut_atomic_replace_skill_file(&source_path, source_json)
    {
        let rollback_content = qicut_atomic_replace_skill_file(&target, current.content.as_bytes());
        let rollback_source = match &previous_source {
            Some(previous_source) => qicut_atomic_replace_skill_file(&source_path, previous_source),
            None => match fs::remove_file(&source_path) {
                Ok(()) => Ok(()),
                Err(remove_error) if remove_error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(remove_error) => Err(remove_error.to_string()),
            },
        };
        if rollback_content.is_ok() && rollback_source.is_ok() {
            let _ = fs::remove_dir_all(&archive);
            return Err(error);
        }
        return Err(format!(
            "skill source metadata update failed: {error}; rollback was incomplete; recovery files remain at {}",
            archive
                .strip_prefix(&project_root)
                .unwrap_or(&archive)
                .display()
        ));
    }

    Ok(json!({
        "name": name,
        "content_sha256": qicut_skill_sha256(content.as_bytes()),
        "previous_content_sha256": current_sha256,
        "source_recorded": source_json.is_some() || previous_source.is_some(),
        "updated": true,
        "archived_relative_path": archive.strip_prefix(&project_root)
            .map_err(|error| error.to_string())?.to_string_lossy(),
        "arbitrary_code_executed": false
    }))
}

/// Move a standalone project skill to the recovery archive after a SHA-256 compare-and-swap check.
pub fn qicut_uninstall_project_skill(
    project_root: &Path,
    name: &str,
    expected_sha256: &str,
) -> Result<Value, String> {
    if !qicut_skill_name_is_valid(name) {
        return Err("skill_name must be a lowercase slug of 1 through 64 characters".to_owned());
    }
    if !qicut_sha256_is_valid(expected_sha256) {
        return Err("expected_skill_sha256 must be a 64-character lowercase SHA-256".to_owned());
    }
    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_skills_root(&project_root)
        .ok_or_else(|| "project skills directory does not exist or is unsafe".to_owned())?;
    let directory = qicut_project_skill_directory_for_name(&project_root, name)?;
    let skill_folder = qicut_safe_project_skill_directory(&skills_root, &directory)?;
    qicut_reject_plugin_root_skill(&skill_folder, name)?;
    let current = qicut_load_project_skill(&skills_root, &directory)
        .filter(|skill| skill.summary.name == name)
        .ok_or_else(|| format!("project skill '{name}' was not found or is invalid"))?;
    if current.summary.content_sha256 != expected_sha256 {
        return Err(format!(
            "project skill '{name}' changed since it was read; expected_skill_sha256 does not match"
        ));
    }

    let archive_root = qicut_skill_archive_root(&project_root)?;
    let archive = qicut_create_skill_archive(&archive_root, name, "uninstall")?;
    let archived_skill = archive.join(name);
    if let Err(error) = fs::rename(&skill_folder, &archived_skill) {
        let _ = fs::remove_dir(&archive);
        return Err(error.to_string());
    }
    Ok(json!({
        "name": name,
        "uninstalled": true,
        "archived_relative_path": archived_skill.strip_prefix(&project_root)
            .map_err(|error| error.to_string())?.to_string_lossy(),
        "archive_preserved": true,
        "arbitrary_code_executed": false
    }))
}

pub(crate) fn qicut_project_skills_root(project_root: &Path) -> Option<PathBuf> {
    let canonical_project_root = fs::canonicalize(project_root).ok()?;
    let requested = canonical_project_root.join(QICUT_PROJECT_SKILLS_DIRECTORY);
    let metadata = fs::symlink_metadata(&requested).ok()?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return None;
    }
    let canonical = fs::canonicalize(requested).ok()?;
    canonical
        .starts_with(&canonical_project_root)
        .then_some(canonical)
}

pub(crate) fn qicut_load_project_skill(
    skills_root: &Path,
    name: &str,
) -> Option<QiCutProjectSkill> {
    let folder = skills_root.join(name);
    let folder_metadata = fs::symlink_metadata(&folder).ok()?;
    if !folder_metadata.is_dir() || folder_metadata.file_type().is_symlink() {
        return None;
    }
    let canonical_folder = fs::canonicalize(&folder).ok()?;
    if !canonical_folder.starts_with(skills_root) {
        return None;
    }

    let requested_file = canonical_folder.join(QICUT_PROJECT_SKILL_FILE);
    let file_metadata = fs::symlink_metadata(&requested_file).ok()?;
    if !file_metadata.is_file()
        || file_metadata.file_type().is_symlink()
        || file_metadata.len() > QICUT_PROJECT_SKILL_FILE_MAX_BYTES
    {
        return None;
    }
    let canonical_file = fs::canonicalize(requested_file).ok()?;
    if !canonical_file.starts_with(&canonical_folder) {
        return None;
    }
    let file = fs::File::open(canonical_file).ok()?;
    let mut content = String::new();
    file.take(QICUT_PROJECT_SKILL_FILE_MAX_BYTES + 1)
        .read_to_string(&mut content)
        .ok()?;
    if content.len() as u64 > QICUT_PROJECT_SKILL_FILE_MAX_BYTES {
        return None;
    }
    let (skill_name, description) = qicut_parse_skill_front_matter(&content, name);
    if !qicut_skill_name_is_valid(&skill_name) {
        return None;
    }
    let content_sha256 = qicut_skill_sha256(content.as_bytes());
    let source = qicut_read_skill_source_file(&canonical_folder)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<QiCutProjectSkillSource>(&bytes).ok())
        .filter(|source| qicut_validate_skill_source_metadata(name, source).is_ok());
    let source_content_matches = source
        .as_ref()
        .is_some_and(|source| source.content_sha256 == content_sha256);
    Some(QiCutProjectSkill {
        summary: QiCutProjectSkillSummary {
            name: skill_name,
            directory: name.to_owned(),
            description: description
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(512)
                .collect(),
            content_sha256,
            source,
            source_content_matches,
        },
        content,
    })
}

fn qicut_project_skill_directory_for_name(
    project_root: &Path,
    name: &str,
) -> Result<String, String> {
    qicut_list_project_skills(project_root)?
        .skills
        .into_iter()
        .find(|skill| skill.name == name)
        .map(|skill| skill.directory)
        .ok_or_else(|| format!("project skill '{name}' was not found or is invalid"))
}

pub(crate) fn qicut_validate_project_skill_content(
    name: &str,
    content: &str,
) -> Result<(), String> {
    if !qicut_skill_name_is_valid(name) {
        return Err("skill_name must be a lowercase slug of 1 through 64 characters".to_owned());
    }
    if content.is_empty() || content.len() as u64 > QICUT_PROJECT_SKILL_FILE_MAX_BYTES {
        return Err("skill content must be non-empty and at most 512 KiB".to_owned());
    }
    if !qicut_skill_front_matter_declares_name(content) {
        return Err(
            "SKILL.md must have a closed YAML frontmatter with an explicit name field".to_owned(),
        );
    }
    let (declared_name, description) = qicut_parse_skill_front_matter(content, name);
    if declared_name != name {
        return Err("SKILL.md frontmatter name must exactly match skill_name".to_owned());
    }
    if description.split_whitespace().next().is_none() {
        return Err(
            "SKILL.md must contain a closed YAML frontmatter with a non-empty description"
                .to_owned(),
        );
    }
    Ok(())
}

pub(crate) fn qicut_skill_sha256_hex(bytes: &[u8]) -> String {
    qicut_skill_sha256(bytes)
}

fn qicut_validate_project_skill_source(
    name: &str,
    content: &str,
    source: &QiCutProjectSkillSource,
) -> Result<(), String> {
    qicut_validate_project_skill_content(name, content)?;
    qicut_validate_skill_source_metadata(name, source)?;
    if source.content_sha256 != qicut_skill_sha256(content.as_bytes()) {
        return Err("community skill source digest does not match SKILL.md".to_owned());
    }
    Ok(())
}

fn qicut_validate_skill_source_metadata(
    name: &str,
    source: &QiCutProjectSkillSource,
) -> Result<(), String> {
    if !qicut_skill_name_is_valid(name) {
        return Err("skill_name must be a lowercase slug of 1 through 64 characters".to_owned());
    }
    if source.path != format!("skills/{name}") {
        return Err("community skill source path does not match its skill name".to_owned());
    }
    if !qicut_skill_version_is_valid(&source.version) {
        return Err("community skill source version must be a stable x.y.z release".to_owned());
    }
    if !qicut_git_commit_is_valid(&source.commit) {
        return Err("community skill source commit must be a pinned lowercase Git SHA".to_owned());
    }
    if !qicut_sha256_is_valid(&source.content_sha256) {
        return Err("community skill source digest must be a lowercase SHA-256".to_owned());
    }
    let Some(repo_path) = source.repo.strip_prefix("https://github.com/") else {
        return Err("community skill source must use a GitHub HTTPS repository URL".to_owned());
    };
    let mut segments = repo_path.split('/');
    let (Some(owner), Some(repository), None) = (segments.next(), segments.next(), segments.next())
    else {
        return Err("community skill source repository URL is invalid".to_owned());
    };
    if !qicut_github_segment_is_valid(owner) || !qicut_github_segment_is_valid(repository) {
        return Err("community skill source repository URL is invalid".to_owned());
    }
    Ok(())
}

fn qicut_github_segment_is_valid(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

fn qicut_skill_version_is_valid(version: &str) -> bool {
    let mut parts = version.split('.');
    let Some(major) = parts.next() else {
        return false;
    };
    let Some(minor) = parts.next() else {
        return false;
    };
    let Some(patch) = parts.next() else {
        return false;
    };
    [major, minor, patch].iter().all(|part| {
        !part.is_empty()
            && (part == &"0" || !part.starts_with('0'))
            && part.bytes().all(|byte| byte.is_ascii_digit())
    }) && parts.next().is_none()
}

fn qicut_git_commit_is_valid(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn qicut_read_skill_source_file(skill_folder: &Path) -> Result<Option<Vec<u8>>, String> {
    let path = skill_folder.join(QICUT_PROJECT_SKILL_SOURCE_FILE);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() > QICUT_PROJECT_SKILL_SOURCE_MAX_BYTES
    {
        return Err("project skill source metadata is not a safe bounded file".to_owned());
    }
    let canonical = fs::canonicalize(&path).map_err(|error| error.to_string())?;
    if !canonical.starts_with(skill_folder) {
        return Err("project skill source metadata escapes its directory".to_owned());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(canonical)
        .map_err(|error| error.to_string())?
        .take(QICUT_PROJECT_SKILL_SOURCE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > QICUT_PROJECT_SKILL_SOURCE_MAX_BYTES {
        return Err("project skill source metadata exceeds its size limit".to_owned());
    }
    Ok(Some(bytes))
}

fn qicut_atomic_replace_skill_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {}
        Ok(_) => {
            return Err("project skill source metadata target is not a regular file".to_owned());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let parent = path
        .parent()
        .ok_or_else(|| "project skill source metadata has no parent directory".to_owned())?;
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    temporary
        .persist(path)
        .map(|_| ())
        .map_err(|error| error.error.to_string())
}

fn qicut_skill_front_matter_declares_name(content: &str) -> bool {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.lines();
    if lines.next().map(|line| line.trim_end_matches('\r')) != Some("---") {
        return false;
    }
    let mut has_name = false;
    for line in lines {
        let line = line.trim_end_matches('\r');
        if line == "---" {
            return has_name;
        }
        if !line.chars().next().is_some_and(char::is_whitespace)
            && line
                .split_once(':')
                .is_some_and(|(key, _)| key.trim() == "name")
        {
            has_name = true;
        }
    }
    false
}

fn qicut_project_skills_root_for_write(project_root: &Path) -> Result<PathBuf, String> {
    let requested = project_root.join(QICUT_PROJECT_SKILLS_DIRECTORY);
    match fs::symlink_metadata(&requested) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("project skills path is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&requested).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    let canonical = fs::canonicalize(requested).map_err(|error| error.to_string())?;
    if !canonical.starts_with(project_root) {
        return Err("project skills directory escapes the project root".to_owned());
    }
    Ok(canonical)
}

fn qicut_safe_project_skill_directory(skills_root: &Path, name: &str) -> Result<PathBuf, String> {
    if !qicut_skill_name_is_valid(name) {
        return Err("skill_name must be a lowercase slug of 1 through 64 characters".to_owned());
    }
    let folder = skills_root.join(name);
    let metadata = fs::symlink_metadata(&folder).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("project skill '{name}' was not found")
        } else {
            error.to_string()
        }
    })?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!("project skill directory '{name}' is not safe"));
    }
    let canonical = fs::canonicalize(folder).map_err(|error| error.to_string())?;
    if !canonical.starts_with(skills_root) {
        return Err(format!("project skill directory '{name}' escapes skills/"));
    }
    Ok(canonical)
}

fn qicut_safe_project_skill_file(skill_folder: &Path) -> Result<PathBuf, String> {
    let requested = skill_folder.join(QICUT_PROJECT_SKILL_FILE);
    let metadata = fs::symlink_metadata(&requested).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("project skill SKILL.md is not a safe regular file".to_owned());
    }
    let canonical = fs::canonicalize(requested).map_err(|error| error.to_string())?;
    if !canonical.starts_with(skill_folder) {
        return Err("project skill SKILL.md escapes its directory".to_owned());
    }
    Ok(canonical)
}

fn qicut_reject_plugin_root_skill(skill_folder: &Path, name: &str) -> Result<(), String> {
    let manifest = skill_folder.join("openfilm.json");
    match fs::symlink_metadata(manifest) {
        Ok(_) => Err(format!(
            "'{name}' is a project plugin directory; standalone skill operations cannot modify it"
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn qicut_skill_archive_root(project_root: &Path) -> Result<PathBuf, String> {
    let requested = project_root.join(".qicut-skill-archive");
    match fs::symlink_metadata(&requested) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("skill archive path is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&requested).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    let canonical = fs::canonicalize(requested).map_err(|error| error.to_string())?;
    if !canonical.starts_with(project_root) {
        return Err("skill archive directory escapes the project root".to_owned());
    }
    Ok(canonical)
}

fn qicut_create_skill_archive(
    archive_root: &Path,
    name: &str,
    operation: &str,
) -> Result<PathBuf, String> {
    let archive_count = fs::read_dir(archive_root)
        .map_err(|error| error.to_string())?
        .take(QICUT_PROJECT_SKILL_ARCHIVE_MAX_ENTRIES + 1)
        .count();
    if archive_count >= QICUT_PROJECT_SKILL_ARCHIVE_MAX_ENTRIES {
        return Err("project skill archive is at its 256-entry limit".to_owned());
    }
    let stamp = qicut_skill_timestamp()?;
    let archive = archive_root.join(format!("{name}-{operation}-{stamp}"));
    fs::create_dir(&archive).map_err(|error| error.to_string())?;
    Ok(archive)
}

fn qicut_skill_timestamp() -> Result<u128, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos())
}

fn qicut_write_new_skill_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| error.to_string())
}

fn qicut_skill_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn qicut_sha256_is_valid(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(crate) fn qicut_skill_name_is_valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= QICUT_PROJECT_SKILL_NAME_MAX_BYTES
        && matches!(name.as_bytes().first(), Some(byte) if byte.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn qicut_parse_skill_front_matter(content: &str, folder_name: &str) -> (String, String) {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.lines();
    if lines.next().map(|line| line.trim_end_matches('\r')) != Some("---") {
        return (folder_name.to_owned(), String::new());
    }

    let mut name = None;
    let mut description = String::new();
    let mut description_block: Option<(bool, Vec<String>)> = None;
    let mut current_field = None;
    let mut closed = false;
    for line in lines {
        let line = line.trim_end_matches('\r');
        if line == "---" {
            closed = true;
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && !line.chars().next().is_some_and(char::is_whitespace)
        {
            if let Some(block) = description_block.take() {
                description = qicut_finish_skill_description_block(block);
            }
            current_field = Some(key.trim());
            let value = value.trim();
            if key.trim() == "name" {
                name = Some(qicut_unquote_skill_value(value));
            } else if key.trim() == "description" {
                if matches!(value, "|" | "|-" | "|+" | ">" | ">-" | ">+") {
                    description_block = Some((value.starts_with('>'), Vec::new()));
                } else {
                    description = qicut_unquote_skill_value(value);
                    description_block = None;
                }
            } else {
                description_block = None;
            }
        } else if let Some((_, block)) = description_block.as_mut() {
            if line.is_empty() || line.chars().next().is_some_and(char::is_whitespace) {
                block.push(line.trim().to_owned());
            } else {
                description_block = None;
                current_field = None;
            }
        } else if current_field == Some("description")
            && line.chars().next().is_some_and(char::is_whitespace)
        {
            description.push(' ');
            description.push_str(line.trim());
        }
    }
    if !closed {
        return (folder_name.to_owned(), String::new());
    }
    if let Some((folded, lines)) = description_block {
        description = qicut_finish_skill_description_block((folded, lines));
    }
    (
        name.unwrap_or_else(|| folder_name.to_owned()),
        description.trim().to_owned(),
    )
}

fn qicut_finish_skill_description_block((folded, lines): (bool, Vec<String>)) -> String {
    if folded {
        lines
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        lines.join("\n").trim().to_owned()
    }
}

fn qicut_unquote_skill_value(value: &str) -> String {
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        serde_json::from_str(value).unwrap_or_else(|_| value[1..value.len() - 1].to_owned())
    } else if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
        value[1..value.len() - 1].replace("''", "'")
    } else {
        value.to_owned()
    }
}

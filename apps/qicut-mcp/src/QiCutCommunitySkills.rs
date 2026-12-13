//! Pinned, read-only discovery and Markdown-only installation from OpenFilm's official community index.

use std::{
    collections::BTreeSet,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::qicut_project_skills::{
    self, QiCutProjectSkillSource, qicut_skill_name_is_valid, qicut_skill_sha256_hex,
};
use qicut_services::qicut_fetch_github_raw_file;

const QICUT_COMMUNITY_INDEX_OWNER: &str = "openfilm";
const QICUT_COMMUNITY_INDEX_REPOSITORY: &str = "community";
const QICUT_COMMUNITY_INDEX_REVISION: &str = "main";
const QICUT_COMMUNITY_INDEX_PATH: &str = "index.json";
const QICUT_COMMUNITY_INDEX_URL: &str =
    "https://raw.githubusercontent.com/openfilm/community/main/index.json";
const QICUT_COMMUNITY_INDEX_MAX_BYTES: u64 = 2 * 1024 * 1024;
const QICUT_COMMUNITY_SKILL_MAX_BYTES: u64 = 512 * 1024;
const QICUT_COMMUNITY_MAX_ENTRIES: usize = 2048;
const QICUT_COMMUNITY_MAX_MANIFEST_FILES: usize = 512;
const QICUT_COMMUNITY_MAX_MANIFEST_BYTES: u64 = 20 * 1024 * 1024;
const QICUT_COMMUNITY_CACHE_TTL: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, Serialize)]
struct QiCutCommunitySkillEntry {
    name: String,
    repo: String,
    path: String,
    version: String,
    commit: String,
    skill_size: u64,
    skill_sha256: String,
}

#[derive(Clone, Debug)]
struct QiCutCommunityCatalog {
    read_at_unix_seconds: u64,
    entries: Vec<QiCutCommunitySkillEntry>,
    skipped_entries: usize,
    revoked_entries: usize,
}

struct QiCutCommunityCatalogCache {
    refreshed_at: Instant,
    catalog: QiCutCommunityCatalog,
}

static QICUT_COMMUNITY_CATALOG_CACHE: OnceLock<Mutex<Option<QiCutCommunityCatalogCache>>> =
    OnceLock::new();

/// Read the official community index. A stale in-memory snapshot is returned only to discovery callers.
pub fn qicut_community_skill_catalog(refresh: bool) -> Result<Value, String> {
    let cache = QICUT_COMMUNITY_CATALOG_CACHE.get_or_init(|| Mutex::new(None));
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !refresh
        && let Some(cached) = cache.as_ref()
        && cached.refreshed_at.elapsed() < QICUT_COMMUNITY_CACHE_TTL
    {
        return Ok(qicut_catalog_json(&cached.catalog, false, false, None));
    }

    match qicut_fetch_community_catalog() {
        Ok(catalog) => {
            let result = qicut_catalog_json(&catalog, false, true, None);
            *cache = Some(QiCutCommunityCatalogCache {
                refreshed_at: Instant::now(),
                catalog,
            });
            Ok(result)
        }
        Err(error) => {
            if let Some(cached) = cache.as_ref() {
                return Ok(qicut_catalog_json(
                    &cached.catalog,
                    true,
                    false,
                    Some(&error),
                ));
            }
            Err(error)
        }
    }
}

pub fn qicut_community_skill_read(name: &str, repo: &str, commit: &str) -> Result<Value, String> {
    let catalog = qicut_refresh_community_catalog()?;
    let entry = qicut_find_entry(&catalog, name, repo, commit)?;
    let (content, _) = qicut_read_entry(&entry)?;
    Ok(json!({
        "official_index_url": QICUT_COMMUNITY_INDEX_URL,
        "skill": entry,
        "content": content,
        "untrusted_markdown": true,
        "companion_files_fetched": false,
        "arbitrary_code_executed": false
    }))
}

pub fn qicut_community_skill_install(
    project_root: &std::path::Path,
    name: &str,
    repo: &str,
    commit: &str,
) -> Result<Value, String> {
    let catalog = qicut_refresh_community_catalog()?;
    let entry = qicut_find_entry(&catalog, name, repo, commit)?;
    let (content, source) = qicut_read_entry(&entry)?;
    let mut result = qicut_project_skills::qicut_install_community_project_skill(
        project_root,
        name,
        &content,
        &source,
    )?;
    if let Some(result) = result.as_object_mut() {
        result.insert(
            "official_index_url".to_owned(),
            json!(QICUT_COMMUNITY_INDEX_URL),
        );
    }
    Ok(result)
}

pub fn qicut_community_skill_update(
    project_root: &std::path::Path,
    name: &str,
    repo: &str,
    commit: &str,
    expected_skill_sha256: &str,
) -> Result<Value, String> {
    let catalog = qicut_refresh_community_catalog()?;
    let entry = qicut_find_entry(&catalog, name, repo, commit)?;
    let (content, source) = qicut_read_entry(&entry)?;
    let mut result = qicut_project_skills::qicut_update_community_project_skill(
        project_root,
        name,
        expected_skill_sha256,
        &content,
        &source,
    )?;
    if let Some(result) = result.as_object_mut() {
        result.insert(
            "official_index_url".to_owned(),
            json!(QICUT_COMMUNITY_INDEX_URL),
        );
    }
    Ok(result)
}

fn qicut_catalog_json(
    catalog: &QiCutCommunityCatalog,
    stale: bool,
    refreshed: bool,
    refresh_error: Option<&str>,
) -> Value {
    json!({
        "official_index_url": QICUT_COMMUNITY_INDEX_URL,
        "read_at_unix_seconds": catalog.read_at_unix_seconds,
        "stale": stale,
        "refreshed": refreshed,
        "refresh_error": refresh_error,
        "skipped_entries": catalog.skipped_entries,
        "revoked_entries": catalog.revoked_entries,
        "entries": catalog.entries,
        "cache_ttl_seconds": QICUT_COMMUNITY_CACHE_TTL.as_secs(),
        "arbitrary_code_executed": false
    })
}

fn qicut_refresh_community_catalog() -> Result<QiCutCommunityCatalog, String> {
    let catalog = qicut_fetch_community_catalog()?;
    let cache = QICUT_COMMUNITY_CATALOG_CACHE.get_or_init(|| Mutex::new(None));
    *cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(QiCutCommunityCatalogCache {
        refreshed_at: Instant::now(),
        catalog: catalog.clone(),
    });
    Ok(catalog)
}

fn qicut_fetch_community_catalog() -> Result<QiCutCommunityCatalog, String> {
    let file = qicut_fetch_github_raw_file(
        QICUT_COMMUNITY_INDEX_OWNER,
        QICUT_COMMUNITY_INDEX_REPOSITORY,
        QICUT_COMMUNITY_INDEX_REVISION,
        QICUT_COMMUNITY_INDEX_PATH,
        QICUT_COMMUNITY_INDEX_MAX_BYTES,
    )
    .map_err(|error| format!("official OpenFilm skill index could not be read: {error}"))?;
    let index: Value = serde_json::from_slice(&file.bytes)
        .map_err(|error| format!("official OpenFilm skill index is invalid JSON: {error}"))?;
    if index.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("official OpenFilm skill index schema version is unsupported".to_owned());
    }
    let skills = index
        .get("skills")
        .and_then(Value::as_array)
        .ok_or_else(|| "official OpenFilm skill index has no skills array".to_owned())?;
    if skills.len() > QICUT_COMMUNITY_MAX_ENTRIES {
        return Err("official OpenFilm skill index exceeds the 2,048-entry limit".to_owned());
    }
    let revoked = index
        .get("revoked")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut entries = Vec::new();
    let mut names = BTreeSet::new();
    let mut skipped_entries = 0;
    let mut revoked_entries = 0;
    for raw in skills {
        let Some(entry) = qicut_parse_catalog_entry(raw) else {
            skipped_entries += 1;
            continue;
        };
        if !names.insert(entry.name.clone()) {
            skipped_entries += 1;
            continue;
        }
        if qicut_catalog_entry_is_revoked(&entry, revoked) {
            revoked_entries += 1;
            continue;
        }
        entries.push(entry);
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    let read_at_unix_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    Ok(QiCutCommunityCatalog {
        read_at_unix_seconds,
        entries,
        skipped_entries,
        revoked_entries,
    })
}

fn qicut_parse_catalog_entry(raw: &Value) -> Option<QiCutCommunitySkillEntry> {
    if raw
        .get("kind")
        .is_some_and(|kind| kind.as_str() != Some("skill"))
    {
        return None;
    }
    let name = raw.get("name")?.as_str()?;
    if !qicut_skill_name_is_valid(name) {
        return None;
    }
    let repo = raw.get("repo")?.as_str()?;
    let repo_path = repo.strip_prefix("https://github.com/")?;
    let mut repo_segments = repo_path.split('/');
    let owner = repo_segments.next()?;
    let repository = repo_segments.next()?;
    if repo_segments.next().is_some()
        || !qicut_catalog_segment_is_valid(owner)
        || !qicut_catalog_segment_is_valid(repository)
    {
        return None;
    }
    let path = raw.get("path")?.as_str()?;
    if path != format!("skills/{name}") {
        return None;
    }
    let version = raw.get("version")?.as_str()?;
    if !qicut_catalog_version_is_valid(version) {
        return None;
    }
    let commit = raw.get("commit")?.as_str()?;
    if !qicut_catalog_commit_is_valid(commit) {
        return None;
    }
    let files = raw.get("files")?.as_array()?;
    if files.is_empty() || files.len() > QICUT_COMMUNITY_MAX_MANIFEST_FILES {
        return None;
    }
    let mut seen_paths = BTreeSet::new();
    let mut total_size = 0_u64;
    let mut skill_manifest = None;
    for file in files {
        let path = file.get("path")?.as_str()?;
        if !qicut_catalog_file_path_is_valid(path) || !seen_paths.insert(path.to_owned()) {
            return None;
        }
        let size = file.get("size")?.as_u64()?;
        let sha256 = file.get("sha256")?.as_str()?;
        if size > QICUT_COMMUNITY_MAX_MANIFEST_BYTES || !qicut_catalog_sha256_is_valid(sha256) {
            return None;
        }
        total_size = total_size.checked_add(size)?;
        if total_size > QICUT_COMMUNITY_MAX_MANIFEST_BYTES {
            return None;
        }
        if path == "SKILL.md" {
            skill_manifest = Some((size, sha256.to_owned()));
        }
    }
    let (skill_size, skill_sha256) = skill_manifest?;
    if skill_size == 0 || skill_size > QICUT_COMMUNITY_SKILL_MAX_BYTES {
        return None;
    }
    Some(QiCutCommunitySkillEntry {
        name: name.to_owned(),
        repo: repo.to_owned(),
        path: path.to_owned(),
        version: version.to_owned(),
        commit: commit.to_owned(),
        skill_size,
        skill_sha256,
    })
}

fn qicut_catalog_entry_is_revoked(entry: &QiCutCommunitySkillEntry, revoked: &[Value]) -> bool {
    let owner = entry
        .repo
        .trim_start_matches("https://github.com/")
        .split('/')
        .next()
        .unwrap_or_default();
    let owner = qicut_catalog_uid_part(owner);
    let owner = if matches!(owner.as_str(), "local" | "project") {
        format!("github-{owner}")
    } else {
        owner
    };
    let uid = format!("{owner}/{}", entry.name);
    revoked.iter().any(|record| {
        if record.get("uid").and_then(Value::as_str) != Some(uid.as_str())
            || !matches!(
                record.get("reason").and_then(Value::as_str),
                Some("malware" | "impersonation" | "rights" | "broken" | "policy")
            )
        {
            return false;
        }
        let commits = record
            .get("commits")
            .and_then(Value::as_array)
            .map(|commits| {
                commits
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|commit| qicut_catalog_commit_is_valid(commit))
                    .collect::<Vec<_>>()
            })
            .filter(|commits| !commits.is_empty());
        let commit_matches = commits.is_none_or(|commits| commits.contains(&entry.commit.as_str()));
        let has_digest_revocation =
            record
                .get("digests")
                .and_then(Value::as_array)
                .is_some_and(|digests| {
                    digests
                        .iter()
                        .filter_map(Value::as_str)
                        .any(qicut_catalog_sha256_is_valid)
                });
        // OpenFilm's digest covers every companion file; QiCut intentionally fetches only SKILL.md,
        // so a digest-only withdrawal is conservatively applied to the whole UID.
        commit_matches || has_digest_revocation
    })
}

fn qicut_catalog_uid_part(value: &str) -> String {
    let mut result = String::new();
    let mut previous_was_separator = false;
    for character in value.to_ascii_lowercase().chars() {
        if character.is_ascii_alphanumeric() || character == '-' {
            result.push(character);
            previous_was_separator = character == '-';
        } else if !previous_was_separator {
            result.push('-');
            previous_was_separator = true;
        }
        if result.len() >= 64 {
            result.truncate(64);
            break;
        }
    }
    while result.starts_with('-') {
        result.remove(0);
    }
    while result.ends_with('-') {
        result.pop();
    }
    if result.is_empty() {
        "skill".to_owned()
    } else {
        result
    }
}

fn qicut_find_entry(
    catalog: &QiCutCommunityCatalog,
    name: &str,
    repo: &str,
    commit: &str,
) -> Result<QiCutCommunitySkillEntry, String> {
    catalog
        .entries
        .iter()
        .find(|entry| entry.name == name && entry.repo == repo && entry.commit == commit)
        .cloned()
        .ok_or_else(|| {
            "skill is not present in the current official index at the requested repository and commit".to_owned()
        })
}

fn qicut_read_entry(
    entry: &QiCutCommunitySkillEntry,
) -> Result<(String, QiCutProjectSkillSource), String> {
    let owner = entry
        .repo
        .trim_start_matches("https://github.com/")
        .split('/')
        .next()
        .unwrap_or_default();
    let repository = entry.repo.rsplit('/').next().unwrap_or_default();
    let file = qicut_fetch_github_raw_file(
        owner,
        repository,
        &entry.commit,
        &format!("{}/SKILL.md", entry.path),
        QICUT_COMMUNITY_SKILL_MAX_BYTES,
    )
    .map_err(|error| format!("community SKILL.md could not be fetched: {error}"))?;
    if file.bytes.len() as u64 != entry.skill_size {
        return Err(
            "community SKILL.md size does not match the official index manifest".to_owned(),
        );
    }
    let digest = format!("{:x}", Sha256::digest(&file.bytes));
    if digest != entry.skill_sha256 {
        return Err(
            "community SKILL.md SHA-256 does not match the official index manifest".to_owned(),
        );
    }
    let content = String::from_utf8(file.bytes)
        .map_err(|error| format!("community SKILL.md is not UTF-8: {error}"))?;
    super::qicut_project_skills::qicut_validate_project_skill_content(&entry.name, &content)?;
    let source = QiCutProjectSkillSource {
        repo: entry.repo.clone(),
        path: entry.path.clone(),
        version: entry.version.clone(),
        commit: entry.commit.clone(),
        content_sha256: qicut_skill_sha256_hex(content.as_bytes()),
    };
    Ok((content, source))
}

fn qicut_catalog_segment_is_valid(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

fn qicut_catalog_file_path_is_valid(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.contains('\\')
        && !path.contains('%')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

fn qicut_catalog_version_is_valid(version: &str) -> bool {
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

fn qicut_catalog_commit_is_valid(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn qicut_catalog_sha256_is_valid(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

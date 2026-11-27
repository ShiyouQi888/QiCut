//! Bounded, read-only discovery for Agent Skills carried beside a QiCut project.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const QICUT_PROJECT_SKILLS_DIRECTORY: &str = "skills";
const QICUT_PROJECT_SKILL_FILE: &str = "SKILL.md";
const QICUT_PROJECT_SKILL_NAME_MAX_BYTES: usize = 64;
const QICUT_PROJECT_SKILL_FILE_MAX_BYTES: u64 = 512 * 1024;
const QICUT_PROJECT_SKILLS_MAX_COUNT: usize = 64;
const QICUT_PROJECT_SKILLS_MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024;
const QICUT_PROJECT_SKILLS_MAX_ENTRIES: usize = 256;

#[derive(Clone, Debug)]
pub struct QiCutProjectSkillSummary {
    pub name: String,
    pub directory: String,
    pub description: String,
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
        },
        content,
    })
}

fn qicut_skill_name_is_valid(name: &str) -> bool {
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

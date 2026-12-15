//! User-wide Agent Skill storage shared across QiCut projects.

use std::{fs, path::PathBuf};

use super::qicut_project_skills::{QiCutProjectSkill, QiCutProjectSkillListing};
use serde_json::Value;

const QICUT_GLOBAL_SKILL_STORE_DIRECTORY: &str = "GlobalSkills";

pub fn qicut_global_skill_list() -> Result<QiCutProjectSkillListing, String> {
    let Some(root) = qicut_global_skill_store_root(false)? else {
        return Ok(QiCutProjectSkillListing {
            skills: Vec::new(),
            truncated: false,
        });
    };
    super::qicut_project_skills::qicut_list_project_skills(&root)
}

pub fn qicut_global_skill_read(name: &str) -> Result<Option<QiCutProjectSkill>, String> {
    let Some(root) = qicut_global_skill_store_root(false)? else {
        return Ok(None);
    };
    super::qicut_project_skills::qicut_read_project_skill(&root, name)
}

pub fn qicut_global_skill_install(name: &str, content: &str) -> Result<Value, String> {
    let root = qicut_global_skill_store_root(true)?
        .ok_or_else(|| "QiCut global skill store is unavailable".to_owned())?;
    super::qicut_project_skills::qicut_install_project_skill(&root, name, content)
}

pub fn qicut_global_skill_update(
    name: &str,
    expected_sha256: &str,
    content: &str,
) -> Result<Value, String> {
    let root = qicut_global_skill_store_root(false)?
        .ok_or_else(|| "QiCut global skill store does not exist".to_owned())?;
    super::qicut_project_skills::qicut_update_project_skill(&root, name, expected_sha256, content)
}

pub fn qicut_global_skill_uninstall(name: &str, expected_sha256: &str) -> Result<Value, String> {
    let root = qicut_global_skill_store_root(false)?
        .ok_or_else(|| "QiCut global skill store does not exist".to_owned())?;
    super::qicut_project_skills::qicut_uninstall_project_skill(&root, name, expected_sha256)
}

pub fn qicut_global_community_skill_install(
    name: &str,
    repo: &str,
    commit: &str,
) -> Result<Value, String> {
    let root = qicut_global_skill_store_root(true)?
        .ok_or_else(|| "QiCut global skill store is unavailable".to_owned())?;
    super::qicut_community_skills::qicut_community_skill_install(&root, name, repo, commit)
}

pub fn qicut_global_community_skill_update(
    name: &str,
    repo: &str,
    commit: &str,
    expected_sha256: &str,
) -> Result<Value, String> {
    let root = qicut_global_skill_store_root(false)?
        .ok_or_else(|| "QiCut global skill store does not exist".to_owned())?;
    super::qicut_community_skills::qicut_community_skill_update(
        &root,
        name,
        repo,
        commit,
        expected_sha256,
    )
}

fn qicut_global_skill_store_root(create: bool) -> Result<Option<PathBuf>, String> {
    let config_directory =
        qicut_preferences::qicut_user_config_directory().map_err(|error| error.to_string())?;
    if create {
        fs::create_dir_all(&config_directory).map_err(|error| error.to_string())?;
    }
    match fs::symlink_metadata(&config_directory) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("QiCut user config path is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !create => return Ok(None),
        Err(error) => return Err(error.to_string()),
    }
    let config_directory = fs::canonicalize(config_directory).map_err(|error| error.to_string())?;
    let requested = config_directory.join(QICUT_GLOBAL_SKILL_STORE_DIRECTORY);
    match fs::symlink_metadata(&requested) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("QiCut global skill store is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && create => {
            fs::create_dir(&requested).map_err(|error| error.to_string())?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    }
    let canonical = fs::canonicalize(requested).map_err(|error| error.to_string())?;
    if !canonical.starts_with(&config_directory) {
        return Err("QiCut global skill store escapes the user config directory".to_owned());
    }
    Ok(Some(canonical))
}

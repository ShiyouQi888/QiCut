//! Recently opened projects, scoped to the current QiCut user profile.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_RECENT_PROJECT_LIMIT: usize = 32;
const QICUT_RECENT_PROJECT_SCHEMA_VERSION: u32 = 1;
const QICUT_RECENT_PROJECT_FILE_NAME: &str = "QiCut-Recent-Projects.json";
const QICUT_RECENT_PROJECT_LOCK_NAME: &str = "QiCut-Recent-Projects.lock";
const QICUT_RECENT_PROJECT_FILE_LIMIT: u64 = 64 * 1024;
const QICUT_RECENT_PROJECT_ID_LIMIT: usize = 128;
const QICUT_RECENT_PROJECT_NAME_LIMIT: usize = 256;
const QICUT_MANIFEST_FILE_NAME: &str = "QiCut.project.json";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct QiCutRecentProject {
    pub manifest_path: PathBuf,
    pub project_id: String,
    pub name: String,
    pub last_opened_unix_ms: u128,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutRecentProjectDocument {
    schema_version: u32,
    projects: Vec<QiCutRecentProject>,
}

impl Default for QiCutRecentProjectDocument {
    fn default() -> Self {
        Self {
            schema_version: QICUT_RECENT_PROJECT_SCHEMA_VERSION,
            projects: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutRecentProjectStore {
    projects_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutRecentProjectStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            projects_path: config_directory.join(QICUT_RECENT_PROJECT_FILE_NAME),
            lock_path: config_directory.join(QICUT_RECENT_PROJECT_LOCK_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutRecentProject>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        Ok(self.load_document()?.projects)
    }

    pub fn record(
        &self,
        manifest_path: &Path,
        project_id: &str,
        name: &str,
    ) -> Result<Vec<QiCutRecentProject>, QiCutPreferencesError> {
        let manifest_path = fs::canonicalize(manifest_path)?;
        let project = QiCutRecentProject {
            manifest_path,
            project_id: qicut_recent_project_id(project_id)?,
            name: qicut_recent_project_name(name)?,
            last_opened_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| {
                    QiCutPreferencesError::InvalidRecentProjects(
                        "system clock predates the Unix epoch".to_owned(),
                    )
                })?
                .as_millis(),
        };
        qicut_recent_project_validate(&project)?;
        let _lock = self.lock()?;
        let mut document = self.load_document()?;
        document.projects.retain(|existing| {
            !existing
                .manifest_path
                .to_string_lossy()
                .eq_ignore_ascii_case(&project.manifest_path.to_string_lossy())
        });
        document.projects.insert(0, project);
        document.projects.truncate(QICUT_RECENT_PROJECT_LIMIT);
        self.save_document(&document)?;
        Ok(document.projects)
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.projects_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("recent-project path has no parent".to_owned())
        })?;
        fs::create_dir_all(parent)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock_path)?;
        lock.lock()?;
        Ok(lock)
    }

    fn load_document(&self) -> Result<QiCutRecentProjectDocument, QiCutPreferencesError> {
        let file = match File::open(&self.projects_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutRecentProjectDocument::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_RECENT_PROJECT_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_RECENT_PROJECT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidRecentProjects(
                "recent-project file exceeds its 64 KiB limit".to_owned(),
            ));
        }
        let document: QiCutRecentProjectDocument = serde_json::from_slice(&raw)?;
        if document.schema_version != QICUT_RECENT_PROJECT_SCHEMA_VERSION
            || document.projects.len() > QICUT_RECENT_PROJECT_LIMIT
        {
            return Err(QiCutPreferencesError::InvalidRecentProjects(
                "unsupported schema version or too many recent projects".to_owned(),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for project in &document.projects {
            qicut_recent_project_validate(project)?;
            let key = project.manifest_path.to_string_lossy().to_lowercase();
            if !seen.insert(key) {
                return Err(QiCutPreferencesError::InvalidRecentProjects(
                    "registry contains duplicate manifest paths".to_owned(),
                ));
            }
        }
        Ok(document)
    }

    fn save_document(
        &self,
        document: &QiCutRecentProjectDocument,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.projects_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("recent-project path has no parent".to_owned())
        })?;
        let encoded = serde_json::to_vec_pretty(document)?;
        if encoded.len() as u64 > QICUT_RECENT_PROJECT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidRecentProjects(
                "recent-project registry exceeds its 64 KiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Recent-Projects-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.projects_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_recent_project_validate(
    project: &QiCutRecentProject,
) -> Result<(), QiCutPreferencesError> {
    let path = &project.manifest_path;
    if !path.is_absolute()
        || path.file_name().and_then(|name| name.to_str()) != Some(QICUT_MANIFEST_FILE_NAME)
    {
        return Err(QiCutPreferencesError::InvalidRecentProjects(
            "project manifest paths must be absolute QiCut.project.json files".to_owned(),
        ));
    }
    qicut_recent_project_id(&project.project_id)?;
    qicut_recent_project_name(&project.name)?;
    if project.last_opened_unix_ms == 0 {
        return Err(QiCutPreferencesError::InvalidRecentProjects(
            "project open timestamp must be positive".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_recent_project_id(value: &str) -> Result<String, QiCutPreferencesError> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > QICUT_RECENT_PROJECT_ID_LIMIT
        || value.chars().any(char::is_control)
    {
        return Err(QiCutPreferencesError::InvalidRecentProjects(
            "project IDs must contain 1-128 non-control characters".to_owned(),
        ));
    }
    Ok(value.to_owned())
}

fn qicut_recent_project_name(value: &str) -> Result<String, QiCutPreferencesError> {
    let value = value.trim();
    if value.is_empty()
        || value.chars().count() > QICUT_RECENT_PROJECT_NAME_LIMIT
        || value.chars().any(char::is_control)
    {
        return Err(QiCutPreferencesError::InvalidRecentProjects(
            "project names must contain 1-256 non-control characters".to_owned(),
        ));
    }
    Ok(value.to_owned())
}

//! Per-user proportions for the native QiCut editor workspace panels.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

const QICUT_WORKSPACE_LAYOUT_SCHEMA_VERSION: u32 = 1;
const QICUT_WORKSPACE_LAYOUT_FILE_NAME: &str = "QiCut-Workspace-Layout.json";
const QICUT_WORKSPACE_LAYOUT_LOCK_NAME: &str = "QiCut-Workspace-Layout.lock";
const QICUT_WORKSPACE_LAYOUT_FILE_LIMIT: u64 = 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct QiCutWorkspaceLayoutPreferences {
    /// Panel proportions in tenths of one percent, with 10 units equal to 1%.
    pub media_panel_percent_tenths: u16,
    pub inspector_panel_percent_tenths: u16,
    pub wide_inspector_panel_percent_tenths: u16,
    /// Optional custom timeline panel height in physical client pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_panel_height_px: Option<u16>,
}

impl Default for QiCutWorkspaceLayoutPreferences {
    fn default() -> Self {
        Self {
            media_panel_percent_tenths: 280,
            inspector_panel_percent_tenths: 220,
            wide_inspector_panel_percent_tenths: 340,
            timeline_panel_height_px: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutWorkspaceLayoutDocument {
    schema_version: u32,
    preferences: QiCutWorkspaceLayoutPreferences,
}

#[derive(Clone, Debug)]
pub struct QiCutWorkspaceLayoutStore {
    settings_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutWorkspaceLayoutStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            settings_path: config_directory.join(QICUT_WORKSPACE_LAYOUT_FILE_NAME),
            lock_path: config_directory.join(QICUT_WORKSPACE_LAYOUT_LOCK_NAME),
        })
    }

    pub fn load(&self) -> Result<QiCutWorkspaceLayoutPreferences, QiCutPreferencesError> {
        let _lock = self.lock()?;
        let file = match File::open(&self.settings_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutWorkspaceLayoutPreferences::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_WORKSPACE_LAYOUT_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_WORKSPACE_LAYOUT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidWorkspaceLayout(
                "workspace layout preference exceeds 1 KiB".to_owned(),
            ));
        }
        let document: QiCutWorkspaceLayoutDocument = serde_json::from_slice(&raw)?;
        if document.schema_version != QICUT_WORKSPACE_LAYOUT_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidWorkspaceLayout(
                "unsupported workspace layout preference version".to_owned(),
            ));
        }
        qicut_validate_workspace_layout_preferences(document.preferences)?;
        Ok(document.preferences)
    }

    pub fn save(
        &self,
        preferences: QiCutWorkspaceLayoutPreferences,
    ) -> Result<(), QiCutPreferencesError> {
        qicut_validate_workspace_layout_preferences(preferences)?;
        let _lock = self.lock()?;
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable(
                "workspace layout preference path has no parent".to_owned(),
            )
        })?;
        fs::create_dir_all(parent)?;
        let document = QiCutWorkspaceLayoutDocument {
            schema_version: QICUT_WORKSPACE_LAYOUT_SCHEMA_VERSION,
            preferences,
        };
        let encoded = serde_json::to_vec_pretty(&document)?;
        if encoded.len() as u64 > QICUT_WORKSPACE_LAYOUT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidWorkspaceLayout(
                "workspace layout preference exceeds 1 KiB".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Workspace-Layout-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.settings_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.lock_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable(
                "workspace layout lock path has no parent".to_owned(),
            )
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
}

fn qicut_validate_workspace_layout_preferences(
    preferences: QiCutWorkspaceLayoutPreferences,
) -> Result<(), QiCutPreferencesError> {
    if !(50..=450).contains(&preferences.media_panel_percent_tenths)
        || !(50..=420).contains(&preferences.inspector_panel_percent_tenths)
        || !(50..=500).contains(&preferences.wide_inspector_panel_percent_tenths)
        || preferences
            .timeline_panel_height_px
            .is_some_and(|height| !(150..=16_384).contains(&height))
    {
        return Err(QiCutPreferencesError::InvalidWorkspaceLayout(
            "panel proportions or timeline height are outside their supported ranges".to_owned(),
        ));
    }
    Ok(())
}

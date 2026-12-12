//! Per-user QiCut preference for rides-on-footage linkage.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

const QICUT_TIMELINE_LINKAGE_SCHEMA_VERSION: u32 = 1;
const QICUT_TIMELINE_LINKAGE_FILE_NAME: &str = "QiCut-Timeline-Linkage.json";
const QICUT_TIMELINE_LINKAGE_LOCK_NAME: &str = "QiCut-Timeline-Linkage.lock";
const QICUT_TIMELINE_LINKAGE_FILE_LIMIT: u64 = 1024;
const QICUT_TIMELINE_LINKAGE_DEFAULT: bool = true;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutTimelineLinkageDocument {
    schema_version: u32,
    enabled: bool,
}

#[derive(Clone, Debug)]
pub struct QiCutTimelineLinkageStore {
    settings_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutTimelineLinkageStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            settings_path: config_directory.join(QICUT_TIMELINE_LINKAGE_FILE_NAME),
            lock_path: config_directory.join(QICUT_TIMELINE_LINKAGE_LOCK_NAME),
        })
    }

    pub fn load(&self) -> Result<bool, QiCutPreferencesError> {
        let _lock = self.lock()?;
        let file = match File::open(&self.settings_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QICUT_TIMELINE_LINKAGE_DEFAULT);
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_TIMELINE_LINKAGE_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_TIMELINE_LINKAGE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidTimelineLinkage(
                "timeline linkage preference exceeds 1 KiB".to_owned(),
            ));
        }
        let document: QiCutTimelineLinkageDocument = serde_json::from_slice(&raw)?;
        if document.schema_version != QICUT_TIMELINE_LINKAGE_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidTimelineLinkage(
                "unsupported timeline linkage preference version".to_owned(),
            ));
        }
        Ok(document.enabled)
    }

    pub fn save(&self, enabled: bool) -> Result<(), QiCutPreferencesError> {
        let _lock = self.lock()?;
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable(
                "timeline linkage preference path has no parent".to_owned(),
            )
        })?;
        fs::create_dir_all(parent)?;
        let document = QiCutTimelineLinkageDocument {
            schema_version: QICUT_TIMELINE_LINKAGE_SCHEMA_VERSION,
            enabled,
        };
        let encoded = serde_json::to_vec_pretty(&document)?;
        if encoded.len() as u64 > QICUT_TIMELINE_LINKAGE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidTimelineLinkage(
                "timeline linkage preference exceeds 1 KiB".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Timeline-Linkage-")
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
                "timeline linkage lock path has no parent".to_owned(),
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

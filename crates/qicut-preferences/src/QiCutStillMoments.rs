//! Per-user, per-project still selections, persisted like OpenFilm's export moment picks.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_SAVED_STILL_MOMENT_LIMIT: usize = 50;
const QICUT_STILL_MOMENTS_SCHEMA_VERSION: u32 = 1;
const QICUT_STILL_MOMENTS_FILE_NAME: &str = "QiCut-Still-Moments.json";
const QICUT_STILL_MOMENTS_LOCK_NAME: &str = "QiCut-Still-Moments.lock";
const QICUT_STILL_MOMENTS_FILE_LIMIT: u64 = 2 * 1024 * 1024;
const QICUT_STILL_MOMENTS_PER_SELECTION_LIMIT: usize = 500;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutSavedStillMoments {
    pub project_id: String,
    pub sequence_id: String,
    /// Strictly ascending, unique sequence times in microseconds.
    pub at_us: Vec<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutStillMomentsRegistry {
    schema_version: u32,
    selections: Vec<QiCutSavedStillMoments>,
}

impl Default for QiCutStillMomentsRegistry {
    fn default() -> Self {
        Self {
            schema_version: QICUT_STILL_MOMENTS_SCHEMA_VERSION,
            selections: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutStillMomentStore {
    selections_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutStillMomentStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            selections_path: config_directory.join(QICUT_STILL_MOMENTS_FILE_NAME),
            lock_path: config_directory.join(QICUT_STILL_MOMENTS_LOCK_NAME),
        })
    }

    /// Return the last selection for one project sequence, if it has been saved.
    pub fn get(
        &self,
        project_id: &str,
        sequence_id: &str,
    ) -> Result<Option<QiCutSavedStillMoments>, QiCutPreferencesError> {
        qicut_validate_still_moment_key(project_id, sequence_id)?;
        let _lock = self.lock()?;
        Ok(self
            .load_registry()?
            .selections
            .into_iter()
            .find(|selection| {
                selection.project_id == project_id && selection.sequence_id == sequence_id
            }))
    }

    /// Save the most recent selection, keeping 50 project-sequence pairs like OpenFilm's UI.
    pub fn save(
        &self,
        project_id: &str,
        sequence_id: &str,
        at_us: Vec<u64>,
    ) -> Result<QiCutSavedStillMoments, QiCutPreferencesError> {
        qicut_validate_still_moment_key(project_id, sequence_id)?;
        qicut_validate_still_moment_values(&at_us)?;

        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        registry.selections.retain(|selection| {
            selection.project_id != project_id || selection.sequence_id != sequence_id
        });
        let selection = QiCutSavedStillMoments {
            project_id: project_id.to_owned(),
            sequence_id: sequence_id.to_owned(),
            at_us,
        };
        registry.selections.insert(0, selection.clone());
        registry.selections.truncate(QICUT_SAVED_STILL_MOMENT_LIMIT);
        self.save_registry(&registry)?;
        Ok(selection)
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.selections_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("still-moments path has no parent".to_owned())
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

    fn load_registry(&self) -> Result<QiCutStillMomentsRegistry, QiCutPreferencesError> {
        let file = match File::open(&self.selections_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutStillMomentsRegistry::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_STILL_MOMENTS_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_STILL_MOMENTS_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidStillMoments(
                "saved selection file exceeds its 2 MiB limit".to_owned(),
            ));
        }
        let registry: QiCutStillMomentsRegistry = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_STILL_MOMENTS_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidStillMoments(format!(
                "unsupported saved selection schema version {}",
                registry.schema_version
            )));
        }
        if registry.selections.len() > QICUT_SAVED_STILL_MOMENT_LIMIT {
            return Err(QiCutPreferencesError::InvalidStillMoments(format!(
                "registry has more than {QICUT_SAVED_STILL_MOMENT_LIMIT} selections"
            )));
        }
        for (index, selection) in registry.selections.iter().enumerate() {
            qicut_validate_still_moment_key(&selection.project_id, &selection.sequence_id)?;
            qicut_validate_still_moment_values(&selection.at_us)?;
            if registry.selections[..index].iter().any(|previous| {
                previous.project_id == selection.project_id
                    && previous.sequence_id == selection.sequence_id
            }) {
                return Err(QiCutPreferencesError::InvalidStillMoments(
                    "registry contains a duplicate project-sequence selection".to_owned(),
                ));
            }
        }
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutStillMomentsRegistry,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.selections_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("still-moments path has no parent".to_owned())
        })?;
        let encoded = serde_json::to_vec_pretty(registry)?;
        if encoded.len() as u64 > QICUT_STILL_MOMENTS_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidStillMoments(
                "saved selection registry exceeds its 2 MiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Still-Moments-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.selections_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_validate_still_moment_key(
    project_id: &str,
    sequence_id: &str,
) -> Result<(), QiCutPreferencesError> {
    for (name, value) in [("project_id", project_id), ("sequence_id", sequence_id)] {
        if value.trim().is_empty() || value.len() > 160 || value.chars().any(char::is_control) {
            return Err(QiCutPreferencesError::InvalidStillMoments(format!(
                "{name} must be 1 to 160 UTF-8 bytes without control characters"
            )));
        }
    }
    Ok(())
}

fn qicut_validate_still_moment_values(at_us: &[u64]) -> Result<(), QiCutPreferencesError> {
    if at_us.len() > QICUT_STILL_MOMENTS_PER_SELECTION_LIMIT
        || at_us.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(QiCutPreferencesError::InvalidStillMoments(
            "a selection must contain at most 500 strictly ascending unique moments".to_owned(),
        ));
    }
    Ok(())
}

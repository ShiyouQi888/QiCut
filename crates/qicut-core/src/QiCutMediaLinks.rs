//! Explicitly authorized external media locations for non-copying project links.
//!
//! A project may remember a media path, but only the current user's local location
//! allowlist can authorize QiCut to read that path. Projects cannot grant themselves access.

use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;
use thiserror::Error;

const QICUT_MEDIA_LOCATION_FILE: &str = "QiCut-Media-Locations.json";
const QICUT_MEDIA_LOCATION_SCHEMA_VERSION: u32 = 1;
const QICUT_MEDIA_LOCATION_LIMIT: usize = 64;
const QICUT_MEDIA_LOCATION_FILE_MAX_BYTES: u64 = 256 * 1024;
const QICUT_MEDIA_PATH_MAX_BYTES: usize = 32_768;

#[derive(Debug, Error)]
pub enum QiCutMediaLinkError {
    #[error("QiCut media location settings are unavailable: {0}")]
    SettingsUnavailable(String),
    #[error("could not read or write QiCut media location settings: {0}")]
    Io(#[from] std::io::Error),
    #[error("QiCut media location settings are invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("media location must be an existing absolute local directory")]
    InvalidLocation,
    #[error("at most {QICUT_MEDIA_LOCATION_LIMIT} media locations can be authorized")]
    TooManyLocations,
    #[error("the media location is not in the current user's authorized locations")]
    LocationNotAuthorized,
    #[error("the authorized media location was not found")]
    LocationNotFound,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutMediaLocationRegistry {
    product: String,
    schema_version: u32,
    locations: Vec<String>,
}

impl Default for QiCutMediaLocationRegistry {
    fn default() -> Self {
        Self {
            product: "QiCut".to_owned(),
            schema_version: QICUT_MEDIA_LOCATION_SCHEMA_VERSION,
            locations: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutMediaLocationSummary {
    /// Canonical local directory explicitly authorized by the current user.
    pub path: String,
}

#[derive(Clone, Debug)]
pub struct QiCutUserMediaLocationStore {
    settings_path: PathBuf,
}

impl QiCutUserMediaLocationStore {
    pub fn for_current_user() -> Result<Self, QiCutMediaLinkError> {
        let config_directory = if let Some(app_data) = env::var_os("APPDATA") {
            PathBuf::from(app_data).join("QiCut")
        } else if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(config_home).join("qicut")
        } else if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
            PathBuf::from(home).join(".config").join("qicut")
        } else {
            return Err(QiCutMediaLinkError::SettingsUnavailable(
                "neither APPDATA nor a user home directory is available".to_owned(),
            ));
        };
        Ok(Self {
            settings_path: config_directory.join(QICUT_MEDIA_LOCATION_FILE),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutMediaLocationSummary>, QiCutMediaLinkError> {
        Ok(self
            .load_registry()?
            .locations
            .into_iter()
            .map(|path| QiCutMediaLocationSummary { path })
            .collect())
    }

    /// Add an existing local directory to the user's allowlist after canonicalizing it.
    pub fn add(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<QiCutMediaLocationSummary, QiCutMediaLinkError> {
        let canonical = qicut_canonical_local_directory(path.as_ref())?;
        let canonical_text = qicut_path_to_string(&canonical)?;
        let mut registry = self.load_registry()?;
        if let Some(existing) = registry
            .locations
            .iter()
            .find(|existing| qicut_paths_equal(existing, &canonical_text))
        {
            return Ok(QiCutMediaLocationSummary {
                path: existing.clone(),
            });
        }
        if registry.locations.len() >= QICUT_MEDIA_LOCATION_LIMIT {
            return Err(QiCutMediaLinkError::TooManyLocations);
        }
        registry.locations.push(canonical_text.clone());
        registry.locations.sort_by_key(|value| value.to_lowercase());
        self.save_registry(&registry)?;
        Ok(QiCutMediaLocationSummary {
            path: canonical_text,
        })
    }

    /// Remove one exact canonical location from the user's allowlist.
    pub fn remove(&self, path: &str) -> Result<(), QiCutMediaLinkError> {
        if path.is_empty()
            || path.len() > QICUT_MEDIA_PATH_MAX_BYTES
            || path.chars().any(char::is_control)
            || qicut_is_network_path(path)
        {
            return Err(QiCutMediaLinkError::InvalidLocation);
        }
        let mut registry = self.load_registry()?;
        let previous_count = registry.locations.len();
        registry
            .locations
            .retain(|location| !qicut_paths_equal(location, path));
        if registry.locations.len() == previous_count {
            return Err(QiCutMediaLinkError::LocationNotFound);
        }
        self.save_registry(&registry)
    }

    /// Resolve a project-stored linked file only when its canonical location is still authorized.
    pub fn resolve_authorized_file(
        &self,
        source_path: impl AsRef<Path>,
    ) -> Result<PathBuf, QiCutMediaLinkError> {
        let source = qicut_canonical_local_file(source_path.as_ref())?;
        let source_text = qicut_path_to_string(&source)?;
        let registry = self.load_registry()?;
        for location in registry.locations {
            let root = PathBuf::from(&location);
            let Ok(canonical_root) = fs::canonicalize(&root) else {
                continue;
            };
            let canonical_root_text = qicut_path_to_string(&canonical_root)?;
            if !canonical_root.is_dir()
                || !qicut_paths_equal(&location, &canonical_root_text)
                || !qicut_path_is_within(&source_text, &canonical_root_text)
            {
                continue;
            }
            return Ok(source);
        }
        Err(QiCutMediaLinkError::LocationNotAuthorized)
    }

    fn load_registry(&self) -> Result<QiCutMediaLocationRegistry, QiCutMediaLinkError> {
        let file = match fs::File::open(&self.settings_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutMediaLocationRegistry::default());
            }
            Err(error) => return Err(error.into()),
        };
        let metadata = file.metadata()?;
        if metadata.len() > QICUT_MEDIA_LOCATION_FILE_MAX_BYTES {
            return Err(QiCutMediaLinkError::SettingsUnavailable(
                "media location file exceeds its size limit".to_owned(),
            ));
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take(QICUT_MEDIA_LOCATION_FILE_MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > QICUT_MEDIA_LOCATION_FILE_MAX_BYTES {
            return Err(QiCutMediaLinkError::SettingsUnavailable(
                "media location file exceeds its size limit".to_owned(),
            ));
        }
        let registry: QiCutMediaLocationRegistry = serde_json::from_slice(&bytes)?;
        if registry.product != "QiCut"
            || registry.schema_version != QICUT_MEDIA_LOCATION_SCHEMA_VERSION
            || registry.locations.len() > QICUT_MEDIA_LOCATION_LIMIT
            || registry.locations.iter().any(|path| {
                path.is_empty()
                    || path.len() > QICUT_MEDIA_PATH_MAX_BYTES
                    || path.chars().any(char::is_control)
                    || qicut_is_network_path(path)
                    || !Path::new(path).is_absolute()
            })
        {
            return Err(QiCutMediaLinkError::SettingsUnavailable(
                "media location file has an unsupported or invalid QiCut schema".to_owned(),
            ));
        }
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutMediaLocationRegistry,
    ) -> Result<(), QiCutMediaLinkError> {
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutMediaLinkError::SettingsUnavailable("settings path has no parent".to_owned())
        })?;
        fs::create_dir_all(parent)?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Media-Locations-")
            .tempfile_in(parent)?;
        serde_json::to_writer_pretty(&mut temporary, registry)?;
        temporary.write_all(b"\n")?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.settings_path)
            .map_err(|error| QiCutMediaLinkError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_canonical_local_directory(path: &Path) -> Result<PathBuf, QiCutMediaLinkError> {
    if !path.is_absolute()
        || qicut_is_network_path(&path.to_string_lossy())
        || path.to_string_lossy().len() > QICUT_MEDIA_PATH_MAX_BYTES
        || path.to_string_lossy().chars().any(char::is_control)
    {
        return Err(QiCutMediaLinkError::InvalidLocation);
    }
    let canonical = fs::canonicalize(path).map_err(|_| QiCutMediaLinkError::InvalidLocation)?;
    if !canonical.is_dir() || qicut_is_network_path(&canonical.to_string_lossy()) {
        return Err(QiCutMediaLinkError::InvalidLocation);
    }
    Ok(canonical)
}

fn qicut_canonical_local_file(path: &Path) -> Result<PathBuf, QiCutMediaLinkError> {
    if !path.is_absolute()
        || qicut_is_network_path(&path.to_string_lossy())
        || path.to_string_lossy().len() > QICUT_MEDIA_PATH_MAX_BYTES
        || path.to_string_lossy().chars().any(char::is_control)
    {
        return Err(QiCutMediaLinkError::InvalidLocation);
    }
    let canonical = fs::canonicalize(path).map_err(|_| QiCutMediaLinkError::InvalidLocation)?;
    if !canonical.is_file() || qicut_is_network_path(&canonical.to_string_lossy()) {
        return Err(QiCutMediaLinkError::InvalidLocation);
    }
    Ok(canonical)
}

fn qicut_path_to_string(path: &Path) -> Result<String, QiCutMediaLinkError> {
    let value = path
        .to_str()
        .filter(|value| !value.is_empty() && value.len() <= QICUT_MEDIA_PATH_MAX_BYTES)
        .ok_or(QiCutMediaLinkError::InvalidLocation)?;
    if value.chars().any(char::is_control) {
        return Err(QiCutMediaLinkError::InvalidLocation);
    }
    Ok(value.to_owned())
}

fn qicut_paths_equal(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn qicut_path_is_within(path: &str, root: &str) -> bool {
    if cfg!(windows) {
        let path = path.replace('/', "\\");
        let root = root.replace('/', "\\");
        let path = path.to_lowercase();
        let root = root.trim_end_matches('\\').to_lowercase();
        path == root || path.strip_prefix(&(root + "\\")).is_some()
    } else {
        Path::new(path).starts_with(Path::new(root))
    }
}

fn qicut_is_network_path(path: &str) -> bool {
    if path.starts_with("//") {
        return true;
    }
    let Some(rest) = path.strip_prefix("\\\\") else {
        return false;
    };
    if let Some(rest) = rest.strip_prefix("?\\") {
        return rest
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC\\"));
    }
    true
}

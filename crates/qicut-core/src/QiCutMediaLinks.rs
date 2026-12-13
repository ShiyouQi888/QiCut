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
const QICUT_MEDIA_LOCATION_SCHEMA_VERSION: u32 = 2;
const QICUT_MEDIA_LOCATION_LIMIT: usize = 64;
const QICUT_MEDIA_LOCATION_BATCH_LIMIT: usize = 64;
const QICUT_MEDIA_LOCATION_FILE_MAX_BYTES: u64 = 256 * 1024;
const QICUT_MEDIA_PATH_MAX_BYTES: usize = 32_768;
const QICUT_MEDIA_GROUP_MAX_CHARS: usize = 64;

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
    #[error(
        "a media location batch must contain between 1 and {QICUT_MEDIA_LOCATION_BATCH_LIMIT} paths"
    )]
    InvalidBatch,
    #[error("media location group must contain 1–{QICUT_MEDIA_GROUP_MAX_CHARS} visible characters")]
    InvalidGroup,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutMediaLocationRegistry {
    product: String,
    schema_version: u32,
    locations: Vec<QiCutMediaLocationEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutMediaLocationEntry {
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QiCutMediaLocationRegistryV1 {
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
    /// Optional user-facing group name for organizing authorized directories.
    pub group: Option<String>,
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
            .map(qicut_location_summary)
            .collect())
    }

    /// Add an existing local directory to the user's allowlist after canonicalizing it.
    pub fn add(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<QiCutMediaLocationSummary, QiCutMediaLinkError> {
        self.add_many(&[path.as_ref().to_path_buf()], None)?
            .into_iter()
            .next()
            .ok_or(QiCutMediaLinkError::InvalidBatch)
    }

    /// Add or organize up to 64 directories in one atomic settings update.
    /// Existing groups are preserved when `group` is `None`; a supplied group
    /// is applied to both existing and newly authorized paths in this batch.
    pub fn add_many(
        &self,
        paths: &[PathBuf],
        group: Option<&str>,
    ) -> Result<Vec<QiCutMediaLocationSummary>, QiCutMediaLinkError> {
        qicut_validate_location_batch(paths.len())?;
        if let Some(group) = group {
            qicut_validate_media_group(group)?;
        }
        let mut canonical_paths: Vec<String> = Vec::with_capacity(paths.len());
        for path in paths {
            let canonical = qicut_path_to_string(&qicut_canonical_local_directory(path)?)?;
            if !canonical_paths
                .iter()
                .any(|existing| qicut_paths_equal(existing, &canonical))
            {
                canonical_paths.push(canonical);
            }
        }

        let mut registry = self.load_registry()?;
        let added_count = canonical_paths
            .iter()
            .filter(|path| {
                !registry
                    .locations
                    .iter()
                    .any(|entry| qicut_paths_equal(&entry.path, path))
            })
            .count();
        if registry.locations.len().saturating_add(added_count) > QICUT_MEDIA_LOCATION_LIMIT {
            return Err(QiCutMediaLinkError::TooManyLocations);
        }

        let mut changed = false;
        for path in &canonical_paths {
            if let Some(existing) = registry
                .locations
                .iter_mut()
                .find(|entry| qicut_paths_equal(&entry.path, path))
            {
                if let Some(group) = group
                    && existing.group.as_deref() != Some(group)
                {
                    existing.group = Some(group.to_owned());
                    changed = true;
                }
            } else {
                registry.locations.push(QiCutMediaLocationEntry {
                    path: path.clone(),
                    group: group.map(str::to_owned),
                });
                changed = true;
            }
        }
        if changed {
            qicut_sort_media_locations(&mut registry.locations);
            self.save_registry(&registry)?;
        }
        Ok(canonical_paths
            .iter()
            .filter_map(|path| {
                registry
                    .locations
                    .iter()
                    .find(|entry| qicut_paths_equal(&entry.path, path))
                    .cloned()
                    .map(qicut_location_summary)
            })
            .collect())
    }

    /// Remove one exact canonical location from the user's allowlist.
    pub fn remove(&self, path: &str) -> Result<(), QiCutMediaLinkError> {
        self.remove_many(&[path.to_owned()]).map(|_| ())
    }

    /// Revoke up to 64 exact canonical directories as one atomic update.
    pub fn remove_many(&self, paths: &[String]) -> Result<Vec<String>, QiCutMediaLinkError> {
        qicut_validate_location_batch(paths.len())?;
        let mut requested: Vec<&str> = Vec::with_capacity(paths.len());
        for path in paths {
            if !qicut_valid_location_text(path) {
                return Err(QiCutMediaLinkError::InvalidLocation);
            }
            if !requested
                .iter()
                .any(|existing| qicut_paths_equal(existing, path))
            {
                requested.push(path.as_str());
            }
        }
        let mut registry = self.load_registry()?;
        let mut matched = Vec::with_capacity(requested.len());
        for path in requested {
            let Some(entry) = registry
                .locations
                .iter()
                .find(|entry| qicut_paths_equal(&entry.path, path))
            else {
                return Err(QiCutMediaLinkError::LocationNotFound);
            };
            matched.push(entry.path.clone());
        }
        registry.locations.retain(|entry| {
            !matched
                .iter()
                .any(|path| qicut_paths_equal(&entry.path, path))
        });
        self.save_registry(&registry)?;
        Ok(matched)
    }

    /// Assign a group to existing authorized directories; `None` clears it.
    pub fn set_group(
        &self,
        paths: &[String],
        group: Option<&str>,
    ) -> Result<Vec<QiCutMediaLocationSummary>, QiCutMediaLinkError> {
        qicut_validate_location_batch(paths.len())?;
        if let Some(group) = group {
            qicut_validate_media_group(group)?;
        }
        let mut requested: Vec<&str> = Vec::with_capacity(paths.len());
        for path in paths {
            if !qicut_valid_location_text(path) {
                return Err(QiCutMediaLinkError::InvalidLocation);
            }
            if !requested
                .iter()
                .any(|existing| qicut_paths_equal(existing, path))
            {
                requested.push(path.as_str());
            }
        }
        let mut registry = self.load_registry()?;
        let mut selected_paths = Vec::with_capacity(requested.len());
        for path in requested {
            let Some(entry) = registry
                .locations
                .iter_mut()
                .find(|entry| qicut_paths_equal(&entry.path, path))
            else {
                return Err(QiCutMediaLinkError::LocationNotFound);
            };
            entry.group = group.map(str::to_owned);
            selected_paths.push(entry.path.clone());
        }
        qicut_sort_media_locations(&mut registry.locations);
        self.save_registry(&registry)?;
        Ok(selected_paths
            .iter()
            .filter_map(|path| {
                registry
                    .locations
                    .iter()
                    .find(|entry| qicut_paths_equal(&entry.path, path))
                    .cloned()
                    .map(qicut_location_summary)
            })
            .collect())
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
            let root = PathBuf::from(&location.path);
            let Ok(canonical_root) = fs::canonicalize(&root) else {
                continue;
            };
            let canonical_root_text = qicut_path_to_string(&canonical_root)?;
            if !canonical_root.is_dir()
                || !qicut_paths_equal(&location.path, &canonical_root_text)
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
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let schema_version = value
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|version| u32::try_from(version).ok());
        let mut registry = match schema_version {
            Some(1) => {
                let legacy: QiCutMediaLocationRegistryV1 = serde_json::from_value(value)?;
                if legacy.product != "QiCut" || legacy.schema_version != 1 {
                    return Err(QiCutMediaLinkError::SettingsUnavailable(
                        "media location file has an unsupported QiCut schema".to_owned(),
                    ));
                }
                QiCutMediaLocationRegistry {
                    product: "QiCut".to_owned(),
                    schema_version: QICUT_MEDIA_LOCATION_SCHEMA_VERSION,
                    locations: legacy
                        .locations
                        .into_iter()
                        .map(|path| QiCutMediaLocationEntry { path, group: None })
                        .collect(),
                }
            }
            Some(QICUT_MEDIA_LOCATION_SCHEMA_VERSION) => {
                serde_json::from_value::<QiCutMediaLocationRegistry>(value)?
            }
            _ => {
                return Err(QiCutMediaLinkError::SettingsUnavailable(
                    "media location file has an unsupported QiCut schema".to_owned(),
                ));
            }
        };
        if registry.product != "QiCut"
            || registry.locations.len() > QICUT_MEDIA_LOCATION_LIMIT
            || registry.locations.iter().any(|entry| {
                !qicut_valid_location_text(&entry.path)
                    || entry
                        .group
                        .as_deref()
                        .is_some_and(|group| qicut_validate_media_group(group).is_err())
            })
        {
            return Err(QiCutMediaLinkError::SettingsUnavailable(
                "media location file has an unsupported or invalid QiCut schema".to_owned(),
            ));
        }
        registry.schema_version = QICUT_MEDIA_LOCATION_SCHEMA_VERSION;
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

fn qicut_validate_location_batch(count: usize) -> Result<(), QiCutMediaLinkError> {
    if !(1..=QICUT_MEDIA_LOCATION_BATCH_LIMIT).contains(&count) {
        return Err(QiCutMediaLinkError::InvalidBatch);
    }
    Ok(())
}

fn qicut_validate_media_group(group: &str) -> Result<(), QiCutMediaLinkError> {
    if group.is_empty()
        || group.trim() != group
        || group.chars().count() > QICUT_MEDIA_GROUP_MAX_CHARS
        || group.chars().any(char::is_control)
    {
        return Err(QiCutMediaLinkError::InvalidGroup);
    }
    Ok(())
}

fn qicut_valid_location_text(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= QICUT_MEDIA_PATH_MAX_BYTES
        && !path.chars().any(char::is_control)
        && !qicut_is_network_path(path)
        && Path::new(path).is_absolute()
}

fn qicut_location_summary(entry: QiCutMediaLocationEntry) -> QiCutMediaLocationSummary {
    QiCutMediaLocationSummary {
        path: entry.path,
        group: entry.group,
    }
}

fn qicut_sort_media_locations(locations: &mut [QiCutMediaLocationEntry]) {
    locations.sort_by_key(|entry| {
        (
            entry.group.as_deref().unwrap_or_default().to_lowercase(),
            entry.path.to_lowercase(),
        )
    });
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

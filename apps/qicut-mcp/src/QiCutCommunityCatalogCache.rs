//! Persistent, integrity-checked storage for the public OpenFilm community catalog snapshot.

use std::{
    env, fs,
    io::{Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const QICUT_COMMUNITY_CATALOG_MAX_BYTES: usize = 2 << 20;
const QICUT_COMMUNITY_DISK_CACHE_SCHEMA: u32 = 1;
const QICUT_COMMUNITY_DISK_CACHE_MAX_BYTES: u64 = (4 << 20) + (16 << 10);
const QICUT_COMMUNITY_DISK_CACHE_FILE: &str = "QiCut-OpenFilm-Community-Catalog.json";

#[derive(Debug, Deserialize, Serialize)]
struct QiCutCommunityDiskCacheEnvelope {
    schema_version: u32,
    fetched_at_unix_seconds: u64,
    manifest_sha256: String,
    catalog_json: String,
}

pub(super) struct QiCutCommunityDiskSnapshot {
    pub fetched_at_unix_seconds: u64,
    pub manifest_sha256: String,
    pub catalog_json: String,
}

pub(super) fn qicut_read_community_disk_cache() -> Result<Option<QiCutCommunityDiskSnapshot>, String>
{
    let path = qicut_community_disk_cache_path()?;
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("persistent community cache is not a regular file".to_owned());
    }
    if metadata.len() > QICUT_COMMUNITY_DISK_CACHE_MAX_BYTES {
        return Err("persistent community cache exceeds its size limit".to_owned());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(&path)
        .map_err(|error| error.to_string())?
        .take(QICUT_COMMUNITY_DISK_CACHE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > QICUT_COMMUNITY_DISK_CACHE_MAX_BYTES {
        return Err("persistent community cache exceeds its size limit".to_owned());
    }
    let envelope: QiCutCommunityDiskCacheEnvelope = serde_json::from_slice(&bytes)
        .map_err(|error| format!("persistent community cache JSON is invalid: {error}"))?;
    if envelope.schema_version != QICUT_COMMUNITY_DISK_CACHE_SCHEMA {
        return Err("persistent community cache schema is unsupported".to_owned());
    }
    if envelope.catalog_json.len() > QICUT_COMMUNITY_CATALOG_MAX_BYTES
        || qicut_sha256_hex(envelope.catalog_json.as_bytes()) != envelope.manifest_sha256
    {
        return Err("persistent community cache manifest digest is invalid".to_owned());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    if envelope.fetched_at_unix_seconds > now.saturating_add(300) {
        return Err("persistent community cache timestamp is in the future".to_owned());
    }
    Ok(Some(QiCutCommunityDiskSnapshot {
        fetched_at_unix_seconds: envelope.fetched_at_unix_seconds,
        manifest_sha256: envelope.manifest_sha256,
        catalog_json: envelope.catalog_json,
    }))
}

pub(super) fn qicut_write_community_disk_cache(
    raw_catalog: &str,
    manifest_sha256: &str,
    fetched_at_unix_seconds: u64,
) -> Result<(), String> {
    if raw_catalog.len() > QICUT_COMMUNITY_CATALOG_MAX_BYTES
        || qicut_sha256_hex(raw_catalog.as_bytes()) != manifest_sha256
    {
        return Err("community catalog cache content failed its size or digest check".to_owned());
    }
    let path = qicut_community_disk_cache_path()?;
    let parent = path
        .parent()
        .ok_or_else(|| "persistent community cache has no parent directory".to_owned())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("persistent community cache target is not a regular file".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let envelope = QiCutCommunityDiskCacheEnvelope {
        schema_version: QICUT_COMMUNITY_DISK_CACHE_SCHEMA,
        fetched_at_unix_seconds,
        manifest_sha256: manifest_sha256.to_owned(),
        catalog_json: raw_catalog.to_owned(),
    };
    let bytes = serde_json::to_vec(&envelope)
        .map_err(|error| format!("community cache envelope serialization failed: {error}"))?;
    if bytes.len() as u64 > QICUT_COMMUNITY_DISK_CACHE_MAX_BYTES {
        return Err("persistent community cache envelope exceeds its size limit".to_owned());
    }
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    temporary
        .write_all(&bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    temporary
        .persist(&path)
        .map(|_| ())
        .map_err(|error| error.error.to_string())
}

fn qicut_community_disk_cache_path() -> Result<PathBuf, String> {
    let nonempty_env_path = |name: &str| {
        env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let cache_directory = if let Some(local_app_data) = nonempty_env_path("LOCALAPPDATA") {
        local_app_data.join("QiCut").join("Cache")
    } else if let Some(app_data) = nonempty_env_path("APPDATA") {
        app_data.join("QiCut").join("Cache")
    } else if let Some(cache_home) = nonempty_env_path("XDG_CACHE_HOME") {
        cache_home.join("qicut")
    } else if let Some(home) =
        nonempty_env_path("USERPROFILE").or_else(|| nonempty_env_path("HOME"))
    {
        home.join(".cache").join("qicut")
    } else {
        return Err("a per-user QiCut cache directory is unavailable".to_owned());
    };
    Ok(cache_directory.join(QICUT_COMMUNITY_DISK_CACHE_FILE))
}

fn qicut_sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

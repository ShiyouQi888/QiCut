//! Short-lived editor presence records for project folders shared by QiCut instances.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use thiserror::Error;

const QICUT_PROJECT_PRESENCE_DIRECTORY: &str = "QiCut-Presence";
const QICUT_PROJECT_PRESENCE_LOCK_FILE: &str = "QiCut-Project-Presence.lock";
const QICUT_PROJECT_PRESENCE_SCHEMA_VERSION: u32 = 1;
const QICUT_PROJECT_PRESENCE_LEASE_MS: u64 = 15_000;
const QICUT_PROJECT_PRESENCE_FUTURE_TOLERANCE_MS: u64 = 30_000;
const QICUT_PROJECT_PRESENCE_FILE_LIMIT: usize = 8 * 1024;
const QICUT_PROJECT_PRESENCE_SCAN_LIMIT: usize = 128;
const QICUT_PROJECT_PRESENCE_ACTIVE_LIMIT: usize = 64;

#[derive(Debug, Error)]
pub enum QiCutProjectPresenceError {
    #[error("project identity is empty or too long")]
    InvalidProjectId,
    #[error("editor display name must contain 1–48 printable characters")]
    InvalidDisplayName,
    #[error("could not generate a unique editor session ID")]
    Random(#[from] getrandom::Error),
    #[error("project presence directory is outside the project folder")]
    UnsafeDirectory,
    #[error("could not read or write project presence: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not serialize project presence: {0}")]
    Json(#[from] serde_json::Error),
}

/// One recent QiCut editor session that can see the same project directory.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutProjectPresenceParticipant {
    pub session_id: String,
    pub display_name: String,
    pub color_index: u8,
    pub last_seen_unix_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QiCutProjectPresenceRecord {
    schema_version: u32,
    project_id: String,
    session_id: String,
    display_name: String,
    color_index: u8,
    last_seen_unix_ms: u64,
}

/// A session heartbeats one bounded project-local record and removes it on normal close.
pub struct QiCutProjectPresenceSession {
    directory: PathBuf,
    project_id: String,
    record_path: PathBuf,
    participant: QiCutProjectPresenceParticipant,
}

impl QiCutProjectPresenceSession {
    pub fn join(
        manifest_path: impl AsRef<Path>,
        project_id: &str,
        display_name: &str,
    ) -> Result<Self, QiCutProjectPresenceError> {
        if project_id.is_empty()
            || project_id.len() > 256
            || project_id.chars().any(char::is_control)
        {
            return Err(QiCutProjectPresenceError::InvalidProjectId);
        }
        let display_name = display_name.trim();
        if display_name.is_empty()
            || display_name.chars().count() > 48
            || display_name.chars().any(char::is_control)
        {
            return Err(QiCutProjectPresenceError::InvalidDisplayName);
        }
        let root = manifest_path
            .as_ref()
            .parent()
            .ok_or(QiCutProjectPresenceError::UnsafeDirectory)?;
        let root = fs::canonicalize(root)?;
        let directory = qicut_project_presence_directory(&root, project_id)?;
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random)?;
        let session_id = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let color_index = random[0] % 6;
        let participant = QiCutProjectPresenceParticipant {
            session_id: session_id.clone(),
            display_name: display_name.to_owned(),
            color_index,
            last_seen_unix_ms: qicut_project_presence_now_ms(),
        };
        let session = Self {
            record_path: directory.join(format!("{session_id}.json")),
            directory,
            project_id: project_id.to_owned(),
            participant,
        };
        session.write_heartbeat()?;
        Ok(session)
    }

    pub fn participants(
        &self,
    ) -> Result<Vec<QiCutProjectPresenceParticipant>, QiCutProjectPresenceError> {
        qicut_read_project_presence(&self.directory, &self.project_id)
    }

    pub fn heartbeat(
        &mut self,
    ) -> Result<Vec<QiCutProjectPresenceParticipant>, QiCutProjectPresenceError> {
        self.participant.last_seen_unix_ms = qicut_project_presence_now_ms();
        self.write_heartbeat()?;
        self.participants()
    }

    fn write_heartbeat(&self) -> Result<(), QiCutProjectPresenceError> {
        let lock = qicut_lock_project_presence(&self.directory)?;
        let record = QiCutProjectPresenceRecord {
            schema_version: QICUT_PROJECT_PRESENCE_SCHEMA_VERSION,
            project_id: self.project_id.clone(),
            session_id: self.participant.session_id.clone(),
            display_name: self.participant.display_name.clone(),
            color_index: self.participant.color_index,
            last_seen_unix_ms: self.participant.last_seen_unix_ms,
        };
        let mut temporary = NamedTempFile::new_in(&self.directory)?;
        serde_json::to_writer(&mut temporary, &record)?;
        temporary.write_all(b"\n")?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.record_path)
            .map_err(|error| error.error)?;
        drop(lock);
        Ok(())
    }
}

impl Drop for QiCutProjectPresenceSession {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.record_path);
    }
}

pub fn qicut_list_project_presence(
    manifest_path: impl AsRef<Path>,
    project_id: &str,
) -> Result<Vec<QiCutProjectPresenceParticipant>, QiCutProjectPresenceError> {
    if project_id.is_empty() || project_id.len() > 256 || project_id.chars().any(char::is_control) {
        return Err(QiCutProjectPresenceError::InvalidProjectId);
    }
    let root = manifest_path
        .as_ref()
        .parent()
        .ok_or(QiCutProjectPresenceError::UnsafeDirectory)?;
    let root = fs::canonicalize(root)?;
    let directory = qicut_existing_project_presence_directory(&root, project_id)?;
    let Some(directory) = directory else {
        return Ok(Vec::new());
    };
    qicut_read_project_presence(&directory, project_id)
}

fn qicut_project_presence_directory(
    root: &Path,
    project_id: &str,
) -> Result<PathBuf, QiCutProjectPresenceError> {
    let parent = root.join(QICUT_PROJECT_PRESENCE_DIRECTORY);
    qicut_create_checked_presence_directory(root, &parent)?;
    let project_hash = Sha256::digest(project_id.as_bytes());
    let project_directory = parent.join(format!("{:x}", project_hash));
    qicut_create_checked_presence_directory(root, &project_directory)?;
    Ok(project_directory)
}

fn qicut_create_checked_presence_directory(
    root: &Path,
    path: &Path,
) -> Result<(), QiCutProjectPresenceError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(_) => return Err(QiCutProjectPresenceError::UnsafeDirectory),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir(path)?,
        Err(error) => return Err(error.into()),
    }
    let resolved = fs::canonicalize(path)?;
    if !resolved.starts_with(root) {
        return Err(QiCutProjectPresenceError::UnsafeDirectory);
    }
    Ok(())
}

fn qicut_existing_project_presence_directory(
    root: &Path,
    project_id: &str,
) -> Result<Option<PathBuf>, QiCutProjectPresenceError> {
    let parent = root.join(QICUT_PROJECT_PRESENCE_DIRECTORY);
    let parent_metadata = match fs::symlink_metadata(&parent) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !parent_metadata.file_type().is_dir() {
        return Ok(None);
    }
    let parent = fs::canonicalize(parent)?;
    if !parent.starts_with(root) {
        return Err(QiCutProjectPresenceError::UnsafeDirectory);
    }
    let project_hash = Sha256::digest(project_id.as_bytes());
    let directory = parent.join(format!("{:x}", project_hash));
    match fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let resolved = fs::canonicalize(directory)?;
    if !resolved.starts_with(&parent) {
        return Err(QiCutProjectPresenceError::UnsafeDirectory);
    }
    Ok(Some(resolved))
}

fn qicut_read_project_presence(
    directory: &Path,
    project_id: &str,
) -> Result<Vec<QiCutProjectPresenceParticipant>, QiCutProjectPresenceError> {
    let _lock = qicut_lock_project_presence(directory)?;
    let now_ms = qicut_project_presence_now_ms();
    let mut participants = Vec::new();
    let mut entries = fs::read_dir(directory)?;
    for _ in 0..QICUT_PROJECT_PRESENCE_SCAN_LIMIT {
        let Some(entry) = entries.next() else {
            break;
        };
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if !file_type.is_file() {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(session_id) = file_name.strip_suffix(".json") else {
            continue;
        };
        if !qicut_project_presence_session_id_is_valid(session_id) {
            continue;
        }
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if metadata.len() > QICUT_PROJECT_PRESENCE_FILE_LIMIT as u64 {
            continue;
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        if file
            .take(QICUT_PROJECT_PRESENCE_FILE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() > QICUT_PROJECT_PRESENCE_FILE_LIMIT
        {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<QiCutProjectPresenceRecord>(&bytes) else {
            continue;
        };
        if record.schema_version != QICUT_PROJECT_PRESENCE_SCHEMA_VERSION
            || record.project_id != project_id
            || record.session_id != session_id
            || !qicut_project_presence_display_name_is_valid(&record.display_name)
            || record.color_index >= 6
            || record.last_seen_unix_ms
                > now_ms.saturating_add(QICUT_PROJECT_PRESENCE_FUTURE_TOLERANCE_MS)
        {
            continue;
        }
        if now_ms.saturating_sub(record.last_seen_unix_ms) > QICUT_PROJECT_PRESENCE_LEASE_MS {
            let _ = fs::remove_file(path);
            continue;
        }
        participants.push(QiCutProjectPresenceParticipant {
            session_id: record.session_id,
            display_name: record.display_name,
            color_index: record.color_index,
            last_seen_unix_ms: record.last_seen_unix_ms,
        });
        if participants.len() >= QICUT_PROJECT_PRESENCE_ACTIVE_LIMIT {
            break;
        }
    }
    participants.sort_by(|left, right| {
        left.display_name
            .cmp(&right.display_name)
            .then_with(|| left.session_id.cmp(&right.session_id))
    });
    Ok(participants)
}

fn qicut_lock_project_presence(directory: &Path) -> Result<File, QiCutProjectPresenceError> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join(QICUT_PROJECT_PRESENCE_LOCK_FILE))?;
    lock.lock()?;
    Ok(lock)
}

fn qicut_project_presence_session_id_is_valid(session_id: &str) -> bool {
    session_id.len() == 32
        && session_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn qicut_project_presence_display_name_is_valid(display_name: &str) -> bool {
    let name = display_name.trim();
    !name.is_empty() && name.chars().count() <= 48 && !name.chars().any(char::is_control)
}

fn qicut_project_presence_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or_default()
}

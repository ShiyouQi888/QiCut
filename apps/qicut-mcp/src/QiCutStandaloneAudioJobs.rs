//! Durable no-retry reservations for standalone provider music and sound-effect generation.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

const QICUT_STANDALONE_AUDIO_JOURNAL: &str = "QiCut-Audio-Generation-Jobs.json";
const QICUT_STANDALONE_AUDIO_LOCK: &str = "QiCut-Audio-Generation-Jobs.lock";
const QICUT_STANDALONE_AUDIO_SCHEMA: u32 = 1;
const QICUT_STANDALONE_AUDIO_JOB_LIMIT: usize = 512;
const QICUT_STANDALONE_AUDIO_FILE_LIMIT: u64 = 2 << 20;

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub(super) struct QiCutStandaloneAudioJob {
    pub(super) operation_id: String,
    pub(super) request_fingerprint: String,
    pub(super) media_kind: String,
    pub(super) provider: String,
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) asset_id: String,
    pub(super) status: String,
    pub(super) created_at_unix_ms: u128,
    pub(super) updated_at_unix_ms: u128,
}

#[derive(Deserialize, Serialize)]
struct QiCutStandaloneAudioJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutStandaloneAudioJob>,
}

struct QiCutStandaloneAudioState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutStandaloneAudioJob>,
}

#[derive(Clone)]
pub(super) struct QiCutStandaloneAudioJobs {
    state: Arc<Mutex<QiCutStandaloneAudioState>>,
}

impl QiCutStandaloneAudioJobs {
    pub(super) fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_STANDALONE_AUDIO_LOCK);
        qicut_standalone_audio_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open standalone audio job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!("another QiCut MCP process is managing standalone audio jobs: {error}")
        })?;

        let journal_path = project_root.join(QICUT_STANDALONE_AUDIO_JOURNAL);
        qicut_standalone_audio_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect standalone audio journal: {error}"))?;
            if metadata.len() > QICUT_STANDALONE_AUDIO_FILE_LIMIT {
                return Err("standalone audio job journal exceeds its 2 MiB limit".to_owned());
            }
            let mut bytes = Vec::with_capacity(metadata.len() as usize);
            File::open(&journal_path)
                .and_then(|file| {
                    file.take(QICUT_STANDALONE_AUDIO_FILE_LIMIT + 1)
                        .read_to_end(&mut bytes)
                })
                .map_err(|error| format!("could not read standalone audio journal: {error}"))?;
            if bytes.len() as u64 > QICUT_STANDALONE_AUDIO_FILE_LIMIT {
                return Err("standalone audio job journal exceeds its 2 MiB limit".to_owned());
            }
            let journal: QiCutStandaloneAudioJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("standalone audio job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_STANDALONE_AUDIO_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_STANDALONE_AUDIO_JOB_LIMIT
            {
                return Err(
                    "standalone audio journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_standalone_audio_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "standalone audio journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutStandaloneAudioState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Persist a no-retry reservation before making a potentially billable synchronous request.
    pub(super) fn reserve(
        &self,
        project_id: &str,
        job: QiCutStandaloneAudioJob,
    ) -> Result<Option<QiCutStandaloneAudioJob>, &'static str> {
        if !qicut_standalone_audio_job_is_valid(&job) || job.status != "submitting" {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        if let Some(existing) = state.jobs.get(&job.operation_id) {
            if existing.request_fingerprint == job.request_fingerprint
                && existing.media_kind == job.media_kind
                && existing.provider == job.provider
                && existing.service_id == job.service_id
                && existing.model == job.model
                && existing.asset_id == job.asset_id
            {
                return Ok(Some(existing.clone()));
            }
            return Err("OPERATION_CONFLICT");
        }
        if state.jobs.len() >= QICUT_STANDALONE_AUDIO_JOB_LIMIT {
            return Err("JOB_RETENTION_LIMIT");
        }
        state.jobs.insert(job.operation_id.clone(), job.clone());
        if self.persist_locked(&state).is_err() {
            state.jobs.remove(&job.operation_id);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(None)
    }

    pub(super) fn get(
        &self,
        project_id: &str,
        operation_id: &str,
    ) -> Result<Option<QiCutStandaloneAudioJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub(super) fn complete(
        &self,
        project_id: &str,
        operation_id: &str,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "submitting" {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = "completed".to_owned();
            job.updated_at_unix_ms = qicut_standalone_audio_now_ms();
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutStandaloneAudioJob) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let previous = state
            .jobs
            .get(operation_id)
            .cloned()
            .ok_or("JOB_NOT_FOUND")?;
        let job = state.jobs.get_mut(operation_id).ok_or("JOB_NOT_FOUND")?;
        change(job)?;
        if !qicut_standalone_audio_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutStandaloneAudioState) -> Result<(), String> {
        let journal = QiCutStandaloneAudioJournal {
            schema_version: QICUT_STANDALONE_AUDIO_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "standalone audio journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix(".QiCut-audio-generation-")
            .tempfile_in(parent)
            .map_err(|error| format!("could not create standalone audio journal: {error}"))?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize standalone audio journal: {error}"))?;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush standalone audio journal: {error}"))?;
        temporary.persist(&state.journal_path).map_err(|error| {
            format!("could not commit standalone audio journal: {}", error.error)
        })?;
        Ok(())
    }
}

fn qicut_standalone_audio_job_is_valid(job: &QiCutStandaloneAudioJob) -> bool {
    let printable_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let model_matches = match (job.provider.as_str(), job.media_kind.as_str()) {
        ("elevenlabs", "music") => matches!(job.model.as_str(), "music_v2_5" | "music_v2"),
        ("elevenlabs", "sound_effect") => job.model == "eleven_text_to_sound_v3",
        ("doubao", "music" | "sound_effect") => job.model == "seed-audio-1.0",
        _ => false,
    };
    printable_id(&job.operation_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && printable_id(&job.service_id, 64)
        && printable_id(&job.asset_id, 96)
        && model_matches
        && matches!(job.status.as_str(), "submitting" | "completed")
        && job.created_at_unix_ms > 0
        && job.updated_at_unix_ms >= job.created_at_unix_ms
}

fn qicut_standalone_audio_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_standalone_audio_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "standalone audio journal paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect standalone audio journal: {error}"
        )),
    }
}

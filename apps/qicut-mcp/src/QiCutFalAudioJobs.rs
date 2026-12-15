//! Durable Fal queue checkpoints for Canvas and standalone audio generation.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

const QICUT_FAL_AUDIO_JOURNAL: &str = "QiCut-Fal-Audio-Jobs.json";
const QICUT_FAL_AUDIO_LOCK: &str = "QiCut-Fal-Audio-Jobs.lock";
const QICUT_FAL_AUDIO_SCHEMA: u32 = 1;
const QICUT_FAL_AUDIO_JOB_LIMIT: usize = 512;
const QICUT_FAL_AUDIO_JOURNAL_LIMIT_BYTES: u64 = 4 << 20;

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub(super) struct QiCutFalAudioJob {
    /// Existing journal records default to false and retain their Canvas board/node binding.
    #[serde(default)]
    pub(super) standalone: bool,
    pub(super) board_id: String,
    pub(super) node_id: String,
    pub(super) operation_id: String,
    pub(super) asset_id: String,
    pub(super) request_fingerprint: String,
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) status_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) response_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) imported_asset_id: Option<String>,
    pub(super) created_at_unix_ms: u128,
    pub(super) updated_at_unix_ms: u128,
}

#[derive(Serialize, Deserialize)]
struct QiCutFalAudioJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutFalAudioJob>,
}

struct QiCutFalAudioState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutFalAudioJob>,
}

#[derive(Clone)]
pub(super) struct QiCutFalAudioJobs {
    state: Arc<Mutex<QiCutFalAudioState>>,
}

impl QiCutFalAudioJobs {
    pub(super) fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_FAL_AUDIO_LOCK);
        qicut_fal_audio_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open Fal audio job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!(
                "another QiCut MCP process is managing Fal audio jobs for this project: {error}"
            )
        })?;

        let journal_path = project_root.join(QICUT_FAL_AUDIO_JOURNAL);
        qicut_fal_audio_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect Fal audio job journal: {error}"))?;
            if metadata.len() > QICUT_FAL_AUDIO_JOURNAL_LIMIT_BYTES {
                return Err("Fal audio job journal exceeds the 4 MiB limit".to_owned());
            }
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read Fal audio job journal: {error}"))?;
            let journal: QiCutFalAudioJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Fal audio job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_FAL_AUDIO_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_FAL_AUDIO_JOB_LIMIT
            {
                return Err(
                    "Fal audio job journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_fal_audio_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "Fal audio job journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutFalAudioState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Persist the no-retry reservation before any paid Fal submission is sent.
    pub(super) fn reserve(
        &self,
        project_id: &str,
        job: QiCutFalAudioJob,
    ) -> Result<Option<QiCutFalAudioJob>, &'static str> {
        if !qicut_fal_audio_job_is_valid(&job) || job.status != "submitting" {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        if let Some(existing) = state.jobs.get(&job.operation_id) {
            if existing.standalone == job.standalone
                && existing.board_id == job.board_id
                && existing.node_id == job.node_id
                && existing.asset_id == job.asset_id
                && existing.request_fingerprint == job.request_fingerprint
                && existing.service_id == job.service_id
                && existing.model == job.model
            {
                return Ok(Some(existing.clone()));
            }
            return Err("CANVAS_OPERATION_CONFLICT");
        }
        if state.jobs.len() >= QICUT_FAL_AUDIO_JOB_LIMIT {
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
    ) -> Result<Option<QiCutFalAudioJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub(super) fn accept(
        &self,
        project_id: &str,
        operation_id: &str,
        request_id: String,
        status_path: String,
        response_path: String,
    ) -> Result<(), &'static str> {
        if request_id.is_empty()
            || request_id.len() > 256
            || request_id.chars().any(char::is_control)
            || !qicut_fal_audio_relative_queue_path_is_valid(&status_path)
            || !qicut_fal_audio_relative_queue_path_is_valid(&response_path)
        {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.status != "submitting" {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = "accepted".to_owned();
            job.request_id = Some(request_id);
            job.status_path = Some(status_path);
            job.response_path = Some(response_path);
            job.updated_at_unix_ms = qicut_fal_audio_now_ms();
            Ok(())
        })
    }

    pub(super) fn fail(
        &self,
        project_id: &str,
        operation_id: &str,
        message: String,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "accepted" {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = "failed".to_owned();
            job.error = Some(message.chars().take(1000).collect());
            job.updated_at_unix_ms = qicut_fal_audio_now_ms();
            Ok(())
        })
    }

    pub(super) fn complete(
        &self,
        project_id: &str,
        operation_id: &str,
        asset_id: String,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "accepted" || asset_id != job.asset_id {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = "completed".to_owned();
            job.imported_asset_id = Some(asset_id);
            job.updated_at_unix_ms = qicut_fal_audio_now_ms();
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutFalAudioJob) -> Result<(), &'static str>,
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
        if !qicut_fal_audio_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutFalAudioState) -> Result<(), String> {
        let journal = QiCutFalAudioJournal {
            schema_version: QICUT_FAL_AUDIO_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "Fal audio job journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Fal-Audio-")
            .tempfile_in(parent)
            .map_err(|error| {
                format!("could not create Fal audio job journal temp file: {error}")
            })?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize Fal audio job journal: {error}"))?;
        use std::io::Write;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush Fal audio job journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit Fal audio job journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_fal_audio_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_fal_audio_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "Fal audio job state paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect Fal audio job state file: {error}"
        )),
    }
}

fn qicut_fal_audio_relative_queue_path_is_valid(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && !path.contains('\\')
        && !path
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .split('/')
            .any(|part| part == "." || part == "..")
}

fn qicut_fal_audio_job_is_valid(job: &QiCutFalAudioJob) -> bool {
    let valid_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let endpoints_match = job.request_id.as_deref().is_some_and(|request_id| {
        let status_path = format!("/{}/requests/{request_id}/status", job.model);
        let response_path = format!("/{}/requests/{request_id}", job.model);
        job.status_path.as_deref() == Some(status_path.as_str())
            && job.response_path.as_deref() == Some(response_path.as_str())
    });
    (if job.standalone {
        job.board_id.is_empty() && job.node_id.is_empty()
    } else {
        valid_id(&job.board_id, 128) && valid_id(&job.node_id, 128)
    }) && valid_id(&job.operation_id, 128)
        && valid_id(&job.asset_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && valid_id(&job.service_id, 64)
        && matches!(
            job.model.as_str(),
            "fal-ai/stable-audio-25/text-to-audio" | "fal-ai/lyria2"
        )
        && matches!(
            job.status.as_str(),
            "submitting" | "accepted" | "failed" | "completed"
        )
        && job.request_id.as_deref().is_none_or(|request_id| {
            valid_id(request_id, 256)
                && request_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        && job
            .status_path
            .as_deref()
            .is_none_or(qicut_fal_audio_relative_queue_path_is_valid)
        && job
            .response_path
            .as_deref()
            .is_none_or(qicut_fal_audio_relative_queue_path_is_valid)
        && (job.status == "submitting"
            || (job.request_id.is_some()
                && job.status_path.is_some()
                && job.response_path.is_some()))
        && (job.status != "submitting"
            || (job.request_id.is_none()
                && job.status_path.is_none()
                && job.response_path.is_none()))
        && (job.status == "submitting" || endpoints_match)
        && (job.status != "failed" || job.error.is_some())
        && (job.status != "completed" || job.imported_asset_id.as_deref() == Some(&job.asset_id))
        && job.error.as_deref().is_none_or(|error| error.len() <= 1000)
        && job.created_at_unix_ms > 0
        && job.updated_at_unix_ms >= job.created_at_unix_ms
}

//! Durable Fal FLUX.2 image queue operations. Reservations are saved before billable submissions.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

const QICUT_FAL_IMAGE_JOURNAL: &str = "QiCut-Fal-Image-Jobs.json";
const QICUT_FAL_IMAGE_LOCK: &str = "QiCut-Fal-Image-Jobs.lock";
const QICUT_FAL_IMAGE_SCHEMA: u32 = 1;
const QICUT_FAL_IMAGE_JOB_LIMIT: usize = 200;
const QICUT_FAL_IMAGE_JOURNAL_LIMIT_BYTES: u64 = 16 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct QiCutFalImageJob {
    pub(super) operation_id: String,
    pub(super) request_fingerprint: String,
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) endpoint: String,
    pub(super) prompt: String,
    pub(super) aspect_ratio: String,
    pub(super) size: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) imported_asset_id: Option<String>,
    pub(super) created_at_unix_ms: u128,
    pub(super) updated_at_unix_ms: u128,
}

#[derive(Serialize, Deserialize)]
struct QiCutFalImageJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutFalImageJob>,
}

struct QiCutFalImageState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutFalImageJob>,
}

#[derive(Clone)]
pub(super) struct QiCutFalImageJobs {
    state: Arc<Mutex<QiCutFalImageState>>,
}

impl QiCutFalImageJobs {
    pub(super) fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_FAL_IMAGE_LOCK);
        qicut_fal_image_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open Fal image job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!(
                "another QiCut MCP process is managing Fal image jobs for this project: {error}"
            )
        })?;

        let journal_path = project_root.join(QICUT_FAL_IMAGE_JOURNAL);
        qicut_fal_image_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect Fal image job journal: {error}"))?;
            if metadata.len() > QICUT_FAL_IMAGE_JOURNAL_LIMIT_BYTES {
                return Err("Fal image job journal exceeds the 16 MiB limit".to_owned());
            }
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read Fal image job journal: {error}"))?;
            let journal: QiCutFalImageJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Fal image job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_FAL_IMAGE_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_FAL_IMAGE_JOB_LIMIT
            {
                return Err(
                    "Fal image job journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_fal_image_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "Fal image job journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutFalImageState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Persist before dispatch so an ambiguous provider result cannot trigger an automatic paid retry.
    pub(super) fn reserve(
        &self,
        project_id: &str,
        job: QiCutFalImageJob,
    ) -> Result<Option<QiCutFalImageJob>, &'static str> {
        if !qicut_fal_image_job_is_valid(&job) || job.status != "submitting" {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        if let Some(existing) = state.jobs.get(&job.operation_id) {
            if existing.request_fingerprint == job.request_fingerprint
                && existing.service_id == job.service_id
                && existing.model == job.model
                && existing.endpoint == job.endpoint
                && existing.prompt == job.prompt
                && existing.aspect_ratio == job.aspect_ratio
                && existing.size == job.size
                && existing.width == job.width
                && existing.height == job.height
            {
                return Ok(Some(existing.clone()));
            }
            return Err("OPERATION_CONFLICT");
        }
        if state.jobs.len() >= QICUT_FAL_IMAGE_JOB_LIMIT {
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
    ) -> Result<Option<QiCutFalImageJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub(super) fn list(&self, project_id: &str) -> Result<Vec<QiCutFalImageJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut jobs = state.jobs.values().cloned().collect::<Vec<_>>();
        jobs.sort_by_key(|job| job.created_at_unix_ms);
        Ok(jobs)
    }

    pub(super) fn accept(
        &self,
        project_id: &str,
        operation_id: &str,
        request_id: String,
    ) -> Result<(), &'static str> {
        if request_id.is_empty()
            || request_id.len() > 256
            || !request_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.status != "submitting" {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = "accepted".to_owned();
            job.request_id = Some(request_id);
            job.updated_at_unix_ms = qicut_fal_image_now_ms();
            Ok(())
        })
    }

    pub(super) fn update_status(
        &self,
        project_id: &str,
        operation_id: &str,
        status: &str,
        error: Option<String>,
    ) -> Result<(), &'static str> {
        if !matches!(
            status,
            "accepted" | "in_progress" | "completed" | "failed" | "cancelled"
        ) {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.request_id.is_none()
                || job.status == "submitting"
                || job.imported_asset_id.is_some()
                || (matches!(job.status.as_str(), "completed" | "failed" | "cancelled")
                    && job.status != status)
            {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = status.to_owned();
            job.error = error.map(|message| message.chars().take(1000).collect());
            job.updated_at_unix_ms = qicut_fal_image_now_ms();
            Ok(())
        })
    }

    pub(super) fn mark_imported(
        &self,
        project_id: &str,
        operation_id: &str,
        asset_id: String,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "completed" || job.imported_asset_id.is_some() {
                return Err("JOB_STATE_CONFLICT");
            }
            job.imported_asset_id = Some(asset_id);
            job.updated_at_unix_ms = qicut_fal_image_now_ms();
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutFalImageJob) -> Result<(), &'static str>,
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
        if !qicut_fal_image_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutFalImageState) -> Result<(), String> {
        let journal = QiCutFalImageJournal {
            schema_version: QICUT_FAL_IMAGE_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "Fal image job journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Fal-Image-")
            .tempfile_in(parent)
            .map_err(|error| {
                format!("could not create Fal image job journal temp file: {error}")
            })?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize Fal image job journal: {error}"))?;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush Fal image job journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit Fal image job journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_fal_image_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_fal_image_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "Fal image job state paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect Fal image job state file: {error}"
        )),
    }
}

fn qicut_fal_image_job_is_valid(job: &QiCutFalImageJob) -> bool {
    let valid_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let request = super::qicut_fal_image::QiCutFalImageRequest {
        model: job.model.clone(),
        prompt: job.prompt.clone(),
        aspect_ratio: Some(job.aspect_ratio.clone()),
        size: Some(job.size.clone()),
    };
    let Ok(plan) = super::qicut_fal_image::qicut_fal_image_plan(&request) else {
        return false;
    };
    valid_id(&job.operation_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && valid_id(&job.service_id, 64)
        && job.endpoint == plan.endpoint
        && job.aspect_ratio == plan.aspect_ratio
        && job.size == plan.size
        && job.width == plan.width
        && job.height == plan.height
        && matches!(
            job.status.as_str(),
            "submitting" | "accepted" | "in_progress" | "completed" | "failed" | "cancelled"
        )
        && job.request_id.as_deref().is_none_or(|id| {
            valid_id(id, 256)
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        && ((job.status == "submitting") == job.request_id.is_none())
        && job
            .error
            .as_deref()
            .is_none_or(|message| message.len() <= 1000 && !message.chars().any(char::is_control))
        && job
            .imported_asset_id
            .as_deref()
            .is_none_or(|asset_id| valid_id(asset_id, 96) && job.status == "completed")
        && job.updated_at_unix_ms >= job.created_at_unix_ms
}

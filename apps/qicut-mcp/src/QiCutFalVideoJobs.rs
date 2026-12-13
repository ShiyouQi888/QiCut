//! Durable Fal video queue operations. Reservations are persisted before billable submissions.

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

const QICUT_FAL_VIDEO_JOURNAL: &str = "QiCut-Fal-Video-Jobs.json";
const QICUT_FAL_VIDEO_LOCK: &str = "QiCut-Fal-Video-Jobs.lock";
const QICUT_FAL_VIDEO_SCHEMA: u32 = 1;
const QICUT_FAL_VIDEO_JOB_LIMIT: usize = 200;
const QICUT_FAL_VIDEO_JOURNAL_LIMIT_BYTES: u64 = 16 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct QiCutFalVideoCanvasTarget {
    pub(super) board_id: String,
    pub(super) node_id: String,
    pub(super) operation_id: String,
    pub(super) asset_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct QiCutFalVideoJob {
    pub(super) operation_id: String,
    pub(super) request_fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) canvas_target: Option<QiCutFalVideoCanvasTarget>,
    pub(super) service_id: String,
    pub(super) model: String,
    pub(super) endpoint: String,
    pub(super) prompt: String,
    pub(super) duration_seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) aspect_ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) first_frame_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_frame_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) reference_image_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) reference_video_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) reference_audio_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) source_audio_duration_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) source_video_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) source_video_duration_us: Option<u64>,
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
struct QiCutFalVideoJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutFalVideoJob>,
}

struct QiCutFalVideoState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutFalVideoJob>,
}

#[derive(Clone)]
pub(super) struct QiCutFalVideoJobs {
    state: Arc<Mutex<QiCutFalVideoState>>,
}

impl QiCutFalVideoJobs {
    pub(super) fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_FAL_VIDEO_LOCK);
        qicut_fal_video_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open Fal video job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!(
                "another QiCut MCP process is managing Fal video jobs for this project: {error}"
            )
        })?;

        let journal_path = project_root.join(QICUT_FAL_VIDEO_JOURNAL);
        qicut_fal_video_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect Fal video job journal: {error}"))?;
            if metadata.len() > QICUT_FAL_VIDEO_JOURNAL_LIMIT_BYTES {
                return Err("Fal video job journal exceeds the 16 MiB limit".to_owned());
            }
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read Fal video job journal: {error}"))?;
            let journal: QiCutFalVideoJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Fal video job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_FAL_VIDEO_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_FAL_VIDEO_JOB_LIMIT
            {
                return Err(
                    "Fal video job journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_fal_video_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "Fal video job journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutFalVideoState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Persist an operation reservation before sending a billable request. Existing matching IDs never resubmit.
    pub(super) fn reserve(
        &self,
        project_id: &str,
        job: QiCutFalVideoJob,
    ) -> Result<Option<QiCutFalVideoJob>, &'static str> {
        if !qicut_fal_video_job_is_valid(&job) || job.status != "submitting" {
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
                && existing.prompt == job.prompt
                && existing.duration_seconds == job.duration_seconds
                && existing.aspect_ratio == job.aspect_ratio
                && existing.first_frame_asset_id == job.first_frame_asset_id
                && existing.last_frame_asset_id == job.last_frame_asset_id
                && existing.reference_image_asset_ids == job.reference_image_asset_ids
                && existing.reference_video_asset_id == job.reference_video_asset_id
                && existing.reference_audio_asset_id == job.reference_audio_asset_id
                && existing.source_audio_duration_us == job.source_audio_duration_us
                && existing.source_video_asset_id == job.source_video_asset_id
                && existing.source_video_duration_us == job.source_video_duration_us
                && existing.canvas_target == job.canvas_target
            {
                return Ok(Some(existing.clone()));
            }
            return Err("OPERATION_CONFLICT");
        }
        if state.jobs.len() >= QICUT_FAL_VIDEO_JOB_LIMIT {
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
    ) -> Result<Option<QiCutFalVideoJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub(super) fn list(&self, project_id: &str) -> Result<Vec<QiCutFalVideoJob>, &'static str> {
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
            job.updated_at_unix_ms = qicut_fal_video_now_ms();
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
            job.updated_at_unix_ms = qicut_fal_video_now_ms();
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
            job.updated_at_unix_ms = qicut_fal_video_now_ms();
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutFalVideoJob) -> Result<(), &'static str>,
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
        if !qicut_fal_video_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutFalVideoState) -> Result<(), String> {
        let journal = QiCutFalVideoJournal {
            schema_version: QICUT_FAL_VIDEO_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "Fal video job journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Fal-Video-")
            .tempfile_in(parent)
            .map_err(|error| {
                format!("could not create Fal video job journal temp file: {error}")
            })?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize Fal video job journal: {error}"))?;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush Fal video job journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit Fal video job journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_fal_video_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_fal_video_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "Fal video job state paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect Fal video job state file: {error}"
        )),
    }
}

fn qicut_fal_video_job_is_valid(job: &QiCutFalVideoJob) -> bool {
    let valid_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let expected_endpoint = if let Some(model) =
        super::qicut_fal_video::qicut_fal_video_speech_model(&job.model)
    {
        Some(model.endpoint)
    } else if job.source_video_asset_id.is_some() {
        super::qicut_fal_video::qicut_fal_video_clip_model(&job.model).map(|model| model.endpoint)
    } else {
        let Some(model) = super::qicut_fal_video::qicut_fal_video_model(&job.model) else {
            return false;
        };
        if !job.reference_image_asset_ids.is_empty()
            || job.reference_video_asset_id.is_some()
            || job.reference_audio_asset_id.is_some()
        {
            model.reference_endpoint
        } else if job.first_frame_asset_id.is_some() {
            Some(model.image_endpoint)
        } else {
            Some(model.text_endpoint)
        }
    };
    let unique_references = job
        .reference_image_asset_ids
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
        == job.reference_image_asset_ids.len();
    valid_id(&job.operation_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && valid_id(&job.service_id, 64)
        && super::qicut_fal_video::qicut_fal_video_endpoint_is_valid(&job.model, &job.endpoint)
        && expected_endpoint == Some(job.endpoint.as_str())
        && super::qicut_fal_video::qicut_fal_video_validate_request(
            &job.model,
            &job.prompt,
            job.duration_seconds,
            job.aspect_ratio.as_deref(),
            super::qicut_fal_video::QiCutFalVideoInputProfile {
                has_first_frame: job.first_frame_asset_id.is_some(),
                has_last_frame: job.last_frame_asset_id.is_some(),
                reference_image_count: job.reference_image_asset_ids.len(),
                has_reference_video: job.reference_video_asset_id.is_some(),
                has_reference_audio: job.reference_audio_asset_id.is_some(),
                source_video_duration_us: job.source_video_duration_us,
                source_audio_duration_us: job.source_audio_duration_us,
            },
        )
        .is_ok()
        && unique_references
        && job
            .reference_image_asset_ids
            .iter()
            .all(|id| valid_id(id, 128))
        && job
            .reference_video_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 128))
        && job
            .reference_audio_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 128))
        && (job.reference_audio_asset_id.is_some() == job.source_audio_duration_us.is_some())
        && job
            .source_video_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 128))
        && (job.source_video_asset_id.is_some() == job.source_video_duration_us.is_some())
        && (job.reference_video_asset_id.is_none()
            || (job.first_frame_asset_id.is_none() && job.last_frame_asset_id.is_none()))
        && job
            .first_frame_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 128))
        && job
            .last_frame_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 128))
        && (job.reference_image_asset_ids.is_empty()
            || job.reference_audio_asset_id.is_some()
            || (job.first_frame_asset_id.is_none() && job.last_frame_asset_id.is_none()))
        && (job.reference_audio_asset_id.is_none()
            || job.first_frame_asset_id.as_ref().is_none_or(|first| {
                !job.reference_image_asset_ids
                    .iter()
                    .any(|reference| reference == first)
            }))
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
        && (job.status == "submitting") == job.request_id.is_none()
        && (job.status != "failed" || job.error.is_some())
        && job.error.as_deref().is_none_or(|error| error.len() <= 1000)
        && job
            .imported_asset_id
            .as_deref()
            .is_none_or(|id| valid_id(id, 96))
        && job.canvas_target.as_ref().is_none_or(|target| {
            valid_id(&target.board_id, 128)
                && valid_id(&target.node_id, 128)
                && target.operation_id == job.operation_id
                && valid_id(&target.asset_id, 96)
                && job
                    .imported_asset_id
                    .as_deref()
                    .is_none_or(|asset_id| asset_id == target.asset_id)
        })
        && (job.imported_asset_id.is_none() || job.status == "completed")
        && job.created_at_unix_ms > 0
        && job.updated_at_unix_ms >= job.created_at_unix_ms
}

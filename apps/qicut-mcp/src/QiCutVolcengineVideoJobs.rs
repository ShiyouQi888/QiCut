//! Durable, project-local Seedance task reservations and recovery state.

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

const QICUT_VOLCENGINE_VIDEO_JOURNAL: &str = "QiCut-Volcengine-Video-Jobs.json";
const QICUT_VOLCENGINE_VIDEO_LOCK: &str = "QiCut-Volcengine-Video-Jobs.lock";
const QICUT_VOLCENGINE_VIDEO_SCHEMA: u32 = 1;
const QICUT_VOLCENGINE_VIDEO_JOB_LIMIT: usize = 200;
const QICUT_VOLCENGINE_VIDEO_JOURNAL_LIMIT: u64 = 16 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QiCutVolcengineVideoCanvasTarget {
    pub board_id: String,
    pub node_id: String,
    pub operation_id: String,
    pub asset_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutVolcengineVideoJob {
    pub operation_id: String,
    pub request_fingerprint: String,
    pub plan: super::qicut_volcengine_video::QiCutVolcengineVideoPlan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_target: Option<QiCutVolcengineVideoCanvasTarget>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_duration_seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_asset_id: Option<String>,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutVolcengineVideoJobSummary {
    pub operation_id: String,
    pub request_fingerprint: String,
    pub service_id: String,
    pub model: String,
    pub duration_seconds: u32,
    pub aspect_ratio: String,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    pub reference_audio_asset_ids: Vec<String>,
    pub reference_video_ark_asset_ids: Vec<String>,
    pub status: String,
    pub task_id: Option<String>,
    pub error: Option<String>,
    pub output_duration_seconds: Option<f64>,
    pub completion_tokens: Option<u64>,
    pub imported_asset_id: Option<String>,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
}

impl From<&QiCutVolcengineVideoJob> for QiCutVolcengineVideoJobSummary {
    fn from(job: &QiCutVolcengineVideoJob) -> Self {
        Self {
            operation_id: job.operation_id.clone(),
            request_fingerprint: job.request_fingerprint.clone(),
            service_id: job.plan.service_id.clone(),
            model: job.plan.model.clone(),
            duration_seconds: job.plan.duration_seconds,
            aspect_ratio: job.plan.aspect_ratio.clone(),
            resolution: job.plan.resolution.clone(),
            first_frame_asset_id: job.plan.first_frame_asset_id.clone(),
            last_frame_asset_id: job.plan.last_frame_asset_id.clone(),
            reference_image_asset_ids: job.plan.reference_image_asset_ids.clone(),
            reference_audio_asset_ids: job.plan.reference_audio_asset_ids.clone(),
            reference_video_ark_asset_ids: job.plan.reference_video_ark_asset_ids.clone(),
            status: job.status.clone(),
            task_id: job.task_id.clone(),
            error: job.error.clone(),
            output_duration_seconds: job.output_duration_seconds,
            completion_tokens: job.completion_tokens,
            imported_asset_id: job.imported_asset_id.clone(),
            created_at_unix_ms: job.created_at_unix_ms,
            updated_at_unix_ms: job.updated_at_unix_ms,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct QiCutVolcengineVideoJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutVolcengineVideoJob>,
}

struct QiCutVolcengineVideoState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutVolcengineVideoJob>,
}

#[derive(Clone)]
pub struct QiCutVolcengineVideoJobs {
    state: Arc<Mutex<QiCutVolcengineVideoState>>,
}

impl QiCutVolcengineVideoJobs {
    pub fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_VOLCENGINE_VIDEO_LOCK);
        qicut_volcengine_video_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open Seedance task lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!("another QiCut MCP process manages this project's Seedance tasks: {error}")
        })?;

        let journal_path = project_root.join(QICUT_VOLCENGINE_VIDEO_JOURNAL);
        qicut_volcengine_video_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect Seedance task journal: {error}"))?;
            if metadata.len() > QICUT_VOLCENGINE_VIDEO_JOURNAL_LIMIT {
                return Err("Seedance task journal exceeds the 16 MiB limit".to_owned());
            }
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read Seedance task journal: {error}"))?;
            let journal: QiCutVolcengineVideoJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Seedance task journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_VOLCENGINE_VIDEO_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_VOLCENGINE_VIDEO_JOB_LIMIT
            {
                return Err(
                    "Seedance task journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_volcengine_video_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "Seedance task journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutVolcengineVideoState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Reserve and persist before POST; a reservation without a task ID is permanently indeterminate.
    pub fn reserve(
        &self,
        project_id: &str,
        operation_id: &str,
        request_fingerprint: &str,
        plan: super::qicut_volcengine_video::QiCutVolcengineVideoPlan,
        canvas_target: Option<QiCutVolcengineVideoCanvasTarget>,
    ) -> Result<Option<QiCutVolcengineVideoJob>, &'static str> {
        let now = qicut_volcengine_video_now_ms();
        let job = QiCutVolcengineVideoJob {
            operation_id: operation_id.to_owned(),
            request_fingerprint: request_fingerprint.to_owned(),
            plan,
            canvas_target,
            status: "submitting".to_owned(),
            task_id: None,
            error: None,
            output_duration_seconds: None,
            completion_tokens: None,
            imported_asset_id: None,
            created_at_unix_ms: now,
            updated_at_unix_ms: now,
        };
        if !qicut_volcengine_video_job_is_valid(&job) {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        if let Some(existing) = state.jobs.get(operation_id) {
            if existing.request_fingerprint == request_fingerprint
                && existing.plan == job.plan
                && existing.canvas_target == job.canvas_target
            {
                return Ok(Some(existing.clone()));
            }
            return Err("OPERATION_CONFLICT");
        }
        if state.jobs.len() >= QICUT_VOLCENGINE_VIDEO_JOB_LIMIT {
            return Err("JOB_RETENTION_LIMIT");
        }
        state.jobs.insert(operation_id.to_owned(), job.clone());
        if self.persist_locked(&state).is_err() {
            state.jobs.remove(operation_id);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(None)
    }

    pub fn get(
        &self,
        project_id: &str,
        operation_id: &str,
    ) -> Result<Option<QiCutVolcengineVideoJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub fn list(
        &self,
        project_id: &str,
    ) -> Result<Vec<QiCutVolcengineVideoJobSummary>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut jobs = state.jobs.values().collect::<Vec<_>>();
        jobs.sort_by_key(|job| job.created_at_unix_ms);
        Ok(jobs
            .into_iter()
            .map(QiCutVolcengineVideoJobSummary::from)
            .collect())
    }

    pub fn set_task(
        &self,
        project_id: &str,
        operation_id: &str,
        task_id: &str,
    ) -> Result<(), &'static str> {
        if !super::qicut_volcengine_video::qicut_volcengine_video_task_id_is_valid(task_id) {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.status != "submitting" || job.task_id.is_some() {
                return Err("JOB_STATE_CONFLICT");
            }
            job.task_id = Some(task_id.to_owned());
            job.status = "accepted".to_owned();
            job.updated_at_unix_ms = qicut_volcengine_video_now_ms();
            Ok(())
        })
    }

    pub fn update_status(
        &self,
        project_id: &str,
        operation_id: &str,
        status: &str,
        error: Option<String>,
        duration_seconds: Option<f64>,
        completion_tokens: Option<u64>,
    ) -> Result<(), &'static str> {
        if !matches!(
            status,
            "queued" | "pending" | "running" | "succeeded" | "failed" | "expired" | "cancelled"
        ) {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.task_id.is_none()
                || job.status == "submitting"
                || job.imported_asset_id.is_some()
                || (matches!(
                    job.status.as_str(),
                    "succeeded" | "failed" | "expired" | "cancelled"
                ) && job.status != status)
            {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = status.to_owned();
            job.error = error.map(|value| value.chars().take(1000).collect());
            job.output_duration_seconds = duration_seconds;
            job.completion_tokens = completion_tokens;
            job.updated_at_unix_ms = qicut_volcengine_video_now_ms();
            Ok(())
        })
    }

    pub fn mark_imported(
        &self,
        project_id: &str,
        operation_id: &str,
        asset_id: &str,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "succeeded" || job.imported_asset_id.is_some() {
                return Err("JOB_STATE_CONFLICT");
            }
            job.imported_asset_id = Some(asset_id.to_owned());
            job.updated_at_unix_ms = qicut_volcengine_video_now_ms();
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutVolcengineVideoJob) -> Result<(), &'static str>,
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
        if !qicut_volcengine_video_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutVolcengineVideoState) -> Result<(), String> {
        let journal = QiCutVolcengineVideoJournal {
            schema_version: QICUT_VOLCENGINE_VIDEO_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "Seedance task journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix("QiCut-Volcengine-Video-")
            .tempfile_in(parent)
            .map_err(|error| format!("could not create Seedance journal temp file: {error}"))?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize Seedance journal: {error}"))?;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush Seedance journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit Seedance journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_volcengine_video_job_is_valid(job: &QiCutVolcengineVideoJob) -> bool {
    let valid_id = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let supported_plan =
        super::qicut_volcengine_video::qicut_volcengine_video_plan_is_valid(&job.plan);
    valid_id(&job.operation_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && valid_id(&job.plan.service_id, 64)
        && supported_plan
        && matches!(
            job.status.as_str(),
            "submitting"
                | "accepted"
                | "queued"
                | "pending"
                | "running"
                | "succeeded"
                | "failed"
                | "expired"
                | "cancelled"
        )
        && (job.status == "submitting") == job.task_id.is_none()
        && job
            .task_id
            .as_deref()
            .is_none_or(super::qicut_volcengine_video::qicut_volcengine_video_task_id_is_valid)
        && job.error.as_ref().is_none_or(|error| error.len() <= 4096)
        && job
            .output_duration_seconds
            .is_none_or(|seconds| seconds.is_finite() && seconds > 0.0 && seconds <= 180.0)
        && job
            .imported_asset_id
            .as_ref()
            .is_none_or(|id| valid_id(id, 96))
        && job.canvas_target.as_ref().is_none_or(|target| {
            valid_id(&target.board_id, 128)
                && valid_id(&target.node_id, 128)
                && valid_id(&target.operation_id, 128)
                && target.operation_id == job.operation_id
                && valid_id(&target.asset_id, 96)
        })
        && (job.imported_asset_id.is_none() || job.status == "succeeded")
        && (job.status != "succeeded" || job.error.is_none())
}

fn qicut_volcengine_video_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "Seedance task state paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect Seedance task state file: {error}"
        )),
    }
}

fn qicut_volcengine_video_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

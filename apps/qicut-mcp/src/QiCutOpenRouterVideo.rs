//! OpenRouter text-to-video jobs for QiCut, including durable task recovery.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::ImageReader;
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use qicut_services::{QiCutServiceCallResponse, QiCutServiceRequest, QiCutServiceStore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::{Host, Url};

const QICUT_OPENROUTER_API_ORIGIN: &str = "https://openrouter.ai";
const QICUT_OPENROUTER_VIDEO_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_OPENROUTER_VIDEO_FILE_LIMIT: u64 = 200 << 20;
const QICUT_OPENROUTER_INLINE_VIDEO_LIMIT: u64 = 48 << 20;
const QICUT_OPENROUTER_INLINE_IMAGE_LIMIT: u64 = 24 << 20;
const QICUT_OPENROUTER_HEYGEN_INLINE_IMAGE_LIMIT: u64 = 5_000_000;
pub const QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES: usize = 66 << 20;
pub const QICUT_OPENROUTER_REFERENCE_VIDEO_URL_LIMIT: usize = 10;
pub(super) const QICUT_OPENROUTER_REFERENCE_VIDEO_URL_BYTES_LIMIT: usize = 8 << 10;
pub(super) const QICUT_OPENROUTER_REFERENCE_VIDEO_URL_TOTAL_BYTES_LIMIT: usize = 64 << 10;
const QICUT_OPENROUTER_VIDEO_JOB_LIMIT: usize = 200;
const QICUT_OPENROUTER_VIDEO_JOURNAL_LIMIT_BYTES: u64 = 16 << 20;
const QICUT_OPENROUTER_VIDEO_JOURNAL: &str = "QiCut-OpenRouter-Video-Jobs.json";
const QICUT_OPENROUTER_VIDEO_LOCK: &str = "QiCut-OpenRouter-Video-Jobs.lock";
const QICUT_OPENROUTER_VIDEO_SCHEMA: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_video_references_respect_model_limits_and_order() {
        let videos = vec![
            "data:video/mp4;base64,AAAA".to_owned(),
            "data:video/webm;base64,BBBB".to_owned(),
        ];
        let body = qicut_openrouter_build_video_body(QiCutOpenRouterVideoBodyInput {
            model_id: "bytedance/seedance-2.0",
            prompt: "A scene",
            duration_seconds: 5,
            aspect_ratio: Some("16:9"),
            resolution: "720p",
            first_frame_data_uri: None,
            last_frame_data_uri: None,
            reference_image_data_uris: &[],
            reference_video_data_uris: &videos,
            reference_audio_data_uris: &[],
            reference_video_urls: &[],
        })
        .expect("supported references");
        assert_eq!(body["input_references"][0]["video_url"]["url"], videos[0]);
        assert_eq!(body["input_references"][1]["video_url"]["url"], videos[1]);
        assert!(
            qicut_openrouter_validate_video_request(
                "bytedance/seedance-2.0",
                "A scene",
                5,
                Some("16:9"),
                "720p",
                QiCutOpenRouterVideoInputProfile {
                    reference_video_count: 4,
                    ..Default::default()
                },
            )
            .is_err()
        );
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenRouterVideoModel {
    pub id: &'static str,
    pub name: &'static str,
    pub duration_seconds: Vec<u32>,
    pub aspect_ratios: &'static [&'static str],
    pub resolutions: &'static [&'static str],
    pub audio_behavior: &'static str,
    pub first_frame_supported: bool,
    pub last_frame_supported: bool,
    pub first_frame_required: bool,
    pub reference_image_limit: u8,
    pub reference_video_input_supported: bool,
    pub public_video_url_reference_supported: bool,
    pub inline_reference_video_supported: bool,
    pub reference_video_limit: usize,
    pub reference_audio_input_supported: bool,
    pub reference_audio_limit: usize,
    pub reference_audio_requires_visual: bool,
    pub reference_clip_max_duration_seconds: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutOpenRouterVideoJob {
    pub task_id: String,
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_frame_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_frame_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_image_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_video_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_reference_video_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_audio_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_video_url_sha256s: Vec<String>,
    pub status: String,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_duration_seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_target: Option<QiCutOpenRouterVideoCanvasTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_linked_at_unix_ms: Option<u128>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct QiCutOpenRouterVideoCanvasTarget {
    pub board_id: String,
    pub node_id: String,
    pub operation_id: String,
    pub asset_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QiCutOpenRouterVideoCanvasRequest {
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    pub reference_video_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_reference_video_asset_ids: Vec<String>,
    #[serde(default)]
    pub reference_audio_asset_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_video_url_sha256s: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutOpenRouterCanvasSubmissionReservation {
    target: QiCutOpenRouterVideoCanvasTarget,
    request: QiCutOpenRouterVideoCanvasRequest,
    created_at_unix_ms: u128,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenRouterVideoJobSummary {
    pub task_id: String,
    pub service_id: String,
    pub model: String,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    pub reference_video_asset_id: Option<String>,
    pub additional_reference_video_asset_ids: Vec<String>,
    pub reference_audio_asset_ids: Vec<String>,
    pub reference_video_url_count: usize,
    pub status: String,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
    pub error: Option<String>,
    pub output_duration_seconds: Option<f64>,
    pub reported_cost_usd: Option<f64>,
    pub imported_asset_id: Option<String>,
    pub canvas_target: Option<QiCutOpenRouterVideoCanvasTarget>,
    pub canvas_linked_at_unix_ms: Option<u128>,
}

pub struct QiCutOpenRouterVideoNewJob {
    pub task_id: String,
    pub service_id: String,
    pub model: String,
    pub prompt: String,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<String>,
    pub resolution: String,
    pub first_frame_asset_id: Option<String>,
    pub last_frame_asset_id: Option<String>,
    pub reference_image_asset_ids: Vec<String>,
    pub reference_video_asset_id: Option<String>,
    pub additional_reference_video_asset_ids: Vec<String>,
    pub reference_audio_asset_ids: Vec<String>,
    pub reference_video_url_sha256s: Vec<String>,
    pub canvas_target: Option<QiCutOpenRouterVideoCanvasTarget>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct QiCutOpenRouterVideoInputProfile {
    pub has_first_frame: bool,
    pub has_last_frame: bool,
    pub reference_image_count: usize,
    pub reference_video_count: usize,
    pub reference_audio_count: usize,
    pub reference_video_url_count: usize,
}

pub struct QiCutOpenRouterVideoBodyInput<'a> {
    pub model_id: &'a str,
    pub prompt: &'a str,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<&'a str>,
    pub resolution: &'a str,
    pub first_frame_data_uri: Option<&'a str>,
    pub last_frame_data_uri: Option<&'a str>,
    pub reference_image_data_uris: &'a [String],
    pub reference_video_data_uris: &'a [String],
    pub reference_audio_data_uris: &'a [String],
    pub reference_video_urls: &'a [String],
}

impl From<&QiCutOpenRouterVideoJob> for QiCutOpenRouterVideoJobSummary {
    fn from(job: &QiCutOpenRouterVideoJob) -> Self {
        Self {
            task_id: job.task_id.clone(),
            service_id: job.service_id.clone(),
            model: job.model.clone(),
            duration_seconds: job.duration_seconds,
            aspect_ratio: job.aspect_ratio.clone(),
            resolution: job.resolution.clone(),
            first_frame_asset_id: job.first_frame_asset_id.clone(),
            last_frame_asset_id: job.last_frame_asset_id.clone(),
            reference_image_asset_ids: job.reference_image_asset_ids.clone(),
            reference_video_asset_id: job.reference_video_asset_id.clone(),
            additional_reference_video_asset_ids: job.additional_reference_video_asset_ids.clone(),
            reference_audio_asset_ids: job.reference_audio_asset_ids.clone(),
            reference_video_url_count: job.reference_video_url_sha256s.len(),
            status: job.status.clone(),
            created_at_unix_ms: job.created_at_unix_ms,
            updated_at_unix_ms: job.updated_at_unix_ms,
            error: job.error.clone(),
            output_duration_seconds: job.output_duration_seconds,
            reported_cost_usd: job.reported_cost_usd,
            imported_asset_id: job.imported_asset_id.clone(),
            canvas_target: job.canvas_target.clone(),
            canvas_linked_at_unix_ms: job.canvas_linked_at_unix_ms,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct QiCutOpenRouterVideoJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutOpenRouterVideoJob>,
    #[serde(default)]
    canvas_reservations: Vec<QiCutOpenRouterCanvasSubmissionReservation>,
}

struct QiCutOpenRouterVideoState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: HashMap<String, QiCutOpenRouterVideoJob>,
    canvas_reservations: HashMap<String, QiCutOpenRouterCanvasSubmissionReservation>,
}

#[derive(Clone)]
pub struct QiCutOpenRouterVideoJobs {
    state: Arc<Mutex<QiCutOpenRouterVideoState>>,
}

impl QiCutOpenRouterVideoJobs {
    pub fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_OPENROUTER_VIDEO_LOCK);
        qicut_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open OpenRouter video job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!(
                "another QiCut MCP process is managing OpenRouter jobs for this project: {error}"
            )
        })?;

        let journal_path = project_root.join(QICUT_OPENROUTER_VIDEO_JOURNAL);
        qicut_validate_state_file(&journal_path)?;
        let mut jobs = HashMap::new();
        let mut canvas_reservations = HashMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path).map_err(|error| {
                format!("could not inspect OpenRouter video job journal: {error}")
            })?;
            if metadata.len() > QICUT_OPENROUTER_VIDEO_JOURNAL_LIMIT_BYTES {
                return Err("OpenRouter video job journal exceeds the 16 MiB limit".to_owned());
            }
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read OpenRouter video job journal: {error}"))?;
            let journal: QiCutOpenRouterVideoJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("OpenRouter video job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_OPENROUTER_VIDEO_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_OPENROUTER_VIDEO_JOB_LIMIT
            {
                return Err(
                    "OpenRouter video job journal metadata or retention limit is invalid"
                        .to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_openrouter_job_is_valid(&job)
                    || jobs.insert(job.task_id.clone(), job).is_some()
                {
                    return Err(
                        "OpenRouter video job journal contains an invalid or duplicate task"
                            .to_owned(),
                    );
                }
            }
            if journal.canvas_reservations.len() > QICUT_OPENROUTER_VIDEO_JOB_LIMIT {
                return Err("OpenRouter Canvas submission reservation limit is invalid".to_owned());
            }
            for reservation in journal.canvas_reservations {
                let operation_id = reservation.target.operation_id.clone();
                if !qicut_openrouter_canvas_reservation_is_valid(&reservation)
                    || jobs.values().any(|job| {
                        job.canvas_target
                            .as_ref()
                            .is_some_and(|target| target.operation_id == operation_id)
                    })
                    || canvas_reservations
                        .insert(operation_id, reservation)
                        .is_some()
                {
                    return Err(
                        "OpenRouter Canvas submission journal contains an invalid or duplicate reservation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutOpenRouterVideoState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
                canvas_reservations,
            })),
        })
    }

    pub fn list(
        &self,
        project_id: &str,
    ) -> Result<Vec<QiCutOpenRouterVideoJobSummary>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut jobs = state.jobs.values().collect::<Vec<_>>();
        jobs.sort_by_key(|job| job.created_at_unix_ms);
        Ok(jobs
            .iter()
            .map(|job| QiCutOpenRouterVideoJobSummary::from(*job))
            .collect())
    }

    pub fn get(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<QiCutOpenRouterVideoJob, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        state.jobs.get(task_id).cloned().ok_or("JOB_NOT_FOUND")
    }

    pub fn find_canvas_operation(
        &self,
        project_id: &str,
        operation_id: &str,
    ) -> Result<Option<QiCutOpenRouterVideoJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut matches = state.jobs.values().filter(|job| {
            job.canvas_target
                .as_ref()
                .is_some_and(|target| target.operation_id == operation_id)
        });
        let Some(job) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err("CANVAS_OPERATION_AMBIGUOUS");
        }
        Ok(Some(job.clone()))
    }

    pub fn reserve_canvas_submission(
        &self,
        project_id: &str,
        target: QiCutOpenRouterVideoCanvasTarget,
        request: QiCutOpenRouterVideoCanvasRequest,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let reservation = QiCutOpenRouterCanvasSubmissionReservation {
            target: target.clone(),
            request: request.clone(),
            created_at_unix_ms: qicut_unix_time_ms(),
        };
        if !qicut_openrouter_canvas_reservation_is_valid(&reservation) {
            return Err("INVALID_CANVAS_SUBMISSION");
        }
        if state.jobs.values().any(|job| {
            job.canvas_target
                .as_ref()
                .is_some_and(|current| current.operation_id == target.operation_id)
        }) {
            return Err("CANVAS_OPERATION_EXISTS");
        }
        if let Some(existing) = state.canvas_reservations.get(&target.operation_id) {
            return Err(
                if existing.target == target && existing.request == request {
                    "CANVAS_SUBMISSION_INDETERMINATE"
                } else {
                    "CANVAS_OPERATION_CONFLICT"
                },
            );
        }
        if state.canvas_reservations.len() >= QICUT_OPENROUTER_VIDEO_JOB_LIMIT {
            return Err("CANVAS_SUBMISSION_RETENTION_LIMIT");
        }
        state
            .canvas_reservations
            .insert(target.operation_id.clone(), reservation);
        if self.persist_locked(&state).is_err() {
            state.canvas_reservations.remove(&target.operation_id);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    pub fn release_canvas_submission(
        &self,
        project_id: &str,
        operation_id: &str,
        target: &QiCutOpenRouterVideoCanvasTarget,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let Some(reservation) = state.canvas_reservations.get(operation_id) else {
            return Ok(());
        };
        if &reservation.target != target {
            return Err("CANVAS_OPERATION_CONFLICT");
        }
        let reservation = state
            .canvas_reservations
            .remove(operation_id)
            .ok_or("JOB_MANAGER_ERROR")?;
        if self.persist_locked(&state).is_err() {
            state
                .canvas_reservations
                .insert(operation_id.to_owned(), reservation);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    pub fn register(&self, job: QiCutOpenRouterVideoJob) -> Result<(), &'static str> {
        if !qicut_openrouter_job_is_valid(&job) {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.jobs.contains_key(&job.task_id) {
            return Err("JOB_EXISTS");
        }
        if job.canvas_target.as_ref().is_some_and(|target| {
            state.jobs.values().any(|existing| {
                existing
                    .canvas_target
                    .as_ref()
                    .is_some_and(|current| current.operation_id == target.operation_id)
            })
        }) {
            return Err("CANVAS_OPERATION_EXISTS");
        }
        let canvas_reservation = if let Some(target) = job.canvas_target.as_ref() {
            let reservation = state
                .canvas_reservations
                .get(&target.operation_id)
                .ok_or("CANVAS_SUBMISSION_RESERVATION_MISSING")?;
            if &reservation.target != target
                || reservation.request != qicut_openrouter_canvas_request_from_job(&job)
            {
                return Err("CANVAS_OPERATION_CONFLICT");
            }
            Some(target.operation_id.clone())
        } else {
            None
        };
        let evicted = if state.jobs.len() >= QICUT_OPENROUTER_VIDEO_JOB_LIMIT {
            let terminal = state
                .jobs
                .values()
                .filter(|existing| {
                    let is_terminal = matches!(
                        existing.status.as_str(),
                        "completed" | "failed" | "cancelled" | "expired"
                    );
                    let result_is_recoverable = existing.status != "completed"
                        || if existing.canvas_target.is_some() {
                            existing.canvas_linked_at_unix_ms.is_some()
                        } else {
                            existing.imported_asset_id.is_some()
                        };
                    is_terminal && result_is_recoverable
                })
                .min_by_key(|existing| existing.updated_at_unix_ms)
                .map(|existing| existing.task_id.clone());
            let Some(terminal) = terminal else {
                return Err("JOB_RETENTION_LIMIT");
            };
            state.jobs.remove(&terminal)
        } else {
            None
        };
        let task_id = job.task_id.clone();
        state.jobs.insert(task_id.clone(), job);
        let reservation = canvas_reservation
            .as_deref()
            .and_then(|operation_id| state.canvas_reservations.remove(operation_id));
        if self.persist_locked(&state).is_err() {
            state.jobs.remove(&task_id);
            if let (Some(operation_id), Some(reservation)) = (canvas_reservation, reservation) {
                state.canvas_reservations.insert(operation_id, reservation);
            }
            if let Some(evicted) = evicted {
                state.jobs.insert(evicted.task_id.clone(), evicted);
            }
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    pub fn update(&self, job: QiCutOpenRouterVideoJob) -> Result<(), &'static str> {
        if !qicut_openrouter_job_is_valid(&job) {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        let prior = state
            .jobs
            .get(&job.task_id)
            .cloned()
            .ok_or("JOB_NOT_FOUND")?;
        state.jobs.insert(job.task_id.clone(), job.clone());
        if self.persist_locked(&state).is_err() {
            state.jobs.insert(prior.task_id.clone(), prior);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    pub fn mark_canvas_linked(
        &self,
        project_id: &str,
        task_id: &str,
        asset_id: &str,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let prior = state.jobs.get(task_id).cloned().ok_or("JOB_NOT_FOUND")?;
        let valid_target = prior
            .canvas_target
            .as_ref()
            .is_some_and(|target| target.asset_id == asset_id);
        if !valid_target
            || prior.imported_asset_id.as_deref() != Some(asset_id)
            || prior.status != "completed"
        {
            return Err("CANVAS_LINK_PROVENANCE_MISMATCH");
        }
        if prior.canvas_linked_at_unix_ms.is_some() {
            return Ok(());
        }
        let job = state.jobs.get_mut(task_id).ok_or("JOB_NOT_FOUND")?;
        job.canvas_linked_at_unix_ms = Some(qicut_unix_time_ms().max(job.created_at_unix_ms));
        job.updated_at_unix_ms = qicut_unix_time_ms().max(job.updated_at_unix_ms);
        if self.persist_locked(&state).is_err() {
            state.jobs.insert(prior.task_id.clone(), prior);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutOpenRouterVideoState) -> Result<(), String> {
        let mut jobs = state.jobs.values().cloned().collect::<Vec<_>>();
        jobs.sort_by_key(|job| job.created_at_unix_ms);
        let journal = QiCutOpenRouterVideoJournal {
            schema_version: QICUT_OPENROUTER_VIDEO_SCHEMA,
            project_id: state.project_id.clone(),
            jobs,
            canvas_reservations: {
                let mut reservations = state
                    .canvas_reservations
                    .values()
                    .cloned()
                    .collect::<Vec<_>>();
                reservations.sort_by_key(|reservation| reservation.created_at_unix_ms);
                reservations
            },
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "OpenRouter job journal has no project directory".to_owned())?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|error| {
            format!("could not create OpenRouter job journal temp file: {error}")
        })?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize OpenRouter job journal: {error}"))?;
        temporary
            .as_file_mut()
            .write_all(b"\n")
            .map_err(|error| format!("could not write OpenRouter job journal: {error}"))?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| format!("could not flush OpenRouter job journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit OpenRouter job journal: {}", error.error))?;
        Ok(())
    }
}

pub fn qicut_openrouter_video_models() -> Vec<QiCutOpenRouterVideoModel> {
    QICUT_OPENROUTER_VIDEO_MODELS
        .iter()
        .map(|model| QiCutOpenRouterVideoModel {
            id: model.id,
            name: model.name,
            duration_seconds: match model.allowed_durations {
                Some(allowed) => allowed.to_vec(),
                None => (model.min_duration..=model.max_duration).collect(),
            },
            aspect_ratios: model.aspect_ratios,
            resolutions: model.resolutions,
            audio_behavior: model.audio_behavior,
            first_frame_supported: qicut_openrouter_frame_rules(model.id).0,
            last_frame_supported: qicut_openrouter_frame_rules(model.id).1,
            first_frame_required: qicut_openrouter_frame_rules(model.id).2,
            reference_image_limit: model.reference_image_limit,
            reference_video_input_supported: model.reference_clip_max_duration_seconds.is_some(),
            public_video_url_reference_supported: model
                .reference_clip_max_duration_seconds
                .is_some(),
            inline_reference_video_supported: model.reference_clip_max_duration_seconds.is_some(),
            reference_video_limit: if model.reference_clip_max_duration_seconds.is_some() {
                qicut_openrouter_video_reference_limit(model.id)
            } else {
                0
            },
            reference_audio_input_supported: qicut_openrouter_audio_rules(model.id).0 > 0,
            reference_audio_limit: qicut_openrouter_audio_rules(model.id).0,
            reference_audio_requires_visual: qicut_openrouter_audio_rules(model.id).1,
            reference_clip_max_duration_seconds: model.reference_clip_max_duration_seconds,
        })
        .collect()
}

pub fn qicut_openrouter_video_input_mode(
    model: &str,
    has_inline_video: bool,
    has_public_url: bool,
) -> Option<&'static str> {
    match (has_inline_video, has_public_url) {
        (false, false) => None,
        (false, true) => Some("public_url_reference"),
        (true, false) if model == "google/gemini-omni-1.2-flash" => Some("gemini_inline_edit"),
        (true, false) => Some("inline_video_reference"),
        (true, true) => Some("mixed_video_references"),
    }
}

#[derive(Clone, Copy)]
struct QiCutOpenRouterVideoModelSpec {
    id: &'static str,
    name: &'static str,
    min_duration: u32,
    max_duration: u32,
    allowed_durations: Option<&'static [u32]>,
    aspect_ratios: &'static [&'static str],
    resolutions: &'static [&'static str],
    audio_behavior: &'static str,
    reference_image_limit: u8,
    reference_clip_max_duration_seconds: Option<u32>,
}

const QICUT_OPENROUTER_RATIO_SEEDANCE: &[&str] =
    &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16", "9:21"];
const QICUT_OPENROUTER_RATIO_SEEDANCE_25: &[&str] = &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"];
const QICUT_OPENROUTER_RATIO_WAN: &[&str] = &["16:9", "4:3", "1:1", "3:4", "9:16"];
const QICUT_OPENROUTER_RATIO_HAILUO: &[&str] = &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"];
const QICUT_OPENROUTER_RATIO_KLING: &[&str] = &["16:9", "9:16", "1:1"];
const QICUT_OPENROUTER_RATIO_GEMINI: &[&str] = &["16:9", "9:16"];
const QICUT_OPENROUTER_RATIO_LANDSCAPE: &[&str] = &["16:9"];
const QICUT_OPENROUTER_RATIO_GROK: &[&str] = &["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3"];
const QICUT_OPENROUTER_RES_480_720: &[&str] = &["480p", "720p"];
const QICUT_OPENROUTER_RES_SEEDANCE: &[&str] = &["480p", "720p", "1080p", "4K"];
const QICUT_OPENROUTER_RES_WAN: &[&str] = &["480p", "720p", "1080p"];
const QICUT_OPENROUTER_RES_HAILUO: &[&str] = &["2K"];
const QICUT_OPENROUTER_RES_HAILUO_MAX: &[&str] = &["480p", "768p"];
const QICUT_OPENROUTER_RES_HEYGEN: &[&str] = &["480p", "768p", "1080p", "2K"];
const QICUT_OPENROUTER_RES_KLING: &[&str] = &["720p"];
const QICUT_OPENROUTER_RES_GEMINI: &[&str] = &["360p", "720p", "1080p", "4K"];
const QICUT_OPENROUTER_RES_GROK: &[&str] = &["480p", "720p", "1080p"];
const QICUT_OPENROUTER_DURATIONS_TBC: &[u32] = &[3, 5];

const QICUT_OPENROUTER_VIDEO_MODELS: &[QiCutOpenRouterVideoModelSpec] = &[
    QiCutOpenRouterVideoModelSpec {
        id: "bytedance/seedance-2.0-fast",
        name: "Seedance 2.0 Fast",
        min_duration: 4,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_SEEDANCE,
        resolutions: QICUT_OPENROUTER_RES_480_720,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 9,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "bytedance/seedance-2.0-mini",
        name: "Seedance 2.0 Mini",
        min_duration: 4,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_SEEDANCE,
        resolutions: QICUT_OPENROUTER_RES_480_720,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 9,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "bytedance/seedance-2.0",
        name: "Seedance 2.0",
        min_duration: 4,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_SEEDANCE,
        resolutions: QICUT_OPENROUTER_RES_SEEDANCE,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 9,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "bytedance/seedance-2.5",
        name: "Seedance 2.5",
        min_duration: 4,
        max_duration: 30,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_SEEDANCE_25,
        resolutions: QICUT_OPENROUTER_RES_480_720,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 30,
        reference_clip_max_duration_seconds: Some(30),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "alibaba/wan-3.0",
        name: "Wan 3.0",
        min_duration: 2,
        max_duration: 30,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_WAN,
        resolutions: QICUT_OPENROUTER_RES_WAN,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 10,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "alibaba/wan-3.0-prime",
        name: "Wan 3.0 Prime",
        min_duration: 2,
        max_duration: 30,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_WAN,
        resolutions: QICUT_OPENROUTER_RES_WAN,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 10,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "minimax/hailuo-3",
        name: "MiniMax Hailuo 3",
        min_duration: 5,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_HAILUO,
        resolutions: QICUT_OPENROUTER_RES_HAILUO,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 9,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "minimax/hailuo-3-max",
        name: "MiniMax Hailuo 3 Max",
        min_duration: 5,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_HAILUO,
        resolutions: QICUT_OPENROUTER_RES_HAILUO_MAX,
        audio_behavior: "provider_default",
        reference_image_limit: 0,
        reference_clip_max_duration_seconds: None,
    },
    QiCutOpenRouterVideoModelSpec {
        id: "heygen/heygen-video-1",
        name: "HeyGen Video",
        min_duration: 5,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_HAILUO,
        resolutions: QICUT_OPENROUTER_RES_HEYGEN,
        audio_behavior: "provider_default",
        reference_image_limit: 9,
        reference_clip_max_duration_seconds: Some(15),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "kwaivgi/kling-v3.0-std",
        name: "Kling 3.0 Standard",
        min_duration: 3,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_KLING,
        resolutions: QICUT_OPENROUTER_RES_KLING,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 0,
        reference_clip_max_duration_seconds: None,
    },
    QiCutOpenRouterVideoModelSpec {
        id: "kwaivgi/kling-v3.0-pro",
        name: "Kling 3.0 Pro",
        min_duration: 3,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_KLING,
        resolutions: QICUT_OPENROUTER_RES_KLING,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 0,
        reference_clip_max_duration_seconds: None,
    },
    QiCutOpenRouterVideoModelSpec {
        id: "google/gemini-omni-1.2-flash",
        name: "Gemini Omni 1.2 Flash",
        min_duration: 3,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_GEMINI,
        resolutions: QICUT_OPENROUTER_RES_GEMINI,
        audio_behavior: "request_generated_audio",
        reference_image_limit: 6,
        reference_clip_max_duration_seconds: Some(30),
    },
    QiCutOpenRouterVideoModelSpec {
        id: "tbc/mischief-1",
        name: "TBC mischief 1",
        min_duration: 3,
        max_duration: 5,
        allowed_durations: Some(QICUT_OPENROUTER_DURATIONS_TBC),
        aspect_ratios: QICUT_OPENROUTER_RATIO_LANDSCAPE,
        resolutions: QICUT_OPENROUTER_RES_480_720,
        audio_behavior: "silent",
        reference_image_limit: 0,
        reference_clip_max_duration_seconds: None,
    },
    QiCutOpenRouterVideoModelSpec {
        id: "x-ai/grok-imagine-video-1.5-lite",
        name: "Grok Imagine Video 1.5 Lite",
        min_duration: 1,
        max_duration: 15,
        allowed_durations: None,
        aspect_ratios: QICUT_OPENROUTER_RATIO_GROK,
        resolutions: QICUT_OPENROUTER_RES_GROK,
        audio_behavior: "provider_default",
        reference_image_limit: 0,
        reference_clip_max_duration_seconds: None,
    },
];

fn qicut_openrouter_frame_rules(model_id: &str) -> (bool, bool, bool) {
    match model_id {
        "tbc/mischief-1" => (true, false, true),
        "heygen/heygen-video-1" | "x-ai/grok-imagine-video-1.5-lite" => (true, false, false),
        _ => (true, true, false),
    }
}

fn qicut_openrouter_video_reference_limit(model_id: &str) -> usize {
    match model_id {
        "bytedance/seedance-2.0"
        | "bytedance/seedance-2.0-fast"
        | "bytedance/seedance-2.0-mini" => 3,
        "bytedance/seedance-2.5" => 10,
        "alibaba/wan-3.0" | "alibaba/wan-3.0-prime" => 5,
        "minimax/hailuo-3" | "heygen/heygen-video-1" => 3,
        _ => 1,
    }
}

fn qicut_openrouter_audio_rules(model_id: &str) -> (usize, bool) {
    match model_id {
        "bytedance/seedance-2.0"
        | "bytedance/seedance-2.0-fast"
        | "bytedance/seedance-2.0-mini" => (3, true),
        "bytedance/seedance-2.5" => (10, false),
        "alibaba/wan-3.0" | "alibaba/wan-3.0-prime" => (5, false),
        "minimax/hailuo-3" | "heygen/heygen-video-1" => (3, true),
        _ => (0, false),
    }
}

fn qicut_openrouter_validate_video_options(
    model_id: &str,
    prompt: &str,
    duration_seconds: u32,
    aspect_ratio: Option<&str>,
    resolution: &str,
    input: QiCutOpenRouterVideoInputProfile,
) -> Result<&'static QiCutOpenRouterVideoModelSpec, String> {
    let spec = QICUT_OPENROUTER_VIDEO_MODELS
        .iter()
        .find(|spec| spec.id == model_id)
        .ok_or_else(|| {
            format!("model is not in QiCut's supported OpenRouter video catalog: {model_id}")
        })?;
    if prompt.trim().is_empty()
        || prompt.chars().count() > 8192
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("prompt must contain 1-8192 printable characters".to_owned());
    }
    let (first_supported, last_supported, first_required) = qicut_openrouter_frame_rules(model_id);
    let (audio_limit, audio_needs_visual) = qicut_openrouter_audio_rules(model_id);
    if input.reference_audio_count > audio_limit {
        return Err(format!(
            "{} accepts at most {audio_limit} audio references",
            spec.name
        ));
    }
    if input.reference_audio_count > 0
        && audio_needs_visual
        && !input.has_first_frame
        && input.reference_image_count == 0
        && input
            .reference_video_count
            .saturating_add(input.reference_video_url_count)
            == 0
    {
        return Err(format!(
            "{} requires an image or video alongside audio references",
            spec.name
        ));
    }
    if input.reference_audio_count > 0 && (input.has_first_frame || input.has_last_frame) {
        return Err(
            "Use reference images instead of frame inputs when supplying audio references"
                .to_owned(),
        );
    }
    if first_required && !input.has_first_frame {
        return Err(format!("{} requires a first-frame image asset", spec.name));
    }
    if input.has_first_frame && !first_supported {
        return Err(format!("{} does not accept a first-frame image", spec.name));
    }
    if input.has_last_frame && !last_supported {
        return Err(format!("{} accepts only a first-frame image", spec.name));
    }
    if input.reference_image_count > 0
        && input.reference_image_count > spec.reference_image_limit as usize
    {
        return Err(format!(
            "{} accepts at most {} reference images",
            spec.name, spec.reference_image_limit
        ));
    }
    if input.reference_image_count > 0 && (input.has_first_frame || input.has_last_frame) {
        return Err(
            "reference images cannot be combined with first/last-frame inputs; choose one image input mode"
                .to_owned(),
        );
    }
    let video_limit = qicut_openrouter_video_reference_limit(model_id);
    let reference_video_count = input
        .reference_video_count
        .saturating_add(input.reference_video_url_count);
    if reference_video_count > video_limit {
        return Err(format!(
            "{} accepts at most {video_limit} reference videos",
            spec.name
        ));
    }
    if reference_video_count > 0 {
        if spec.reference_clip_max_duration_seconds.is_none() {
            return Err(format!(
                "{} does not accept reference video URLs or inline reference clips",
                spec.name
            ));
        }
        if input.has_first_frame || input.has_last_frame {
            return Err(
                "reference clips cannot be combined with first/last-frame inputs; use reference_image_asset_ids for extra images"
                    .to_owned(),
            );
        }
        if aspect_ratio.is_some() && model_id == "google/gemini-omni-1.2-flash" {
            return Err(
                "Gemini Omni preserves a reference clip's shape; omit aspect_ratio when reference_video_asset_id is set"
                    .to_owned(),
            );
        }
    }
    if aspect_ratio.is_none()
        && !(reference_video_count > 0 && model_id == "google/gemini-omni-1.2-flash")
    {
        return Err("aspect_ratio is required when no reference clip is supplied".to_owned());
    }
    if !(spec.min_duration..=spec.max_duration).contains(&duration_seconds)
        || spec
            .allowed_durations
            .is_some_and(|allowed| !allowed.contains(&duration_seconds))
    {
        let allowed = spec
            .allowed_durations
            .map(|values| {
                values
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| format!("{} through {}", spec.min_duration, spec.max_duration));
        return Err(format!("{} duration must be {allowed} seconds", spec.name));
    }
    let duration_limit = if model_id == "google/gemini-omni-1.2-flash"
        && input.has_first_frame
        && input.has_last_frame
    {
        10
    } else {
        spec.max_duration
    };
    if duration_seconds > duration_limit {
        return Err(format!(
            "{} between-frame generation is limited to {duration_limit} seconds",
            spec.name
        ));
    }
    if let Some(aspect_ratio) = aspect_ratio {
        if !spec.aspect_ratios.contains(&aspect_ratio) {
            return Err(format!(
                "{} aspect_ratio must be one of {}",
                spec.name,
                spec.aspect_ratios.join(", ")
            ));
        }
        if spec.id == "heygen/heygen-video-1"
            && matches!(resolution, "1080p" | "2K")
            && !matches!(aspect_ratio, "16:9" | "9:16")
        {
            return Err(
                "HeyGen 1080p and 2K video outputs require a 16:9 or 9:16 aspect ratio".to_owned(),
            );
        }
    }
    if !spec.resolutions.contains(&resolution) {
        return Err(format!(
            "{} resolution must be one of {}",
            spec.name,
            spec.resolutions.join(", ")
        ));
    }
    Ok(spec)
}

pub fn qicut_openrouter_validate_video_request(
    model_id: &str,
    prompt: &str,
    duration_seconds: u32,
    aspect_ratio: Option<&str>,
    resolution: &str,
    input: QiCutOpenRouterVideoInputProfile,
) -> Result<(), String> {
    qicut_openrouter_validate_video_options(
        model_id,
        prompt,
        duration_seconds,
        aspect_ratio,
        resolution,
        input,
    )
    .map(|_| ())
}

pub fn qicut_openrouter_normalize_reference_video_urls(
    urls: &[String],
) -> Result<Vec<String>, String> {
    if urls.len() > QICUT_OPENROUTER_REFERENCE_VIDEO_URL_LIMIT {
        return Err(format!(
            "at most {QICUT_OPENROUTER_REFERENCE_VIDEO_URL_LIMIT} public video URLs are allowed"
        ));
    }
    let mut normalized = Vec::with_capacity(urls.len());
    let mut total_input_bytes = 0usize;
    let mut total_bytes = 0usize;
    for raw in urls {
        if raw.len() > QICUT_OPENROUTER_REFERENCE_VIDEO_URL_BYTES_LIMIT
            || raw.chars().any(char::is_control)
        {
            return Err("each reference video URL must be at most 8192 printable bytes".to_owned());
        }
        total_input_bytes = total_input_bytes
            .checked_add(raw.len())
            .ok_or_else(|| "reference video URLs exceed the aggregate byte limit".to_owned())?;
        if total_input_bytes > QICUT_OPENROUTER_REFERENCE_VIDEO_URL_TOTAL_BYTES_LIMIT {
            return Err("reference video URLs exceed the 64 KiB aggregate limit".to_owned());
        }
        let url = Url::parse(raw)
            .map_err(|_| "reference video URLs must be absolute public HTTPS URLs".to_owned())?;
        let host = url
            .host_str()
            .ok_or_else(|| "reference video URLs must have a public DNS host".to_owned())?;
        let domain = host.trim_end_matches('.');
        let lower_domain = domain.to_ascii_lowercase();
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.port_or_known_default() != Some(443)
            || !matches!(url.host(), Some(Host::Domain(_)))
            || !lower_domain.contains('.')
            || [
                "localhost",
                "localdomain",
                "local",
                "internal",
                "intranet",
                "test",
                "example",
                "invalid",
                "lan",
                "home",
                "corp",
                "private",
                "home.arpa",
                "onion",
            ]
            .iter()
            .any(|suffix| lower_domain == *suffix || lower_domain.ends_with(&format!(".{suffix}")))
        {
            return Err(
                "reference video URLs must use public HTTPS DNS hosts without credentials, fragments, or nonstandard ports"
                    .to_owned(),
            );
        }
        let value = url.to_string();
        if value.len() > QICUT_OPENROUTER_REFERENCE_VIDEO_URL_BYTES_LIMIT {
            return Err(
                "each normalized reference video URL must be at most 8192 bytes".to_owned(),
            );
        }
        total_bytes = total_bytes
            .checked_add(value.len())
            .ok_or_else(|| "reference video URLs exceed the aggregate byte limit".to_owned())?;
        if total_bytes > QICUT_OPENROUTER_REFERENCE_VIDEO_URL_TOTAL_BYTES_LIMIT {
            return Err("reference video URLs exceed the 64 KiB aggregate limit".to_owned());
        }
        normalized.push(value);
    }
    if normalized.iter().collect::<HashSet<_>>().len() != normalized.len() {
        return Err("reference video URLs must be unique after URL normalization".to_owned());
    }
    Ok(normalized)
}

pub fn qicut_openrouter_reference_video_url_sha256s(
    urls: &[String],
) -> Result<Vec<String>, String> {
    qicut_openrouter_normalize_reference_video_urls(urls).map(|urls| {
        urls.iter()
            .map(|url| format!("{:x}", Sha256::digest(url.as_bytes())))
            .collect()
    })
}

pub fn qicut_openrouter_build_video_body(
    input: QiCutOpenRouterVideoBodyInput<'_>,
) -> Result<Value, String> {
    let reference_video_urls =
        qicut_openrouter_normalize_reference_video_urls(input.reference_video_urls)?;
    let profile = QiCutOpenRouterVideoInputProfile {
        has_first_frame: input.first_frame_data_uri.is_some(),
        has_last_frame: input.last_frame_data_uri.is_some(),
        reference_image_count: input.reference_image_data_uris.len(),
        reference_video_count: input.reference_video_data_uris.len(),
        reference_audio_count: input.reference_audio_data_uris.len(),
        reference_video_url_count: reference_video_urls.len(),
    };
    let spec = qicut_openrouter_validate_video_options(
        input.model_id,
        input.prompt,
        input.duration_seconds,
        input.aspect_ratio,
        input.resolution,
        profile,
    )?;
    for (label, data_uri) in [
        ("first frame", input.first_frame_data_uri),
        ("last frame", input.last_frame_data_uri),
    ] {
        if let Some(data_uri) = data_uri
            && (!data_uri.starts_with("data:image/png;base64,")
                && !data_uri.starts_with("data:image/jpeg;base64,")
                && !data_uri.starts_with("data:image/webp;base64,"))
        {
            return Err(format!(
                "{label} must use an inline PNG, JPEG, or WebP image"
            ));
        }
    }
    for data_uri in input.reference_image_data_uris {
        if !data_uri.starts_with("data:image/png;base64,")
            && !data_uri.starts_with("data:image/jpeg;base64,")
            && !data_uri.starts_with("data:image/webp;base64,")
        {
            return Err("reference images must use inline PNG, JPEG, or WebP data URIs".to_owned());
        }
    }
    if input.reference_video_data_uris.iter().any(|data_uri| {
        !data_uri.starts_with("data:video/mp4;base64,")
            && !data_uri.starts_with("data:video/quicktime;base64,")
            && !data_uri.starts_with("data:video/webm;base64,")
    }) {
        return Err(
            "reference video must use an inline MP4, QuickTime, or WebM data URI".to_owned(),
        );
    }
    if input
        .reference_audio_data_uris
        .iter()
        .any(|uri| !uri.starts_with("data:audio/"))
    {
        return Err("audio references must use inline audio data URIs".to_owned());
    }
    let encoded_reference_bytes = input
        .first_frame_data_uri
        .into_iter()
        .chain(input.last_frame_data_uri)
        .chain(input.reference_image_data_uris.iter().map(String::as_str))
        .chain(input.reference_video_data_uris.iter().map(String::as_str))
        .chain(input.reference_audio_data_uris.iter().map(String::as_str))
        .map(str::len)
        .sum::<usize>();
    if encoded_reference_bytes > QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES {
        return Err(
            "all inline frame and reference media exceed the 66 MiB encoded request budget"
                .to_owned(),
        );
    }
    let mut body = json!({
        "model": spec.id,
        "prompt": input.prompt,
        "duration": input.duration_seconds,
        "resolution": input.resolution
    });
    if let Some(aspect_ratio) = input.aspect_ratio {
        body["aspect_ratio"] = Value::String(aspect_ratio.to_owned());
    }
    if spec.audio_behavior == "request_generated_audio" {
        body["generate_audio"] = Value::Bool(true);
    }
    let mut frames = Vec::with_capacity(2);
    if let Some(data_uri) = input.first_frame_data_uri {
        frames.push(json!({
            "type": "image_url",
            "image_url": { "url": data_uri },
            "frame_type": "first_frame"
        }));
    }
    if let Some(data_uri) = input.last_frame_data_uri {
        frames.push(json!({
            "type": "image_url",
            "image_url": { "url": data_uri },
            "frame_type": "last_frame"
        }));
    }
    if !frames.is_empty() {
        body["frame_images"] = Value::Array(frames);
    }
    let mut references = Vec::with_capacity(
        input.reference_image_data_uris.len()
            + input.reference_video_data_uris.len()
            + reference_video_urls.len()
            + input.reference_audio_data_uris.len(),
    );
    for data_uri in input.reference_video_data_uris {
        references.push(json!({ "type": "video_url", "video_url": { "url": data_uri } }));
    }
    for url in &reference_video_urls {
        references.push(json!({ "type": "video_url", "video_url": { "url": url } }));
    }
    for data_uri in input.reference_image_data_uris {
        references.push(json!({ "type": "image_url", "image_url": { "url": data_uri } }));
    }
    for data_uri in input.reference_audio_data_uris {
        references.push(json!({ "type": "audio_url", "audio_url": { "url": data_uri } }));
    }
    if !references.is_empty() {
        body["input_references"] = Value::Array(references);
    }
    Ok(body)
}

pub fn qicut_openrouter_prepare_image(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    model_id: &str,
    remaining_encoded_budget: usize,
) -> Result<String, String> {
    if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
        return Err("frame asset ID must contain 1-128 printable characters".to_owned());
    }
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| format!("frame image asset {asset_id} is not registered in this project"))?;
    if asset.kind != QiCutAssetKind::Image {
        return Err(format!("reference asset {asset_id} is not an image"));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve frame image asset {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect frame image asset {asset_id}: {error}"))?;
    let byte_limit = if model_id == "heygen/heygen-video-1" {
        QICUT_OPENROUTER_HEYGEN_INLINE_IMAGE_LIMIT
    } else {
        QICUT_OPENROUTER_INLINE_IMAGE_LIMIT
    };
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > byte_limit {
        return Err(format!(
            "image asset {asset_id} must be a regular file of at most {byte_limit} bytes"
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("cannot read frame image asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > byte_limit {
        return Err(format!(
            "image asset {asset_id} must contain at most {byte_limit} bytes"
        ));
    }
    let format = image::guess_format(&bytes).map_err(|error| {
        format!("frame image asset {asset_id} has an unreadable image header: {error}")
    })?;
    let content_type = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => {
            return Err(format!(
                "frame image asset {asset_id} must be PNG, JPEG, or WebP"
            ));
        }
    };
    qicut_openrouter_check_inline_budget(content_type, bytes.len(), remaining_encoded_budget)?;
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|error| {
            format!("frame image asset {asset_id} has an invalid image header: {error}")
        })?;
    let (width, height) = reader.into_dimensions().map_err(|error| {
        format!("frame image asset {asset_id} dimensions are unreadable: {error}")
    })?;
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > 100_000_000
    {
        return Err(format!(
            "frame image asset {asset_id} exceeds QiCut's 16,384-pixel edge or 100-megapixel limit"
        ));
    }
    Ok(format!(
        "data:{content_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

pub fn qicut_openrouter_prepare_reference_video(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    model_id: &str,
    remaining_encoded_budget: usize,
) -> Result<String, String> {
    let spec = QICUT_OPENROUTER_VIDEO_MODELS
        .iter()
        .find(|spec| spec.id == model_id)
        .ok_or_else(|| format!("unsupported OpenRouter video model: {model_id}"))?;
    let max_duration_seconds = spec
        .reference_clip_max_duration_seconds
        .ok_or_else(|| format!("{} does not accept inline reference clips", spec.name))?;
    super::qicut_video_references::qicut_prepare_registered_video_reference(
        store,
        project,
        asset_id,
        max_duration_seconds,
        QICUT_OPENROUTER_INLINE_VIDEO_LIMIT as usize,
        remaining_encoded_budget,
    )
}

fn qicut_openrouter_check_inline_budget(
    content_type: &str,
    source_bytes: usize,
    remaining_encoded_budget: usize,
) -> Result<(), String> {
    let prefix_bytes = format!("data:{content_type};base64,").len();
    let base64_bytes = source_bytes
        .checked_add(2)
        .and_then(|length| length.checked_div(3))
        .and_then(|groups| groups.checked_mul(4))
        .ok_or_else(|| "inline media size calculation overflowed".to_owned())?;
    let encoded_bytes = prefix_bytes
        .checked_add(base64_bytes)
        .ok_or_else(|| "inline media size calculation overflowed".to_owned())?;
    if encoded_bytes > remaining_encoded_budget {
        return Err(format!(
            "inline reference media exceeds the remaining {} MiB encoded request budget",
            QICUT_OPENROUTER_INLINE_REFERENCE_BUDGET_BYTES / (1 << 20)
        ));
    }
    Ok(())
}

pub fn qicut_openrouter_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("OpenRouter service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("OpenRouter service base URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("openrouter.ai")
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
        || base.username() != ""
        || base.password().is_some()
    {
        return Err(format!(
            "service {service_id} must use the exact base URL {QICUT_OPENROUTER_API_ORIGIN}"
        ));
    }
    if !service.has_key {
        return Err(format!(
            "service {service_id} has no protected OpenRouter API key"
        ));
    }
    Ok(())
}

pub fn qicut_openrouter_submit_video(
    services: &QiCutServiceStore,
    service_id: &str,
    body: &Value,
) -> Result<Value, String> {
    let response = qicut_openrouter_service_call(
        services,
        service_id,
        "POST",
        "/api/v1/videos",
        Some(body),
        QICUT_OPENROUTER_VIDEO_RESPONSE_LIMIT,
    )?;
    qicut_openrouter_json_response(response, "video submission")
}

pub fn qicut_openrouter_video_status(
    services: &QiCutServiceStore,
    service_id: &str,
    task_id: &str,
) -> Result<Value, String> {
    let task_id = qicut_validate_openrouter_task_id(task_id)?;
    let response = qicut_openrouter_service_call(
        services,
        service_id,
        "GET",
        &format!("/api/v1/videos/{task_id}"),
        None,
        QICUT_OPENROUTER_VIDEO_RESPONSE_LIMIT,
    )?;
    qicut_openrouter_json_response(response, "video status")
}

pub fn qicut_openrouter_download_video(
    services: &QiCutServiceStore,
    service_id: &str,
    task_id: &str,
) -> Result<Vec<u8>, String> {
    let task_id = qicut_validate_openrouter_task_id(task_id)?;
    let response = qicut_openrouter_service_call(
        services,
        service_id,
        "GET",
        &format!("/api/v1/videos/{task_id}/content?index=0"),
        None,
        QICUT_OPENROUTER_VIDEO_FILE_LIMIT,
    )?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "OpenRouter video download returned HTTP {}",
            response.status
        ));
    }
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if content_type != "video/mp4" {
        return Err(format!(
            "OpenRouter video content type is {content_type}, expected video/mp4"
        ));
    }
    if response.body.is_empty() || response.body.len() as u64 > QICUT_OPENROUTER_VIDEO_FILE_LIMIT {
        return Err("OpenRouter video file is empty or exceeds the 200 MiB limit".to_owned());
    }
    Ok(response.body)
}

fn qicut_openrouter_service_call(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
    response_limit: u64,
) -> Result<QiCutServiceCallResponse, String> {
    qicut_openrouter_validate_service(services, service_id)?;
    let body_bytes = body
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|error| format!("could not encode OpenRouter request: {error}"))?;
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method,
                path,
                headers: &[],
                content_type: body_bytes.as_ref().map(|_| "application/json"),
                body: body_bytes.as_deref(),
                response_completion: None,
            },
            response_limit,
        )
        .map_err(|error| format!("OpenRouter request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        let preview = String::from_utf8_lossy(&response.body)
            .chars()
            .take(1000)
            .collect::<String>();
        return Err(format!(
            "OpenRouter returned HTTP {}: {preview}",
            response.status
        ));
    }
    Ok(response)
}

fn qicut_openrouter_json_response(
    response: QiCutServiceCallResponse,
    label: &str,
) -> Result<Value, String> {
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !content_type.contains("json") {
        return Err(format!(
            "OpenRouter {label} response is not JSON ({content_type})"
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("OpenRouter {label} response JSON is invalid: {error}"))
}

pub fn qicut_openrouter_task_id(value: &Value) -> Result<String, String> {
    let task_id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    qicut_validate_openrouter_task_id(task_id).map(str::to_owned)
}

pub fn qicut_openrouter_job_status(value: &Value) -> (String, Option<String>) {
    let raw_status = value
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let status = match raw_status {
        "queued" | "pending" => "queued",
        "in_progress" | "processing" => "processing",
        "completed" => "completed",
        "failed" => "failed",
        "cancelled" => "cancelled",
        "expired" => "expired",
        _ => "unknown",
    }
    .to_owned();
    let error = value
        .get("error")
        .and_then(Value::as_str)
        .map(|message| message.chars().take(500).collect::<String>());
    (status, error)
}

pub fn qicut_openrouter_job_result_facts(value: &Value) -> (Option<f64>, Option<f64>) {
    let duration = value
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0 && *seconds <= 3600.0);
    let cost = value
        .get("usage")
        .and_then(|usage| usage.get("cost"))
        .and_then(Value::as_f64)
        .filter(|usd| usd.is_finite() && *usd >= 0.0 && *usd <= 1_000_000.0);
    (duration, cost)
}

pub fn qicut_openrouter_new_job(input: QiCutOpenRouterVideoNewJob) -> QiCutOpenRouterVideoJob {
    let now = qicut_unix_time_ms();
    QiCutOpenRouterVideoJob {
        task_id: input.task_id,
        service_id: input.service_id,
        model: input.model,
        prompt: input.prompt,
        duration_seconds: input.duration_seconds,
        aspect_ratio: input.aspect_ratio,
        resolution: input.resolution,
        first_frame_asset_id: input.first_frame_asset_id,
        last_frame_asset_id: input.last_frame_asset_id,
        reference_image_asset_ids: input.reference_image_asset_ids,
        reference_video_asset_id: input.reference_video_asset_id,
        additional_reference_video_asset_ids: input.additional_reference_video_asset_ids,
        reference_audio_asset_ids: input.reference_audio_asset_ids,
        reference_video_url_sha256s: input.reference_video_url_sha256s,
        status: "queued".to_owned(),
        created_at_unix_ms: now,
        updated_at_unix_ms: now,
        error: None,
        output_duration_seconds: None,
        reported_cost_usd: None,
        imported_asset_id: None,
        canvas_target: input.canvas_target,
        canvas_linked_at_unix_ms: None,
    }
}

pub fn qicut_openrouter_apply_status(job: &mut QiCutOpenRouterVideoJob, value: &Value) {
    let (status, error) = qicut_openrouter_job_status(value);
    let (duration, cost) = qicut_openrouter_job_result_facts(value);
    job.status = status;
    job.error = error;
    if duration.is_some() {
        job.output_duration_seconds = duration;
    }
    if cost.is_some() {
        job.reported_cost_usd = cost;
    }
    job.updated_at_unix_ms = qicut_unix_time_ms().max(job.updated_at_unix_ms);
}

pub fn qicut_openrouter_mark_imported(job: &mut QiCutOpenRouterVideoJob, asset_id: String) {
    job.imported_asset_id = Some(asset_id);
    job.updated_at_unix_ms = qicut_unix_time_ms().max(job.updated_at_unix_ms);
}

fn qicut_validate_openrouter_task_id(task_id: &str) -> Result<&str, String> {
    if task_id.is_empty()
        || task_id.len() > 256
        || !task_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    {
        return Err(
            "OpenRouter task ID must contain only ASCII letters, digits, hyphens, or underscores"
                .to_owned(),
        );
    }
    Ok(task_id)
}

fn qicut_openrouter_job_is_valid(job: &QiCutOpenRouterVideoJob) -> bool {
    !job.task_id.is_empty()
        && job.task_id.len() <= 256
        && job
            .task_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        && !job.service_id.is_empty()
        && job.service_id.len() <= 64
        && job
            .service_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        && QICUT_OPENROUTER_VIDEO_MODELS
            .iter()
            .any(|spec| spec.id == job.model)
        && qicut_openrouter_validate_video_options(
            &job.model,
            &job.prompt,
            job.duration_seconds,
            job.aspect_ratio.as_deref(),
            &job.resolution,
            QiCutOpenRouterVideoInputProfile {
                has_first_frame: job.first_frame_asset_id.is_some(),
                has_last_frame: job.last_frame_asset_id.is_some(),
                reference_image_count: job.reference_image_asset_ids.len(),
                reference_video_count: usize::from(job.reference_video_asset_id.is_some())
                    + job.additional_reference_video_asset_ids.len(),
                reference_audio_count: job.reference_audio_asset_ids.len(),
                reference_video_url_count: job.reference_video_url_sha256s.len(),
            },
        )
        .is_ok()
        && !job.prompt.trim().is_empty()
        && job.prompt.chars().count() <= 8192
        && matches!(
            job.status.as_str(),
            "queued" | "processing" | "completed" | "failed" | "cancelled" | "expired" | "unknown"
        )
        && job.duration_seconds > 0
        && job.created_at_unix_ms > 0
        && job.updated_at_unix_ms >= job.created_at_unix_ms
        && job
            .output_duration_seconds
            .is_none_or(|seconds| seconds.is_finite() && seconds > 0.0)
        && job
            .reported_cost_usd
            .is_none_or(|usd| usd.is_finite() && usd >= 0.0)
        && job
            .imported_asset_id
            .as_ref()
            .is_none_or(|id| !id.is_empty() && id.len() <= 96)
        && job
            .first_frame_asset_id
            .as_ref()
            .is_none_or(|id| !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control))
        && job
            .last_frame_asset_id
            .as_ref()
            .is_none_or(|id| !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control))
        && qicut_openrouter_reference_ids_are_valid(&job.reference_image_asset_ids)
        && qicut_openrouter_reference_ids_are_valid(&job.reference_audio_asset_ids)
        && qicut_openrouter_additional_video_ids_valid(
            job.reference_video_asset_id.as_deref(),
            &job.additional_reference_video_asset_ids,
        )
        && qicut_openrouter_reference_video_url_hashes_are_valid(&job.reference_video_url_sha256s)
        && job
            .reference_video_asset_id
            .as_ref()
            .is_none_or(|id| qicut_openrouter_asset_id_is_valid(id))
        && (job.imported_asset_id.is_none() || job.status == "completed")
        && job.canvas_linked_at_unix_ms.is_none_or(|linked_at| {
            job.canvas_target.is_some()
                && job.imported_asset_id.is_some()
                && job.status == "completed"
                && linked_at >= job.created_at_unix_ms
        })
        && job.error.as_ref().is_none_or(|error| error.len() <= 2000)
        && job
            .canvas_target
            .as_ref()
            .is_none_or(qicut_openrouter_canvas_target_is_valid)
}

fn qicut_openrouter_canvas_reservation_is_valid(
    reservation: &QiCutOpenRouterCanvasSubmissionReservation,
) -> bool {
    qicut_openrouter_canvas_target_is_valid(&reservation.target)
        && qicut_openrouter_canvas_request_is_valid(&reservation.request)
        && reservation.created_at_unix_ms > 0
}

fn qicut_openrouter_canvas_target_is_valid(target: &QiCutOpenRouterVideoCanvasTarget) -> bool {
    !target.board_id.is_empty()
        && target.board_id.len() <= 128
        && !target.board_id.chars().any(char::is_control)
        && !target.node_id.is_empty()
        && target.node_id.len() <= 128
        && !target.node_id.chars().any(char::is_control)
        && !target.operation_id.is_empty()
        && target.operation_id.len() <= 128
        && !target.operation_id.chars().any(char::is_control)
        && qicut_openrouter_asset_id_is_valid(&target.asset_id)
}

fn qicut_openrouter_canvas_request_is_valid(request: &QiCutOpenRouterVideoCanvasRequest) -> bool {
    !request.service_id.is_empty()
        && request.service_id.len() <= 64
        && request
            .service_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        && qicut_openrouter_validate_video_options(
            &request.model,
            &request.prompt,
            request.duration_seconds,
            request.aspect_ratio.as_deref(),
            &request.resolution,
            QiCutOpenRouterVideoInputProfile {
                has_first_frame: request.first_frame_asset_id.is_some(),
                has_last_frame: request.last_frame_asset_id.is_some(),
                reference_image_count: request.reference_image_asset_ids.len(),
                reference_video_count: usize::from(request.reference_video_asset_id.is_some())
                    + request.additional_reference_video_asset_ids.len(),
                reference_audio_count: request.reference_audio_asset_ids.len(),
                reference_video_url_count: request.reference_video_url_sha256s.len(),
            },
        )
        .is_ok()
        && request
            .first_frame_asset_id
            .as_ref()
            .is_none_or(|id| qicut_openrouter_asset_id_is_valid(id))
        && request
            .last_frame_asset_id
            .as_ref()
            .is_none_or(|id| qicut_openrouter_asset_id_is_valid(id))
        && qicut_openrouter_reference_ids_are_valid(&request.reference_image_asset_ids)
        && qicut_openrouter_reference_ids_are_valid(&request.reference_audio_asset_ids)
        && qicut_openrouter_additional_video_ids_valid(
            request.reference_video_asset_id.as_deref(),
            &request.additional_reference_video_asset_ids,
        )
        && qicut_openrouter_reference_video_url_hashes_are_valid(
            &request.reference_video_url_sha256s,
        )
        && request
            .reference_video_asset_id
            .as_ref()
            .is_none_or(|id| qicut_openrouter_asset_id_is_valid(id))
}

fn qicut_openrouter_canvas_request_from_job(
    job: &QiCutOpenRouterVideoJob,
) -> QiCutOpenRouterVideoCanvasRequest {
    QiCutOpenRouterVideoCanvasRequest {
        service_id: job.service_id.clone(),
        model: job.model.clone(),
        prompt: job.prompt.clone(),
        duration_seconds: job.duration_seconds,
        aspect_ratio: job.aspect_ratio.clone(),
        resolution: job.resolution.clone(),
        first_frame_asset_id: job.first_frame_asset_id.clone(),
        last_frame_asset_id: job.last_frame_asset_id.clone(),
        reference_image_asset_ids: job.reference_image_asset_ids.clone(),
        reference_video_asset_id: job.reference_video_asset_id.clone(),
        additional_reference_video_asset_ids: job.additional_reference_video_asset_ids.clone(),
        reference_audio_asset_ids: job.reference_audio_asset_ids.clone(),
        reference_video_url_sha256s: job.reference_video_url_sha256s.clone(),
    }
}

fn qicut_openrouter_additional_video_ids_valid(first: Option<&str>, additional: &[String]) -> bool {
    (additional.is_empty() || first.is_some())
        && additional.len() <= 9
        && qicut_openrouter_reference_ids_are_valid(additional)
        && first.is_none_or(|id| !additional.iter().any(|other| other == id))
}

fn qicut_openrouter_reference_ids_are_valid(asset_ids: &[String]) -> bool {
    asset_ids.len() <= 30
        && asset_ids
            .iter()
            .all(|asset_id| qicut_openrouter_asset_id_is_valid(asset_id))
        && asset_ids.iter().collect::<HashSet<_>>().len() == asset_ids.len()
}

fn qicut_openrouter_reference_video_url_hashes_are_valid(hashes: &[String]) -> bool {
    hashes.len() <= QICUT_OPENROUTER_REFERENCE_VIDEO_URL_LIMIT
        && hashes.iter().all(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        && hashes.iter().collect::<HashSet<_>>().len() == hashes.len()
}

fn qicut_openrouter_asset_id_is_valid(asset_id: &str) -> bool {
    !asset_id.is_empty() && asset_id.len() <= 128 && !asset_id.chars().any(char::is_control)
}

fn qicut_unix_time_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(format!(
            "QiCut OpenRouter job state must be a regular file: {}",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect QiCut OpenRouter job state {}: {error}",
            path.display()
        )),
    }
}

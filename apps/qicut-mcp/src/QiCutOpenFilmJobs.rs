//! Durable OpenFilm account-run reservations and result-import checkpoints.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_core::{QiCutMediaImportPlacement, QiCutTrackClipBatch};
use qicut_project::QiCutAssetKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::Builder;

const QICUT_OPENFILM_JOURNAL: &str = "QiCut-OpenFilm-Runs.json";
const QICUT_OPENFILM_LOCK: &str = "QiCut-OpenFilm-Runs.lock";
const QICUT_OPENFILM_SCHEMA: u32 = 1;
const QICUT_OPENFILM_JOB_LIMIT: usize = 256;
const QICUT_OPENFILM_JOURNAL_LIMIT_BYTES: u64 = 16 << 20;
const QICUT_OPENFILM_ARGUMENT_LIMIT_BYTES: usize = 64 << 10;
const QICUT_OPENFILM_RECEIPT_LIMIT_BYTES: usize = 1 << 20;
const QICUT_OPENFILM_OUTPUT_LIMIT: usize = 32;
const QICUT_OPENFILM_PLACEMENT_LIMIT_BYTES: usize = 1 << 20;

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub(super) struct QiCutOpenFilmInputFile {
    pub(super) path: String,
    pub(super) asset_id: String,
    pub(super) sha256: String,
    pub(super) bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct QiCutOpenFilmOutput {
    pub(super) path: String,
    pub(super) asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) text_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) imported_kind: Option<QiCutAssetKind>,
    #[serde(default)]
    pub(super) imported: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct QiCutOpenFilmTimelinePlacement {
    pub(super) sequence_id: String,
    pub(super) track_id: Option<String>,
    pub(super) start_us: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct QiCutOpenFilmTimelinePlan {
    pub(super) clip_batches: Vec<QiCutTrackClipBatch>,
    pub(super) placements: Vec<QiCutMediaImportPlacement>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct QiCutOpenFilmJob {
    pub(super) operation_id: String,
    pub(super) request_fingerprint: String,
    pub(super) service_id: String,
    pub(super) verb: String,
    pub(super) model: String,
    pub(super) arguments: Value,
    pub(super) inputs: Vec<QiCutOpenFilmInputFile>,
    pub(super) asset_id_prefix: String,
    pub(super) run_key: String,
    pub(super) status: String,
    #[serde(default)]
    pub(super) outputs: Vec<QiCutOpenFilmOutput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) receipt: Option<Value>,
    #[serde(default)]
    pub(super) files_unavailable: bool,
    #[serde(default)]
    pub(super) acknowledged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) acknowledgement_supported: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) timeline_placement: Option<QiCutOpenFilmTimelinePlacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) timeline_plan: Option<QiCutOpenFilmTimelinePlan>,
    #[serde(default)]
    pub(super) timeline_placement_completed: bool,
    pub(super) created_at_unix_ms: u128,
    pub(super) updated_at_unix_ms: u128,
}

#[derive(Deserialize, Serialize)]
struct QiCutOpenFilmJournal {
    schema_version: u32,
    project_id: String,
    jobs: Vec<QiCutOpenFilmJob>,
}

struct QiCutOpenFilmState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: BTreeMap<String, QiCutOpenFilmJob>,
}

#[derive(Clone)]
pub(super) struct QiCutOpenFilmJobs {
    state: Arc<Mutex<QiCutOpenFilmState>>,
}

impl QiCutOpenFilmJobs {
    pub(super) fn open(project_root: &Path, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_OPENFILM_LOCK);
        qicut_openfilm_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open OpenFilm run lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!("another QiCut MCP process is managing OpenFilm runs for this project: {error}")
        })?;

        let journal_path = project_root.join(QICUT_OPENFILM_JOURNAL);
        qicut_openfilm_validate_state_file(&journal_path)?;
        let mut jobs = BTreeMap::new();
        if journal_path.exists() {
            let metadata = fs::metadata(&journal_path)
                .map_err(|error| format!("could not inspect OpenFilm run journal: {error}"))?;
            if metadata.len() > QICUT_OPENFILM_JOURNAL_LIMIT_BYTES {
                return Err("OpenFilm run journal exceeds the 16 MiB limit".to_owned());
            }
            let mut bytes = Vec::with_capacity(metadata.len() as usize);
            File::open(&journal_path)
                .and_then(|file| {
                    file.take(QICUT_OPENFILM_JOURNAL_LIMIT_BYTES + 1)
                        .read_to_end(&mut bytes)
                })
                .map_err(|error| format!("could not read OpenFilm run journal: {error}"))?;
            if bytes.len() as u64 > QICUT_OPENFILM_JOURNAL_LIMIT_BYTES {
                return Err("OpenFilm run journal exceeds the 16 MiB limit".to_owned());
            }
            let journal: QiCutOpenFilmJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("OpenFilm run journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_OPENFILM_SCHEMA
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_OPENFILM_JOB_LIMIT
            {
                return Err(
                    "OpenFilm run journal metadata or retention limit is invalid".to_owned(),
                );
            }
            for job in journal.jobs {
                if !qicut_openfilm_job_is_valid(&job)
                    || jobs.insert(job.operation_id.clone(), job).is_some()
                {
                    return Err(
                        "OpenFilm run journal contains an invalid or duplicate operation"
                            .to_owned(),
                    );
                }
            }
        }
        Ok(Self {
            state: Arc::new(Mutex::new(QiCutOpenFilmState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
            })),
        })
    }

    /// Save the idempotency key and exact request before any paid `/v1/media/run` call.
    pub(super) fn reserve(
        &self,
        project_id: &str,
        job: QiCutOpenFilmJob,
    ) -> Result<Option<QiCutOpenFilmJob>, &'static str> {
        if !qicut_openfilm_job_is_valid(&job) || job.status != "reserved" {
            return Err("INVALID_JOB");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        if let Some(existing) = state.jobs.get(&job.operation_id) {
            if existing.request_fingerprint == job.request_fingerprint
                && existing.service_id == job.service_id
                && existing.verb == job.verb
                && existing.model == job.model
                && existing.arguments == job.arguments
                && existing.inputs == job.inputs
                && existing.asset_id_prefix == job.asset_id_prefix
            {
                return Ok(Some(existing.clone()));
            }
            return Err("OPERATION_CONFLICT");
        }
        if state
            .jobs
            .values()
            .any(|existing| existing.asset_id_prefix == job.asset_id_prefix)
        {
            return Err("ASSET_ID_PREFIX_CONFLICT");
        }
        if state.jobs.len() >= QICUT_OPENFILM_JOB_LIMIT {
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
    ) -> Result<Option<QiCutOpenFilmJob>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        Ok(state.jobs.get(operation_id).cloned())
    }

    pub(super) fn update_remote(
        &self,
        project_id: &str,
        operation_id: &str,
        status: &str,
        outputs: Option<Vec<QiCutOpenFilmOutput>>,
        receipt: Option<Value>,
        files_unavailable: bool,
    ) -> Result<(), &'static str> {
        if !matches!(
            status,
            "reserved"
                | "running"
                | "reconciliation"
                | "completed"
                | "files_unavailable"
                | "failed"
        ) || outputs
            .as_ref()
            .is_some_and(|items| items.len() > QICUT_OPENFILM_OUTPUT_LIMIT)
            || receipt.as_ref().is_some_and(|value| {
                !serde_json::to_vec(value)
                    .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_RECEIPT_LIMIT_BYTES)
            })
        {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.status == "imported" || job.acknowledged {
                return Err("JOB_STATE_CONFLICT");
            }
            job.status = status.to_owned();
            if let Some(outputs) = outputs {
                job.outputs = outputs;
            }
            if receipt.is_some() {
                job.receipt = receipt;
            }
            job.files_unavailable = files_unavailable || status == "files_unavailable";
            job.updated_at_unix_ms = qicut_openfilm_now_ms();
            Ok(())
        })
    }

    pub(super) fn mark_output_imported(
        &self,
        project_id: &str,
        operation_id: &str,
        output_index: usize,
        kind: QiCutAssetKind,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "completed" {
                return Err("JOB_STATE_CONFLICT");
            }
            let output = job.outputs.get_mut(output_index).ok_or("JOB_NOT_FOUND")?;
            output.imported = true;
            output.imported_kind = Some(kind);
            job.updated_at_unix_ms = qicut_openfilm_now_ms();
            Ok(())
        })
    }

    pub(super) fn mark_output_text_returned(
        &self,
        project_id: &str,
        operation_id: &str,
        output_index: usize,
        text: String,
    ) -> Result<(), &'static str> {
        if text.len() > QICUT_OPENFILM_RECEIPT_LIMIT_BYTES
            || text
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
        {
            return Err("INVALID_JOB");
        }
        self.update(project_id, operation_id, |job| {
            if job.status != "completed" {
                return Err("JOB_STATE_CONFLICT");
            }
            let output = job.outputs.get_mut(output_index).ok_or("JOB_NOT_FOUND")?;
            output.text_content = Some(text);
            output.imported = true;
            job.updated_at_unix_ms = qicut_openfilm_now_ms();
            Ok(())
        })
    }

    pub(super) fn mark_acknowledged(
        &self,
        project_id: &str,
        operation_id: &str,
        acknowledgement_supported: bool,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "completed" || job.outputs.iter().any(|output| !output.imported) {
                return Err("JOB_STATE_CONFLICT");
            }
            job.acknowledged = true;
            job.acknowledgement_supported = Some(acknowledgement_supported);
            job.status = "imported".to_owned();
            job.updated_at_unix_ms = qicut_openfilm_now_ms();
            Ok(())
        })
    }

    pub(super) fn reserve_timeline_placement(
        &self,
        project_id: &str,
        operation_id: &str,
        placement: QiCutOpenFilmTimelinePlacement,
        plan: QiCutOpenFilmTimelinePlan,
    ) -> Result<QiCutOpenFilmTimelinePlan, &'static str> {
        if placement.sequence_id.is_empty()
            || placement.sequence_id.len() > 128
            || placement.sequence_id.chars().any(char::is_control)
            || placement.track_id.as_ref().is_some_and(|track_id| {
                track_id.is_empty()
                    || track_id.len() > 128
                    || track_id.chars().any(char::is_control)
            })
        {
            return Err("INVALID_PLACEMENT");
        }
        if plan.placements.is_empty()
            || plan.placements.len() > QICUT_OPENFILM_OUTPUT_LIMIT
            || plan.clip_batches.is_empty()
            || plan.clip_batches.len() > QICUT_OPENFILM_OUTPUT_LIMIT
            || !serde_json::to_vec(&plan)
                .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_PLACEMENT_LIMIT_BYTES)
        {
            return Err("INVALID_PLACEMENT");
        }
        let mut reserved_plan = None;
        self.update(project_id, operation_id, |job| {
            if job.status != "imported" || !job.acknowledged {
                return Err("JOB_STATE_CONFLICT");
            }
            match &job.timeline_placement {
                Some(existing) if existing != &placement => return Err("PLACEMENT_CONFLICT"),
                Some(_) => {
                    let saved = job.timeline_plan.as_ref().ok_or("JOB_JOURNAL_ERROR")?;
                    reserved_plan = Some(saved.clone());
                    return Ok(());
                }
                None => {
                    job.timeline_placement = Some(placement);
                    job.timeline_plan = Some(plan.clone());
                    reserved_plan = Some(plan.clone());
                }
            }
            job.updated_at_unix_ms = qicut_openfilm_now_ms();
            Ok(())
        })?;
        reserved_plan.ok_or("JOB_JOURNAL_ERROR")
    }

    pub(super) fn mark_timeline_placement_completed(
        &self,
        project_id: &str,
        operation_id: &str,
    ) -> Result<(), &'static str> {
        self.update(project_id, operation_id, |job| {
            if job.status != "imported"
                || !job.acknowledged
                || job.timeline_placement.is_none()
                || job.timeline_plan.is_none()
            {
                return Err("JOB_STATE_CONFLICT");
            }
            if !job.timeline_placement_completed {
                job.timeline_placement_completed = true;
                job.updated_at_unix_ms = qicut_openfilm_now_ms();
            }
            Ok(())
        })
    }

    fn update(
        &self,
        project_id: &str,
        operation_id: &str,
        change: impl FnOnce(&mut QiCutOpenFilmJob) -> Result<(), &'static str>,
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
        if !qicut_openfilm_job_is_valid(job) || self.persist_locked(&state).is_err() {
            state.jobs.insert(operation_id.to_owned(), previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    fn persist_locked(&self, state: &QiCutOpenFilmState) -> Result<(), String> {
        let journal = QiCutOpenFilmJournal {
            schema_version: QICUT_OPENFILM_SCHEMA,
            project_id: state.project_id.clone(),
            jobs: state.jobs.values().cloned().collect(),
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "OpenFilm run journal has no project directory".to_owned())?;
        let mut temporary = Builder::new()
            .prefix(".QiCut-OpenFilm-Runs-")
            .tempfile_in(parent)
            .map_err(|error| format!("could not create OpenFilm run journal: {error}"))?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize OpenFilm run journal: {error}"))?;
        temporary
            .as_file_mut()
            .flush()
            .and_then(|()| temporary.as_file_mut().sync_all())
            .map_err(|error| format!("could not flush OpenFilm run journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit OpenFilm run journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_openfilm_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_openfilm_validate_state_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => Err(
            "OpenFilm run state paths must be regular files, not symlinks or directories"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("could not inspect OpenFilm run state: {error}")),
    }
}

fn qicut_openfilm_job_is_valid(job: &QiCutOpenFilmJob) -> bool {
    let printable = |value: &str, maximum: usize| {
        !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
    };
    let arguments_size = serde_json::to_vec(&job.arguments)
        .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_ARGUMENT_LIMIT_BYTES);
    let receipt_size = job.receipt.as_ref().is_none_or(|receipt| {
        serde_json::to_vec(receipt)
            .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_RECEIPT_LIMIT_BYTES)
    });
    printable(&job.operation_id, 128)
        && job.request_fingerprint.len() == 64
        && job
            .request_fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        && printable(&job.service_id, 64)
        && matches!(
            job.verb.as_str(),
            "tts" | "voice" | "sfx" | "music" | "asr" | "image-search" | "image" | "video"
        )
        && printable(&job.model, 512)
        && arguments_size
        && job.inputs.len() <= 32
        && job
            .inputs
            .iter()
            .fold(0_u64, |total, input| total.saturating_add(input.bytes))
            <= (1 << 30)
        && job.inputs.iter().all(|input| {
            printable(&input.path, 512)
                && !input.path.starts_with('/')
                && !input.path.contains('\\')
                && !input
                    .path
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
                && printable(&input.asset_id, 128)
                && input.sha256.len() == 64
                && input.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
                && input.bytes > 0
                && input.bytes <= (200 << 20)
        })
        && printable(&job.asset_id_prefix, 64)
        && printable(&job.run_key, 128)
        && job
            .run_key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        && matches!(
            job.status.as_str(),
            "reserved"
                | "running"
                | "reconciliation"
                | "completed"
                | "files_unavailable"
                | "failed"
                | "imported"
        )
        && job.outputs.len() <= QICUT_OPENFILM_OUTPUT_LIMIT
        && job.outputs.iter().all(|output| {
            printable(&output.path, 1024)
                && !output.path.starts_with('/')
                && !output.path.contains('\\')
                && !output
                    .path
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
                && printable(&output.asset_id, 128)
                && output
                    .content_type
                    .as_deref()
                    .is_none_or(|content_type| printable(content_type, 128))
                && (output.imported_kind.is_none() || output.imported)
                && output.text_content.as_ref().is_none_or(|text| {
                    text.len() <= QICUT_OPENFILM_RECEIPT_LIMIT_BYTES
                        && !text.chars().any(|character| {
                            character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                        })
                })
        })
        && receipt_size
        && (job.status != "completed" || !job.files_unavailable)
        && (job.status != "files_unavailable" || job.files_unavailable)
        && (!job.acknowledged
            || (job.status == "imported" && job.acknowledgement_supported.is_some()))
        && (job.status != "imported"
            || (job.acknowledged && job.outputs.iter().all(|output| output.imported)))
        && job.timeline_placement.as_ref().is_none_or(|placement| {
            printable(&placement.sequence_id, 128)
                && placement
                    .track_id
                    .as_deref()
                    .is_none_or(|track_id| printable(track_id, 128))
                && job.status == "imported"
                && job.acknowledged
        })
        && job.timeline_plan.as_ref().is_none_or(|plan| {
            !plan.placements.is_empty()
                && plan.placements.len() <= QICUT_OPENFILM_OUTPUT_LIMIT
                && !plan.clip_batches.is_empty()
                && plan.clip_batches.len() <= QICUT_OPENFILM_OUTPUT_LIMIT
                && serde_json::to_vec(plan)
                    .is_ok_and(|bytes| bytes.len() <= QICUT_OPENFILM_PLACEMENT_LIMIT_BYTES)
                && job.timeline_placement.is_some()
                && job.status == "imported"
                && job.acknowledged
        })
        && (!job.timeline_placement_completed
            || (job.timeline_placement.is_some() && job.timeline_plan.is_some()))
        && job.created_at_unix_ms > 0
        && job.updated_at_unix_ms >= job.created_at_unix_ms
}

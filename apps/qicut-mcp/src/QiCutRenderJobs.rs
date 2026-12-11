//! Durable, project-scoped render job state for the QiCut MCP server.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::QiCutProject;
use qicut_render::{QiCutRenderOptions, QiCutRenderResult};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    task::JoinHandle,
};

pub(super) const QICUT_RENDER_JOB_RETAIN_LIMIT: usize = 100;
pub(super) const QICUT_RENDER_JOB_ACTIVE_LIMIT: usize = 2;
pub(super) const QICUT_RENDER_PRESET_LIMIT: usize = 100;
const QICUT_RENDER_JOB_JOURNAL_NAME: &str = "QiCut-Render-Jobs.json";
const QICUT_RENDER_JOB_LOCK_NAME: &str = "QiCut-Render-Jobs.lock";
const QICUT_RENDER_JOB_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct QiCutRenderJobSnapshot {
    pub job_id: String,
    #[serde(default)]
    pub queue_order: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_id: Option<String>,
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub status: String,
    pub progress_percent: u8,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
    pub result: Option<QiCutRenderResult>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct QiCutRenderPreset {
    pub preset_id: String,
    pub name: String,
    pub render: QiCutRenderOptions,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutRenderJobRecovery {
    pub project: Arc<QiCutProject>,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub render: QiCutRenderOptions,
    pub overwrite: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutRenderJobRecoverySettings {
    project_revision: u64,
    sequence_id: String,
    output_relative_path: String,
    render: QiCutRenderOptions,
    overwrite: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutStoredRenderJob {
    snapshot: QiCutRenderJobSnapshot,
    recovery: Option<QiCutRenderJobRecoverySettings>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutRenderJobJournal {
    schema_version: u32,
    project_id: String,
    #[serde(default)]
    export_presets: Vec<QiCutRenderPreset>,
    project_snapshots: HashMap<u64, QiCutProject>,
    jobs: Vec<QiCutStoredRenderJob>,
}

#[derive(Clone)]
pub(super) struct QiCutRenderJobManager {
    state: Arc<Mutex<QiCutRenderJobState>>,
}

pub(super) type QiCutRenderJobRegistration = (
    QiCutRenderJobSnapshot,
    QiCutRenderJobRecovery,
    Arc<AtomicU8>,
);
pub(super) type QiCutRenderJobLaunch = (String, QiCutRenderJobRecovery, Arc<AtomicU8>);

struct QiCutRenderJobState {
    project_id: String,
    journal_path: PathBuf,
    _process_lock: File,
    jobs: HashMap<String, QiCutRenderJob>,
    export_presets: Vec<QiCutRenderPreset>,
    next_queue_order: u64,
    render_slots: Arc<Semaphore>,
}

struct QiCutRenderJob {
    snapshot: QiCutRenderJobSnapshot,
    recovery: Option<QiCutRenderJobRecovery>,
    progress: Arc<AtomicU8>,
    task: Option<JoinHandle<()>>,
}

impl QiCutRenderJobManager {
    pub(super) fn open(project_root: PathBuf, project_id: &str) -> Result<Self, String> {
        let lock_path = project_root.join(QICUT_RENDER_JOB_LOCK_NAME);
        qicut_validate_state_file(&lock_path)?;
        let process_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|error| format!("could not open render job lock: {error}"))?;
        process_lock.try_lock().map_err(|error| {
            format!("another QiCut MCP render manager is using this project: {error}")
        })?;

        let journal_path = project_root.join(QICUT_RENDER_JOB_JOURNAL_NAME);
        qicut_validate_state_file(&journal_path)?;
        let mut jobs = HashMap::new();
        let mut export_presets = Vec::new();
        let mut needs_checkpoint = false;
        if journal_path.exists() {
            let bytes = fs::read(&journal_path)
                .map_err(|error| format!("could not read render job journal: {error}"))?;
            let mut journal: QiCutRenderJobJournal = serde_json::from_slice(&bytes)
                .map_err(|error| format!("render job journal is invalid: {error}"))?;
            if journal.schema_version != QICUT_RENDER_JOB_SCHEMA_VERSION
                || journal.project_id != project_id
                || journal.jobs.len() > QICUT_RENDER_JOB_RETAIN_LIMIT
                || journal.export_presets.len() > QICUT_RENDER_PRESET_LIMIT
            {
                return Err("render job journal metadata or retention limit is invalid".to_owned());
            }
            for preset in journal.export_presets {
                if !qicut_render_preset_is_valid(&preset)
                    || export_presets
                        .iter()
                        .any(|existing: &QiCutRenderPreset| existing.preset_id == preset.preset_id)
                {
                    return Err(
                        "render job journal contains an invalid or duplicate export preset"
                            .to_owned(),
                    );
                }
                export_presets.push(preset);
            }
            let mut project_snapshots = HashMap::new();
            for (revision, project) in journal.project_snapshots {
                if revision != project.revision
                    || project.project_id != project_id
                    || !project.is_valid()
                {
                    return Err(
                        "render job journal contains an invalid project snapshot".to_owned()
                    );
                }
                project_snapshots.insert(revision, Arc::new(project));
            }
            for mut stored in journal.jobs.drain(..) {
                let recovery = qicut_materialize_recovery(
                    stored.recovery.take(),
                    &stored.snapshot,
                    project_id,
                    &project_snapshots,
                )?;
                if stored.snapshot.project_id != project_id
                    || stored.snapshot.job_id.is_empty()
                    || stored.snapshot.progress_percent > 100
                    || !matches!(
                        stored.snapshot.status.as_str(),
                        "queued"
                            | "rendering"
                            | "interrupted"
                            | "failed"
                            | "cancelled"
                            | "succeeded"
                    )
                    || (stored.snapshot.status == "succeeded" && stored.snapshot.result.is_none())
                    || (stored.snapshot.status != "succeeded" && stored.snapshot.result.is_some())
                    || (stored.snapshot.status == "succeeded" && recovery.is_some())
                    || (stored.snapshot.status != "succeeded" && recovery.is_none())
                    || stored.snapshot.result.as_ref().is_some_and(|result| {
                        result.project_id != project_id
                            || result.project_revision != stored.snapshot.project_revision
                            || result.sequence_id != stored.snapshot.sequence_id
                            || result.output_relative_path != stored.snapshot.output_relative_path
                    })
                    || jobs.contains_key(&stored.snapshot.job_id)
                {
                    return Err(
                        "render job journal contains an invalid or duplicate job".to_owned()
                    );
                }
                if matches!(stored.snapshot.status.as_str(), "queued" | "rendering") {
                    stored.snapshot.status = "interrupted".to_owned();
                    stored.snapshot.error = Some(
                        "MCP stopped before this render completed; call render.resume to continue from its pinned project snapshot".to_owned(),
                    );
                    stored.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
                    needs_checkpoint = true;
                }
                let progress = Arc::new(AtomicU8::new(stored.snapshot.progress_percent.min(100)));
                jobs.insert(
                    stored.snapshot.job_id.clone(),
                    QiCutRenderJob {
                        snapshot: stored.snapshot,
                        recovery,
                        progress,
                        task: None,
                    },
                );
            }
        }

        let next_queue_order = jobs
            .values()
            .map(|job| job.snapshot.queue_order)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let manager = Self {
            state: Arc::new(Mutex::new(QiCutRenderJobState {
                project_id: project_id.to_owned(),
                journal_path,
                _process_lock: process_lock,
                jobs,
                export_presets,
                next_queue_order,
                render_slots: Arc::new(Semaphore::new(QICUT_RENDER_JOB_ACTIVE_LIMIT)),
            })),
        };
        if needs_checkpoint {
            manager.persist()?;
        }
        Ok(manager)
    }

    pub(super) fn list_presets(
        &self,
        project_id: &str,
    ) -> Result<Vec<QiCutRenderPreset>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut presets = state.export_presets.clone();
        presets.sort_by(|left, right| left.preset_id.cmp(&right.preset_id));
        Ok(presets)
    }

    pub(super) fn get_preset(
        &self,
        project_id: &str,
        preset_id: &str,
    ) -> Result<QiCutRenderPreset, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        state
            .export_presets
            .iter()
            .find(|preset| preset.preset_id == preset_id)
            .cloned()
            .ok_or("PRESET_NOT_FOUND")
    }

    pub(super) fn get_presets(
        &self,
        project_id: &str,
        preset_ids: &[String],
    ) -> Result<Vec<QiCutRenderPreset>, &'static str> {
        let state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        preset_ids
            .iter()
            .map(|preset_id| {
                state
                    .export_presets
                    .iter()
                    .find(|preset| preset.preset_id == *preset_id)
                    .cloned()
                    .ok_or("PRESET_NOT_FOUND")
            })
            .collect()
    }

    pub(super) async fn acquire_render_slot(&self) -> Result<OwnedSemaphorePermit, &'static str> {
        let render_slots = self
            .state
            .lock()
            .map_err(|_| "JOB_MANAGER_ERROR")?
            .render_slots
            .clone();
        render_slots
            .acquire_owned()
            .await
            .map_err(|_| "JOB_MANAGER_ERROR")
    }

    pub(super) fn create_preset(
        &self,
        preset: QiCutRenderPreset,
    ) -> Result<QiCutRenderPreset, &'static str> {
        if !qicut_render_preset_is_valid(&preset) {
            return Err("INVALID_PRESET");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.export_presets.len() >= QICUT_RENDER_PRESET_LIMIT {
            return Err("PRESET_LIMIT_REACHED");
        }
        if state
            .export_presets
            .iter()
            .any(|existing| existing.preset_id == preset.preset_id)
        {
            return Err("PRESET_ID_CONFLICT");
        }
        state.export_presets.push(preset.clone());
        if self.persist_locked(&state).is_err() {
            state.export_presets.pop();
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(preset)
    }

    pub(super) fn update_preset(
        &self,
        preset: QiCutRenderPreset,
    ) -> Result<QiCutRenderPreset, &'static str> {
        if !qicut_render_preset_is_valid(&preset) {
            return Err("INVALID_PRESET");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        let index = state
            .export_presets
            .iter()
            .position(|existing| existing.preset_id == preset.preset_id)
            .ok_or("PRESET_NOT_FOUND")?;
        let previous = std::mem::replace(&mut state.export_presets[index], preset.clone());
        if self.persist_locked(&state).is_err() {
            state.export_presets[index] = previous;
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(preset)
    }

    pub(super) fn delete_preset(
        &self,
        project_id: &str,
        preset_id: &str,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let index = state
            .export_presets
            .iter()
            .position(|preset| preset.preset_id == preset_id)
            .ok_or("PRESET_NOT_FOUND")?;
        let previous = state.export_presets.remove(index);
        if self.persist_locked(&state).is_err() {
            state.export_presets.insert(index, previous);
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(())
    }

    pub(super) fn register(
        &self,
        snapshot: QiCutRenderJobSnapshot,
        recovery: QiCutRenderJobRecovery,
        progress: Arc<AtomicU8>,
    ) -> Result<(), &'static str> {
        self.register_batch(vec![(snapshot, recovery, progress)])
    }

    pub(super) fn register_batch(
        &self,
        registrations: Vec<QiCutRenderJobRegistration>,
    ) -> Result<(), &'static str> {
        if registrations.is_empty() || registrations.len() > QICUT_RENDER_JOB_RETAIN_LIMIT {
            return Err("INVALID_BATCH");
        }
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        let mut registration_ids = HashSet::new();
        for (snapshot, recovery, _) in &registrations {
            if snapshot.project_id != state.project_id
                || recovery.project.project_id != state.project_id
                || snapshot.status != "queued"
                || snapshot.result.is_some()
                || snapshot.batch_id.as_deref() != registrations[0].0.batch_id.as_deref()
                || !registration_ids.insert(snapshot.job_id.as_str())
            {
                return Err("INVALID_BATCH");
            }
            if state.jobs.contains_key(&snapshot.job_id) {
                return Err("JOB_ID_CONFLICT");
            }
        }
        let mut evicted = Vec::new();
        while state.jobs.len() + registrations.len() > QICUT_RENDER_JOB_RETAIN_LIMIT {
            let terminal = state
                .jobs
                .iter()
                .filter(|(_, job)| {
                    matches!(
                        job.snapshot.status.as_str(),
                        "succeeded" | "failed" | "cancelled" | "interrupted"
                    )
                })
                .min_by_key(|(_, job)| job.snapshot.created_at_unix_ms)
                .map(|(id, _)| id.clone());
            let Some(terminal) = terminal else {
                state.jobs.extend(evicted);
                return Err("JOB_LIMIT_REACHED");
            };
            if let Some(job) = state.jobs.remove(&terminal) {
                evicted.push((terminal, job));
            }
        }
        let job_ids = registrations
            .iter()
            .map(|(snapshot, _, _)| snapshot.job_id.clone())
            .collect::<Vec<_>>();
        let previous_next_queue_order = state.next_queue_order;
        for (mut snapshot, recovery, progress) in registrations {
            snapshot.queue_order = state.next_queue_order;
            state.next_queue_order = state.next_queue_order.saturating_add(1);
            state.jobs.insert(
                snapshot.job_id.clone(),
                QiCutRenderJob {
                    snapshot,
                    recovery: Some(recovery),
                    progress,
                    task: None,
                },
            );
        }
        if self.persist_locked(&state).is_err() {
            for job_id in job_ids {
                state.jobs.remove(&job_id);
            }
            state.jobs.extend(evicted);
            state.next_queue_order = previous_next_queue_order;
            return Err("JOB_JOURNAL_ERROR");
        }
        let checkpoint_root = state
            .journal_path
            .parent()
            .map(|project_root| project_root.join("QiCut-Render-Checkpoints"));
        let evicted_job_ids = evicted
            .into_iter()
            .map(|(job_id, _)| job_id)
            .collect::<Vec<_>>();
        drop(state);
        if let Some(checkpoint_root) = checkpoint_root {
            for job_id in evicted_job_ids {
                qicut_cleanup_evicted_render_checkpoint(&checkpoint_root, &job_id);
            }
        }
        Ok(())
    }

    pub(super) fn claim_queued(&self) -> Result<Vec<QiCutRenderJobLaunch>, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        let active_count = state
            .jobs
            .values()
            .filter(|job| job.snapshot.status == "rendering")
            .count();
        let available = QICUT_RENDER_JOB_ACTIVE_LIMIT.saturating_sub(active_count);
        if available == 0 {
            return Ok(Vec::new());
        }
        let mut queued_ids = state
            .jobs
            .iter()
            .filter(|(_, job)| job.snapshot.status == "queued")
            .map(|(job_id, job)| {
                (
                    job_id.clone(),
                    job.snapshot.queue_order,
                    job.snapshot.created_at_unix_ms,
                )
            })
            .collect::<Vec<_>>();
        queued_ids.sort_by_key(|(_, queue_order, created_at)| (*queue_order, *created_at));
        queued_ids.truncate(available);
        if queued_ids.is_empty() {
            return Ok(Vec::new());
        }
        let prior = queued_ids
            .iter()
            .filter_map(|(job_id, _, _)| {
                state.jobs.get(job_id).map(|job| {
                    (
                        job_id.clone(),
                        job.snapshot.status.clone(),
                        job.snapshot.updated_at_unix_ms,
                    )
                })
            })
            .collect::<Vec<_>>();
        let mut launches = Vec::with_capacity(queued_ids.len());
        for (job_id, _, _) in queued_ids {
            let job = state.jobs.get_mut(&job_id).ok_or("JOB_NOT_FOUND")?;
            let recovery = job.recovery.clone().ok_or("JOB_SNAPSHOT_EXPIRED")?;
            job.snapshot.status = "rendering".to_owned();
            job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
            launches.push((job_id, recovery, job.progress.clone()));
        }
        if self.persist_locked(&state).is_err() {
            for (job_id, status, updated_at) in prior {
                if let Some(job) = state.jobs.get_mut(&job_id) {
                    job.snapshot.status = status;
                    job.snapshot.updated_at_unix_ms = updated_at;
                }
            }
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok(launches)
    }

    pub(super) fn attach_task(
        &self,
        job_id: &str,
        task: JoinHandle<()>,
    ) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        let Some(job) = state.jobs.get_mut(job_id) else {
            task.abort();
            return Err("JOB_NOT_FOUND");
        };
        if matches!(
            job.snapshot.status.as_str(),
            "succeeded" | "failed" | "cancelled"
        ) {
            task.abort();
        } else {
            job.task = Some(task);
        }
        Ok(())
    }

    pub(super) fn finish(&self, job_id: &str, result: Result<QiCutRenderResult, String>) {
        if let Ok(mut state) = self.state.lock()
            && let Some(job) = state.jobs.get_mut(job_id)
            && job.snapshot.status != "cancelled"
        {
            match result {
                Ok(result) => {
                    job.snapshot.status = "succeeded".to_owned();
                    job.snapshot.result = Some(result);
                    job.snapshot.error = None;
                    job.recovery = None;
                }
                Err(error) => {
                    job.snapshot.status = "failed".to_owned();
                    job.snapshot.error = Some(error);
                    job.snapshot.result = None;
                }
            }
            job.snapshot.progress_percent = job.progress.load(Ordering::Acquire).min(100);
            job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
            let _ = self.persist_locked(&state);
        }
    }

    pub(super) fn get(
        &self,
        project_id: &str,
        job_id: &str,
    ) -> Result<QiCutRenderJobSnapshot, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let (snapshot, changed) = {
            let job = state.jobs.get_mut(job_id).ok_or("JOB_NOT_FOUND")?;
            let progress = job.progress.load(Ordering::Acquire).min(100);
            let changed = progress > job.snapshot.progress_percent;
            if changed {
                job.snapshot.progress_percent = progress;
                job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
            }
            (qicut_render_job_snapshot(job), changed)
        };
        if changed {
            self.persist_locked(&state)
                .map_err(|_| "JOB_JOURNAL_ERROR")?;
        }
        Ok(snapshot)
    }

    pub(super) fn list(
        &self,
        project_id: &str,
    ) -> Result<Vec<QiCutRenderJobSnapshot>, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut changed = false;
        let mut jobs = Vec::with_capacity(state.jobs.len());
        for job in state.jobs.values_mut() {
            let progress = job.progress.load(Ordering::Acquire).min(100);
            if progress > job.snapshot.progress_percent {
                job.snapshot.progress_percent = progress;
                job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
                changed = true;
            }
            jobs.push(qicut_render_job_snapshot(job));
        }
        if changed {
            self.persist_locked(&state)
                .map_err(|_| "JOB_JOURNAL_ERROR")?;
        }
        jobs.sort_by_key(|job| job.queue_order);
        Ok(jobs)
    }

    pub(super) fn list_batch(
        &self,
        project_id: &str,
        batch_id: &str,
    ) -> Result<Vec<QiCutRenderJobSnapshot>, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let mut changed = false;
        let mut jobs = Vec::new();
        for job in state
            .jobs
            .values_mut()
            .filter(|job| job.snapshot.batch_id.as_deref() == Some(batch_id))
        {
            let progress = job.progress.load(Ordering::Acquire).min(100);
            if progress > job.snapshot.progress_percent {
                job.snapshot.progress_percent = progress;
                job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
                changed = true;
            }
            jobs.push(qicut_render_job_snapshot(job));
        }
        if jobs.is_empty() {
            return Err("BATCH_NOT_FOUND");
        }
        if changed {
            self.persist_locked(&state)
                .map_err(|_| "JOB_JOURNAL_ERROR")?;
        }
        jobs.sort_by_key(|job| job.queue_order);
        Ok(jobs)
    }

    pub(super) fn resume(
        &self,
        project_id: &str,
        job_id: &str,
        overwrite: bool,
    ) -> Result<
        (
            QiCutRenderJobSnapshot,
            QiCutRenderJobRecovery,
            Arc<AtomicU8>,
        ),
        &'static str,
    > {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let (prior_snapshot, prior_recovery, prior_progress) = {
            let job = state.jobs.get(job_id).ok_or("JOB_NOT_FOUND")?;
            (
                job.snapshot.clone(),
                job.recovery.clone(),
                job.progress.load(Ordering::Acquire),
            )
        };
        if !matches!(
            prior_snapshot.status.as_str(),
            "interrupted" | "failed" | "cancelled"
        ) {
            return Err("JOB_NOT_RESUMABLE");
        }
        let mut recovery = prior_recovery.clone().ok_or("JOB_SNAPSHOT_EXPIRED")?;
        recovery.overwrite = overwrite;
        let prior_next_queue_order = state.next_queue_order;
        state.next_queue_order = state.next_queue_order.saturating_add(1);
        let job = state.jobs.get_mut(job_id).ok_or("JOB_NOT_FOUND")?;
        job.recovery = Some(recovery.clone());
        job.snapshot.queue_order = prior_next_queue_order;
        job.snapshot.status = "queued".to_owned();
        job.snapshot.progress_percent = 0;
        job.snapshot.result = None;
        job.snapshot.error = None;
        job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
        job.progress.store(0, Ordering::Release);
        let snapshot = job.snapshot.clone();
        let progress = job.progress.clone();
        if self.persist_locked(&state).is_err() {
            if let Some(job) = state.jobs.get_mut(job_id) {
                job.snapshot = prior_snapshot;
                job.recovery = prior_recovery;
                job.progress.store(prior_progress, Ordering::Release);
            }
            state.next_queue_order = prior_next_queue_order;
            return Err("JOB_JOURNAL_ERROR");
        }
        Ok((snapshot, recovery, progress))
    }

    pub(super) fn cancel(
        &self,
        project_id: &str,
        job_id: &str,
    ) -> Result<QiCutRenderJobSnapshot, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let job = state.jobs.get_mut(job_id).ok_or("JOB_NOT_FOUND")?;
        if !matches!(job.snapshot.status.as_str(), "queued" | "rendering")
            || job.progress.load(Ordering::Acquire) >= 100
            || job.task.as_ref().is_some_and(JoinHandle::is_finished)
        {
            return Err("JOB_NOT_CANCELLABLE");
        }
        let prior_snapshot = job.snapshot.clone();
        job.snapshot.status = "cancelled".to_owned();
        job.snapshot.progress_percent = job.progress.load(Ordering::Acquire).min(100);
        job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
        let snapshot = qicut_render_job_snapshot(job);
        if self.persist_locked(&state).is_err() {
            if let Some(job) = state.jobs.get_mut(job_id) {
                job.snapshot = prior_snapshot;
            }
            return Err("JOB_JOURNAL_ERROR");
        }
        if let Some(task) = state.jobs.get_mut(job_id).and_then(|job| job.task.take()) {
            task.abort();
        }
        Ok(snapshot)
    }

    pub(super) fn cancel_batch(
        &self,
        project_id: &str,
        batch_id: &str,
    ) -> Result<Vec<QiCutRenderJobSnapshot>, &'static str> {
        let mut state = self.state.lock().map_err(|_| "JOB_MANAGER_ERROR")?;
        if state.project_id != project_id {
            return Err("PROJECT_ACCESS_ERROR");
        }
        let batch_job_ids = state
            .jobs
            .iter()
            .filter(|(_, job)| job.snapshot.batch_id.as_deref() == Some(batch_id))
            .map(|(job_id, _)| job_id.clone())
            .collect::<Vec<_>>();
        if batch_job_ids.is_empty() {
            return Err("BATCH_NOT_FOUND");
        }
        let prior = batch_job_ids
            .iter()
            .filter_map(|job_id| {
                state
                    .jobs
                    .get(job_id)
                    .map(|job| (job_id.clone(), job.snapshot.clone()))
            })
            .collect::<Vec<_>>();
        let mut changed = false;
        for job_id in &batch_job_ids {
            if let Some(job) = state.jobs.get_mut(job_id)
                && matches!(job.snapshot.status.as_str(), "queued" | "rendering")
            {
                job.snapshot.status = "cancelled".to_owned();
                job.snapshot.progress_percent = job.progress.load(Ordering::Acquire).min(100);
                job.snapshot.updated_at_unix_ms = qicut_unix_time_ms();
                changed = true;
            }
        }
        if !changed {
            return Err("BATCH_NOT_CANCELLABLE");
        }
        if self.persist_locked(&state).is_err() {
            for (job_id, snapshot) in prior {
                if let Some(job) = state.jobs.get_mut(&job_id) {
                    job.snapshot = snapshot;
                }
            }
            return Err("JOB_JOURNAL_ERROR");
        }
        let mut snapshots = Vec::new();
        for job_id in batch_job_ids {
            if let Some(job) = state.jobs.get_mut(&job_id) {
                if job.snapshot.status == "cancelled"
                    && let Some(task) = job.task.take()
                {
                    task.abort();
                }
                snapshots.push(qicut_render_job_snapshot(job));
            }
        }
        snapshots.sort_by_key(|job| job.created_at_unix_ms);
        Ok(snapshots)
    }

    pub(super) fn persist(&self) -> Result<(), String> {
        let state = self
            .state
            .lock()
            .map_err(|_| "render job manager lock is poisoned".to_owned())?;
        self.persist_locked(&state)
    }

    fn persist_locked(&self, state: &QiCutRenderJobState) -> Result<(), String> {
        let mut jobs = Vec::with_capacity(state.jobs.len());
        let mut project_snapshots = HashMap::new();
        for job in state.jobs.values() {
            let recovery = job.recovery.as_ref().map(|recovery| {
                project_snapshots
                    .entry(recovery.project.revision)
                    .or_insert_with(|| recovery.project.as_ref().clone());
                QiCutRenderJobRecoverySettings {
                    project_revision: recovery.project.revision,
                    sequence_id: recovery.sequence_id.clone(),
                    output_relative_path: recovery.output_relative_path.clone(),
                    render: recovery.render,
                    overwrite: recovery.overwrite,
                }
            });
            jobs.push(QiCutStoredRenderJob {
                snapshot: qicut_render_job_snapshot(job),
                recovery,
            });
        }
        jobs.sort_by_key(|job| job.snapshot.created_at_unix_ms);
        let journal = QiCutRenderJobJournal {
            schema_version: QICUT_RENDER_JOB_SCHEMA_VERSION,
            project_id: state.project_id.clone(),
            export_presets: state.export_presets.clone(),
            project_snapshots,
            jobs,
        };
        let parent = state
            .journal_path
            .parent()
            .ok_or_else(|| "render job journal has no project directory".to_owned())?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)
            .map_err(|error| format!("could not create render job journal temp file: {error}"))?;
        serde_json::to_writer_pretty(temporary.as_file_mut(), &journal)
            .map_err(|error| format!("could not serialize render job journal: {error}"))?;
        temporary
            .as_file_mut()
            .write_all(b"\n")
            .map_err(|error| format!("could not write render job journal: {error}"))?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| format!("could not flush render job journal: {error}"))?;
        temporary
            .persist(&state.journal_path)
            .map_err(|error| format!("could not commit render job journal: {}", error.error))?;
        Ok(())
    }
}

fn qicut_render_preset_is_valid(preset: &QiCutRenderPreset) -> bool {
    let id_is_valid = !preset.preset_id.is_empty()
        && preset.preset_id.len() <= 64
        && preset.preset_id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte)
        });
    let name_is_valid = !preset.name.trim().is_empty()
        && preset.name.chars().count() <= 80
        && !preset.name.chars().any(char::is_control);
    let render = preset.render;
    let scale_is_valid = render
        .scale
        .is_none_or(|scale| scale.is_finite() && (0.1..=8.0).contains(&scale));
    let range_is_valid = match (render.from_us, render.to_us) {
        (None, None) => true,
        (Some(from_us), Some(to_us)) => from_us < to_us,
        _ => false,
    };
    id_is_valid
        && name_is_valid
        && scale_is_valid
        && range_is_valid
        && render
            .samples
            .is_none_or(|samples| (1..=64).contains(&samples))
        && render
            .shutter
            .is_none_or(|shutter| shutter.is_finite() && (0.0..=1.0).contains(&shutter))
        && render
            .loudness_lufs
            .is_none_or(|loudness| loudness.is_finite() && (-70.0..=-5.0).contains(&loudness))
        && !(render.quality.is_some() && render.bitrate.is_some())
        && render
            .bitrate
            .is_none_or(|bitrate| (100_000..=200_000_000).contains(&bitrate))
        && render.maxrate.is_none_or(|maxrate| {
            render
                .bitrate
                .is_some_and(|bitrate| maxrate >= bitrate && maxrate <= bitrate.saturating_mul(2))
        })
        && !(render.alpha
            && (render.quality.is_some() || render.bitrate.is_some() || render.maxrate.is_some()))
        && !(render.include_audio == Some(false) && render.loudness_lufs.is_some())
}

fn qicut_render_job_snapshot(job: &QiCutRenderJob) -> QiCutRenderJobSnapshot {
    let mut snapshot = job.snapshot.clone();
    snapshot.progress_percent = job.progress.load(Ordering::Acquire).min(100);
    snapshot
}

fn qicut_materialize_recovery(
    settings: Option<QiCutRenderJobRecoverySettings>,
    snapshot: &QiCutRenderJobSnapshot,
    project_id: &str,
    project_snapshots: &HashMap<u64, Arc<QiCutProject>>,
) -> Result<Option<QiCutRenderJobRecovery>, String> {
    let Some(settings) = settings else {
        return Ok(None);
    };
    if settings.project_revision != snapshot.project_revision
        || settings.sequence_id != snapshot.sequence_id
        || settings.output_relative_path != snapshot.output_relative_path
    {
        return Err("render job recovery metadata does not match its snapshot".to_owned());
    }
    let project = project_snapshots
        .get(&settings.project_revision)
        .ok_or_else(|| "pinned render project snapshot is missing".to_owned())?;
    if project.project_id != project_id
        || project.revision != settings.project_revision
        || !project
            .sequences
            .iter()
            .any(|sequence| sequence.id == settings.sequence_id)
    {
        return Err("pinned render project snapshot is invalid".to_owned());
    }
    Ok(Some(QiCutRenderJobRecovery {
        project: project.clone(),
        sequence_id: settings.sequence_id,
        output_relative_path: settings.output_relative_path,
        render: settings.render,
        overwrite: settings.overwrite,
    }))
}

fn qicut_unix_time_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn qicut_validate_state_file(path: &std::path::Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(format!(
            "QiCut render job state must be a regular file: {}",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "could not inspect QiCut render job state {}: {error}",
            path.display()
        )),
    }
}

fn qicut_cleanup_evicted_render_checkpoint(checkpoint_root: &Path, job_id: &str) {
    if !job_id.starts_with("render_")
        || !job_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return;
    }
    let Ok(root_metadata) = fs::symlink_metadata(checkpoint_root) else {
        return;
    };
    if !root_metadata.is_dir() || qicut_job_path_is_link_or_reparse(&root_metadata) {
        return;
    }
    let Ok(canonical_root) = fs::canonicalize(checkpoint_root) else {
        return;
    };
    let checkpoint_directory = checkpoint_root.join(job_id);
    let Ok(directory_metadata) = fs::symlink_metadata(&checkpoint_directory) else {
        return;
    };
    if !directory_metadata.is_dir() || qicut_job_path_is_link_or_reparse(&directory_metadata) {
        return;
    }
    let Ok(canonical_directory) = fs::canonicalize(&checkpoint_directory) else {
        return;
    };
    if canonical_directory.parent() != Some(canonical_root.as_path()) {
        return;
    }
    let Ok(entries) = fs::read_dir(&canonical_directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_manifest = name == "QiCut-Render-Checkpoint.json";
        let is_chunk = name
            .strip_prefix("QiCut-Render-Chunk-")
            .and_then(|value| value.rsplit_once('.'))
            .is_some_and(|(digits, extension)| {
                !digits.is_empty()
                    && digits.len() <= 8
                    && digits.bytes().all(|byte| byte.is_ascii_digit())
                    && matches!(extension, "mp4" | "mov")
            });
        let is_temporary = name.starts_with("QiCut-Render-Checkpoint-") && name.ends_with(".tmp")
            || (name.starts_with("QiCut-render-")
                && matches!(
                    Path::new(name.as_ref())
                        .extension()
                        .and_then(|value| value.to_str()),
                    Some("mp4" | "mov")
                ))
            || (name.starts_with("QiCut-Render-Concat-") && name.ends_with(".ffconcat"));
        if is_manifest || is_chunk || is_temporary {
            let path = entry.path();
            if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_dir()) {
                let _ = fs::remove_file(path);
            }
        }
    }
    let _ = fs::remove_dir(canonical_directory);
}

fn qicut_job_path_is_link_or_reparse(metadata: &std::fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

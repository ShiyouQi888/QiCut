//! Native desktop worker for bounded clip white-balance and exposure analysis.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::{
    QiCutAssetKind, QiCutClipSource, QiCutProject, QiCutSequence, QiCutTrack, QiCutTrackKind,
};
use qicut_render::QiCutRenderEngine;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

use crate::qicut_window::QICUT_WM_REFRESH;

use super::qicut_editor;

const QICUT_DESKTOP_COLOR_BALANCE_EDGE: u32 = 640;
static QICUT_COLOR_BALANCE_RUNNING: AtomicBool = AtomicBool::new(false);

struct QiCutColorBalanceJob {
    hwnd: usize,
    manifest_path: PathBuf,
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    clip_id: String,
}

pub(super) fn qicut_color_balance_running() -> bool {
    QICUT_COLOR_BALANCE_RUNNING.load(Ordering::Acquire)
}

pub(super) fn qicut_color_balance_available(state: &qicut_editor::QiCutDesktopState) -> bool {
    if state.busy || state.selected_clip_ids.len() > 1 || qicut_color_balance_running() {
        return false;
    }
    let (Some(project), Some(sequence_id)) = (
        state.project.as_ref(),
        state.selected_sequence_id.as_deref(),
    ) else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        return false;
    };
    let Some(clip_id) = state
        .selected_clip_id
        .as_deref()
        .or_else(|| state.selected_clip_ids.last().map(String::as_str))
    else {
        return false;
    };
    qicut_find_color_balance_clip(sequence, clip_id).is_some_and(|(track, clip)| {
        !track.locked
            && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
            && qicut_color_balance_clip_has_picture(project, clip)
    })
}

pub(super) fn qicut_request_color_balance(hwnd: HWND) {
    if QICUT_COLOR_BALANCE_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        qicut_set_color_balance_status(None, "A color balance is already running".to_owned());
        return;
    }
    let job = match qicut_prepare_color_balance_job(hwnd) {
        Ok(job) => job,
        Err(error) => {
            QICUT_COLOR_BALANCE_RUNNING.store(false, Ordering::Release);
            qicut_set_color_balance_status(None, error);
            return;
        }
    };
    qicut_set_color_balance_status(
        Some(&job.manifest_path),
        format!("Analyzing color balance for {}…", job.clip_id),
    );
    let hwnd_token = hwnd as usize;
    if let Err(error) = thread::Builder::new()
        .name("qicut-color-balance".to_owned())
        .spawn(move || qicut_run_color_balance(job))
    {
        QICUT_COLOR_BALANCE_RUNNING.store(false, Ordering::Release);
        qicut_set_color_balance_status(None, format!("Could not start color balance: {error}"));
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
    }
}

fn qicut_prepare_color_balance_job(hwnd: HWND) -> Result<QiCutColorBalanceJob, String> {
    let mut state = qicut_editor::qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let clip_id = state
        .selected_clip_id
        .clone()
        .or_else(|| state.selected_clip_ids.last().cloned())
        .ok_or_else(|| "Select one video clip before balancing color".to_owned())?;
    let project = state
        .project
        .clone()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let store = state
        .store
        .clone()
        .ok_or_else(|| "Project editing is unavailable".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "The open project has no manifest path".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (track, clip) = qicut_find_color_balance_clip(sequence, &clip_id)
        .ok_or_else(|| "The selected clip is not in the current sequence".to_owned())?;
    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
        || !qicut_color_balance_clip_has_picture(&project, clip)
    {
        return Err(
            "Color balance requires a registered visual clip on a video or overlay track"
                .to_owned(),
        );
    }
    if track.locked {
        return Err("The selected clip's track is locked".to_owned());
    }
    state.status = "Preparing color balance…".to_owned();
    Ok(QiCutColorBalanceJob {
        hwnd: hwnd as usize,
        manifest_path,
        store,
        project,
        sequence_id,
        clip_id,
    })
}

fn qicut_find_color_balance_clip<'a>(
    sequence: &'a QiCutSequence,
    clip_id: &str,
) -> Option<(&'a QiCutTrack, &'a qicut_project::QiCutClip)> {
    sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .map(|clip| (track, clip))
    })
}

fn qicut_color_balance_clip_has_picture(
    project: &QiCutProject,
    clip: &qicut_project::QiCutClip,
) -> bool {
    match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .is_some_and(|asset| asset.kind != QiCutAssetKind::Audio),
        QiCutClipSource::Composition { .. } => true,
    }
}

fn qicut_run_color_balance(job: QiCutColorBalanceJob) {
    if let Err(error) = qicut_analyze_and_apply_color_balance(&job) {
        qicut_set_color_balance_status(
            Some(&job.manifest_path),
            format!("Color balance failed: {error}"),
        );
    }
    QICUT_COLOR_BALANCE_RUNNING.store(false, Ordering::Release);
    unsafe { PostMessageW(job.hwnd as HWND, QICUT_WM_REFRESH, 0, 0) };
}

fn qicut_analyze_and_apply_color_balance(job: &QiCutColorBalanceJob) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the render runtime: {error}"))?;
    let engine = QiCutRenderEngine::from_environment();
    let analysis = runtime
        .block_on(engine.balance_clip_color(
            &job.store,
            &job.project,
            &job.sequence_id,
            &job.clip_id,
            Some(QICUT_DESKTOP_COLOR_BALANCE_EDGE),
        ))
        .map_err(|error| error.to_string())?;
    let command = QiCutEditCommand::SetClipColorAdjust {
        clip_id: job.clip_id.clone(),
        color_adjust: analysis.color_adjust,
    };
    qicut_editor::qicut_apply_command_for_project_at_revision(
        &job.manifest_path,
        command,
        format!(
            "Balanced {} ({} IRE median, white balance {})",
            job.clip_id,
            analysis.median_ire.round(),
            if analysis.white_balance_applied {
                "estimated"
            } else {
                "unchanged: no reliable neutrals"
            }
        ),
        job.project.revision,
        "desktop_color_balance",
    )
}

fn qicut_set_color_balance_status(manifest_path: Option<&PathBuf>, message: String) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if manifest_path.is_none_or(|path| state.manifest_path.as_ref() == Some(path)) {
        state.status = message;
    }
}

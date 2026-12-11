//! Native desktop point white-balance picker shared with the QiCut MCP render engine.

use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::{QiCutAssetKind, QiCutClipSource, QiCutProject, QiCutTrackKind};
use qicut_render::{QiCutRenderEngine, QiCutWhiteBalancePointRequest};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

use crate::qicut_window::QICUT_WM_REFRESH;

use super::qicut_editor::{self, QiCutDesktopState};

const QICUT_DESKTOP_WHITE_BALANCE_EDGE: u32 = 640;
static QICUT_WHITE_BALANCE_PICK_PENDING: OnceLock<Mutex<Option<QiCutWhiteBalancePointContext>>> =
    OnceLock::new();
static QICUT_WHITE_BALANCE_PICK_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
struct QiCutWhiteBalancePointContext {
    hwnd: usize,
    manifest_path: PathBuf,
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    clip_id: String,
    time_us: u64,
}

pub(super) fn qicut_white_balance_picker_active() -> bool {
    QICUT_WHITE_BALANCE_PICK_PENDING
        .get_or_init(|| Mutex::new(None))
        .lock()
        .is_ok_and(|pending| pending.is_some())
}

pub(super) fn qicut_white_balance_picker_running() -> bool {
    QICUT_WHITE_BALANCE_PICK_RUNNING.load(Ordering::Acquire)
}

pub(super) fn qicut_white_balance_picker_available(state: &QiCutDesktopState) -> bool {
    if state.busy
        || qicut_editor::qicut_playback_active_for_state(state)
        || qicut_white_balance_picker_running()
    {
        return false;
    }
    let Some(preview) = state.preview.as_ref() else {
        return false;
    };
    if preview.rendered_at_us != Some(state.playhead_us) {
        return false;
    }
    let (Some(project), Some(sequence_id), Some(clip_id)) = (
        state.project.as_ref(),
        state.selected_sequence_id.as_ref(),
        state.selected_clip_id.as_ref(),
    ) else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| &sequence.id == sequence_id)
    else {
        return false;
    };
    let Some((track, clip)) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| &clip.id == clip_id)
            .map(|clip| (track, clip))
    }) else {
        return false;
    };
    if track.locked
        || !track.enabled
        || !clip.enabled
        || !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
    {
        return false;
    }
    let has_picture = match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .is_some_and(|asset| asset.kind != QiCutAssetKind::Audio),
        QiCutClipSource::Composition { .. } => true,
    };
    let duration_us = clip.timeline_duration_us();
    let in_clip = duration_us
        .and_then(|duration| {
            clip.start_us
                .checked_add(duration)
                .map(|end| (duration, end))
        })
        .is_some_and(|(duration, end)| {
            duration > 0 && (clip.start_us..end).contains(&state.playhead_us)
        });
    has_picture && in_clip
}

pub(super) fn qicut_toggle_white_balance_picker(hwnd: HWND) {
    if qicut_cancel_white_balance_picker() {
        qicut_set_white_balance_status(None, "White-balance point picking cancelled".to_owned());
        return;
    }
    if qicut_white_balance_picker_running() {
        qicut_set_white_balance_status(
            None,
            "White-balance analysis is already running".to_owned(),
        );
        return;
    }

    let context = {
        let Some(mut state) = qicut_editor::qicut_lock_state() else {
            qicut_set_white_balance_status(None, "QiCut editor state is unavailable".to_owned());
            return;
        };
        match qicut_white_balance_context(hwnd, &state) {
            Ok(context) => {
                state.status =
                    "Click a visible neutral point on the selected clip in Preview; Esc cancels"
                        .to_owned();
                context
            }
            Err(error) => {
                state.status = error;
                return;
            }
        }
    };
    let manifest_path = context.manifest_path.clone();
    let pending = QICUT_WHITE_BALANCE_PICK_PENDING.get_or_init(|| Mutex::new(None));
    match pending.lock() {
        Ok(mut pending) if pending.is_none() => *pending = Some(context),
        Ok(_) => {
            qicut_set_white_balance_status(
                Some(&manifest_path),
                "Another white-balance point is already waiting".to_owned(),
            );
            return;
        }
        Err(_) => {
            qicut_set_white_balance_status(
                Some(&manifest_path),
                "White-balance picker state is unavailable".to_owned(),
            );
            return;
        }
    }
    unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
}

pub(super) fn qicut_cancel_white_balance_picker() -> bool {
    let Some(pending) = QICUT_WHITE_BALANCE_PICK_PENDING.get() else {
        return false;
    };
    let Ok(mut pending) = pending.lock() else {
        return false;
    };
    pending.take().is_some()
}

pub(super) fn qicut_handle_preview_point_click(hwnd: HWND, x: i32, y: i32) -> bool {
    let Some(context) = QICUT_WHITE_BALANCE_PICK_PENDING
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|pending| pending.clone())
    else {
        return false;
    };
    let Some((left, top, right, bottom)) = (unsafe { super::qicut_review_image_rect(hwnd) }) else {
        return false;
    };
    if x < left || x >= right || y < top || y >= bottom {
        return false;
    }

    let current = qicut_editor::qicut_lock_state().is_some_and(|state| {
        state.manifest_path.as_ref() == Some(&context.manifest_path)
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision == context.project.revision)
            && state.selected_sequence_id.as_deref() == Some(context.sequence_id.as_str())
            && state.selected_clip_id.as_deref() == Some(context.clip_id.as_str())
            && state.playhead_us == context.time_us
            && state
                .preview
                .as_ref()
                .is_some_and(|preview| preview.rendered_at_us == Some(context.time_us))
            && !state.busy
            && !qicut_editor::qicut_playback_active_for_state(&state)
    });
    if !current {
        qicut_cancel_white_balance_picker();
        qicut_set_white_balance_status(
            Some(&context.manifest_path),
            "White-balance point picking cancelled because the project or frame changed".to_owned(),
        );
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }

    let x_percent =
        (f64::from(x - left) / f64::from((right - left - 1).max(1)) * 100.0).clamp(0.0, 100.0);
    let y_percent =
        (f64::from(y - top) / f64::from((bottom - top - 1).max(1)) * 100.0).clamp(0.0, 100.0);
    if QICUT_WHITE_BALANCE_PICK_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        qicut_cancel_white_balance_picker();
        qicut_set_white_balance_status(
            Some(&context.manifest_path),
            "White-balance analysis is already running".to_owned(),
        );
        return true;
    }
    let job = QICUT_WHITE_BALANCE_PICK_PENDING
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut pending| pending.take());
    let Some(context) = job else {
        QICUT_WHITE_BALANCE_PICK_RUNNING.store(false, Ordering::Release);
        return true;
    };
    qicut_set_white_balance_status(
        Some(&context.manifest_path),
        "Sampling the selected clip's white-balance point…".to_owned(),
    );
    let hwnd_token = context.hwnd;
    let worker_error_manifest_path = context.manifest_path.clone();
    let spawn_error_manifest_path = context.manifest_path.clone();
    if let Err(error) = thread::Builder::new()
        .name("qicut-white-balance-point".to_owned())
        .spawn(move || {
            if let Err(error) = qicut_run_white_balance_point(context, x_percent, y_percent) {
                qicut_set_white_balance_status(
                    Some(&worker_error_manifest_path),
                    format!("White-balance point failed: {error}"),
                );
            }
            QICUT_WHITE_BALANCE_PICK_RUNNING.store(false, Ordering::Release);
            unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        })
    {
        QICUT_WHITE_BALANCE_PICK_RUNNING.store(false, Ordering::Release);
        qicut_set_white_balance_status(
            Some(&spawn_error_manifest_path),
            format!("Could not start white-balance analysis: {error}"),
        );
    }
    unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
    true
}

fn qicut_white_balance_context(
    hwnd: HWND,
    state: &QiCutDesktopState,
) -> Result<QiCutWhiteBalancePointContext, String> {
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if qicut_editor::qicut_playback_active_for_state(state) {
        return Err("Pause playback before picking a white-balance point".to_owned());
    }
    let preview = state
        .preview
        .as_ref()
        .ok_or_else(|| "Render the current playhead frame before picking a point".to_owned())?;
    let time_us = preview
        .rendered_at_us
        .ok_or_else(|| "The current preview has no timeline frame timestamp".to_owned())?;
    if time_us != state.playhead_us {
        return Err("Render the current playhead frame before picking a point".to_owned());
    }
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
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select one video clip before picking white balance".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (track, clip) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .map(|clip| (track, clip))
        })
        .ok_or_else(|| "The selected clip is not in this sequence".to_owned())?;
    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
        return Err("White balance requires a video or overlay track".to_owned());
    }
    if track.locked {
        return Err("The selected clip's track is locked".to_owned());
    }
    if !track.enabled || !clip.enabled {
        return Err(
            "Enable the selected clip and its track before picking white balance".to_owned(),
        );
    }
    let has_picture = match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .is_some_and(|asset| asset.kind != QiCutAssetKind::Audio),
        QiCutClipSource::Composition { .. } => true,
    };
    if !has_picture {
        return Err("White balance requires a registered visual source".to_owned());
    }
    let duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "The selected clip has invalid timing".to_owned())?;
    let end_us = clip
        .start_us
        .checked_add(duration_us)
        .ok_or_else(|| "The selected clip end exceeds the supported time range".to_owned())?;
    if duration_us == 0 || !(clip.start_us..end_us).contains(&time_us) {
        return Err("Render a frame while the selected clip is under the playhead".to_owned());
    }
    Ok(QiCutWhiteBalancePointContext {
        hwnd: hwnd as usize,
        manifest_path,
        store,
        project,
        sequence_id,
        clip_id,
        time_us,
    })
}

fn qicut_run_white_balance_point(
    context: QiCutWhiteBalancePointContext,
    x_percent: f64,
    y_percent: f64,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the render runtime: {error}"))?;
    let engine = QiCutRenderEngine::from_environment();
    let analysis = runtime
        .block_on(
            engine.pick_clip_white_balance(QiCutWhiteBalancePointRequest {
                store: &context.store,
                project: &context.project,
                sequence_id: &context.sequence_id,
                clip_id: &context.clip_id,
                time_us: Some(context.time_us),
                x_percent,
                y_percent,
                max_edge: Some(QICUT_DESKTOP_WHITE_BALANCE_EDGE),
            }),
        )
        .map_err(|error| error.to_string())?;
    let status = format!(
        "White balance picked at {:.1}% / {:.1}% · ΔT {:.1}, ΔTint {:.1}",
        x_percent, y_percent, analysis.temperature_delta, analysis.tint_delta
    );
    qicut_editor::qicut_apply_command_for_project_at_revision(
        &context.manifest_path,
        QiCutEditCommand::SetClipColorAdjust {
            clip_id: context.clip_id,
            color_adjust: analysis.color_adjust,
        },
        status,
        context.project.revision,
        "desktop_color_white_balance_point",
    )
}

fn qicut_set_white_balance_status(manifest_path: Option<&PathBuf>, message: String) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if manifest_path.is_none_or(|path| state.manifest_path.as_ref() == Some(path)) {
        state.status = message;
    }
}

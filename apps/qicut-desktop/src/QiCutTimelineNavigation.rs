use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;

use super::{qicut_editor, qicut_timeline};

const QICUT_CUT_SEEK_TOLERANCE_US: u64 = 1_000;
const QICUT_SHUTTLE_PREVIEW_INTERVAL: Duration = Duration::from_millis(120);
const QICUT_SHUTTLE_MAX_TICK: Duration = Duration::from_millis(250);

#[derive(Default)]
struct QiCutTimelineShuttle {
    rate: i8,
    project_id: String,
    revision: u64,
    sequence_id: String,
    last_tick: Option<Instant>,
    last_preview: Option<Instant>,
}

fn qicut_shuttle_lock() -> MutexGuard<'static, QiCutTimelineShuttle> {
    static QICUT_SHUTTLE: OnceLock<Mutex<QiCutTimelineShuttle>> = OnceLock::new();
    QICUT_SHUTTLE
        .get_or_init(|| Mutex::new(QiCutTimelineShuttle::default()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn qicut_shuttle_active() -> bool {
    qicut_shuttle_lock().rate != 0
}

pub(super) fn qicut_shuttle_rate() -> Option<i8> {
    let rate = qicut_shuttle_lock().rate;
    (rate != 0).then_some(rate)
}

pub(super) fn qicut_shuttle_label() -> Option<&'static str> {
    match qicut_shuttle_lock().rate {
        -4 => Some("REV 4× · MUTED"),
        -2 => Some("REV 2× · MUTED"),
        -1 => Some("REV 1× · MUTED"),
        2 => Some("2×"),
        4 => Some("4×"),
        _ => None,
    }
}

pub(super) fn qicut_cancel_shuttle() -> bool {
    let mut shuttle = qicut_shuttle_lock();
    let was_active = shuttle.rate != 0;
    *shuttle = QiCutTimelineShuttle::default();
    was_active
}

fn qicut_set_shuttle(rate: i8, project_id: String, revision: u64, sequence_id: String) {
    *qicut_shuttle_lock() = QiCutTimelineShuttle {
        rate,
        project_id,
        revision,
        sequence_id,
        last_tick: Some(Instant::now()),
        last_preview: None,
    };
}

fn qicut_set_shuttle_preview_error(error: String) {
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.status = format!("Shuttle preview failed: {error}");
    }
}

fn qicut_shuttle_context() -> Result<(String, u64, String), String> {
    let state = qicut_editor::qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy && !(qicut_shuttle_active() && state.status == "Rendering shuttle preview frame…")
    {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Open a project before starting playback".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .as_ref()
        .ok_or_else(|| "Select a sequence before starting playback".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| &sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    if qicut_timeline::qicut_sequence_duration_us(sequence) == 0 {
        return Err("Add a clip or caption before starting playback".to_owned());
    }
    Ok((
        project.project_id.clone(),
        project.revision,
        sequence.id.clone(),
    ))
}

/// Set a transient shuttle rate. Zero stops playback; nonzero rates are frame-aligned.
pub(super) fn qicut_set_shuttle_rate(rate: i8) -> Result<(), String> {
    if !matches!(rate, -4 | -2 | -1 | 0 | 1 | 2 | 4) {
        return Err("Shuttle rate must be one of −4, −2, −1, 0, 1, 2, or 4".to_owned());
    }
    if rate == 0 {
        let was_active = qicut_cancel_shuttle();
        let was_playing = qicut_editor::qicut_native_playback_active();
        qicut_editor::qicut_stop_playback();
        if (was_active || was_playing)
            && let Some(mut state) = qicut_editor::qicut_lock_state()
        {
            state.status = "Playback stopped".to_owned();
        }
        return Ok(());
    }

    let (project_id, revision, sequence_id) = qicut_shuttle_context()?;
    qicut_editor::qicut_clear_timeline_skim_preview();
    qicut_editor::qicut_clear_color_style_hover_preview();
    if rate > 0 {
        let resume_from_current_playhead =
            qicut_shuttle_active() || qicut_editor::qicut_native_playback_active();
        if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
            return Err(
                "Wait for the shuttle preview frame to finish before starting audio playback"
                    .to_owned(),
            );
        }
        if qicut_shuttle_rate() == Some(rate) && qicut_editor::qicut_native_playback_active() {
            return Ok(());
        }
        qicut_cancel_shuttle();
        qicut_editor::qicut_stop_playback();
        if !qicut_editor::qicut_start_playback_at_rate(rate as u8, !resume_from_current_playhead)? {
            return Err("Native A/V shuttle playback did not start".to_owned());
        }
        qicut_set_shuttle(rate, project_id, revision, sequence_id);
        if let Some(mut state) = qicut_editor::qicut_lock_state() {
            state.status = if rate == 1 {
                "Playing at 1× with native audio".to_owned()
            } else {
                format!("Playing at {rate}× · pitch preserved")
            };
        }
        return Ok(());
    }

    qicut_cancel_shuttle();
    qicut_editor::qicut_stop_playback();
    qicut_set_shuttle(rate, project_id, revision, sequence_id);
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.status = if rate < 0 {
            format!(
                "Shuttle −{}× · picture only · audio muted",
                rate.unsigned_abs()
            )
        } else {
            format!("Shuttle {rate}× · picture only · audio muted")
        };
    }
    Ok(())
}

/// Handle the standard J/K/L playback shuttle keys. `None` means the key is unrelated.
pub(super) fn qicut_shuttle_key(key: u8) -> Option<Result<(), String>> {
    if !matches!(key, b'J' | b'K' | b'L') {
        return None;
    }
    if key == b'K' {
        if !qicut_shuttle_active() && !qicut_editor::qicut_native_playback_active() {
            return None;
        }
        return Some(qicut_set_shuttle_rate(0));
    }

    let (project_id, revision, sequence_id) = match qicut_shuttle_context() {
        Ok(context) => context,
        Err(error) => return Some(Err(error)),
    };
    let prior_rate = {
        let shuttle = qicut_shuttle_lock();
        if shuttle.rate != 0
            && shuttle.project_id == project_id
            && shuttle.revision == revision
            && shuttle.sequence_id == sequence_id
        {
            shuttle.rate
        } else {
            0
        }
    };
    let current_rate = if prior_rate != 0 {
        prior_rate
    } else if qicut_editor::qicut_native_playback_active() {
        1
    } else {
        0
    };
    let next_rate = if key == b'J' {
        if current_rate < 0 {
            current_rate.saturating_mul(2).max(-4)
        } else {
            -1
        }
    } else if current_rate > 0 {
        current_rate.saturating_mul(2).min(4)
    } else {
        1
    };
    Some(qicut_set_shuttle_rate(next_rate))
}

/// Advance picture-only reverse or fast shuttle playback on the native UI timer.
pub(super) fn qicut_shuttle_tick(hwnd: HWND) -> bool {
    let now = Instant::now();
    let (rate, project_id, revision, sequence_id, elapsed) = {
        let mut shuttle = qicut_shuttle_lock();
        if shuttle.rate == 0 {
            return false;
        }
        let Some(last_tick) = shuttle.last_tick.replace(now) else {
            return false;
        };
        (
            shuttle.rate,
            shuttle.project_id.clone(),
            shuttle.revision,
            shuttle.sequence_id.clone(),
            now.saturating_duration_since(last_tick)
                .min(QICUT_SHUTTLE_MAX_TICK),
        )
    };

    let state_snapshot = qicut_editor::qicut_lock_state().and_then(|state| {
        let project = state.project.as_ref()?;
        let selected_sequence_id = state.selected_sequence_id.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| &sequence.id == selected_sequence_id)?;
        Some((
            state.busy,
            project.project_id.clone(),
            project.revision,
            sequence.id.clone(),
            sequence.frame_rate,
            qicut_timeline::qicut_sequence_duration_us(sequence),
            state.playhead_us,
        ))
    });
    let Some((
        busy,
        current_project_id,
        current_revision,
        current_sequence_id,
        frame_rate,
        duration_us,
        playhead_us,
    )) = state_snapshot
    else {
        qicut_editor::qicut_stop_playback();
        qicut_cancel_shuttle();
        return true;
    };
    if current_project_id != project_id
        || current_revision != revision
        || current_sequence_id != sequence_id
        || duration_us == 0
    {
        qicut_editor::qicut_stop_playback();
        qicut_cancel_shuttle();
        return true;
    }
    if rate > 0 {
        let native_playing = qicut_editor::qicut_native_playback_active();
        if !native_playing {
            qicut_cancel_shuttle();
            return true;
        }
        return false;
    }
    if qicut_editor::qicut_native_playback_active() {
        qicut_cancel_shuttle();
        return true;
    }

    let scaled_delta = i128::from(elapsed.as_micros() as u64) * i128::from(rate);
    let raw_target =
        (i128::from(playhead_us) + scaled_delta).clamp(0, i128::from(duration_us)) as u64;
    let reached_start = rate < 0 && raw_target == 0;
    let reached_end = rate > 0 && raw_target == duration_us;
    let target_us = if reached_end {
        qicut_project::qicut_step_frame_time_us(frame_rate, duration_us, duration_us, -1)
            .unwrap_or(duration_us)
    } else {
        qicut_editor::qicut_snap_timeline_time_us(raw_target, frame_rate, duration_us)
    };
    let mut changed = false;
    let render_due = {
        let Some(mut state) = qicut_editor::qicut_lock_state() else {
            qicut_cancel_shuttle();
            return true;
        };
        if state.playhead_us != target_us {
            state.playhead_us = target_us;
            changed = true;
        }
        if reached_start || reached_end {
            state.status = if reached_start {
                "Shuttle stopped at sequence start".to_owned()
            } else {
                "Shuttle stopped at sequence end".to_owned()
            };
            changed = true;
        }
        !busy && !state.busy
    };
    let finished = reached_start || reached_end;
    if finished {
        qicut_cancel_shuttle();
        if render_due && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
            qicut_set_shuttle_preview_error(error);
        }
        return changed;
    }

    let preview_due = {
        let mut shuttle = qicut_shuttle_lock();
        let due = render_due
            && shuttle.rate != 0
            && shuttle.last_preview.is_none_or(|last| {
                now.saturating_duration_since(last) >= QICUT_SHUTTLE_PREVIEW_INTERVAL
            });
        if due {
            shuttle.last_preview = Some(now);
        }
        due
    };
    if preview_due && let Err(error) = qicut_editor::qicut_spawn_shuttle_preview(hwnd) {
        qicut_set_shuttle_preview_error(error);
        qicut_cancel_shuttle();
        changed = true;
    }
    changed
}

pub(super) fn qicut_step_frames(hwnd: HWND, direction: i8, count: u8) -> Result<(), String> {
    if !matches!(direction, -1 | 1) || count == 0 {
        return Err(
            "Timeline frame navigation requires a direction and positive frame count".to_owned(),
        );
    }
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let current_us = qicut_editor::qicut_lock_state().map_or(0, |state| state.playhead_us);
    let mut target_us = current_us;
    for _ in 0..count {
        let stepped_us = qicut_project::qicut_step_frame_time_us(
            sequence.frame_rate,
            duration_us,
            target_us,
            direction,
        )?;
        if stepped_us == target_us {
            break;
        }
        target_us = stepped_us;
    }
    qicut_seek_preview(hwnd, current_us, target_us)
}

pub(super) fn qicut_seek_sequence_edge(hwnd: HWND, end: bool) -> Result<(), String> {
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let current_us = qicut_editor::qicut_lock_state().map_or(0, |state| state.playhead_us);
    let target_us = if end && duration_us > 0 {
        qicut_project::qicut_step_frame_time_us(sequence.frame_rate, duration_us, duration_us, -1)?
    } else {
        0
    };
    qicut_seek_preview(hwnd, current_us, target_us)
}

/// Seek to the inclusive start or exclusive end of the temporary marked timeline range.
pub(super) fn qicut_seek_marked_range_edge(hwnd: HWND, end: bool) -> Result<(), String> {
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let Some(range) = qicut_editor::qicut_marked_timeline_range() else {
        return Ok(());
    };
    let current_us = qicut_editor::qicut_lock_state().map_or(0, |state| state.playhead_us);
    qicut_seek_preview(
        hwnd,
        current_us,
        if end { range.end_us } else { range.start_us },
    )
}

pub(super) fn qicut_jump_to_cut(hwnd: HWND, direction: i8) -> Result<(), String> {
    if !matches!(direction, -1 | 1) {
        return Err("Timeline cut navigation requires a direction of -1 or 1".to_owned());
    }
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let current_us = qicut_editor::qicut_lock_state().map_or(0, |state| state.playhead_us);
    let mut cuts = sequence
        .tracks
        .iter()
        .filter(|track| track.enabled && !track.locked)
        .flat_map(|track| {
            track.clips.iter().flat_map(|clip| {
                let end_us = clip
                    .timeline_duration_us()
                    .map(|duration_us| clip.start_us.saturating_add(duration_us));
                std::iter::once(clip.start_us).chain(end_us)
            })
        })
        .collect::<Vec<_>>();
    cuts.sort_unstable();
    cuts.dedup();
    let target_us = if direction > 0 {
        cuts.into_iter()
            .find(|cut_us| *cut_us > current_us.saturating_add(QICUT_CUT_SEEK_TOLERANCE_US))
    } else {
        cuts.into_iter()
            .rev()
            .find(|cut_us| cut_us.saturating_add(QICUT_CUT_SEEK_TOLERANCE_US) < current_us)
    };
    let Some(target_us) = target_us else {
        if let Some(mut state) = qicut_editor::qicut_lock_state() {
            state.status = if direction > 0 {
                "No later edit point".to_owned()
            } else {
                "No earlier edit point".to_owned()
            };
        }
        return Ok(());
    };
    qicut_seek_preview(hwnd, current_us, target_us)
}

fn qicut_seek_preview(hwnd: HWND, current_us: u64, target_us: u64) -> Result<(), String> {
    if current_us == target_us {
        return Ok(());
    }
    qicut_editor::qicut_set_playhead(target_us);
    qicut_editor::qicut_spawn_preview(hwnd)
}

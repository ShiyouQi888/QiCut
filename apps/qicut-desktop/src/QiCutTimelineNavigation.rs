use windows_sys::Win32::Foundation::HWND;

use super::{qicut_editor, qicut_timeline};

const QICUT_CUT_SEEK_TOLERANCE_US: u64 = 1_000;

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

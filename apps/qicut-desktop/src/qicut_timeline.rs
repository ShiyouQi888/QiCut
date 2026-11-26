use qicut_project::QiCutSequence;

use super::qicut_editor::qicut_lock_state;

pub(super) fn qicut_sequence_duration_us(sequence: &QiCutSequence) -> u64 {
    sequence
        .tracks
        .iter()
        .flat_map(|track| {
            track
                .clips
                .iter()
                .filter_map(|clip| clip.start_us.checked_add(clip.timeline_duration_us()?))
                .chain(track.captions.iter().map(|cue| cue.end_us))
        })
        .max()
        .unwrap_or(0)
        .max(1)
}

pub(super) fn qicut_timeline_top(client_height: i32) -> i32 {
    (client_height - 250).max(156)
}

pub(super) fn qicut_wheel_steps(delta: i32, horizontal: bool) -> i32 {
    let Some(mut state) = qicut_lock_state() else {
        return delta / 120;
    };
    let remainder = if horizontal {
        &mut state.timeline_horizontal_wheel_remainder
    } else {
        &mut state.timeline_vertical_wheel_remainder
    };
    let accumulated_delta = remainder.saturating_add(delta);
    let steps = accumulated_delta / 120;
    *remainder = accumulated_delta % 120;
    steps
}

pub(super) fn qicut_timeline_view_range(duration_us: u64, zoom: f64, scroll_us: u64) -> (u64, u64) {
    let duration_us = duration_us.max(1);
    let zoom = zoom.clamp(1.0, 32.0);
    let visible_duration_us = ((duration_us as f64 / zoom).round() as u64)
        .max(1)
        .min(duration_us);
    let max_scroll_us = duration_us.saturating_sub(visible_duration_us);
    (scroll_us.min(max_scroll_us), visible_duration_us)
}

pub(super) fn qicut_adjust_timeline_zoom(steps: i32) {
    qicut_adjust_timeline_zoom_with_anchor(steps, None);
}

pub(super) fn qicut_adjust_timeline_zoom_at(steps: i32, anchor_fraction: f64) {
    qicut_adjust_timeline_zoom_with_anchor(steps, Some(anchor_fraction.clamp(0.0, 1.0)));
}

fn qicut_adjust_timeline_zoom_with_anchor(steps: i32, anchor_fraction: Option<f64>) {
    if steps == 0 {
        return;
    }
    if let Some(mut state) = qicut_lock_state()
        && let Some(sequence) = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
    {
        let duration_us = qicut_sequence_duration_us(sequence);
        let old_zoom = state.timeline_zoom.clamp(1.0, 32.0);
        let new_zoom = (old_zoom * 1.2_f64.powi(steps.clamp(-16, 16))).clamp(1.0, 32.0);
        if (new_zoom - old_zoom).abs() < f64::EPSILON {
            return;
        }
        let (old_start_us, old_visible_us) =
            qicut_timeline_view_range(duration_us, old_zoom, state.timeline_scroll_us);
        let (_, new_visible_us) = qicut_timeline_view_range(duration_us, new_zoom, 0);
        let old_end_us = old_start_us.saturating_add(old_visible_us);
        let (anchor_us, anchor_fraction) = if let Some(anchor_fraction) = anchor_fraction {
            let anchor_us = old_start_us
                .saturating_add((anchor_fraction * old_visible_us as f64).round() as u64);
            (anchor_us.min(old_end_us), anchor_fraction)
        } else {
            let anchor_us = state.playhead_us.clamp(old_start_us, old_end_us);
            let fraction = anchor_us.saturating_sub(old_start_us) as f64 / old_visible_us as f64;
            (anchor_us, fraction)
        };
        let new_scroll_us = (anchor_us as f64 - anchor_fraction * new_visible_us as f64)
            .round()
            .clamp(0.0, duration_us.saturating_sub(new_visible_us) as f64)
            as u64;
        state.timeline_zoom = new_zoom;
        state.timeline_scroll_us = new_scroll_us;
        state.status = format!("Timeline zoom: {new_zoom:.1}×");
    }
}

pub(super) fn qicut_pan_timeline(direction: i32) {
    if direction == 0 {
        return;
    }
    if let Some(mut state) = qicut_lock_state()
        && let Some(sequence) = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
    {
        let duration_us = qicut_sequence_duration_us(sequence);
        let (start_us, visible_us) =
            qicut_timeline_view_range(duration_us, state.timeline_zoom, state.timeline_scroll_us);
        let step_us = (visible_us / 8)
            .max(1)
            .saturating_mul(u64::from(direction.unsigned_abs()));
        let max_start_us = duration_us.saturating_sub(visible_us);
        state.timeline_scroll_us = if direction < 0 {
            start_us.saturating_sub(step_us)
        } else {
            start_us.saturating_add(step_us).min(max_start_us)
        };
        state.status = format!(
            "Timeline starts at {:.2}s",
            state.timeline_scroll_us as f64 / 1_000_000.0
        );
    }
}

pub(super) fn qicut_scroll_timeline_tracks(direction: i32) {
    if direction == 0 {
        return;
    }
    if let Some(mut state) = qicut_lock_state()
        && let Some(sequence) = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
    {
        let track_count = sequence.tracks.len();
        let max_scroll = track_count.saturating_sub(4);
        state.timeline_track_scroll = if direction < 0 {
            state
                .timeline_track_scroll
                .saturating_sub(direction.unsigned_abs() as usize)
        } else {
            state
                .timeline_track_scroll
                .saturating_add(direction as usize)
                .min(max_scroll)
        };
        state.status = format!(
            "Tracks {}–{} of {}",
            state.timeline_track_scroll + 1,
            (state.timeline_track_scroll + 4).min(track_count),
            track_count
        );
    }
}

pub(super) fn qicut_fit_timeline() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_zoom = 1.0;
        state.timeline_scroll_us = 0;
        state.status = "Timeline fitted to sequence".to_owned();
    }
}

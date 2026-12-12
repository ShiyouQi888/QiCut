use qicut_project::{
    QiCutAnimatedProperty, QiCutAssetKind, QiCutClipSource, QiCutKeyframe, QiCutSequence,
    QiCutTrackKind,
};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicI32, Ordering},
};
use windows_sys::Win32::Foundation::RECT;

use super::qicut_editor::{
    QiCutDesktopState, QiCutMediaThumbnailKey, qicut_lock_state, qicut_timeline_preview_clip_range,
    qicut_timeline_preview_clip_source_range,
};

pub(super) const QICUT_TIMELINE_KEYFRAME_MARKER_BUDGET: usize = 2048;
pub(super) const QICUT_TIMELINE_MOTION_LANE_HEIGHT_PX: i32 = 18;
const QICUT_TIMELINE_THUMBNAIL_CELL_WIDTH_PX: i32 = 96;
const QICUT_TIMELINE_THUMBNAIL_MIN_CLIP_WIDTH_PX: i32 = 36;
const QICUT_TIMELINE_THUMBNAIL_MAX_SAMPLES: usize = 8;
const QICUT_TIMELINE_THUMBNAIL_CANDIDATE_LIMIT: usize = 96;
const QICUT_TIMELINE_PANEL_HEIGHT_DEFAULT_PX: i32 = 250;
const QICUT_EMPTY_TIMELINE_VIEW_DURATION_US: u64 = 30_000_000;
static QICUT_TIMELINE_PANEL_HEIGHT_PX: AtomicI32 =
    AtomicI32::new(QICUT_TIMELINE_PANEL_HEIGHT_DEFAULT_PX);

pub(super) fn qicut_timeline_panel_height_px() -> i32 {
    QICUT_TIMELINE_PANEL_HEIGHT_PX.load(Ordering::Relaxed)
}

pub(super) fn qicut_set_timeline_panel_height_px(height_px: i32) {
    QICUT_TIMELINE_PANEL_HEIGHT_PX.store(height_px.max(150), Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct QiCutVisibleTrackRow {
    pub(super) track_index: usize,
    pub(super) y_offset: i32,
    pub(super) base_height_px: i32,
    pub(super) height_px: i32,
    pub(super) visible_height_px: i32,
}

pub(super) fn qicut_timeline_track_badges(sequence: &QiCutSequence) -> Vec<Option<String>> {
    let visual_track_count = sequence
        .tracks
        .iter()
        .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .count();
    let mut visual_track_seen = 0;
    let mut audio_track_seen = 0;
    sequence
        .tracks
        .iter()
        .map(|track| match track.kind {
            QiCutTrackKind::Video | QiCutTrackKind::Overlay => {
                visual_track_seen += 1;
                Some(format!(
                    "V{}",
                    visual_track_count
                        .saturating_sub(visual_track_seen)
                        .saturating_add(1)
                ))
            }
            QiCutTrackKind::Audio => {
                audio_track_seen += 1;
                Some(format!("A{audio_track_seen}"))
            }
            QiCutTrackKind::Captions => None,
        })
        .collect()
}

#[derive(Clone)]
pub(super) struct QiCutTimelineMotionLaneRow {
    pub(super) property: QiCutAnimatedProperty,
    pub(super) keyframes: Vec<QiCutKeyframe>,
}

pub(super) fn qicut_timeline_track_viewport_height_px() -> i32 {
    qicut_timeline_panel_height_px().saturating_sub(86).max(100)
}

pub(super) fn qicut_visible_track_rows_for_state(
    sequence: &QiCutSequence,
    first_track_index: usize,
    state: &super::qicut_editor::QiCutDesktopState,
    height_override: Option<(&str, u16)>,
) -> Vec<QiCutVisibleTrackRow> {
    let expansion = qicut_motion_lane_expansion_for_state(state, sequence);
    let height_override = height_override.or_else(|| {
        state
            .timeline_track_resize
            .as_ref()
            .map(|drag| (drag.track_id.as_str(), drag.current_height_px))
    });
    qicut_visible_track_rows_with_lane_expansion(
        sequence,
        first_track_index,
        height_override,
        expansion
            .as_ref()
            .map(|(track_id, row_count)| (track_id.as_str(), *row_count)),
    )
}

pub(super) fn qicut_visible_track_rows_with_lane_expansion(
    sequence: &QiCutSequence,
    first_track_index: usize,
    height_override: Option<(&str, u16)>,
    motion_lane_expansion: Option<(&str, usize)>,
) -> Vec<QiCutVisibleTrackRow> {
    let mut rows = Vec::new();
    let mut y_offset = 0;
    for (track_index, track) in sequence.tracks.iter().enumerate().skip(first_track_index) {
        let base_height_px = i32::from(
            height_override
                .filter(|(track_id, _)| *track_id == track.id)
                .map_or_else(
                    || track.timeline_height_px(track_index),
                    |(_, height)| height,
                ),
        );
        let lane_extra_px = motion_lane_expansion
            .filter(|(track_id, _)| *track_id == track.id)
            .map_or(0, |(_, row_count)| {
                if row_count == 0 {
                    0
                } else {
                    4 + row_count.min(128) as i32 * QICUT_TIMELINE_MOTION_LANE_HEIGHT_PX
                }
            });
        let height_px = base_height_px.saturating_add(lane_extra_px);
        let visible_height_px =
            (qicut_timeline_track_viewport_height_px() - y_offset).min(height_px);
        if visible_height_px <= 0 {
            break;
        }
        rows.push(QiCutVisibleTrackRow {
            track_index,
            y_offset,
            base_height_px,
            height_px,
            visible_height_px,
        });
        y_offset += height_px;
        if visible_height_px < height_px {
            break;
        }
    }
    rows
}

pub(super) fn qicut_motion_lane_expansion_for_state(
    state: &super::qicut_editor::QiCutDesktopState,
    sequence: &QiCutSequence,
) -> Option<(String, usize)> {
    let clip_id = state.selected_clip_id.as_deref()?;
    let (track, clip) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .map(|clip| (track, clip))
    })?;
    if track.locked || state.composition_layer_animation_target {
        return None;
    }
    let row_count = clip
        .animations
        .iter()
        .filter(|animation| {
            animation.property != QiCutAnimatedProperty::Text && !animation.keyframes.is_empty()
        })
        .count();
    (row_count > 0).then(|| (track.id.clone(), row_count))
}

pub(super) fn qicut_motion_lane_rows_for_state(
    state: &super::qicut_editor::QiCutDesktopState,
    sequence: &QiCutSequence,
    track_id: &str,
) -> Vec<QiCutTimelineMotionLaneRow> {
    let Some(clip_id) = state.selected_clip_id.as_deref() else {
        return Vec::new();
    };
    if state.composition_layer_animation_target {
        return Vec::new();
    }
    let Some(track) = sequence.tracks.iter().find(|track| track.id == track_id) else {
        return Vec::new();
    };
    if track.locked {
        return Vec::new();
    }
    let Some(clip) = track.clips.iter().find(|clip| clip.id == clip_id) else {
        return Vec::new();
    };
    clip.animations
        .iter()
        .filter(|animation| {
            animation.property != QiCutAnimatedProperty::Text && !animation.keyframes.is_empty()
        })
        .map(|animation| QiCutTimelineMotionLaneRow {
            property: animation.property,
            keyframes: animation.keyframes.clone(),
        })
        .collect()
}

pub(super) fn qicut_track_boundary_at_y_for_state(
    sequence: &QiCutSequence,
    first_track_index: usize,
    state: &super::qicut_editor::QiCutDesktopState,
    y_offset: i32,
) -> Option<(usize, usize)> {
    qicut_visible_track_rows_for_state(sequence, first_track_index, state, None)
        .into_iter()
        .enumerate()
        .find(|(_, row)| {
            let tolerance = if row.height_px > row.base_height_px {
                1
            } else {
                4
            };
            (row.y_offset + row.height_px - tolerance..=row.y_offset + row.height_px + tolerance)
                .contains(&y_offset)
        })
        .map(|(visible_row, row)| (row.track_index, visible_row))
}

pub(super) fn qicut_track_index_at_y_for_state(
    sequence: &QiCutSequence,
    first_track_index: usize,
    state: &super::qicut_editor::QiCutDesktopState,
    y_offset: i32,
) -> Option<(usize, usize)> {
    qicut_visible_track_rows_for_state(sequence, first_track_index, state, None)
        .into_iter()
        .enumerate()
        .find(|(_, row)| (row.y_offset..row.y_offset + row.visible_height_px).contains(&y_offset))
        .map(|(visible_row, row)| (row.track_index, visible_row))
}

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

pub(super) fn qicut_timeline_display_duration_us(sequence: &QiCutSequence) -> u64 {
    if sequence
        .tracks
        .iter()
        .all(|track| track.clips.is_empty() && track.captions.is_empty())
    {
        QICUT_EMPTY_TIMELINE_VIEW_DURATION_US
    } else {
        qicut_sequence_duration_us(sequence)
    }
}

pub(super) fn qicut_timeline_top(client_height: i32) -> i32 {
    (client_height - qicut_timeline_panel_height_px()).max(156)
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

pub(super) fn qicut_timeline_thumbnail_sample_times(
    clip_start_us: u64,
    clip_duration_us: u64,
    source_in_us: u64,
    source_out_us: u64,
    visible_start_us: u64,
    visible_end_us: u64,
    visible_width_px: i32,
) -> Vec<u64> {
    if clip_duration_us == 0
        || source_out_us <= source_in_us
        || visible_end_us <= visible_start_us
        || visible_width_px < QICUT_TIMELINE_THUMBNAIL_MIN_CLIP_WIDTH_PX
    {
        return Vec::new();
    }

    let sample_count = visible_width_px.saturating_add(QICUT_TIMELINE_THUMBNAIL_CELL_WIDTH_PX - 1)
        / QICUT_TIMELINE_THUMBNAIL_CELL_WIDTH_PX;
    let sample_count = sample_count
        .max(1)
        .min(QICUT_TIMELINE_THUMBNAIL_MAX_SAMPLES as i32) as usize;
    let source_duration_us = source_out_us - source_in_us;
    let visible_duration_us = visible_end_us - visible_start_us;
    let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
    let samples = (0..sample_count)
        .map(|sample_index| {
            let fraction_numerator = (sample_index * 2 + 1) as u128;
            let fraction_denominator = (sample_count * 2) as u128;
            let timeline_offset_us = (u128::from(visible_duration_us) * fraction_numerator
                / fraction_denominator) as u64;
            let timeline_time_us = visible_start_us
                .saturating_add(timeline_offset_us)
                .clamp(clip_start_us, clip_end_us);
            let clip_offset_us = timeline_time_us.saturating_sub(clip_start_us);
            let source_offset_us = (u128::from(source_duration_us)
                * u128::from(clip_offset_us.min(clip_duration_us))
                / u128::from(clip_duration_us)) as u64;
            source_in_us.saturating_add(source_offset_us.min(source_duration_us))
        })
        .collect::<Vec<_>>();
    samples.into_iter().fold(Vec::new(), |mut unique, sample| {
        if unique.last() != Some(&sample) {
            unique.push(sample);
        }
        unique
    })
}

pub(super) fn qicut_timeline_thumbnail_candidates(
    state: &QiCutDesktopState,
    client: &RECT,
) -> Vec<QiCutMediaThumbnailKey> {
    if state.canvas_panel_open {
        return Vec::new();
    }
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return Vec::new();
    };
    let assets_by_id = project
        .assets
        .iter()
        .map(|asset| (asset.id.as_str(), asset))
        .collect::<HashMap<_, _>>();

    let timeline_left = 390;
    let preview_right =
        (client.right - super::qicut_editor::qicut_inspector_panel_width(client.right)).max(400);
    let timeline_width = (preview_right - timeline_left - 12).max(1) as f64;
    let display_duration_us = qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    let rows =
        qicut_visible_track_rows_for_state(sequence, state.timeline_track_scroll, state, None);
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let Some(track) = sequence.tracks.get(row.track_index) else {
            continue;
        };
        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) || !track.enabled
        {
            continue;
        }
        for clip in &track.clips {
            if !clip.enabled {
                continue;
            }
            let (QiCutClipSource::Asset { asset_id }, Some(original_clip_duration)) =
                (&clip.source, clip.timeline_duration_us())
            else {
                continue;
            };
            let Some(asset) = assets_by_id.get(asset_id.as_str()) else {
                continue;
            };
            if asset.kind != QiCutAssetKind::Video {
                continue;
            }
            let (clip_start_us, clip_duration_us) = qicut_timeline_preview_clip_range(state, clip)
                .unwrap_or((clip.start_us, original_clip_duration));
            let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
            if clip_end_us <= view_start_us || clip_start_us >= view_end_us {
                continue;
            }
            let visible_start_us = clip_start_us.max(view_start_us);
            let visible_end_us = clip_end_us.min(view_end_us);
            let (source_in_us, source_out_us) =
                qicut_timeline_preview_clip_source_range(state, clip);
            let clip_left = timeline_left
                + ((visible_start_us.saturating_sub(view_start_us) as f64
                    / view_duration_us as f64)
                    * timeline_width) as i32;
            let clip_right = timeline_left
                + ((visible_end_us.saturating_sub(view_start_us) as f64 / view_duration_us as f64)
                    * timeline_width) as i32;
            let visible_width_px = (clip_right - clip_left).max(0);
            for time_us in qicut_timeline_thumbnail_sample_times(
                clip_start_us,
                clip_duration_us,
                source_in_us,
                source_out_us,
                visible_start_us,
                visible_end_us,
                visible_width_px,
            ) {
                let key = (asset.id.clone(), asset.relative_path.clone(), time_us);
                if seen.insert(key.clone()) {
                    candidates.push(key);
                    if candidates.len() >= QICUT_TIMELINE_THUMBNAIL_CANDIDATE_LIMIT {
                        return candidates;
                    }
                }
            }
        }
    }
    candidates
}

pub(super) fn qicut_adjust_timeline_zoom_at(steps: i32, anchor_fraction: f64) {
    qicut_adjust_timeline_zoom_with_anchor(steps, Some(anchor_fraction.clamp(0.0, 1.0)));
}

fn qicut_adjust_timeline_zoom_with_anchor(steps: i32, anchor_fraction: Option<f64>) {
    if steps == 0 {
        return;
    }
    qicut_adjust_timeline_zoom_with_factor(1.2_f64.powi(steps.clamp(-16, 16)), anchor_fraction);
}

pub(super) fn qicut_adjust_timeline_zoom_factor(factor: f64) {
    qicut_adjust_timeline_zoom_with_factor(factor, None);
}

fn qicut_adjust_timeline_zoom_with_factor(factor: f64, anchor_fraction: Option<f64>) {
    if !factor.is_finite() || factor <= 0.0 {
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
        let duration_us = qicut_timeline_display_duration_us(sequence);
        let old_zoom = state.timeline_zoom.clamp(1.0, 32.0);
        let new_zoom = (old_zoom * factor).clamp(1.0, 32.0);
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
        let duration_us = qicut_timeline_display_duration_us(sequence);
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
        let max_scroll = track_count.saturating_sub(1);
        let next_scroll = if direction < 0 {
            state
                .timeline_track_scroll
                .saturating_sub(direction.unsigned_abs() as usize)
        } else {
            state
                .timeline_track_scroll
                .saturating_add(direction as usize)
                .min(max_scroll)
        };
        let visible_track_count =
            qicut_visible_track_rows_for_state(sequence, next_scroll, &state, None).len();
        state.timeline_track_scroll = next_scroll;
        state.status = format!(
            "Tracks {}–{} of {}",
            state.timeline_track_scroll + 1,
            (state.timeline_track_scroll + visible_track_count).min(track_count),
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

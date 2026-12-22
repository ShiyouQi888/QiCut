use qicut_project::{
    QICUT_TRACK_HEIGHT_DEFAULT_PX, QiCutAnimatedProperty, QiCutAssetKind, QiCutClipSource,
    QiCutKeyframe, QiCutSequence, QiCutTimelineTransition, QiCutTimelineTransitionEdge,
    QiCutTimelineTransitionKind, QiCutTrackKind,
};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
use windows_sys::Win32::Foundation::RECT;

use super::qicut_editor::{
    self, QiCutDesktopState, QiCutMediaThumbnailKey, qicut_lock_state,
    qicut_timeline_preview_clip_range, qicut_timeline_preview_clip_source_range,
};

pub(super) const QICUT_TIMELINE_KEYFRAME_MARKER_BUDGET: usize = 2048;
pub(super) const QICUT_TIMELINE_MOTION_LANE_HEIGHT_PX: i32 = 18;
pub(super) const QICUT_TIMELINE_TOOLBAR_HEIGHT_PX: i32 = 44;
pub(super) const QICUT_TIMELINE_RULER_TOP_PX: i32 = QICUT_TIMELINE_TOOLBAR_HEIGHT_PX;
pub(super) const QICUT_TIMELINE_TRACK_AREA_TOP_PX: i32 = 76;
pub(super) const QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX: i32 = 8;
const QICUT_TIMELINE_THUMBNAIL_CELL_WIDTH_PX: i32 = 96;
const QICUT_TIMELINE_THUMBNAIL_MIN_CLIP_WIDTH_PX: i32 = 36;
const QICUT_TIMELINE_THUMBNAIL_MAX_SAMPLES: usize = 8;
const QICUT_TIMELINE_THUMBNAIL_CANDIDATE_LIMIT: usize = 96;
const QICUT_TIMELINE_PANEL_HEIGHT_DEFAULT_PX: i32 = 346;
const QICUT_TIMELINE_TRACK_AREA_CHROME_PX: i32 = QICUT_TIMELINE_TRACK_AREA_TOP_PX + 3;
const QICUT_EMPTY_TIMELINE_VIEW_DURATION_US: u64 = 30_000_000;
const QICUT_TIMELINE_INITIAL_VISIBLE_DURATION_US: u64 = 60_000_000;
static QICUT_TIMELINE_PANEL_HEIGHT_PX: AtomicI32 =
    AtomicI32::new(QICUT_TIMELINE_PANEL_HEIGHT_DEFAULT_PX);
static QICUT_TIMELINE_CLIENT_HEIGHT_PX: AtomicI32 = AtomicI32::new(900);
static QICUT_TIMELINE_HEIGHT_CUSTOM: AtomicBool = AtomicBool::new(false);

pub(super) fn qicut_load_saved_timeline_panel_height(height_px: Option<i32>) {
    if let Some(height_px) = height_px {
        QICUT_TIMELINE_PANEL_HEIGHT_PX.store(height_px, Ordering::Relaxed);
        QICUT_TIMELINE_HEIGHT_CUSTOM.store(true, Ordering::Relaxed);
    }
}

/// Keep the initial workspace proportions while retaining a user's splitter adjustment.
pub(super) fn qicut_resize_timeline_for_window(client_height: i32) {
    QICUT_TIMELINE_CLIENT_HEIGHT_PX.store(client_height.max(0), Ordering::Relaxed);
    if !QICUT_TIMELINE_HEIGHT_CUSTOM.load(Ordering::Relaxed) {
        // Fit the current sequence's first five expanded rows plus the toolbar and ruler.
        // Fall back to five medium rows before a project is loaded, and cap the reservation
        // at 45% on small windows so the preview remains usable.
        let track_rows_height = qicut_lock_state()
            .and_then(|state| {
                let project = state.project.as_ref()?;
                let sequence = project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
                Some(
                    sequence
                        .tracks
                        .iter()
                        .take(5)
                        .enumerate()
                        .map(|(index, track)| i32::from(track.timeline_height_px(index)))
                        .sum::<i32>(),
                )
            })
            .unwrap_or(5 * i32::from(QICUT_TRACK_HEIGHT_DEFAULT_PX));
        let minimum = track_rows_height
            .saturating_add(86)
            .min(client_height * 45 / 100);
        let height = (client_height * 38 / 100).max(minimum).clamp(150, 720);
        QICUT_TIMELINE_PANEL_HEIGHT_PX.store(height, Ordering::Relaxed);
    }
}

pub(super) fn qicut_timeline_panel_height_px() -> i32 {
    QICUT_TIMELINE_PANEL_HEIGHT_PX.load(Ordering::Relaxed)
}

pub(super) fn qicut_set_timeline_panel_height_px(height_px: i32) {
    QICUT_TIMELINE_HEIGHT_CUSTOM.store(true, Ordering::Relaxed);
    QICUT_TIMELINE_PANEL_HEIGHT_PX.store(height_px.clamp(150, 16_384), Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct QiCutVisibleTrackRow {
    pub(super) track_index: usize,
    pub(super) y_offset: i32,
    pub(super) base_height_px: i32,
    pub(super) height_px: i32,
    pub(super) visible_height_px: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutTimelineTransitionResizeMode {
    /// The transition starts at `anchor_us` and its right edge controls duration.
    FromStart,
    /// The transition ends at `anchor_us` and its left edge controls duration.
    ToEnd,
    /// The transition is centered at `anchor_us`; either edge controls half-duration.
    AroundCenter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct QiCutTimelineTransitionRange {
    pub(super) track_index: usize,
    pub(super) start_us: u64,
    pub(super) end_us: u64,
    pub(super) anchor_us: u64,
    pub(super) resize_mode: QiCutTimelineTransitionResizeMode,
    pub(super) resize_start: bool,
    pub(super) resize_end: bool,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutTimelineTransitionViewport {
    pub(super) left: i32,
    pub(super) width: f64,
    pub(super) track_area_top: i32,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct QiCutTimelineTransitionBlock {
    pub(super) range: QiCutTimelineTransitionRange,
    pub(super) left: i32,
    pub(super) right: i32,
    pub(super) top: i32,
    pub(super) bottom: i32,
    pub(super) actual_left: i32,
    pub(super) actual_right: i32,
}

pub(super) fn qicut_timeline_transition_range(
    state: &QiCutDesktopState,
    sequence: &QiCutSequence,
    transition: &QiCutTimelineTransition,
) -> Option<QiCutTimelineTransitionRange> {
    if transition.sequence_id != sequence.id || transition.duration_us == 0 {
        return None;
    }
    let (track_index, first_clip) =
        sequence
            .tracks
            .iter()
            .enumerate()
            .find_map(|(track_index, track)| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == transition.first_clip_id)
                    .map(|clip| (track_index, clip))
            })?;
    let (first_start_us, first_duration_us) = qicut_timeline_preview_clip_range(state, first_clip)
        .or_else(|| Some((first_clip.start_us, first_clip.timeline_duration_us()?)))?;
    let first_end_us = first_start_us.saturating_add(first_duration_us);
    let duration_us = qicut_editor::qicut_timeline_transition_preview(state, &transition.id)
        .unwrap_or(transition.duration_us);
    let range = match transition.kind {
        QiCutTimelineTransitionKind::FadeIn => QiCutTimelineTransitionRange {
            track_index,
            start_us: first_start_us,
            end_us: first_start_us.saturating_add(duration_us),
            anchor_us: first_start_us,
            resize_mode: QiCutTimelineTransitionResizeMode::FromStart,
            resize_start: false,
            resize_end: true,
        },
        QiCutTimelineTransitionKind::FadeOut => QiCutTimelineTransitionRange {
            track_index,
            start_us: first_end_us.saturating_sub(duration_us),
            end_us: first_end_us,
            anchor_us: first_end_us,
            resize_mode: QiCutTimelineTransitionResizeMode::ToEnd,
            resize_start: true,
            resize_end: false,
        },
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite => {
            match transition.edge {
                Some(QiCutTimelineTransitionEdge::In) => QiCutTimelineTransitionRange {
                    track_index,
                    start_us: first_start_us,
                    end_us: first_start_us.saturating_add(duration_us),
                    anchor_us: first_start_us,
                    resize_mode: QiCutTimelineTransitionResizeMode::FromStart,
                    resize_start: false,
                    resize_end: true,
                },
                Some(QiCutTimelineTransitionEdge::Out) => QiCutTimelineTransitionRange {
                    track_index,
                    start_us: first_end_us.saturating_sub(duration_us),
                    end_us: first_end_us,
                    anchor_us: first_end_us,
                    resize_mode: QiCutTimelineTransitionResizeMode::ToEnd,
                    resize_start: true,
                    resize_end: false,
                },
                None => {
                    let left_duration = duration_us / 2;
                    QiCutTimelineTransitionRange {
                        track_index,
                        start_us: first_end_us.saturating_sub(left_duration),
                        end_us: first_end_us.saturating_add(duration_us - left_duration),
                        anchor_us: first_end_us,
                        resize_mode: QiCutTimelineTransitionResizeMode::AroundCenter,
                        resize_start: true,
                        resize_end: true,
                    }
                }
            }
        }
        QiCutTimelineTransitionKind::Dissolve
        | QiCutTimelineTransitionKind::Crossfade
        | QiCutTimelineTransitionKind::Move => QiCutTimelineTransitionRange {
            track_index,
            start_us: first_end_us.saturating_sub(duration_us),
            end_us: first_end_us,
            anchor_us: first_end_us,
            resize_mode: QiCutTimelineTransitionResizeMode::ToEnd,
            resize_start: true,
            resize_end: false,
        },
    };
    Some(range)
}

pub(super) fn qicut_timeline_transition_block(
    state: &QiCutDesktopState,
    sequence: &QiCutSequence,
    transition: &QiCutTimelineTransition,
    visible_rows: &[QiCutVisibleTrackRow],
    viewport: QiCutTimelineTransitionViewport,
) -> Option<QiCutTimelineTransitionBlock> {
    if !viewport.width.is_finite() || viewport.width <= 0.0 || viewport.view_duration_us == 0 {
        return None;
    }
    let range = qicut_timeline_transition_range(state, sequence, transition)?;
    let view_end_us = viewport
        .view_start_us
        .saturating_add(viewport.view_duration_us);
    if range.end_us <= viewport.view_start_us || range.start_us >= view_end_us {
        return None;
    }
    let row = visible_rows
        .iter()
        .find(|row| row.track_index == range.track_index)?;
    let visible_start_us = range.start_us.max(viewport.view_start_us);
    let visible_end_us = range.end_us.min(view_end_us);
    let content_right = viewport.left + viewport.width.round() as i32;
    let actual_left = (viewport.left
        + ((visible_start_us - viewport.view_start_us) as f64 / viewport.view_duration_us as f64
            * viewport.width)
            .round() as i32)
        .max(viewport.left);
    let actual_right = (viewport.left
        + ((visible_end_us - viewport.view_start_us) as f64 / viewport.view_duration_us as f64
            * viewport.width)
            .round() as i32)
        .min(content_right);
    if actual_right < actual_left {
        return None;
    }
    let block_width = (actual_right - actual_left).max(14);
    let center = actual_left + (actual_right - actual_left) / 2;
    let left = (center - block_width / 2).max(viewport.left);
    let right = (left + block_width).min(content_right);
    let strip_height = 16.min((row.base_height_px - 8).max(8));
    let row_top = viewport.track_area_top + row.y_offset;
    let top = row_top + (row.base_height_px - strip_height).max(0) / 2;
    let bottom = (top + strip_height).min(row_top + row.visible_height_px - 2);
    (right > left && bottom > top).then_some(QiCutTimelineTransitionBlock {
        range,
        left,
        right,
        top,
        bottom,
        actual_left,
        actual_right,
    })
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
    let client_height = QICUT_TIMELINE_CLIENT_HEIGHT_PX.load(Ordering::Relaxed);
    client_height
        .saturating_sub(qicut_timeline_top(client_height))
        .saturating_sub(QICUT_TIMELINE_TRACK_AREA_CHROME_PX)
        .max(0)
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
    if state.inspector_mode != super::qicut_editor::QiCutDesktopInspectorMode::Animation {
        return None;
    }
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
    if state.inspector_mode != super::qicut_editor::QiCutDesktopInspectorMode::Animation {
        return Vec::new();
    }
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

pub(super) fn qicut_timeline_initial_zoom(duration_us: u64) -> f64 {
    (duration_us.max(1) as f64 / QICUT_TIMELINE_INITIAL_VISIBLE_DURATION_US as f64).clamp(1.0, 32.0)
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

    let timeline_left = super::QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_width = (client.right - timeline_left - 12).max(1) as f64;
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
        if track_count == 0 {
            state.timeline_track_scroll = 0;
            state.status = "The selected sequence has no tracks to scroll".to_owned();
            return;
        }
        let visible_rows = qicut_visible_track_rows_for_state(sequence, 0, &state, None);
        let all_tracks_fit = visible_rows.last().is_some_and(|row| {
            row.track_index + 1 == track_count && row.visible_height_px == row.height_px
        });
        let max_scroll = if all_tracks_fit {
            0
        } else {
            track_count.saturating_sub(1)
        };
        let current_scroll = state.timeline_track_scroll.min(max_scroll);
        let next_scroll = if direction < 0 {
            current_scroll.saturating_sub(direction.unsigned_abs() as usize)
        } else {
            current_scroll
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

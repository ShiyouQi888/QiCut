//! Timeline speed-edge preview, snapping, and ripple planning.

use std::collections::{HashMap, HashSet};

use qicut_project::{
    QiCutRational, QiCutSequence, QiCutTrackKind, qicut_timeline_marker_position_us,
};

use super::{
    QiCutDesktopState, QiCutTimelineDrag, QiCutTimelineDragKind, qicut_drag_delta,
    qicut_sequence_duration_us, qicut_snap_timeline_time_us,
};

pub(super) fn qicut_speed_drag_magnet_applies(
    state: &QiCutDesktopState,
    drag: &QiCutTimelineDrag,
) -> bool {
    if !drag.magnet_enabled {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return false;
    };
    let Some(track) = sequence
        .tracks
        .iter()
        .find(|track| track.clips.iter().any(|clip| clip.id == drag.clip_id))
    else {
        return false;
    };
    track.kind == QiCutTrackKind::Video
        && sequence
            .tracks
            .iter()
            .find(|candidate| candidate.kind == QiCutTrackKind::Video)
            .is_some_and(|main_track| main_track.id == track.id)
}

fn qicut_speed_snap_edge(
    state: &QiCutDesktopState,
    drag: &QiCutTimelineDrag,
    requested_edge_us: u64,
    sequence: &QiCutSequence,
) -> (u64, Option<u64>) {
    let sequence_duration_us = qicut_sequence_duration_us(sequence);
    let frame_edge_us =
        qicut_snap_timeline_time_us(requested_edge_us, sequence.frame_rate, sequence_duration_us);
    if !drag.snap_enabled {
        return (frame_edge_us, None);
    }
    let mut excluded_ids = HashSet::from([drag.clip_id.as_str()]);
    let primary_clip = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == drag.clip_id);
    if drag.linkage_enabled
        && let Some(group_id) = primary_clip.and_then(|clip| clip.link_group_id.as_deref())
    {
        excluded_ids.extend(
            sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.link_group_id.as_deref() == Some(group_id))
                .map(|clip| clip.id.as_str()),
        );
    }
    let mut candidates = vec![0, state.playhead_us.min(sequence_duration_us)];
    for clip in sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| !excluded_ids.contains(clip.id.as_str()))
    {
        if let Some(end_us) = clip
            .timeline_duration_us()
            .and_then(|duration| clip.start_us.checked_add(duration))
        {
            candidates.extend([clip.start_us, end_us]);
        }
    }
    for cue in sequence.tracks.iter().flat_map(|track| &track.captions) {
        candidates.extend([cue.start_us, cue.end_us]);
    }
    for marker in &sequence.markers {
        if let Some(time_us) = qicut_timeline_marker_position_us(sequence, marker) {
            candidates.push(time_us);
        }
    }
    candidates
        .into_iter()
        .map(|candidate| (requested_edge_us.abs_diff(candidate), candidate))
        .filter(|(distance, _)| *distance <= drag.snap_tolerance_us)
        .min()
        .map(|(_, target)| (target, Some(target)))
        .unwrap_or((frame_edge_us, None))
}

pub(super) fn qicut_speed_drag_preview(
    state: &QiCutDesktopState,
    drag: &QiCutTimelineDrag,
    cursor_x: i32,
) -> Option<(QiCutRational, u64, u64, Option<u64>)> {
    let project = state.project.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let (primary_track, primary_clip) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == drag.clip_id)
            .map(|clip| (track, clip))
    })?;
    if primary_track.locked {
        return None;
    }
    let edge_start = matches!(drag.kind, QiCutTimelineDragKind::SpeedStart);
    let magnet_applies = qicut_speed_drag_magnet_applies(state, drag);
    let related_clips = sequence
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter().map(move |clip| (track, clip)))
        .filter(|(_, clip)| {
            clip.id == primary_clip.id
                || (drag.linkage_enabled
                    && primary_clip.link_group_id.is_some()
                    && clip.link_group_id == primary_clip.link_group_id)
        })
        .collect::<Vec<_>>();
    let mut slowest_allowed = 0.1_f64;
    for (track, clip) in &related_clips {
        if track.locked {
            return None;
        }
        let source_duration_us = clip.source_out_us.checked_sub(clip.source_in_us)?;
        let duration_us = clip.timeline_duration_us()?;
        let end_us = clip.start_us.checked_add(duration_us)?;
        if !magnet_applies {
            let max_duration_us = if edge_start {
                let previous_end_us = track
                    .clips
                    .iter()
                    .filter(|candidate| candidate.id != clip.id)
                    .filter_map(|candidate| {
                        candidate
                            .timeline_duration_us()
                            .and_then(|duration| candidate.start_us.checked_add(duration))
                    })
                    .filter(|candidate_end| *candidate_end <= clip.start_us)
                    .max()
                    .unwrap_or(0);
                end_us.saturating_sub(previous_end_us)
            } else {
                track
                    .clips
                    .iter()
                    .filter(|candidate| candidate.id != clip.id && candidate.start_us >= end_us)
                    .map(|candidate| candidate.start_us.saturating_sub(clip.start_us))
                    .min()
                    .unwrap_or(u64::MAX)
            };
            if max_duration_us == 0 {
                return None;
            }
            slowest_allowed =
                slowest_allowed.max(source_duration_us as f64 / max_duration_us as f64);
        }
    }

    let source_duration_us = if drag.source_duration_us > 0 {
        drag.source_duration_us
    } else {
        primary_clip
            .source_out_us
            .checked_sub(primary_clip.source_in_us)?
    };
    if source_duration_us == 0 {
        return None;
    }
    let duration_us = primary_clip.timeline_duration_us()?;
    let old_end_us = primary_clip.start_us.checked_add(duration_us)?;
    let moving_end = !edge_start || magnet_applies;
    let pointer_delta_us = i128::from(qicut_drag_delta(drag, cursor_x));
    let edge_delta_us = if edge_start && magnet_applies {
        pointer_delta_us.saturating_neg()
    } else {
        pointer_delta_us
    };
    let original_edge_us = if moving_end {
        old_end_us
    } else {
        primary_clip.start_us
    };
    let requested_edge_us = u64::try_from(
        (i128::from(original_edge_us) + edge_delta_us).clamp(0, i128::from(u64::MAX)),
    )
    .ok()?;
    let (edge_us, snap_guide_us) = qicut_speed_snap_edge(state, drag, requested_edge_us, sequence);
    let requested_duration_us = if moving_end {
        edge_us.saturating_sub(primary_clip.start_us)
    } else {
        old_end_us.saturating_sub(edge_us)
    }
    .max(1);
    let requested_speed = source_duration_us as f64 / requested_duration_us as f64;
    let speed = requested_speed.max(slowest_allowed).clamp(0.1, 100.0);
    let scaled_speed = speed * 10_000.0;
    let numerator = (if snap_guide_us.is_some() {
        scaled_speed.ceil()
    } else {
        scaled_speed.round()
    })
    .clamp(1_000.0, 1_000_000.0) as u32;
    let mut divisor = numerator;
    let mut remainder = 10_000_u32;
    while remainder != 0 {
        let next = divisor % remainder;
        divisor = remainder;
        remainder = next;
    }
    let playback_rate = QiCutRational {
        numerator: numerator / divisor,
        denominator: 10_000 / divisor,
    };
    let mut preview_clip = primary_clip.clone();
    preview_clip.playback_rate = playback_rate;
    let preview_duration_us = preview_clip.timeline_duration_us()?;
    let preview_start_us = if edge_start && !magnet_applies {
        primary_clip
            .start_us
            .checked_add(duration_us)?
            .checked_sub(preview_duration_us)?
    } else {
        primary_clip.start_us
    };
    Some((
        playback_rate,
        preview_start_us,
        preview_duration_us,
        snap_guide_us,
    ))
}

pub(super) fn qicut_speed_ripple_preview_starts(
    state: &QiCutDesktopState,
    drag: &QiCutTimelineDrag,
    new_duration_us: u64,
) -> HashMap<String, u64> {
    let mut preview_starts = HashMap::new();
    if !qicut_speed_drag_magnet_applies(state, drag) {
        return preview_starts;
    }
    let Some(project) = state.project.as_ref() else {
        return preview_starts;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return preview_starts;
    };
    let Some(primary_clip) = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == drag.clip_id)
    else {
        return preview_starts;
    };
    let Some(old_duration_us) = primary_clip.timeline_duration_us() else {
        return preview_starts;
    };
    let Some(old_end_us) = primary_clip.start_us.checked_add(old_duration_us) else {
        return preview_starts;
    };
    let delta_us = i128::from(new_duration_us) - i128::from(old_duration_us);
    if delta_us == 0 {
        return preview_starts;
    }
    let mut selected_ids = HashSet::from([primary_clip.id.as_str()]);
    if drag.linkage_enabled
        && let Some(group_id) = primary_clip.link_group_id.as_deref()
    {
        selected_ids.extend(
            sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.link_group_id.as_deref() == Some(group_id))
                .map(|clip| clip.id.as_str()),
        );
    }
    let participant_track_ids = sequence
        .tracks
        .iter()
        .filter(|track| {
            track
                .clips
                .iter()
                .any(|clip| selected_ids.contains(clip.id.as_str()))
        })
        .map(|track| track.id.as_str())
        .collect::<HashSet<_>>();
    for track in sequence
        .tracks
        .iter()
        .filter(|track| participant_track_ids.contains(track.id.as_str()))
    {
        for following_clip in &track.clips {
            if selected_ids.contains(following_clip.id.as_str())
                || following_clip.start_us < old_end_us
            {
                continue;
            }
            let affected_ids = following_clip
                .link_group_id
                .as_deref()
                .map(|group_id| {
                    sequence
                        .tracks
                        .iter()
                        .flat_map(|candidate_track| &candidate_track.clips)
                        .filter(move |candidate| {
                            candidate.link_group_id.as_deref() == Some(group_id)
                        })
                        .map(|candidate| candidate.id.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| vec![following_clip.id.as_str()]);
            for affected_id in affected_ids {
                if selected_ids.contains(affected_id) {
                    continue;
                }
                if let Some(affected_clip) = sequence
                    .tracks
                    .iter()
                    .flat_map(|candidate_track| &candidate_track.clips)
                    .find(|candidate| candidate.id == affected_id)
                    && let Ok(start_us) =
                        u64::try_from(i128::from(affected_clip.start_us) + delta_us)
                {
                    preview_starts.insert(affected_clip.id.clone(), start_us);
                }
            }
        }
    }
    preview_starts
}

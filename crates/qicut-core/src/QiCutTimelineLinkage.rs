//! Shared rides-on-footage planning for QiCut timeline edits.

use std::collections::{HashMap, HashSet};

use qicut_project::{QiCutClip, QiCutProject, QiCutSequence, QiCutTrackKind};

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QiCutClipMoveTarget, QiCutCoreError,
    qicut_transition_references_clip_id,
};

pub(super) fn qicut_plan_clip_riding_moves(
    project: &QiCutProject,
    sequence_id: &str,
    targets: &[QiCutClipMoveTarget],
    linkage: bool,
) -> Result<Vec<QiCutClipMoveTarget>, QiCutCoreError> {
    if !linkage || targets.is_empty() {
        return Ok(targets.to_vec());
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let Some(main_track) = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
    else {
        return Ok(targets.to_vec());
    };
    if main_track.locked {
        return Ok(targets.to_vec());
    }

    let rides = qicut_collect_main_track_rides(
        sequence,
        &main_track.id,
        &targets
            .iter()
            .map(|target| target.clip_id.clone())
            .collect(),
    )?;

    let clips_by_id = sequence
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter().map(move |clip| (clip.id.as_str(), clip)))
        .collect::<HashMap<_, _>>();
    let locked_clip_tracks = sequence
        .tracks
        .iter()
        .filter(|track| track.locked)
        .flat_map(|track| {
            track
                .clips
                .iter()
                .map(move |clip| (clip.id.as_str(), track.id.as_str()))
        })
        .collect::<HashMap<_, _>>();
    let mut clips_by_link_group = HashMap::<String, Vec<&QiCutClip>>::new();
    for clip in clips_by_id.values() {
        if let Some(link_group_id) = clip.link_group_id.as_ref() {
            clips_by_link_group
                .entry(link_group_id.clone())
                .or_default()
                .push(*clip);
        }
    }
    let mut planned_deltas = HashMap::<String, i128>::with_capacity(targets.len());
    let mut link_group_deltas = HashMap::<String, i128>::new();
    for target in targets {
        let clip = clips_by_id
            .get(target.clip_id.as_str())
            .copied()
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        if let Some(track_id) = locked_clip_tracks.get(target.clip_id.as_str()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {track_id}"
            )));
        }
        let delta_us = i128::from(target.start_us) - i128::from(clip.start_us);
        if planned_deltas
            .insert(target.clip_id.clone(), delta_us)
            .is_some()
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip appears more than once in move batch: {}",
                target.clip_id
            )));
        }
        if let Some(link_group_id) = clip.link_group_id.as_ref()
            && link_group_deltas
                .insert(link_group_id.clone(), delta_us)
                .is_some_and(|previous| previous != delta_us)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "linked clips in group {link_group_id} must move by the same timeline offset"
            )));
        }
    }

    let mut planned = targets.to_vec();
    let initial_link_groups = link_group_deltas
        .iter()
        .map(|(link_group_id, delta_us)| (link_group_id.clone(), *delta_us))
        .collect::<Vec<_>>();
    for (link_group_id, delta_us) in initial_link_groups {
        for clip in clips_by_link_group
            .get(&link_group_id)
            .into_iter()
            .flatten()
        {
            if let Some(existing_delta) = planned_deltas.get(&clip.id) {
                if *existing_delta != delta_us {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "linked clip '{}' would receive conflicting rides-on-footage offsets",
                        clip.id
                    )));
                }
                continue;
            }
            if let Some(track_id) = locked_clip_tracks.get(clip.id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let start_us = u64::try_from(i128::from(clip.start_us) + delta_us).map_err(|_| {
                QiCutCoreError::InvalidOperation(format!(
                    "linked clip move exceeds the supported timeline range: {}",
                    clip.id
                ))
            })?;
            planned_deltas.insert(clip.id.clone(), delta_us);
            planned.push(QiCutClipMoveTarget {
                clip_id: clip.id.clone(),
                start_us,
            });
            if planned.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "rides-on-footage move exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip change limit"
                )));
            }
        }
    }
    loop {
        let planned_count = planned.len();
        for (rider_id, host_id) in &rides {
            let rider = clips_by_id
                .get(rider_id.as_str())
                .copied()
                .ok_or_else(|| QiCutCoreError::NotFound(rider_id.clone()))?;
            let host = clips_by_id
                .get(host_id.as_str())
                .copied()
                .ok_or_else(|| QiCutCoreError::NotFound(host_id.clone()))?;
            let delta_us = planned_deltas
                .get(host_id)
                .copied()
                .or_else(|| {
                    host.link_group_id
                        .as_ref()
                        .and_then(|group_id| link_group_deltas.get(group_id).copied())
                })
                .unwrap_or(0);
            if delta_us == 0 {
                continue;
            }

            let existing_delta = planned_deltas.get(rider_id).copied().or_else(|| {
                rider
                    .link_group_id
                    .as_ref()
                    .and_then(|group_id| link_group_deltas.get(group_id).copied())
            });
            if let Some(existing_delta) = existing_delta {
                if existing_delta != delta_us {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "linked clip '{}' would receive conflicting rides-on-footage offsets",
                        rider.id
                    )));
                }
                continue;
            }

            let linked_ids = rider
                .link_group_id
                .as_ref()
                .and_then(|link_group_id| clips_by_link_group.get(link_group_id))
                .map(|clips| {
                    clips
                        .iter()
                        .map(|clip| clip.id.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| vec![rider.id.as_str()]);
            if project
                .transitions
                .iter()
                .filter(|transition| transition.sequence_id == sequence.id)
                .any(|transition| {
                    linked_ids
                        .iter()
                        .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
                })
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "rides-on-footage move would move transition-owned clip: {}",
                    rider.id
                )));
            }

            if let Some(link_group_id) = rider.link_group_id.as_ref()
                && link_group_deltas
                    .insert(link_group_id.clone(), delta_us)
                    .is_some_and(|previous| previous != delta_us)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked clip '{}' would receive conflicting rides-on-footage offsets",
                    rider.id
                )));
            }
            let members = rider
                .link_group_id
                .as_ref()
                .and_then(|link_group_id| clips_by_link_group.get(link_group_id))
                .cloned()
                .unwrap_or_else(|| vec![rider]);
            for clip in members {
                if let Some(existing_delta) = planned_deltas.get(&clip.id) {
                    if *existing_delta != delta_us {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "linked clip '{}' would receive conflicting rides-on-footage offsets",
                            clip.id
                        )));
                    }
                    continue;
                }
                if let Some(track_id) = locked_clip_tracks.get(clip.id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {track_id}"
                    )));
                }
                let start_us =
                    u64::try_from(i128::from(clip.start_us) + delta_us).map_err(|_| {
                        QiCutCoreError::InvalidOperation(format!(
                            "rides-on-footage move exceeds the supported timeline range: {}",
                            clip.id
                        ))
                    })?;
                planned_deltas.insert(clip.id.clone(), delta_us);
                planned.push(QiCutClipMoveTarget {
                    clip_id: clip.id.clone(),
                    start_us,
                });
                if planned.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "rides-on-footage move exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip change limit"
                    )));
                }
            }
        }
        if planned.len() == planned_count {
            break;
        }
    }

    Ok(planned)
}

pub(super) fn qicut_planned_carried_rider_ids(
    project: &QiCutProject,
    sequence_id: &str,
    selected_targets: &[QiCutClipMoveTarget],
    planned_targets: &[QiCutClipMoveTarget],
) -> Result<Vec<String>, QiCutCoreError> {
    if selected_targets.is_empty() || planned_targets.is_empty() {
        return Ok(Vec::new());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let Some(main_track) = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
    else {
        return Ok(Vec::new());
    };
    if main_track.locked {
        return Ok(Vec::new());
    }

    let selected_ids = selected_targets
        .iter()
        .map(|target| target.clip_id.clone())
        .collect::<Vec<_>>();
    let skipped_clip_ids =
        super::qicut_expand_linked_clip_ids(project, sequence_id, &selected_ids)?;
    let rides = qicut_collect_main_track_rides(
        sequence,
        &main_track.id,
        &skipped_clip_ids.into_iter().collect(),
    )?;
    let current_starts = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| (clip.id.as_str(), clip.start_us))
        .collect::<HashMap<_, _>>();
    let planned_starts = planned_targets
        .iter()
        .map(|target| (target.clip_id.as_str(), target.start_us))
        .collect::<HashMap<_, _>>();

    let mut rider_ids = Vec::new();
    for (rider_id, host_id) in rides {
        let host_moved = planned_starts
            .get(host_id.as_str())
            .zip(current_starts.get(host_id.as_str()))
            .is_some_and(|(planned, current)| planned != current);
        let rider_moved = planned_starts
            .get(rider_id.as_str())
            .zip(current_starts.get(rider_id.as_str()))
            .is_some_and(|(planned, current)| planned != current);
        if host_moved && rider_moved {
            rider_ids.push(rider_id);
        }
    }
    Ok(rider_ids)
}

pub(super) fn qicut_collect_main_track_rides(
    sequence: &QiCutSequence,
    main_track_id: &str,
    skipped_clip_ids: &HashSet<String>,
) -> Result<Vec<(String, String)>, QiCutCoreError> {
    let main_track = sequence
        .tracks
        .iter()
        .find(|track| track.id == main_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(main_track_id.to_owned()))?;
    if main_track.locked {
        return Ok(Vec::new());
    }
    let mut intervals = Vec::new();
    for track in &sequence.tracks {
        if track.id == main_track_id || track.locked {
            continue;
        }
        for rider in &track.clips {
            if skipped_clip_ids.contains(&rider.id) {
                continue;
            }
            let duration_us = rider.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "rider clip '{}' has an invalid timeline duration",
                    rider.id
                ))
            })?;
            let rider_end_us = rider.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "rider clip '{}' timeline end overflows",
                    rider.id
                ))
            })?;
            intervals.push((rider.id.clone(), rider.start_us, rider_end_us));
        }
    }
    qicut_collect_main_track_rides_for_intervals(sequence, main_track_id, &intervals)
}

pub(super) fn qicut_collect_main_track_rides_for_intervals(
    sequence: &QiCutSequence,
    main_track_id: &str,
    intervals: &[(String, u64, u64)],
) -> Result<Vec<(String, String)>, QiCutCoreError> {
    let main_track = sequence
        .tracks
        .iter()
        .find(|track| track.id == main_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(main_track_id.to_owned()))?;
    if main_track.locked {
        return Ok(Vec::new());
    }
    let main_spans = qicut_main_track_spans(main_track)?;
    let cut_boundaries = qicut_main_track_cut_boundaries(&main_spans);
    Ok(intervals
        .iter()
        .filter_map(|(rider_id, start_us, end_us)| {
            qicut_main_track_riding_host_in_spans(&main_spans, &cut_boundaries, *start_us, *end_us)
                .map(|host_id| (rider_id.clone(), host_id))
        })
        .collect())
}

#[derive(Clone, Debug)]
struct QiCutMainTrackSpan {
    clip_id: String,
    start_us: u64,
    end_us: u64,
}

fn qicut_main_track_spans(
    main_track: &qicut_project::QiCutTrack,
) -> Result<Vec<QiCutMainTrackSpan>, QiCutCoreError> {
    main_track
        .clips
        .iter()
        .map(|host| {
            let duration_us = host.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "main-track clip '{}' has an invalid timeline duration",
                    host.id
                ))
            })?;
            let end_us = host.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "main-track clip '{}' timeline end overflows",
                    host.id
                ))
            })?;
            Ok(QiCutMainTrackSpan {
                clip_id: host.id.clone(),
                start_us: host.start_us,
                end_us,
            })
        })
        .collect()
}

fn qicut_main_track_cut_boundaries(spans: &[QiCutMainTrackSpan]) -> HashSet<u64> {
    spans
        .iter()
        .flat_map(|span| [span.start_us, span.end_us])
        .collect()
}

fn qicut_main_track_riding_host_in_spans(
    spans: &[QiCutMainTrackSpan],
    cut_boundaries: &HashSet<u64>,
    start_us: u64,
    end_us: u64,
) -> Option<String> {
    let start_with_touch = u128::from(start_us) + 1_000;
    let end_before_touch = end_us.saturating_sub(1_000);
    let host = spans.iter().find(|span| {
        u128::from(span.start_us) <= start_with_touch
            && start_us < span.end_us.saturating_sub(1_000)
    })?;
    let crossed_cuts = cut_boundaries
        .iter()
        .filter(|cut_us| u128::from(**cut_us) > start_with_touch && **cut_us < end_before_touch)
        .take(2)
        .count();
    (crossed_cuts <= 1).then(|| host.clip_id.clone())
}

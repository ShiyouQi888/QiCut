//! Main-track magnet move planning shared by the native timeline and MCP.

use std::collections::{HashMap, HashSet};

use qicut_project::{QiCutAssetKind, QiCutClip, QiCutProject, QiCutTrackKind};

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QiCutClipMoveTarget, QiCutCoreError, qicut_apply_clip_moves,
    qicut_apply_clip_moves_to_track, qicut_transition_references_clip_id,
};
pub(super) fn qicut_apply_clip_magnet_moves(
    project: &mut QiCutProject,
    sequence_id: String,
    destination_track_id: Option<String>,
    targets: Vec<QiCutClipMoveTarget>,
    pointer_us: u64,
    linkage: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let planned = qicut_plan_clip_magnet_moves(
        project,
        &sequence_id,
        &targets,
        destination_track_id.as_deref(),
        pointer_us,
        linkage,
    )?;
    let selected_ids = targets
        .iter()
        .map(|target| target.clip_id.as_str())
        .collect::<HashSet<_>>();
    let selected_targets = planned
        .iter()
        .filter(|target| selected_ids.contains(target.clip_id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if selected_targets.len() != targets.len() {
        return Err(QiCutCoreError::InvalidOperation(
            "main-track magnet plan omitted a selected clip".to_owned(),
        ));
    }

    let mut changed_ids = qicut_apply_clip_moves(project, sequence_id.clone(), planned)?;
    if let Some(destination_track_id) = destination_track_id {
        changed_ids.extend(qicut_apply_clip_moves_to_track(
            project,
            sequence_id,
            destination_track_id,
            selected_targets,
        )?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

pub(super) fn qicut_plan_clip_magnet_moves(
    project: &QiCutProject,
    sequence_id: &str,
    targets: &[QiCutClipMoveTarget],
    destination_track_id: Option<&str>,
    pointer_us: u64,
    linkage: bool,
) -> Result<Vec<QiCutClipMoveTarget>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "main-track magnet move batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let main_track = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video);
    let main_track_id = main_track.map(|track| track.id.as_str());
    let mut clips_by_id = HashMap::<&str, (&_, &QiCutClip)>::new();
    let mut linked_clip_ids_by_group = HashMap::<&str, Vec<&str>>::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            clips_by_id.insert(clip.id.as_str(), (track, clip));
            if let Some(link_group_id) = clip.link_group_id.as_deref() {
                linked_clip_ids_by_group
                    .entry(link_group_id)
                    .or_default()
                    .push(clip.id.as_str());
            }
        }
    }

    let mut selected_ids = HashMap::<&str, ()>::with_capacity(targets.len());
    let mut source_tracks = HashMap::<&str, &str>::with_capacity(targets.len());
    let mut selected_clips = Vec::with_capacity(targets.len());
    for target in targets {
        if selected_ids.insert(target.clip_id.as_str(), ()).is_some() {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip appears more than once in main-track magnet move: {}",
                target.clip_id
            )));
        }
        let (track, clip) = clips_by_id
            .get(target.clip_id.as_str())
            .copied()
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let duration_us = clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip '{}' has an invalid timeline duration",
                clip.id
            ))
        })?;
        if duration_us == 0 {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip '{}' has an empty timeline duration",
                clip.id
            )));
        }
        clip.start_us.checked_add(duration_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!("clip '{}' timeline end overflows", clip.id))
        })?;
        source_tracks.insert(target.clip_id.as_str(), track.id.as_str());
        selected_clips.push((target, clip, track));
    }

    let any_selected_on_main = main_track_id
        .is_some_and(|main_id| source_tracks.values().any(|track_id| *track_id == main_id));
    let all_selected_on_main = main_track_id
        .is_some_and(|main_id| source_tracks.values().all(|track_id| *track_id == main_id));
    if destination_track_id.is_none() && any_selected_on_main && !all_selected_on_main {
        return Err(QiCutCoreError::InvalidOperation(
            "main-track magnet move requires one source lane when no destination lane is specified"
                .to_owned(),
        ));
    }

    let destination = destination_track_id
        .map(|destination_track_id| {
            sequence
                .tracks
                .iter()
                .find(|track| track.id == destination_track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(destination_track_id.to_owned()))
        })
        .transpose()?;
    if let Some(destination) = destination {
        let changing_lane = selected_clips
            .iter()
            .any(|(_, _, source_track)| source_track.id != destination.id);
        if changing_lane && (destination.locked || !destination.enabled) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "destination track is disabled or locked: {}",
                destination.id
            )));
        }
        for (target, clip, _) in &selected_clips {
            if !changing_lane {
                continue;
            }
            let compatible = match &clip.source {
                qicut_project::QiCutClipSource::Asset { asset_id } => {
                    let asset = project
                        .assets
                        .iter()
                        .find(|asset| asset.id == *asset_id)
                        .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                    match asset.kind {
                        QiCutAssetKind::Audio => destination.kind == QiCutTrackKind::Audio,
                        QiCutAssetKind::Video | QiCutAssetKind::Image => matches!(
                            destination.kind,
                            QiCutTrackKind::Video | QiCutTrackKind::Overlay
                        ),
                    }
                }
                qicut_project::QiCutClipSource::Composition { .. } => matches!(
                    destination.kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ),
            };
            if !compatible {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "destination track kind is incompatible with clip source: {}",
                    target.clip_id
                )));
            }
        }
        if changing_lane {
            let selected = targets
                .iter()
                .map(|target| target.clip_id.as_str())
                .collect::<HashSet<_>>();
            let transition_owns_clip = project
                .transitions
                .iter()
                .filter(|transition| transition.sequence_id == sequence_id)
                .any(|transition| {
                    selected
                        .iter()
                        .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
                });
            let transition_owns_destination = project
                .transitions
                .iter()
                .filter(|transition| transition.sequence_id == sequence_id)
                .any(|transition| {
                    transition.white_overlay_track_id.as_deref() == Some(destination.id.as_str())
                        || transition.split.as_ref().is_some_and(|split| {
                            split.head_track_id == destination.id
                                || split
                                    .linked_splits
                                    .iter()
                                    .any(|linked| linked.head_track_id == destination.id)
                        })
                });
            if transition_owns_clip || transition_owns_destination {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip moves cannot change lanes for clips or tracks owned by a saved transition"
                        .to_owned(),
                ));
            }
        }
    }

    let insert_on_main = main_track_id.is_some_and(|main_id| {
        destination_track_id == Some(main_id)
            || (destination_track_id.is_none() && all_selected_on_main)
    });
    let spans = if let Some(main_track) = main_track {
        let mut spans = selected_clips
            .iter()
            .filter(|(_, _, track)| track.id == main_track.id)
            .map(|(_, clip, _)| {
                clip.timeline_duration_us()
                    .and_then(|duration| {
                        clip.start_us
                            .checked_add(duration)
                            .map(|end| (clip.start_us, end))
                    })
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip '{}' timeline end overflows",
                            clip.id
                        ))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        spans.sort_unstable();
        let mut merged = Vec::<(u64, u64)>::with_capacity(spans.len());
        for span in spans {
            if let Some(last) = merged.last_mut()
                && span.0 <= last.1
            {
                last.1 = last.1.max(span.1);
            } else {
                merged.push(span);
            }
        }
        merged
    } else {
        Vec::new()
    };

    let insertion = if insert_on_main {
        let main_track = main_track.expect("main-track insertion requires the main track");
        let pointer_point = qicut_magnet_insert_point(
            &main_track.clips,
            pointer_us,
            targets
                .iter()
                .map(|target| target.start_us)
                .min()
                .unwrap_or(0),
            &selected_ids,
        )?;
        Some(qicut_magnet_map_through_spans(pointer_point, &spans))
    } else {
        None
    };

    let mut inserted_duration_us = 0_u64;
    let mut packed_starts = HashMap::<&str, u64>::new();
    if let Some(insertion_us) = insertion {
        let mut incoming = selected_clips.clone();
        incoming.sort_by_key(|(_, clip, _)| (clip.start_us, clip.id.as_str()));
        let mut next_start_us = insertion_us;
        for (_, clip, _) in incoming {
            packed_starts.insert(clip.id.as_str(), next_start_us);
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            next_start_us = next_start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "main-track magnet insertion exceeds the supported timeline range".to_owned(),
                )
            })?;
        }
        inserted_duration_us = next_start_us - insertion_us;
    }

    let mut final_starts = HashMap::<String, u64>::new();
    for target in targets {
        let (_, clip) = clips_by_id[target.clip_id.as_str()];
        let target_start_us = packed_starts
            .get(target.clip_id.as_str())
            .copied()
            .unwrap_or(target.start_us);
        qicut_register_magnet_delta(
            project,
            sequence,
            &clips_by_id,
            &linked_clip_ids_by_group,
            &mut final_starts,
            &clip.id,
            i128::from(target_start_us) - i128::from(clip.start_us),
        )?;
    }

    if let (Some(main_track), Some(insertion_us)) = (main_track, insertion) {
        for clip in &main_track.clips {
            if selected_ids.contains_key(clip.id.as_str()) {
                continue;
            }
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            let mut close_delta_us = 0_i128;
            for (span_start_us, span_end_us) in &spans {
                if end_us <= *span_start_us {
                    break;
                }
                if clip.start_us >= *span_end_us {
                    close_delta_us -= i128::from(*span_end_us - *span_start_us);
                } else {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet move intersects unselected clip '{}'",
                        clip.id
                    )));
                }
            }
            let closed_start_us = u64::try_from(i128::from(clip.start_us) + close_delta_us)
                .map_err(|_| {
                    QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet would move clip '{}' before the sequence start",
                        clip.id
                    ))
                })?;
            let closed_end_us = closed_start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows after main-track magnet",
                    clip.id
                ))
            })?;
            let insert_delta_us = if inserted_duration_us > 0 && closed_start_us >= insertion_us {
                i128::from(inserted_duration_us)
            } else if inserted_duration_us > 0
                && closed_start_us < insertion_us
                && closed_end_us > insertion_us
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "main-track magnet insertion intersects unselected clip '{}'",
                    clip.id
                )));
            } else {
                0
            };
            let delta_us = close_delta_us + insert_delta_us;
            if delta_us != 0 {
                qicut_register_magnet_delta(
                    project,
                    sequence,
                    &clips_by_id,
                    &linked_clip_ids_by_group,
                    &mut final_starts,
                    &clip.id,
                    delta_us,
                )?;
            }
        }
    } else if let Some(main_track) = main_track {
        for clip in &main_track.clips {
            if selected_ids.contains_key(clip.id.as_str()) {
                continue;
            }
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            let mut delta_us = 0_i128;
            for (span_start_us, span_end_us) in &spans {
                if end_us <= *span_start_us {
                    break;
                }
                if clip.start_us >= *span_end_us {
                    delta_us -= i128::from(*span_end_us - *span_start_us);
                } else {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet move intersects unselected clip '{}'",
                        clip.id
                    )));
                }
            }
            if delta_us != 0 {
                qicut_register_magnet_delta(
                    project,
                    sequence,
                    &clips_by_id,
                    &linked_clip_ids_by_group,
                    &mut final_starts,
                    &clip.id,
                    delta_us,
                )?;
            }
        }
    }

    if linkage && let Some(main_track_id) = main_track_id {
        let riders = qicut_collect_main_track_rides(sequence, main_track_id, &selected_ids)?;
        for (rider_id, host_id) in riders {
            if final_starts.contains_key(&rider_id) {
                continue;
            }
            let host = clips_by_id
                .get(host_id.as_str())
                .map(|(_, clip)| *clip)
                .ok_or_else(|| QiCutCoreError::NotFound(host_id.clone()))?;
            let next_host_start = final_starts.get(&host_id).copied().unwrap_or(host.start_us);
            let delta_us = i128::from(next_host_start) - i128::from(host.start_us);
            if delta_us != 0 {
                qicut_register_magnet_delta(
                    project,
                    sequence,
                    &clips_by_id,
                    &linked_clip_ids_by_group,
                    &mut final_starts,
                    &rider_id,
                    delta_us,
                )?;
            }
        }
    }

    if final_starts.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "main-track magnet move exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip change limit"
        )));
    }
    let mut planned = final_starts
        .into_iter()
        .map(|(clip_id, start_us)| QiCutClipMoveTarget { clip_id, start_us })
        .collect::<Vec<_>>();
    planned.sort_by(|left, right| left.clip_id.cmp(&right.clip_id));
    Ok(planned)
}

fn qicut_collect_main_track_rides(
    sequence: &qicut_project::QiCutSequence,
    main_track_id: &str,
    skipped_clip_ids: &HashMap<&str, ()>,
) -> Result<Vec<(String, String)>, QiCutCoreError> {
    let main_track = sequence
        .tracks
        .iter()
        .find(|track| track.id == main_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(main_track_id.to_owned()))?;
    if main_track.locked {
        return Ok(Vec::new());
    }

    let mut main_spans = Vec::with_capacity(main_track.clips.len());
    let mut cut_boundaries = HashSet::with_capacity(main_track.clips.len() * 2);
    for host in &main_track.clips {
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
        main_spans.push((host.id.as_str(), host.start_us, end_us));
        cut_boundaries.insert(host.start_us);
        cut_boundaries.insert(end_us);
    }

    let mut rides = Vec::new();
    for track in &sequence.tracks {
        if track.id == main_track_id || track.locked {
            continue;
        }
        for rider in &track.clips {
            if skipped_clip_ids.contains_key(rider.id.as_str()) {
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
            let start_with_touch = u128::from(rider.start_us) + 1_000;
            let end_before_touch = rider_end_us.saturating_sub(1_000);
            let Some((host_id, _, _)) = main_spans.iter().find(|(_, host_start, host_end)| {
                u128::from(*host_start) <= start_with_touch
                    && rider.start_us < host_end.saturating_sub(1_000)
            }) else {
                continue;
            };
            let crossed_cuts = cut_boundaries
                .iter()
                .filter(|cut_us| {
                    u128::from(**cut_us) > start_with_touch && **cut_us < end_before_touch
                })
                .take(2)
                .count();
            if crossed_cuts <= 1 {
                rides.push((rider.id.clone(), (*host_id).to_owned()));
            }
        }
    }
    Ok(rides)
}

fn qicut_register_magnet_delta<'a>(
    project: &QiCutProject,
    sequence: &qicut_project::QiCutSequence,
    clips_by_id: &HashMap<&'a str, (&'a qicut_project::QiCutTrack, &'a QiCutClip)>,
    linked_clip_ids_by_group: &HashMap<&'a str, Vec<&'a str>>,
    final_starts: &mut HashMap<String, u64>,
    clip_id: &str,
    delta_us: i128,
) -> Result<(), QiCutCoreError> {
    let clip = clips_by_id
        .get(clip_id)
        .map(|(_, clip)| *clip)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let single_id = clip.id.as_str();
    let affected_ids = clip
        .link_group_id
        .as_deref()
        .and_then(|link_group_id| linked_clip_ids_by_group.get(link_group_id))
        .map(Vec::as_slice)
        .unwrap_or(std::slice::from_ref(&single_id));
    for affected_id in affected_ids {
        let (track, affected_clip) = clips_by_id
            .get(*affected_id)
            .copied()
            .ok_or_else(|| QiCutCoreError::NotFound((*affected_id).to_owned()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        if delta_us != 0
            && project.transitions.iter().any(|transition| {
                transition.sequence_id == sequence.id
                    && qicut_transition_references_clip_id(transition, &affected_clip.id)
            })
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "main-track magnet move would move transition-owned clip: {}",
                affected_clip.id
            )));
        }
        let start_us =
            u64::try_from(i128::from(affected_clip.start_us) + delta_us).map_err(|_| {
                QiCutCoreError::InvalidOperation(format!(
                    "main-track magnet move exceeds the supported timeline range: {}",
                    affected_clip.id
                ))
            })?;
        if final_starts
            .insert(affected_clip.id.clone(), start_us)
            .is_some_and(|previous| previous != start_us)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "linked clip '{}' would receive conflicting main-track magnet offsets",
                affected_clip.id
            )));
        }
    }
    Ok(())
}

fn qicut_magnet_insert_point(
    clips: &[QiCutClip],
    pointer_us: u64,
    fallback_us: u64,
    selected_ids: &HashMap<&str, ()>,
) -> Result<u64, QiCutCoreError> {
    let clips = clips
        .iter()
        .filter(|clip| !selected_ids.contains_key(clip.id.as_str()))
        .map(|clip| {
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            Ok((clip.start_us, end_us))
        })
        .collect::<Result<Vec<_>, QiCutCoreError>>()?;
    if let Some((start_us, end_us)) = clips
        .iter()
        .find(|(start_us, end_us)| pointer_us >= *start_us && pointer_us < *end_us)
    {
        let midpoint_us = u128::from(*start_us) + u128::from(*end_us - *start_us) / 2;
        return Ok(if u128::from(pointer_us) < midpoint_us {
            *start_us
        } else {
            *end_us
        });
    }
    let last_end_us = clips.iter().map(|(_, end_us)| *end_us).max().unwrap_or(0);
    if pointer_us >= last_end_us {
        return Ok(last_end_us);
    }
    let gap_start_us = clips
        .iter()
        .filter(|(_, end_us)| *end_us <= pointer_us)
        .map(|(_, end_us)| *end_us)
        .max()
        .unwrap_or(0);
    let gap_end_us = clips
        .iter()
        .filter(|(start_us, _)| *start_us > pointer_us)
        .map(|(start_us, _)| *start_us)
        .min()
        .unwrap_or(last_end_us);
    if gap_start_us > gap_end_us {
        return Err(QiCutCoreError::InvalidOperation(
            "main-track magnet insertion cannot resolve an overlapping destination lane".to_owned(),
        ));
    }
    Ok(fallback_us.clamp(gap_start_us, gap_end_us))
}

pub(super) fn qicut_resolve_magnet_insert_us(
    clips: &[QiCutClip],
    pointer_us: u64,
) -> Result<u64, QiCutCoreError> {
    qicut_magnet_insert_point(clips, pointer_us, pointer_us, &HashMap::new())
}

fn qicut_magnet_map_through_spans(mut point_us: u64, spans: &[(u64, u64)]) -> u64 {
    for (start_us, end_us) in spans.iter().rev() {
        if point_us >= *end_us {
            point_us = point_us.saturating_sub(end_us - start_us);
        } else if point_us > *start_us {
            point_us = *start_us;
        }
    }
    point_us
}

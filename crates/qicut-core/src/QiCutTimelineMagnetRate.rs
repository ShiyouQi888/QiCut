//! Main-track magnet ripple for linked playback-rate edits.

use std::collections::{HashMap, HashSet};

use qicut_project::{QiCutProject, QiCutRational, QiCutTrackKind};

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QiCutClipMoveTarget, QiCutCoreError, qicut_apply_clip_moves,
    qicut_apply_clip_playback_rate_single, qicut_expand_linked_clip_ids,
    qicut_transition_references_clip_id,
};

pub(super) fn qicut_apply_clip_playback_rate(
    project: &mut QiCutProject,
    clip_id: String,
    playback_rate: QiCutRational,
    magnet: bool,
    edge: super::QiCutClipTrimEdge,
) -> Result<Vec<String>, QiCutCoreError> {
    if !playback_rate.is_valid_playback_rate() {
        return Err(QiCutCoreError::InvalidOperation(
            "playback rate must be between 0.1× and 100×".to_owned(),
        ));
    }
    let (
        sequence_id,
        source_track_id,
        main_track_id,
        original_end_us,
        original_duration_us,
        linked_ids,
    ) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let source_track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            .expect("selected clip track was found in sequence");
        let selected_clip = source_track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .expect("selected clip was found in its track");
        let original_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "clip has an invalid source range or playback rate".to_owned(),
            )
        })?;
        let original_end_us = selected_clip
            .start_us
            .checked_add(original_duration_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "clip end overflows after changing playback rate".to_owned(),
                )
            })?;
        let main_track_id = sequence
            .tracks
            .iter()
            .find(|track| track.kind == QiCutTrackKind::Video)
            .map(|track| track.id.clone());
        let linked_ids =
            qicut_expand_linked_clip_ids(project, &sequence.id, std::slice::from_ref(&clip_id))?;
        (
            sequence.id.clone(),
            source_track.id.clone(),
            main_track_id,
            original_end_us,
            original_duration_us,
            linked_ids,
        )
    };
    let magnet_applies = magnet && main_track_id.as_deref() == Some(source_track_id.as_str());
    let original_linked_ends = linked_ids
        .iter()
        .map(|linked_id| {
            let clip = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .flat_map(|track| &track.clips)
                        .find(|clip| clip.id == *linked_id)
                })
                .ok_or_else(|| QiCutCoreError::NotFound(linked_id.clone()))?;
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "linked clip has an invalid source range or playback rate".to_owned(),
                )
            })?;
            clip.start_us
                .checked_add(duration_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "linked clip end overflows after changing playback rate".to_owned(),
                    )
                })
                .map(|end_us| (linked_id.clone(), end_us))
        })
        .collect::<Result<HashMap<_, _>, _>>()?;
    let mut changed_ids = Vec::with_capacity(linked_ids.len() * 2);
    let mut participant_track_ids = HashSet::with_capacity(linked_ids.len());
    for linked_id in &linked_ids {
        let track_id = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == *linked_id))
            })
            .map(|track| track.id.clone())
            .ok_or_else(|| QiCutCoreError::NotFound(linked_id.clone()))?;
        participant_track_ids.insert(track_id);
        changed_ids.extend(qicut_apply_clip_playback_rate_single(
            project,
            linked_id,
            playback_rate,
        )?);
    }

    if edge == super::QiCutClipTrimEdge::Start && !magnet_applies {
        let mut move_targets = Vec::with_capacity(linked_ids.len());
        for linked_id in &linked_ids {
            let clip = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .flat_map(|track| &track.clips)
                        .find(|clip| clip.id == *linked_id)
                })
                .ok_or_else(|| QiCutCoreError::NotFound(linked_id.clone()))?;
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "new playback rate produces an invalid linked clip duration".to_owned(),
                )
            })?;
            let end_us = original_linked_ends
                .get(linked_id)
                .copied()
                .ok_or_else(|| QiCutCoreError::NotFound(linked_id.clone()))?;
            let start_us = end_us.checked_sub(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "start-edge speed edit would move '{linked_id}' before the timeline start"
                ))
            })?;
            move_targets.push(QiCutClipMoveTarget {
                clip_id: linked_id.clone(),
                start_us,
            });
        }
        changed_ids.extend(qicut_apply_clip_moves(
            project,
            sequence_id.clone(),
            move_targets,
        )?);
    }

    if magnet_applies {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        let selected_clip = sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let new_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "new playback rate produces an invalid clip duration".to_owned(),
            )
        })?;
        let delta_us = i128::from(new_duration_us) - i128::from(original_duration_us);
        if delta_us != 0 {
            if linked_ids.iter().any(|linked_id| {
                project.transitions.iter().any(|transition| {
                    transition.sequence_id == sequence_id
                        && qicut_transition_references_clip_id(transition, linked_id)
                })
            }) {
                return Err(QiCutCoreError::InvalidOperation(
                    "main-track magnet speed edits cannot change clips owned by a saved transition"
                        .to_owned(),
                ));
            }
            let selected_ids = linked_ids
                .iter()
                .map(String::as_str)
                .collect::<HashSet<_>>();
            let mut starts_by_clip_id = HashMap::<String, u64>::new();
            let mut clips_by_id = HashMap::new();
            let mut linked_ids_by_group = HashMap::<&str, Vec<&str>>::new();
            for track in &sequence.tracks {
                for clip in &track.clips {
                    clips_by_id.insert(clip.id.as_str(), (track, clip));
                    if let Some(link_group_id) = clip.link_group_id.as_deref() {
                        linked_ids_by_group
                            .entry(link_group_id)
                            .or_default()
                            .push(clip.id.as_str());
                    }
                }
            }
            for track in sequence
                .tracks
                .iter()
                .filter(|track| participant_track_ids.contains(&track.id))
            {
                for following_clip in &track.clips {
                    if selected_ids.contains(following_clip.id.as_str())
                        || following_clip.start_us < original_end_us
                    {
                        continue;
                    }
                    let unlinked_id = [following_clip.id.as_str()];
                    let affected_ids = following_clip
                        .link_group_id
                        .as_deref()
                        .and_then(|group_id| linked_ids_by_group.get(group_id))
                        .map(Vec::as_slice)
                        .unwrap_or(&unlinked_id);
                    for affected_id in affected_ids {
                        if selected_ids.contains(affected_id) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "main-track magnet ripple conflicts with selected linked clip: {affected_id}"
                            )));
                        }
                        let (affected_track, affected_clip) = clips_by_id
                            .get(affected_id)
                            .copied()
                            .ok_or_else(|| QiCutCoreError::NotFound((*affected_id).to_owned()))?;
                        if affected_track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                affected_track.id
                            )));
                        }
                        if project.transitions.iter().any(|transition| {
                            transition.sequence_id == sequence_id
                                && qicut_transition_references_clip_id(transition, affected_id)
                        }) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "main-track magnet ripple would move transition-owned clip: {affected_id}"
                            )));
                        }
                        let start_us = u64::try_from(i128::from(affected_clip.start_us) + delta_us)
                            .map_err(|_| {
                                QiCutCoreError::InvalidOperation(format!(
                                    "main-track magnet ripple exceeds the supported timeline range: {affected_id}"
                                ))
                            })?;
                        if starts_by_clip_id
                            .insert((*affected_id).to_owned(), start_us)
                            .is_some_and(|previous| previous != start_us)
                        {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "linked clip '{affected_id}' receives conflicting magnet ripple positions"
                            )));
                        }
                    }
                }
            }
            if starts_by_clip_id.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "main-track magnet ripple exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip change limit"
                )));
            }
            if !starts_by_clip_id.is_empty() {
                let mut move_targets = starts_by_clip_id
                    .into_iter()
                    .map(|(clip_id, start_us)| QiCutClipMoveTarget { clip_id, start_us })
                    .collect::<Vec<_>>();
                move_targets.sort_by(|left, right| left.clip_id.cmp(&right.clip_id));
                changed_ids.extend(qicut_apply_clip_moves(project, sequence_id, move_targets)?);
            }
        }
    }

    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

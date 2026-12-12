//! Main-track magnet deletion semantics shared by native and MCP editing.

use std::collections::HashMap;

use qicut_project::{QiCutProject, QiCutTrackKind};

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QiCutClipMoveTarget, QiCutCoreError, qicut_apply_clip_deletes,
    qicut_apply_clip_moves, qicut_expand_linked_clip_ids, qicut_transition_references_clip_id,
};

pub(super) fn qicut_apply_clip_magnet_deletes(
    project: &mut QiCutProject,
    sequence_id: String,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "main-track magnet delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut unique_ids = HashMap::with_capacity(clip_ids.len());
    let (main_track_id, mut spans) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        let main_track_id = sequence
            .tracks
            .iter()
            .find(|track| track.kind == QiCutTrackKind::Video)
            .map(|track| track.id.clone());
        let mut spans = Vec::new();
        for clip_id in &clip_ids {
            if unique_ids.insert(clip_id.as_str(), ()).is_some() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in main-track magnet delete batch: {clip_id}"
                )));
            }
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if Some(&track.id) == main_track_id.as_ref() {
                let clip = track
                    .clips
                    .iter()
                    .find(|clip| clip.id == *clip_id)
                    .expect("clip was found on its track");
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
                spans.push((clip.start_us, end_us));
            }
        }
        (main_track_id, spans)
    };

    let mut changed_ids = qicut_apply_clip_deletes(project, sequence_id.clone(), clip_ids.clone())?;
    let Some(main_track_id) = main_track_id else {
        return Ok(changed_ids);
    };
    if spans.is_empty() {
        return Ok(changed_ids);
    }

    spans.sort_unstable();
    let mut merged_spans = Vec::<(u64, u64)>::with_capacity(spans.len());
    for (start_us, end_us) in spans {
        if let Some(previous) = merged_spans.last_mut()
            && start_us <= previous.1
        {
            previous.1 = previous.1.max(end_us);
        } else {
            merged_spans.push((start_us, end_us));
        }
    }

    let move_targets = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        let main_track = sequence
            .tracks
            .iter()
            .find(|track| track.id == main_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(main_track_id.clone()))?;
        let mut starts_by_clip_id = HashMap::<String, u64>::new();
        for main_clip in &main_track.clips {
            let duration_us = main_clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    main_clip.id
                ))
            })?;
            let end_us = main_clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    main_clip.id
                ))
            })?;
            let mut shift_us = 0_u64;
            for (span_start_us, span_end_us) in &merged_spans {
                if end_us <= *span_start_us {
                    break;
                }
                if main_clip.start_us >= *span_end_us {
                    shift_us = shift_us
                        .checked_add(span_end_us - span_start_us)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "main-track magnet duration exceeds the timeline range".to_owned(),
                            )
                        })?;
                } else {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet delete intersects unselected clip '{}'",
                        main_clip.id
                    )));
                }
            }
            if shift_us == 0 {
                continue;
            }

            let linked_ids = qicut_expand_linked_clip_ids(
                project,
                &sequence_id,
                std::slice::from_ref(&main_clip.id),
            )?;
            for linked_id in linked_ids {
                let Some(linked_clip) = sequence
                    .tracks
                    .iter()
                    .find_map(|track| track.clips.iter().find(|clip| clip.id == linked_id))
                else {
                    continue;
                };
                if project.transitions.iter().any(|transition| {
                    transition.sequence_id == sequence_id
                        && qicut_transition_references_clip_id(transition, &linked_clip.id)
                }) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet delete would move transition-owned clip: {}",
                        linked_clip.id
                    )));
                }
                let start_us = linked_clip.start_us.checked_sub(shift_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "main-track magnet would move clip '{}' before the sequence start",
                        linked_clip.id
                    ))
                })?;
                if starts_by_clip_id
                    .insert(linked_clip.id.clone(), start_us)
                    .is_some_and(|previous| previous != start_us)
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "linked clip '{}' would receive conflicting main-track magnet offsets",
                        linked_clip.id
                    )));
                }
            }
        }
        starts_by_clip_id
            .into_iter()
            .map(|(clip_id, start_us)| QiCutClipMoveTarget { clip_id, start_us })
            .collect::<Vec<_>>()
    };

    if !move_targets.is_empty() {
        changed_ids.extend(qicut_apply_clip_moves(project, sequence_id, move_targets)?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

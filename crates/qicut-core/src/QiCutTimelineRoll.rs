//! Atomic roll edits for adjacent timeline clips.

use std::collections::HashSet;

use qicut_project::{QiCutProject, QiCutTrackKind};

use super::{QiCutCoreError, qicut_exact_source_duration_for_timeline_duration};

pub(super) fn qicut_apply_roll_timeline_cut(
    project: &mut QiCutProject,
    sequence_id: &str,
    left_clip_id: &str,
    right_clip_id: &str,
    timeline_delta_us: i64,
) -> Result<Vec<String>, QiCutCoreError> {
    if timeline_delta_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit delta must not be zero".to_owned(),
        ));
    }
    if left_clip_id == right_clip_id {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit requires two distinct clips".to_owned(),
        ));
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let (left_track_id, left_track_locked, left_track_is_editable, left_clip) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == left_clip_id)
                .map(|clip| {
                    (
                        track.id.clone(),
                        track.locked,
                        matches!(
                            track.kind,
                            QiCutTrackKind::Video | QiCutTrackKind::Audio | QiCutTrackKind::Overlay
                        ),
                        clip.clone(),
                    )
                })
        })
        .ok_or_else(|| QiCutCoreError::NotFound(left_clip_id.to_owned()))?;
    let (right_track_id, right_clip) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == right_clip_id)
                .map(|clip| (track.id.clone(), clip.clone()))
        })
        .ok_or_else(|| QiCutCoreError::NotFound(right_clip_id.to_owned()))?;

    if left_track_id != right_track_id {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit clips must be on the same track".to_owned(),
        ));
    }
    if left_track_locked {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "track is locked: {}",
            left_track_id
        )));
    }
    if !left_track_is_editable {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit requires a video, audio, or overlay track".to_owned(),
        ));
    }

    let left_duration_us = left_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "left clip has an invalid source range: {}",
            left_clip.id
        ))
    })?;
    let right_duration_us = right_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "right clip has an invalid source range: {}",
            right_clip.id
        ))
    })?;
    let left_end_us = left_clip
        .start_us
        .checked_add(left_duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("left clip timeline range overflows".to_owned())
        })?;
    if left_end_us != right_clip.start_us {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit clips must meet at one exact timeline cut".to_owned(),
        ));
    }

    let target_left_duration_us = i128::from(left_duration_us)
        .checked_add(i128::from(timeline_delta_us))
        .and_then(|duration| u64::try_from(duration).ok())
        .filter(|duration| *duration >= 100_000)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "roll edit would make the left clip shorter than 100 ms".to_owned(),
            )
        })?;
    let target_right_duration_us = i128::from(right_duration_us)
        .checked_sub(i128::from(timeline_delta_us))
        .and_then(|duration| u64::try_from(duration).ok())
        .filter(|duration| *duration >= 100_000)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "roll edit would make the right clip shorter than 100 ms".to_owned(),
            )
        })?;

    let left_source_duration_us =
        qicut_exact_source_duration_for_timeline_duration(&left_clip, target_left_duration_us)?;
    let right_source_duration_us =
        qicut_exact_source_duration_for_timeline_duration(&right_clip, target_right_duration_us)?;
    let left_source_out_us = left_clip
        .source_in_us
        .checked_add(left_source_duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("left clip source range overflows".to_owned())
        })?;
    let right_source_in_us = right_clip
        .source_out_us
        .checked_sub(right_source_duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "roll edit would move the right clip before its source start".to_owned(),
            )
        })?;

    let left_linked_ids =
        super::qicut_expand_linked_clip_ids(project, sequence_id, &[left_clip_id.to_owned()])?;
    let right_linked_ids =
        super::qicut_expand_linked_clip_ids(project, sequence_id, &[right_clip_id.to_owned()])?;
    let left_ids = left_linked_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    if right_linked_ids
        .iter()
        .any(|clip_id| left_ids.contains(clip_id.as_str()))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "roll edit left and right clips cannot share a link group".to_owned(),
        ));
    }

    let affected_ids = left_linked_ids
        .iter()
        .chain(&right_linked_ids)
        .map(String::as_str)
        .collect::<HashSet<_>>();
    for transition in project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
    {
        if affected_ids
            .iter()
            .any(|clip_id| super::qicut_transition_references_clip_id(transition, clip_id))
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "roll edit intersects transition-owned clips: {}",
                transition.id
            )));
        }
    }

    let mut changed_ids = super::qicut_apply_linked_clip_trim(
        project,
        left_clip_id.to_owned(),
        left_clip.source_in_us,
        left_source_out_us,
    )?;
    changed_ids.extend(super::qicut_apply_linked_clip_trim_start(
        project,
        right_clip_id.to_owned(),
        right_source_in_us,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

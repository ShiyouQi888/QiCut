//! QiCut range-based ripple editing over the shared project transaction model.

use std::collections::{HashMap, HashSet};

use qicut_project::QiCutProject;

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QiCutCoreError, qicut_apply_clip_split,
    qicut_expand_linked_clip_ids, qicut_fresh_clip_id, qicut_project_contains_id,
    qicut_transition_references_clip_id,
};

const QICUT_RANGE_EDGE_TOLERANCE_US: u64 = 1_000;
const QICUT_RANGE_BATCH_LIMIT: usize = 256;

pub(super) fn qicut_apply_cut_ranges(
    project: &mut QiCutProject,
    sequence_id: &str,
    ranges: Vec<(u64, u64)>,
) -> Result<Vec<String>, QiCutCoreError> {
    if ranges.is_empty() || ranges.len() > QICUT_RANGE_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "timeline range batch must contain 1-{QICUT_RANGE_BATCH_LIMIT} ranges"
        )));
    }
    if ranges.iter().any(|(start_us, end_us)| start_us >= end_us) {
        return Err(QiCutCoreError::InvalidOperation(
            "every timeline range must end after it starts".to_owned(),
        ));
    }

    let mut ranges = ranges;
    ranges.sort_by_key(|(start_us, end_us)| (*start_us, *end_us));
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (start_us, end_us) in ranges {
        if let Some(last) = merged.last_mut()
            && start_us <= last.1.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
        {
            last.1 = last.1.max(end_us);
        } else {
            merged.push((start_us, end_us));
        }
    }
    if merged.len() > QICUT_RANGE_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "timeline range batch exceeds the {QICUT_RANGE_BATCH_LIMIT}-range limit"
        )));
    }

    let mut changed_ids = Vec::new();
    for (start_us, end_us) in merged.into_iter().rev() {
        changed_ids.extend(qicut_apply_cut_range(
            project,
            sequence_id,
            start_us,
            end_us,
        )?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

pub(super) fn qicut_apply_cut_range(
    project: &mut QiCutProject,
    sequence_id: &str,
    start_us: u64,
    end_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let duration_us = end_us.checked_sub(start_us).ok_or_else(|| {
        QiCutCoreError::InvalidOperation("range end must be after range start".to_owned())
    })?;
    if duration_us <= QICUT_RANGE_EDGE_TOLERANCE_US {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline range must be wider than 1 ms".to_owned(),
        ));
    }

    let affected_clip_ids = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let mut affected = Vec::new();
        let mut sequence_end_us = 0_u64;
        let mut affects_any = false;
        for track in &sequence.tracks {
            sequence_end_us = sequence_end_us.max(
                track
                    .captions
                    .iter()
                    .map(|cue| cue.end_us)
                    .max()
                    .unwrap_or(0),
            );
            if !track.locked
                && track.captions.iter().any(|cue| {
                    cue.end_us > start_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                        && (cue.start_us >= end_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                            || (cue.start_us < end_us && cue.end_us > start_us))
                })
            {
                affects_any = true;
            }
            for clip in &track.clips {
                let clip_duration_us = clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip has an invalid source range: {}",
                        clip.id
                    ))
                })?;
                let clip_end_us = clip.start_us.checked_add(clip_duration_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip timeline range overflows: {}",
                        clip.id
                    ))
                })?;
                sequence_end_us = sequence_end_us.max(clip_end_us);
                if track.locked {
                    continue;
                }
                if clip_end_us > start_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                    && (clip.start_us >= end_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                        || (clip.start_us < end_us && clip_end_us > start_us))
                {
                    affected.push(clip.id.clone());
                    affects_any = true;
                }
            }
        }
        if end_us > sequence_end_us {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "range end {end_us} exceeds sequence duration {sequence_end_us}"
            )));
        }
        if !affects_any {
            return Err(QiCutCoreError::InvalidOperation(
                "timeline range does not affect any unlocked track".to_owned(),
            ));
        }
        if affected.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "timeline range affects more than {QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
            )));
        }
        affected
    };
    let transition_clip_ids =
        qicut_expand_linked_clip_ids(project, sequence_id, &affected_clip_ids)?;
    if project.transitions.iter().any(|transition| {
        transition.sequence_id == sequence_id
            && transition_clip_ids
                .iter()
                .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
    }) {
        return Err(QiCutCoreError::InvalidOperation(
            "range ripple cannot alter clips owned by a saved transition".to_owned(),
        ));
    }

    let mut changed_ids = vec![sequence_id.to_owned()];
    let mut reserved_clip_ids = HashSet::new();
    let mut reserved_caption_ids = HashSet::new();
    for boundary_us in [start_us, end_us] {
        let candidates = {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before splitting");
            let mut candidates = Vec::new();
            for track in &sequence.tracks {
                if track.locked {
                    continue;
                }
                for clip in &track.clips {
                    let clip_duration_us = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip has an invalid source range: {}",
                            clip.id
                        ))
                    })?;
                    let clip_end_us =
                        clip.start_us.checked_add(clip_duration_us).ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "clip timeline range overflows: {}",
                                clip.id
                            ))
                        })?;
                    if clip.start_us < boundary_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                        && clip_end_us > boundary_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                    {
                        candidates.push(clip.id.clone());
                    }
                }
            }
            candidates
        };

        for clip_id in candidates {
            let still_crosses_boundary = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
                })
                .and_then(|clip| {
                    clip.timeline_duration_us()
                        .and_then(|duration| clip.start_us.checked_add(duration))
                        .map(|end| {
                            clip.start_us
                                < boundary_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                                && end > boundary_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                        })
                })
                .unwrap_or(false);
            if !still_crosses_boundary {
                continue;
            }
            let right_clip_id = qicut_fresh_clip_id(project, &mut reserved_clip_ids)?;
            changed_ids.extend(qicut_apply_clip_split(
                project,
                clip_id,
                boundary_us,
                right_clip_id,
            )?);
        }
    }

    let mut split_caption_ids = HashMap::new();
    for track in project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before caption ID allocation")
        .tracks
        .iter()
        .filter(|track| !track.locked && track.kind == qicut_project::QiCutTrackKind::Captions)
    {
        for cue in &track.captions {
            if cue.start_us < start_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                && cue.end_us > end_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
            {
                let id =
                    qicut_fresh_range_caption_id(project, &track.id, &mut reserved_caption_ids)?;
                split_caption_ids.insert(cue.id.clone(), id);
            }
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before range editing");
    for track in &mut sequence.tracks {
        if track.locked {
            continue;
        }
        let mut kept_clips = Vec::with_capacity(track.clips.len());
        let mut track_changed = false;
        for mut clip in track.clips.drain(..) {
            let clip_duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip has an invalid source range: {}",
                    clip.id
                ))
            })?;
            let clip_end_us = clip.start_us.checked_add(clip_duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip timeline range overflows: {}",
                    clip.id
                ))
            })?;
            if clip_end_us <= start_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US) {
                kept_clips.push(clip);
            } else if clip.start_us >= end_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US) {
                clip.start_us = clip.start_us.checked_sub(duration_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "range ripple would move clip before the sequence start: {}",
                        clip.id
                    ))
                })?;
                changed_ids.push(clip.id.clone());
                track_changed = true;
                kept_clips.push(clip);
            } else if clip.start_us >= start_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                && clip_end_us <= end_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
            {
                changed_ids.push(clip.id.clone());
                track_changed = true;
            } else {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "range boundary could not be mapped exactly for clip {}",
                    clip.id
                )));
            }
        }
        track.clips = kept_clips;
        if track_changed {
            changed_ids.push(track.id.clone());
        }

        if track.kind == qicut_project::QiCutTrackKind::Captions {
            let mut kept_cues = Vec::with_capacity(track.captions.len());
            let mut cues_changed = false;
            for mut cue in track.captions.drain(..) {
                if cue.end_us <= start_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US) {
                    kept_cues.push(cue);
                } else if cue.start_us >= end_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US) {
                    cue.start_us = cue.start_us.checked_sub(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "range ripple would move caption before the sequence start: {}",
                            cue.id
                        ))
                    })?;
                    cue.end_us = cue.end_us.checked_sub(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "range ripple would move caption before the sequence start: {}",
                            cue.id
                        ))
                    })?;
                    changed_ids.push(cue.id.clone());
                    cues_changed = true;
                    kept_cues.push(cue);
                } else if cue.start_us < start_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                    && cue.end_us > end_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                {
                    let mut right_cue = cue.clone();
                    cue.end_us = start_us;
                    right_cue.start_us = end_us.checked_sub(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "range duration exceeds its end time".to_owned(),
                        )
                    })?;
                    right_cue.end_us =
                        right_cue.end_us.checked_sub(duration_us).ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "range ripple would move caption before the sequence start: {}",
                                cue.id
                            ))
                        })?;
                    right_cue.id = split_caption_ids.remove(&cue.id).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "could not allocate a stable ID for split caption {}",
                            cue.id
                        ))
                    })?;
                    changed_ids.extend([cue.id.clone(), right_cue.id.clone()]);
                    cues_changed = true;
                    if cue.end_us > cue.start_us {
                        kept_cues.push(cue);
                    }
                    kept_cues.push(right_cue);
                } else if cue.start_us >= start_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US)
                    && cue.end_us <= end_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US)
                {
                    changed_ids.push(cue.id.clone());
                    cues_changed = true;
                } else if cue.start_us < start_us.saturating_sub(QICUT_RANGE_EDGE_TOLERANCE_US) {
                    cue.end_us = start_us;
                    if cue.end_us > cue.start_us {
                        changed_ids.push(cue.id.clone());
                        cues_changed = true;
                        kept_cues.push(cue);
                    } else {
                        changed_ids.push(cue.id.clone());
                        cues_changed = true;
                    }
                } else if cue.end_us > end_us.saturating_add(QICUT_RANGE_EDGE_TOLERANCE_US) {
                    cue.start_us = start_us;
                    cue.end_us = cue.end_us.checked_sub(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "range ripple would move caption before the sequence start: {}",
                            cue.id
                        ))
                    })?;
                    if cue.end_us > cue.start_us {
                        changed_ids.push(cue.id.clone());
                        cues_changed = true;
                        kept_cues.push(cue);
                    } else {
                        changed_ids.push(cue.id.clone());
                        cues_changed = true;
                    }
                } else {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "range boundary could not be mapped exactly for caption {}",
                        cue.id
                    )));
                }
            }
            track.captions = kept_cues;
            if cues_changed {
                changed_ids.push(track.id.clone());
            }
        }
    }

    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_fresh_range_caption_id(
    project: &QiCutProject,
    track_id: &str,
    reserved_ids: &mut HashSet<String>,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_usize;
    loop {
        let candidate = qicut_project::qicut_caption_cue_id(track_id, ordinal);
        if !qicut_project_contains_id(project, &candidate) && !reserved_ids.contains(&candidate) {
            reserved_ids.insert(candidate.clone());
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not generate a unique caption ID for timeline range edit".to_owned(),
            )
        })?;
    }
}

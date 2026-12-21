//! OpenFilm-compatible settlement for riders carried into same-lane overlaps.

use std::collections::{HashMap, HashSet};

use qicut_project::{QiCutProject, QiCutSequence, QiCutTrack, QiCutTrackKind};

use super::{
    QiCutClipMoveTarget, QiCutCoreError, qicut_apply_clip_moves, qicut_apply_clip_moves_to_track,
    qicut_transition_references_clip_id,
};

const QICUT_SETTLE_TOUCH_US: u64 = 1_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QiCutTimelineRiderTrackPreview {
    pub clip_id: String,
    pub source_track_id: String,
    pub destination_track_id: String,
    pub destination_track_index: usize,
    pub creates_track: bool,
}

pub(super) fn qicut_plan_rider_track_preview(
    project: &QiCutProject,
    sequence_id: &str,
    selected_targets: &[QiCutClipMoveTarget],
    planned_targets: &[QiCutClipMoveTarget],
    destination_track_id: Option<&str>,
    linkage: bool,
) -> Result<Vec<QiCutTimelineRiderTrackPreview>, QiCutCoreError> {
    if !linkage || selected_targets.is_empty() || planned_targets.is_empty() {
        return Ok(Vec::new());
    }

    let rider_ids = super::qicut_timeline_linkage::qicut_planned_carried_rider_ids(
        project,
        sequence_id,
        selected_targets,
        planned_targets,
    )?;
    if rider_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rider_id_set = rider_ids.iter().map(String::as_str).collect::<HashSet<_>>();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut original_tracks = HashMap::with_capacity(rider_ids.len());
    for track in &sequence.tracks {
        for clip in &track.clips {
            if rider_id_set.contains(clip.id.as_str()) {
                original_tracks.insert(clip.id.clone(), track.id.clone());
            }
        }
    }

    let selected_ids = selected_targets
        .iter()
        .map(|target| target.clip_id.as_str())
        .collect::<HashSet<_>>();
    let selected_planned_targets = planned_targets
        .iter()
        .filter(|target| selected_ids.contains(target.clip_id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if selected_planned_targets.len() != selected_targets.len() {
        return Err(QiCutCoreError::InvalidOperation(
            "rider preview plan omitted a selected clip".to_owned(),
        ));
    }

    let mut preview_project = project.clone();
    qicut_apply_clip_moves(
        &mut preview_project,
        sequence_id.to_owned(),
        planned_targets.to_vec(),
    )?;
    if let Some(destination_track_id) = destination_track_id {
        qicut_apply_clip_moves_to_track(
            &mut preview_project,
            sequence_id.to_owned(),
            destination_track_id.to_owned(),
            selected_planned_targets,
            false,
        )?;
    }
    qicut_settle_rider_conflicts(&mut preview_project, sequence_id, &rider_ids)?;

    let original_track_ids = sequence
        .tracks
        .iter()
        .map(|track| track.id.as_str())
        .collect::<HashSet<_>>();
    let preview_sequence = preview_project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("preview sequence is preserved");
    let mut preview_locations = HashMap::with_capacity(rider_ids.len());
    for (track_index, track) in preview_sequence.tracks.iter().enumerate() {
        for clip in &track.clips {
            if rider_id_set.contains(clip.id.as_str()) {
                preview_locations.insert(clip.id.clone(), (track_index, track.id.clone()));
            }
        }
    }
    let mut previews = Vec::new();
    for clip_id in rider_ids {
        let Some(source_track_id) = original_tracks.get(&clip_id) else {
            continue;
        };
        let Some((destination_track_index, destination_track_id)) = preview_locations.get(&clip_id)
        else {
            continue;
        };
        if source_track_id == destination_track_id {
            continue;
        }
        previews.push(QiCutTimelineRiderTrackPreview {
            clip_id,
            source_track_id: source_track_id.clone(),
            destination_track_id: destination_track_id.clone(),
            destination_track_index: *destination_track_index,
            creates_track: !original_track_ids.contains(destination_track_id.as_str()),
        });
    }
    Ok(previews)
}

pub(super) fn qicut_settle_rider_conflicts(
    project: &mut QiCutProject,
    sequence_id: &str,
    moved_rider_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    if moved_rider_ids.is_empty() {
        return Ok(Vec::new());
    }

    let sequence_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut staged = project.sequences[sequence_index].clone();
    let main_track_id = staged
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
        .map(|track| track.id.clone());
    let original_track_ids = staged
        .tracks
        .iter()
        .map(|track| track.id.clone())
        .collect::<Vec<_>>();
    let moved = moved_rider_ids.iter().cloned().collect::<HashSet<_>>();
    let mut reserved_ids = HashSet::new();
    let mut changed_ids = Vec::new();

    for track_id in original_track_ids {
        let Some(track_index) = staged.tracks.iter().position(|track| track.id == track_id) else {
            continue;
        };
        let track = &staged.tracks[track_index];
        if track.locked
            || track.kind == QiCutTrackKind::Captions
            || main_track_id.as_deref() == Some(track.id.as_str())
        {
            continue;
        }

        let mut clips = track.clips.iter().collect::<Vec<_>>();
        clips.sort_by_key(|clip| clip.start_us);
        let ordered_ids = clips
            .into_iter()
            .map(|clip| clip.id.clone())
            .collect::<Vec<_>>();
        let mut kept = Vec::<String>::new();

        for clip_id in ordered_ids {
            if !staged
                .tracks
                .iter()
                .find(|track| track.id == track_id)
                .is_some_and(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            {
                continue;
            }
            let clip = qicut_settle_find_clip(&staged, &clip_id)
                .cloned()
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let clip_end_us = qicut_settle_clip_end(&clip)?;
            let mut hits = Vec::new();
            for kept_id in &kept {
                if let Some(kept_clip) = qicut_settle_find_clip(&staged, kept_id) {
                    let kept_end_us = qicut_settle_clip_end(kept_clip)?;
                    if qicut_settle_overlaps(
                        clip.start_us,
                        clip_end_us,
                        kept_clip.start_us,
                        kept_end_us,
                    ) {
                        hits.push(kept_id.clone());
                    }
                }
            }

            let going = if moved.contains(&clip_id) && !hits.is_empty() {
                vec![clip_id.clone()]
            } else {
                hits.into_iter()
                    .filter(|hit_id| moved.contains(hit_id))
                    .collect::<Vec<_>>()
            };
            for going_id in &going {
                let (from_track_id, to_track_id) = qicut_settle_relocate(
                    project,
                    sequence_id,
                    &mut staged,
                    going_id,
                    main_track_id.as_deref(),
                    &mut reserved_ids,
                )?;
                kept.retain(|kept_id| kept_id != going_id);
                if !changed_ids.iter().any(|changed_id| changed_id == going_id) {
                    changed_ids.push(going_id.clone());
                }
                for changed_track_id in [from_track_id, to_track_id] {
                    if !changed_ids
                        .iter()
                        .any(|changed_id| changed_id == &changed_track_id)
                    {
                        changed_ids.push(changed_track_id);
                    }
                }
            }
            if !going.contains(&clip_id) {
                kept.push(clip_id);
            }
        }
    }

    if !changed_ids.is_empty() {
        changed_ids.push(sequence_id.to_owned());
        changed_ids.sort();
        changed_ids.dedup();
        project.sequences[sequence_index] = staged;
    }
    Ok(changed_ids)
}

fn qicut_settle_relocate(
    project: &QiCutProject,
    sequence_id: &str,
    sequence: &mut QiCutSequence,
    clip_id: &str,
    main_track_id: Option<&str>,
    reserved_ids: &mut HashSet<String>,
) -> Result<(String, String), QiCutCoreError> {
    let source_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let source_track_id = sequence.tracks[source_track_index].id.clone();
    let source_kind = sequence.tracks[source_track_index].kind;
    let clip = sequence.tracks[source_track_index]
        .clips
        .iter()
        .find(|clip| clip.id == clip_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let clip_end_us = qicut_settle_clip_end(&clip)?;
    let transition_owns_clip = project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
        .any(|transition| qicut_transition_references_clip_id(transition, clip_id));
    if transition_owns_clip {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "rides-on-footage settlement cannot move transition-owned clip: {clip_id}"
        )));
    }

    let mut candidates = sequence
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            track.id != source_track_id
                && main_track_id != Some(track.id.as_str())
                && track.enabled
                && !track.locked
                && qicut_settle_same_media_kind(source_kind, track.kind)
                && !qicut_settle_transition_owns_track(project, sequence_id, &track.id)
                && !track.clips.iter().any(|candidate| {
                    qicut_settle_clip_end(candidate).is_ok_and(|candidate_end_us| {
                        qicut_settle_overlaps(
                            clip.start_us,
                            clip_end_us,
                            candidate.start_us,
                            candidate_end_us,
                        )
                    })
                })
        })
        .map(|(index, track)| (index, track.id.clone()))
        .collect::<Vec<_>>();
    let source_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == source_track_id)
        .expect("source track remains in the staged sequence");
    candidates.sort_by_key(|(index, _)| {
        (
            index.abs_diff(source_index),
            if source_kind == QiCutTrackKind::Audio {
                usize::MAX - index
            } else {
                *index
            },
        )
    });

    if let Some((_, destination_track_id)) = candidates.first() {
        qicut_settle_move_clip(sequence, &source_track_id, destination_track_id, clip_id)?;
        return Ok((source_track_id, destination_track_id.clone()));
    }

    let track_id = qicut_settle_fresh_track_id(project, reserved_ids)?;
    let track_name = match source_kind {
        QiCutTrackKind::Audio => "QiCut Settled Audio",
        QiCutTrackKind::Overlay => "QiCut Settled Overlay",
        QiCutTrackKind::Video => "QiCut Settled Video",
        QiCutTrackKind::Captions => {
            return Err(QiCutCoreError::InvalidOperation(
                "caption cues cannot be settled as media riders".to_owned(),
            ));
        }
    };
    let mut track = QiCutTrack {
        id: track_id.clone(),
        name: track_name.to_owned(),
        kind: source_kind,
        audio_role_override: None,
        enabled: true,
        muted: false,
        audio_gain: 1.0,
        audio_pan: 0.0,
        locked: false,
        collapsed: false,
        timeline_height_px: None,
        clips: Vec::new(),
        captions: Vec::new(),
        caption_header: None,
        caption_language: None,
        caption_label: None,
        caption_notes: Vec::new(),
        caption_regions: Vec::new(),
        caption_styles: Vec::new(),
    };
    let clip = qicut_settle_remove_clip(sequence, &source_track_id, clip_id)?;
    track.clips.push(clip);
    let insertion_index = source_index + 1;
    sequence.tracks.insert(insertion_index, track);
    Ok((source_track_id, track_id))
}

fn qicut_settle_move_clip(
    sequence: &mut QiCutSequence,
    source_track_id: &str,
    destination_track_id: &str,
    clip_id: &str,
) -> Result<(), QiCutCoreError> {
    let clip = qicut_settle_remove_clip(sequence, source_track_id, clip_id)?;
    let destination = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == destination_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(destination_track_id.to_owned()))?;
    destination.clips.push(clip);
    Ok(())
}

fn qicut_settle_remove_clip(
    sequence: &mut QiCutSequence,
    track_id: &str,
    clip_id: &str,
) -> Result<qicut_project::QiCutClip, QiCutCoreError> {
    let track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(track_id.to_owned()))?;
    let clip_index = track
        .clips
        .iter()
        .position(|clip| clip.id == clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    Ok(track.clips.remove(clip_index))
}

fn qicut_settle_fresh_track_id(
    project: &QiCutProject,
    reserved_ids: &mut HashSet<String>,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("qicut-settle-track-{ordinal}");
        if !super::qicut_project_contains_id(project, &candidate)
            && reserved_ids.insert(candidate.clone())
        {
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not allocate a unique QiCut settlement track ID".to_owned(),
            )
        })?;
    }
}

fn qicut_settle_find_clip<'a>(
    sequence: &'a QiCutSequence,
    clip_id: &str,
) -> Option<&'a qicut_project::QiCutClip> {
    sequence
        .tracks
        .iter()
        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
}

fn qicut_settle_clip_end(clip: &qicut_project::QiCutClip) -> Result<u64, QiCutCoreError> {
    let duration_us = clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "settlement clip has an invalid timeline duration: {}",
            clip.id
        ))
    })?;
    clip.start_us.checked_add(duration_us).ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "settlement clip timeline range overflows: {}",
            clip.id
        ))
    })
}

fn qicut_settle_overlaps(a_start_us: u64, a_end_us: u64, b_start_us: u64, b_end_us: u64) -> bool {
    a_start_us < b_end_us.saturating_sub(QICUT_SETTLE_TOUCH_US)
        && a_end_us > b_start_us.saturating_add(QICUT_SETTLE_TOUCH_US)
}

fn qicut_settle_same_media_kind(left: QiCutTrackKind, right: QiCutTrackKind) -> bool {
    match left {
        QiCutTrackKind::Audio => right == QiCutTrackKind::Audio,
        QiCutTrackKind::Video | QiCutTrackKind::Overlay => {
            matches!(right, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
        }
        QiCutTrackKind::Captions => false,
    }
}

fn qicut_settle_transition_owns_track(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
) -> bool {
    project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
        .any(|transition| {
            transition.white_overlay_track_id.as_deref() == Some(track_id)
                || transition.split.as_ref().is_some_and(|split| {
                    split.head_track_id == track_id
                        || split
                            .linked_splits
                            .iter()
                            .any(|linked| linked.head_track_id == track_id)
                })
        })
}

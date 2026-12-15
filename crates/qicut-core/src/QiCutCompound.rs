//! Native compound-clip operations for editable nested QiCut timelines.

use std::collections::HashSet;

use qicut_project::{
    QiCutClip, QiCutClipSource, QiCutComposition, QiCutCompositionTimelineTrackOrigin,
    QiCutProject, QiCutRational, QiCutSequence, QiCutTimelineMarkerAnchor, QiCutTrackKind,
};

use super::{QiCutCoreError, qicut_project_contains_id, qicut_transition_references_clip_id};

pub(super) fn qicut_compound_timeline_clips(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    composition_id: &str,
    nested_sequence_id: &str,
    compound_clip_id: &str,
    name: String,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > 999 {
        return Err(QiCutCoreError::InvalidOperation(
            "compound selection must contain 1 to 999 clips".to_owned(),
        ));
    }
    let mut selected_ids = HashSet::with_capacity(clip_ids.len());
    if clip_ids
        .iter()
        .any(|clip_id| !selected_ids.insert(clip_id.as_str()))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "compound selection contains duplicate clip IDs".to_owned(),
        ));
    }
    let source_sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;

    for clip_id in &selected_ids {
        if !source_sequence
            .tracks
            .iter()
            .any(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
        {
            return Err(QiCutCoreError::NotFound((*clip_id).to_owned()));
        }
    }

    let selected_link_groups = source_sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| selected_ids.contains(clip.id.as_str()))
        .filter_map(|clip| clip.link_group_id.as_deref())
        .collect::<HashSet<_>>();
    let mut expanded_ids = selected_ids
        .iter()
        .map(|clip_id| (*clip_id).to_owned())
        .collect::<HashSet<_>>();
    for clip in source_sequence.tracks.iter().flat_map(|track| &track.clips) {
        if clip
            .link_group_id
            .as_deref()
            .is_some_and(|group_id| selected_link_groups.contains(group_id))
        {
            expanded_ids.insert(clip.id.clone());
        }
    }
    if expanded_ids.len() > 999 {
        return Err(QiCutCoreError::InvalidOperation(
            "linked compound selection expands beyond the 999 clip limit".to_owned(),
        ));
    }

    let mut selected_track_indices = Vec::new();
    let mut start_us = u64::MAX;
    let mut end_us = 0_u64;
    let mut has_visual = false;
    let mut has_audio = false;
    for (track_index, track) in source_sequence.tracks.iter().enumerate() {
        let selected = track
            .clips
            .iter()
            .filter(|clip| expanded_ids.contains(&clip.id))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            continue;
        }
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "cannot compound clips on locked track {}",
                track.id
            )));
        }
        match track.kind {
            QiCutTrackKind::Video | QiCutTrackKind::Overlay => has_visual = true,
            QiCutTrackKind::Audio => has_audio = true,
            QiCutTrackKind::Captions => {
                return Err(QiCutCoreError::InvalidOperation(
                    "caption lanes cannot contain compound source clips".to_owned(),
                ));
            }
        }
        selected_track_indices.push(track_index);
        for clip in selected {
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip {} has an invalid source range or playback rate",
                    clip.id
                ))
            })?;
            start_us = start_us.min(clip.start_us);
            end_us = end_us.max(clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!("clip {} exceeds the time range", clip.id))
            })?);
            if project
                .transitions
                .iter()
                .any(|transition| qicut_transition_references_clip_id(transition, &clip.id))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip {} is owned by a timeline transition and cannot be compounded yet",
                    clip.id
                )));
            }
        }
    }
    let duration_us = end_us
        .checked_sub(start_us)
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "compound selection has no positive duration".to_owned(),
            )
        })?;

    if source_sequence
        .tracks
        .iter()
        .filter(|track| track.kind == QiCutTrackKind::Captions)
        .flat_map(|track| &track.captions)
        .any(|cue| cue.start_us < end_us && cue.end_us > start_us)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "move or trim overlapping caption cues before compounding this range".to_owned(),
        ));
    }
    for annotation in project
        .review_annotations
        .iter()
        .filter(|annotation| annotation.sequence_id == sequence_id)
    {
        let annotation_end = annotation.end_us.unwrap_or(annotation.start_us);
        let overlaps = annotation.start_us < end_us && annotation_end > start_us
            || (annotation.start_us == annotation_end
                && annotation.start_us >= start_us
                && annotation.start_us < end_us);
        let contained = annotation.start_us >= start_us && annotation_end <= end_us;
        if overlaps && !contained {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "review annotation {} crosses the compound boundary",
                annotation.id
            )));
        }
    }

    let mut reserved_ids = HashSet::new();
    for id in [composition_id, nested_sequence_id, compound_clip_id] {
        if qicut_project_contains_id(project, id) || !reserved_ids.insert(id.to_owned()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "compound ID is already in use: {id}"
            )));
        }
    }
    let mut nested_tracks = Vec::with_capacity(selected_track_indices.len());
    let mut track_origins = Vec::with_capacity(selected_track_indices.len());
    for source_track_index in selected_track_indices.iter().copied() {
        let source_track = &source_sequence.tracks[source_track_index];
        let nested_track_id = qicut_fresh_id(project, &mut reserved_ids, "QiCutCompoundTrack")?;
        let mut nested_track = source_track.clone();
        nested_track.id.clone_from(&nested_track_id);
        nested_track
            .clips
            .retain(|clip| expanded_ids.contains(&clip.id));
        for clip in &mut nested_track.clips {
            clip.start_us = clip.start_us.checked_sub(start_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation("compound clip start underflow".to_owned())
            })?;
        }
        nested_track
            .clips
            .sort_by_key(|clip| (clip.start_us, clip.id.clone()));
        nested_tracks.push(nested_track);
        track_origins.push(QiCutCompositionTimelineTrackOrigin {
            timeline_track_id: nested_track_id,
            source_track_id: source_track.id.clone(),
            source_track_index,
        });
    }

    let mut nested_sequence = QiCutSequence {
        id: nested_sequence_id.to_owned(),
        name: name.clone(),
        width: source_sequence.width,
        height: source_sequence.height,
        frame_rate: source_sequence.frame_rate,
        audio_sample_rate: source_sequence.audio_sample_rate,
        tracks: nested_tracks,
        markers: Vec::new(),
    };
    let composition = QiCutComposition {
        id: composition_id.to_owned(),
        name: name.clone(),
        width: source_sequence.width,
        height: source_sequence.height,
        duration_us,
        layers: Vec::new(),
        source_document_path: None,
        timeline_sequence_id: Some(nested_sequence_id.to_owned()),
        provenance: None,
        timeline_track_origins: track_origins,
    };

    let link_group_id = if has_visual && has_audio {
        Some(qicut_fresh_id(
            project,
            &mut reserved_ids,
            "QiCutCompoundLink",
        )?)
    } else {
        None
    };
    let primary_track_index = selected_track_indices
        .iter()
        .copied()
        .find(|index| {
            let track = &source_sequence.tracks[*index];
            track.enabled
                && if has_visual {
                    matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                } else {
                    track.kind == QiCutTrackKind::Audio
                }
        })
        .or_else(|| {
            selected_track_indices.iter().copied().find(|index| {
                if has_visual {
                    matches!(
                        source_sequence.tracks[*index].kind,
                        QiCutTrackKind::Video | QiCutTrackKind::Overlay
                    )
                } else {
                    source_sequence.tracks[*index].kind == QiCutTrackKind::Audio
                }
            })
        })
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("compound destination lane is missing".to_owned())
        })?;
    let primary_clip = qicut_compound_source_clip(
        compound_clip_id.to_owned(),
        composition_id,
        start_us,
        duration_us,
        link_group_id.clone(),
    );
    let audio_clip = if has_visual && has_audio {
        let audio_track_index = selected_track_indices
            .iter()
            .copied()
            .find(|index| {
                let track = &source_sequence.tracks[*index];
                track.kind == QiCutTrackKind::Audio && track.enabled
            })
            .or_else(|| {
                selected_track_indices
                    .iter()
                    .copied()
                    .find(|index| source_sequence.tracks[*index].kind == QiCutTrackKind::Audio)
            })
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("compound audio lane is missing".to_owned())
            })?;
        let audio_clip_id = qicut_fresh_id(project, &mut reserved_ids, "QiCutCompoundAudio")?;
        Some((
            audio_track_index,
            qicut_compound_source_clip(
                audio_clip_id,
                composition_id,
                start_us,
                duration_us,
                link_group_id,
            ),
        ))
    } else {
        None
    };

    let source_sequence_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let source_sequence = &mut project.sequences[source_sequence_index];
    let mut changed_ids = vec![
        sequence_id.to_owned(),
        nested_sequence_id.to_owned(),
        composition_id.to_owned(),
        compound_clip_id.to_owned(),
    ];
    changed_ids.extend(nested_sequence.tracks.iter().map(|track| track.id.clone()));
    changed_ids.extend(expanded_ids.iter().cloned());
    for track in &mut source_sequence.tracks {
        track.clips.retain(|clip| !expanded_ids.contains(&clip.id));
    }
    source_sequence.tracks[primary_track_index]
        .clips
        .push(primary_clip.clone());
    changed_ids.push(source_sequence.tracks[primary_track_index].id.clone());
    if let Some((audio_track_index, audio_clip)) = audio_clip {
        source_sequence.tracks[audio_track_index]
            .clips
            .push(audio_clip.clone());
        changed_ids.push(audio_clip.id);
        changed_ids.push(source_sequence.tracks[audio_track_index].id.clone());
    }
    for track in &mut source_sequence.tracks {
        track
            .clips
            .sort_by_key(|clip| (clip.start_us, clip.id.clone()));
    }

    let mut remaining_markers = Vec::new();
    for mut marker in std::mem::take(&mut source_sequence.markers) {
        let should_move = match &mut marker.anchor {
            QiCutTimelineMarkerAnchor::Sequence { time_us } => {
                if *time_us >= start_us && *time_us < end_us {
                    *time_us -= start_us;
                    true
                } else {
                    false
                }
            }
            QiCutTimelineMarkerAnchor::Clip { clip_id, .. } => expanded_ids.contains(clip_id),
        };
        if should_move {
            changed_ids.push(marker.id.clone());
            nested_sequence.markers.push(marker);
        } else {
            remaining_markers.push(marker);
        }
    }
    source_sequence.markers = remaining_markers;
    for annotation in project
        .review_annotations
        .iter_mut()
        .filter(|annotation| annotation.sequence_id == sequence_id)
    {
        let annotation_end = annotation.end_us.unwrap_or(annotation.start_us);
        if annotation.start_us >= start_us && annotation_end <= end_us {
            annotation.sequence_id = nested_sequence_id.to_owned();
            annotation.start_us -= start_us;
            annotation.end_us = annotation.end_us.map(|time| time - start_us);
            changed_ids.push(annotation.id.clone());
        }
    }
    project.compositions.push(composition);
    project.sequences.push(nested_sequence);
    changed_ids.push(primary_clip.id);
    Ok(changed_ids)
}

pub(super) fn qicut_dissolve_compound_clip(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_id: &str,
) -> Result<Vec<String>, QiCutCoreError> {
    let source_sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let selected_clip = source_sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let QiCutClipSource::Composition { composition_id } = &selected_clip.source else {
        return Err(QiCutCoreError::InvalidOperation(
            "selected clip is not a compound composition".to_owned(),
        ));
    };
    if project
        .transitions
        .iter()
        .any(|transition| qicut_transition_references_clip_id(transition, clip_id))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "remove the compound clip's timeline transition before dissolving it".to_owned(),
        ));
    }
    let composition = project
        .compositions
        .iter()
        .find(|composition| composition.id == *composition_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
    let nested_sequence_id = composition.timeline_sequence_id.clone().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(
            "selected composition is layer-based and has no editable nested timeline".to_owned(),
        )
    })?;
    if !composition.layers.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "move composition overlay layers before dissolving this compound clip".to_owned(),
        ));
    }
    let nested_sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == nested_sequence_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(nested_sequence_id.clone()))?;
    if project
        .transitions
        .iter()
        .any(|transition| transition.sequence_id == nested_sequence_id)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "remove nested timeline transitions before dissolving this compound clip".to_owned(),
        ));
    }
    if !qicut_is_unmodified_compound_clip(&selected_clip, &composition) {
        return Err(QiCutCoreError::InvalidOperation(
            "reset the compound clip's outer trim, effects, animation, and transform before dissolving it".to_owned(),
        ));
    }

    let outer_clips = source_sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| {
            clip.id == clip_id
                || selected_clip
                    .link_group_id
                    .as_deref()
                    .is_some_and(|group_id| clip.link_group_id.as_deref() == Some(group_id))
        })
        .cloned()
        .collect::<Vec<_>>();
    if outer_clips.iter().any(|clip| {
        !matches!(&clip.source, QiCutClipSource::Composition { composition_id: id } if id == composition_id)
            || !qicut_is_unmodified_compound_clip(clip, &composition)
            || clip.start_us != selected_clip.start_us
    }) {
        return Err(QiCutCoreError::InvalidOperation(
            "all linked compound picture and audio clips must still reference the same unmodified composition".to_owned(),
        ));
    }
    if outer_clips.iter().any(|clip| {
        project
            .transitions
            .iter()
            .any(|transition| qicut_transition_references_clip_id(transition, &clip.id))
    }) {
        return Err(QiCutCoreError::InvalidOperation(
            "remove transitions from every linked compound picture/audio clip before dissolving it"
                .to_owned(),
        ));
    }
    if source_sequence.tracks.iter().any(|track| {
        track.locked
            && track
                .clips
                .iter()
                .any(|clip| outer_clips.iter().any(|outer| outer.id == clip.id))
    }) {
        return Err(QiCutCoreError::InvalidOperation(
            "unlock every compound picture/audio lane before dissolving it".to_owned(),
        ));
    }
    for (owner_sequence, track) in project
        .sequences
        .iter()
        .flat_map(|sequence| sequence.tracks.iter().map(move |track| (sequence, track)))
    {
        for clip in &track.clips {
            if matches!(&clip.source, QiCutClipSource::Composition { composition_id: id } if id == composition_id)
                && (owner_sequence.id != sequence_id
                    || !outer_clips.iter().any(|outer| outer.id == clip.id))
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "dissolve the other references to this compound composition first".to_owned(),
                ));
            }
        }
    }
    let outer_start_us = selected_clip.start_us;
    let mut restored_tracks = nested_sequence.tracks.clone();
    for track in &mut restored_tracks {
        for clip in &mut track.clips {
            clip.start_us = clip.start_us.checked_add(outer_start_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "restoring clip {} would exceed the supported time range",
                    clip.id
                ))
            })?;
        }
    }
    let mut changed_ids = vec![
        sequence_id.to_owned(),
        nested_sequence_id.clone(),
        composition_id.clone(),
    ];

    for annotation in project
        .review_annotations
        .iter_mut()
        .filter(|annotation| annotation.sequence_id == nested_sequence_id)
    {
        annotation.sequence_id = sequence_id.to_owned();
        annotation.start_us = annotation
            .start_us
            .checked_add(outer_start_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "restoring review annotation {} would exceed the supported time range",
                    annotation.id
                ))
            })?;
        annotation.end_us = match annotation.end_us {
            Some(time) => Some(time.checked_add(outer_start_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation("review range overflow".to_owned())
            })?),
            None => None,
        };
        changed_ids.push(annotation.id.clone());
    }
    for marker in &mut restored_tracks {
        marker
            .clips
            .sort_by_key(|clip| (clip.start_us, clip.id.clone()));
    }
    let mut restored_markers = nested_sequence.markers.clone();
    for marker in &mut restored_markers {
        if let QiCutTimelineMarkerAnchor::Sequence { time_us } = &mut marker.anchor {
            *time_us = time_us.checked_add(outer_start_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "restoring timeline marker {} would exceed the supported time range",
                    marker.id
                ))
            })?;
        }
    }
    changed_ids.extend(nested_sequence.tracks.iter().flat_map(|track| {
        std::iter::once(track.id.clone()).chain(track.clips.iter().map(|clip| clip.id.clone()))
    }));
    changed_ids.extend(restored_markers.iter().map(|marker| marker.id.clone()));

    let mut track_insertions = Vec::new();
    let mut restored_clip_batches = Vec::<(String, Vec<QiCutClip>)>::new();
    let mut track_replacements = Vec::new();
    let mut reserved_track_ids = HashSet::new();
    for (nested_index, mut nested_track) in restored_tracks.into_iter().enumerate() {
        let origin = composition
            .timeline_track_origins
            .iter()
            .find(|origin| origin.timeline_track_id == nested_sequence.tracks[nested_index].id);
        let (source_track_id, source_track_index) = origin.map_or_else(
            || {
                (
                    nested_track.id.clone(),
                    source_sequence.tracks.len() + nested_index,
                )
            },
            |origin| (origin.source_track_id.clone(), origin.source_track_index),
        );
        if source_sequence
            .tracks
            .iter()
            .any(|track| track.id == source_track_id)
        {
            let track = source_sequence
                .tracks
                .iter()
                .find(|track| track.id == source_track_id)
                .expect("track existence was checked");
            if track.locked || track.kind != nested_track.kind {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "original track {source_track_id} is locked or has changed kind"
                )));
            }
            let has_unselected_content = track
                .clips
                .iter()
                .any(|clip| !outer_clips.iter().any(|outer| outer.id == clip.id));
            let mut current_track_state = track.clone();
            current_track_state.id.clone_from(&nested_track.id);
            current_track_state.clips.clear();
            let mut nested_track_state = nested_track.clone();
            nested_track_state.clips.clear();
            if !has_unselected_content {
                nested_track.id.clone_from(&source_track_id);
                track_replacements.push((source_track_id, nested_track));
            } else if current_track_state == nested_track_state {
                restored_clip_batches
                    .push((source_track_id, std::mem::take(&mut nested_track.clips)));
            } else {
                nested_track.id =
                    qicut_fresh_id(project, &mut reserved_track_ids, "QiCutDissolvedTrack")?;
                let clips = std::mem::take(&mut nested_track.clips);
                track_insertions.push((source_track_index.saturating_add(1), nested_track, clips));
            }
        } else {
            nested_track.id = source_track_id;
            let clips = std::mem::take(&mut nested_track.clips);
            track_insertions.push((source_track_index, nested_track, clips));
        }
    }

    project.sequences.remove(
        project
            .sequences
            .iter()
            .position(|sequence| sequence.id == nested_sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(nested_sequence_id.clone()))?,
    );
    project
        .compositions
        .retain(|candidate| candidate.id != *composition_id);
    let source_sequence_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    for (_, track, _) in &mut track_insertions {
        if qicut_project_contains_id(project, &track.id)
            || !reserved_track_ids.insert(track.id.clone())
        {
            track.id = qicut_fresh_id(project, &mut reserved_track_ids, "QiCutDissolvedTrack")?;
        }
    }
    let source_sequence = &mut project.sequences[source_sequence_index];
    for track in &mut source_sequence.tracks {
        track
            .clips
            .retain(|clip| !outer_clips.iter().any(|outer| outer.id == clip.id));
    }
    for (track_id, replacement) in track_replacements {
        let track = source_sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .expect("restored destination track was validated");
        changed_ids.push(track_id);
        *track = replacement;
    }
    for (track_id, clips) in restored_clip_batches {
        let track = source_sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .expect("restored destination track was validated");
        changed_ids.push(track_id);
        for clip in clips {
            changed_ids.push(clip.id.clone());
            track.clips.push(clip);
        }
    }
    track_insertions.sort_by_key(|(index, _, _)| *index);
    for (source_index, mut track, clips) in track_insertions {
        let track_id = track.id.clone();
        track.clips = clips;
        changed_ids.push(track_id);
        source_sequence
            .tracks
            .insert(source_index.min(source_sequence.tracks.len()), track);
    }
    source_sequence.markers.extend(restored_markers);
    source_sequence
        .markers
        .sort_by_key(|marker| match &marker.anchor {
            QiCutTimelineMarkerAnchor::Sequence { time_us } => *time_us,
            QiCutTimelineMarkerAnchor::Clip { source_time_us, .. } => *source_time_us,
        });
    for track in &mut source_sequence.tracks {
        track
            .clips
            .sort_by_key(|clip| (clip.start_us, clip.id.clone()));
    }
    changed_ids.extend(outer_clips.into_iter().map(|clip| clip.id));
    Ok(changed_ids)
}

fn qicut_compound_source_clip(
    clip_id: String,
    composition_id: &str,
    start_us: u64,
    duration_us: u64,
    link_group_id: Option<String>,
) -> QiCutClip {
    QiCutClip {
        id: clip_id,
        link_group_id,
        source: QiCutClipSource::Composition {
            composition_id: composition_id.to_owned(),
        },
        start_us,
        source_in_us: 0,
        source_out_us: duration_us,
        playback_rate: QiCutRational::ONE,
        enabled: true,
        audio_gain: 1.0,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: 0,
        visual_fade_out_us: 0,
        visual_fade_origin_duration_us: 0,
        visual_fade_offset_us: 0,
        visual: Default::default(),
        animations: Vec::new(),
        motion_presets: Vec::new(),
        animation_offset_us: 0,
    }
}

fn qicut_is_unmodified_compound_clip(clip: &QiCutClip, composition: &QiCutComposition) -> bool {
    clip.source_in_us == 0
        && clip.source_out_us == composition.duration_us
        && clip.playback_rate == QiCutRational::ONE
        && clip.enabled
        && clip.audio_gain == 1.0
        && clip.audio_pan == 0.0
        && clip.audio_fade_in_us == 0
        && clip.audio_fade_out_us == 0
        && clip.audio_fade_origin_duration_us == 0
        && clip.audio_fade_offset_us == 0
        && clip.visual_fade_in_us == 0
        && clip.visual_fade_out_us == 0
        && clip.visual_fade_origin_duration_us == 0
        && clip.visual_fade_offset_us == 0
        && clip.visual == Default::default()
        && clip.animations.is_empty()
        && clip.motion_presets.is_empty()
        && clip.animation_offset_us == 0
}

fn qicut_fresh_id(
    project: &QiCutProject,
    reserved_ids: &mut HashSet<String>,
    prefix: &str,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("{prefix}_{ordinal}");
        if !qicut_project_contains_id(project, &candidate) && reserved_ids.insert(candidate.clone())
        {
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("could not generate a unique compound ID".to_owned())
        })?;
    }
}

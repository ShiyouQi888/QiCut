//! QiCut timeline clipboard capture and place-mode paste operations.

use std::collections::{BTreeMap, HashMap, HashSet};

use qicut_project::{
    QiCutCaptionCue, QiCutClip, QiCutClipSource, QiCutEffect, QiCutProject, QiCutTrackKind,
};

use super::{
    QICUT_EDIT_CLIP_BATCH_LIMIT, QICUT_TIMELINE_CLIPBOARD_BYTE_LIMIT, QiCutClipMoveTarget,
    QiCutCoreError, QiCutTimelineClipboard, QiCutTimelineClipboardCaption,
    QiCutTimelineClipboardItem, QiCutTimelinePasteMode, qicut_apply_clip_moves,
    qicut_apply_clip_split, qicut_project_contains_id,
};

/// Capture selected timeline clips with stable source IDs and cut-restoration snapshots.
pub fn qicut_timeline_clipboard(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
) -> Result<QiCutTimelineClipboard, QiCutCoreError> {
    qicut_timeline_clipboard_with_captions(project, sequence_id, clip_ids, &[])
}

/// Capture selected clips and native caption cues with stable IDs and cut-restoration snapshots.
pub fn qicut_timeline_clipboard_with_captions(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    caption_ids: &[String],
) -> Result<QiCutTimelineClipboard, QiCutCoreError> {
    if clip_ids.is_empty() && caption_ids.is_empty()
        || clip_ids.len() + caption_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT
    {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "timeline clipboard must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips or caption cues"
        )));
    }
    let mut requested = HashSet::with_capacity(clip_ids.len() + caption_ids.len());
    if clip_ids
        .iter()
        .chain(caption_ids)
        .any(|id| !requested.insert(id.as_str()))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline clipboard contains duplicate object IDs".to_owned(),
        ));
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut items = Vec::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        let (track_index, track) = sequence
            .tracks
            .iter()
            .enumerate()
            .find_map(|(track_index, track)| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == *clip_id)
                    .map(|clip| (track_index, (track, clip)))
            })
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let (track, clip) = track;
        items.push(QiCutTimelineClipboardItem {
            clip_id: clip.id.clone(),
            track_id: track.id.clone(),
            track_kind: Some(track.kind),
            track_name: Some(track.name.clone()),
            track_ordinal: Some(
                sequence.tracks[..track_index]
                    .iter()
                    .filter(|candidate| candidate.kind == track.kind)
                    .count(),
            ),
            start_us: clip.start_us,
            snapshot: clip.clone(),
        });
    }
    let mut captions = Vec::with_capacity(caption_ids.len());
    for caption_id in caption_ids {
        let (track_index, track, cue) = sequence
            .tracks
            .iter()
            .enumerate()
            .find_map(|(track_index, track)| {
                track
                    .captions
                    .iter()
                    .find(|cue| cue.id == *caption_id)
                    .map(|cue| (track_index, track, cue))
            })
            .ok_or_else(|| QiCutCoreError::NotFound(caption_id.clone()))?;
        if track.kind != QiCutTrackKind::Captions {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "caption cue {caption_id} is not on a captions track"
            )));
        }
        captions.push(QiCutTimelineClipboardCaption {
            caption_id: cue.id.clone(),
            track_id: track.id.clone(),
            track_kind: Some(track.kind),
            track_name: Some(track.name.clone()),
            track_ordinal: Some(
                sequence.tracks[..track_index]
                    .iter()
                    .filter(|candidate| candidate.kind == track.kind)
                    .count(),
            ),
            start_us: cue.start_us,
            snapshot: cue.clone(),
            caption_styles: track.caption_styles.clone(),
        });
    }
    items.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.track_id.cmp(&right.track_id))
            .then_with(|| left.clip_id.cmp(&right.clip_id))
    });
    captions.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.track_id.cmp(&right.track_id))
            .then_with(|| left.caption_id.cmp(&right.caption_id))
    });
    let clipboard = QiCutTimelineClipboard {
        project_id: project.project_id.clone(),
        sequence_id: sequence_id.to_owned(),
        items,
        captions,
    };
    if serde_json::to_vec(&clipboard)?.len() > QICUT_TIMELINE_CLIPBOARD_BYTE_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(
            "selected clips exceed the 16 MiB QiCut clipboard limit".to_owned(),
        ));
    }
    Ok(clipboard)
}

#[derive(Clone)]
struct QiCutPreparedPasteClip {
    clip: QiCutClip,
    original_link_group_id: Option<String>,
    destination_track_id: String,
}

#[derive(Clone)]
struct QiCutPreparedPasteCaption {
    cue: QiCutCaptionCue,
    destination_track_id: String,
    caption_styles: Vec<String>,
}

pub(super) fn qicut_apply_timeline_clipboard_paste(
    project: &mut QiCutProject,
    sequence_id: String,
    clipboard: QiCutTimelineClipboard,
    at_us: u64,
    target_track_id: Option<String>,
    mode: QiCutTimelinePasteMode,
) -> Result<Vec<String>, QiCutCoreError> {
    let same_project = clipboard.project_id == project.project_id;
    let clipboard_object_count = clipboard.items.len() + clipboard.captions.len();
    if clipboard_object_count == 0 || clipboard_object_count > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "timeline paste must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips or caption cues"
        )));
    }
    if serde_json::to_vec(&clipboard)?.len() > QICUT_TIMELINE_CLIPBOARD_BYTE_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(
            "clipboard exceeds the 16 MiB QiCut clipboard limit".to_owned(),
        ));
    }
    if !same_project {
        for item in &clipboard.items {
            let dependency_exists = match &item.snapshot.source {
                QiCutClipSource::Asset { asset_id } => {
                    project.assets.iter().any(|asset| asset.id == *asset_id)
                }
                QiCutClipSource::Composition { composition_id } => project
                    .compositions
                    .iter()
                    .any(|composition| composition.id == *composition_id),
            };
            if !dependency_exists {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "cross-project paste requires the source media or composition to be registered in the destination project: {}",
                    item.clip_id
                )));
            }
            for lut_id in item
                .snapshot
                .visual
                .effects
                .iter()
                .filter_map(|effect| match effect {
                    QiCutEffect::Lut3d { lut_id }
                    | QiCutEffect::ColorInputTransform { lut_id }
                    | QiCutEffect::ColorOutputTransform { lut_id } => Some(lut_id),
                    _ => None,
                })
            {
                if !project.luts.iter().any(|lut| lut.id == *lut_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "cross-project paste requires LUT '{lut_id}' to be registered in the destination project"
                    )));
                }
            }
        }
    }
    let sequence_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    let sequence = &project.sequences[sequence_index];
    let mut copied_ids = HashSet::with_capacity(clipboard_object_count);
    let mut source_track_ids = HashSet::with_capacity(clipboard.items.len());
    let mut source_caption_track_ids = HashSet::with_capacity(clipboard.captions.len());
    let mut source_clip_kind = None;
    let mut source_clip_kinds_conflict = false;
    let mut base_start_us = u64::MAX;
    for item in &clipboard.items {
        if item.clip_id.is_empty()
            || item.clip_id.len() > 128
            || item.snapshot.id != item.clip_id
            || !copied_ids.insert(item.clip_id.clone())
        {
            return Err(QiCutCoreError::InvalidOperation(
                "timeline clipboard has an invalid or duplicate clip ID".to_owned(),
            ));
        }
        base_start_us = base_start_us.min(item.start_us);
        source_track_ids.insert(item.track_id.as_str());
        if let Some(kind) = item.track_kind {
            if source_clip_kind.is_some_and(|existing| existing != kind) {
                source_clip_kinds_conflict = true;
            } else {
                source_clip_kind = Some(kind);
            }
        }
    }
    for item in &clipboard.captions {
        if item.caption_id.is_empty()
            || item.caption_id.len() > 128
            || item.snapshot.id != item.caption_id
            || item.snapshot.start_us != item.start_us
            || item.snapshot.end_us <= item.snapshot.start_us
            || !copied_ids.insert(item.caption_id.clone())
        {
            return Err(QiCutCoreError::InvalidOperation(
                "timeline clipboard has an invalid or duplicate caption ID".to_owned(),
            ));
        }
        base_start_us = base_start_us.min(item.start_us);
        source_caption_track_ids.insert(item.track_id.as_str());
    }
    let (forced_track_id, forced_caption_track_id) = match target_track_id {
        Some(track_id) if !clipboard.items.is_empty() && clipboard.captions.is_empty() => {
            if source_track_ids.len() != 1 || source_clip_kinds_conflict {
                return Err(QiCutCoreError::InvalidOperation(
                    "a target track can only be supplied for a single-lane clipboard".to_owned(),
                ));
            }
            (Some(track_id), None)
        }
        Some(track_id) if clipboard.items.is_empty() => {
            if source_caption_track_ids.len() != 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a target track can only be supplied for a single-lane clipboard".to_owned(),
                ));
            }
            (None, Some(track_id))
        }
        Some(_) => {
            return Err(QiCutCoreError::InvalidOperation(
                "a target track cannot be selected for a mixed clip and caption clipboard"
                    .to_owned(),
            ));
        }
        None => (None, None),
    };
    let mut prepared = Vec::with_capacity(clipboard.items.len());
    for item in clipboard.items {
        let live = same_project
            .then(|| {
                project.sequences.iter().find_map(|source_sequence| {
                    source_sequence.tracks.iter().find_map(|track| {
                        track
                            .clips
                            .iter()
                            .find(|clip| clip.id == item.clip_id)
                            .map(|clip| (track, clip))
                    })
                })
            })
            .flatten();
        let (source_track_id, source_clip) = match live {
            Some((track, clip)) => (track.id.clone(), clip.clone()),
            None => (
                if same_project {
                    item.track_id.clone()
                } else {
                    String::new()
                },
                item.snapshot,
            ),
        };
        let track = qicut_resolve_destination_track(
            sequence,
            &source_track_id,
            item.track_kind,
            item.track_name.as_deref(),
            item.track_ordinal,
            forced_track_id.as_deref(),
        )
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "no compatible destination lane for source track {}",
                item.track_id
            ))
        })?;
        let destination_track_id = track.id.clone();
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        if track.kind == QiCutTrackKind::Captions {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "media clips cannot be pasted onto a captions track: {}",
                track.id
            )));
        }
        let offset_us = item.start_us.checked_sub(base_start_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("invalid clipboard timing".to_owned())
        })?;
        let start_us = at_us.checked_add(offset_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "pasted clip time exceeds the supported range".to_owned(),
            )
        })?;
        let duration_us = source_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clipboard clip has an invalid source range: {}",
                item.clip_id
            ))
        })?;
        if duration_us == 0 || start_us.checked_add(duration_us).is_none() {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "pasted clip has an invalid timeline range: {}",
                item.clip_id
            )));
        }
        prepared.push(QiCutPreparedPasteClip {
            original_link_group_id: source_clip.link_group_id.clone(),
            clip: QiCutClip {
                id: String::new(),
                start_us,
                link_group_id: source_clip.link_group_id.clone(),
                ..source_clip
            },
            destination_track_id,
        });
    }

    let mut prepared_captions = Vec::with_capacity(clipboard.captions.len());
    for item in clipboard.captions {
        let live = same_project
            .then(|| {
                project.sequences.iter().find_map(|source_sequence| {
                    source_sequence.tracks.iter().find_map(|track| {
                        track
                            .captions
                            .iter()
                            .find(|cue| cue.id == item.caption_id)
                            .map(|cue| (track, cue))
                    })
                })
            })
            .flatten();
        let (source_track_id, source_cue, caption_styles) = match live {
            Some((track, cue)) => (track.id.clone(), cue.clone(), track.caption_styles.clone()),
            None => (
                if same_project {
                    item.track_id.clone()
                } else {
                    String::new()
                },
                item.snapshot,
                item.caption_styles,
            ),
        };
        let track = qicut_resolve_destination_track(
            sequence,
            &source_track_id,
            Some(QiCutTrackKind::Captions),
            item.track_name.as_deref(),
            item.track_ordinal,
            forced_caption_track_id.as_deref(),
        )
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "no compatible destination caption lane for source track {}",
                item.track_id
            ))
        })?;
        let destination_track_id = track.id.clone();
        if track.kind != QiCutTrackKind::Captions {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "caption cues cannot be pasted onto a non-caption track: {}",
                track.id
            )));
        }
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let offset_us = item.start_us.checked_sub(base_start_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("invalid clipboard timing".to_owned())
        })?;
        let start_us = at_us.checked_add(offset_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "pasted caption time exceeds the supported range".to_owned(),
            )
        })?;
        let duration_us = source_cue
            .end_us
            .checked_sub(source_cue.start_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clipboard caption has an invalid time range: {}",
                    item.caption_id
                ))
            })?;
        let end_us = start_us.checked_add(duration_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "pasted caption end exceeds the supported range".to_owned(),
            )
        })?;
        prepared_captions.push(QiCutPreparedPasteCaption {
            cue: QiCutCaptionCue {
                start_us,
                end_us,
                ..source_cue
            },
            destination_track_id,
            caption_styles,
        });
    }

    let mut object_ids = HashSet::new();
    let mut existing_link_ids = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.link_group_id.as_deref())
        .map(str::to_owned)
        .collect::<HashSet<_>>();
    let mut by_track = BTreeMap::<String, Vec<usize>>::new();
    for (index, item) in prepared.iter().enumerate() {
        by_track
            .entry(item.destination_track_id.clone())
            .or_default()
            .push(index);
    }
    let mut new_track_batches = Vec::<(qicut_project::QiCutTrack, Vec<usize>, usize, usize)>::new();
    let mut track_id_by_item = prepared
        .iter()
        .map(|item| item.destination_track_id.clone())
        .collect::<Vec<_>>();
    let mut new_track_ids = Vec::new();
    for (track_id, indexes) in by_track {
        if mode == QiCutTimelinePasteMode::Insert {
            continue;
        }
        let source_track_index = sequence
            .tracks
            .iter()
            .position(|candidate| candidate.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        let mut group_is_taken = false;
        for (position, index) in indexes.iter().enumerate() {
            let clip = &prepared[*index].clip;
            for existing in &track.clips {
                if qicut_clip_ranges_overlap(clip, existing)? {
                    group_is_taken = true;
                    break;
                }
            }
            if group_is_taken {
                break;
            }
            for other_index in &indexes[..position] {
                if qicut_clip_ranges_overlap(clip, &prepared[*other_index].clip)? {
                    group_is_taken = true;
                    break;
                }
            }
            if group_is_taken {
                break;
            }
        }
        if !group_is_taken {
            continue;
        }
        let mut ordered_indexes = indexes;
        ordered_indexes.sort_by(|left, right| {
            prepared[*left]
                .clip
                .start_us
                .cmp(&prepared[*right].clip.start_us)
                .then_with(|| prepared[*left].clip.id.cmp(&prepared[*right].clip.id))
        });
        let mut overflow_rows = Vec::<Vec<usize>>::new();
        for index in ordered_indexes {
            let mut row_index = None;
            for (candidate_index, row) in overflow_rows.iter().enumerate() {
                let mut overlaps = false;
                for other_index in row {
                    if qicut_clip_ranges_overlap(
                        &prepared[index].clip,
                        &prepared[*other_index].clip,
                    )? {
                        overlaps = true;
                        break;
                    }
                }
                if !overlaps {
                    row_index = Some(candidate_index);
                    break;
                }
            }
            if let Some(row_index) = row_index {
                overflow_rows[row_index].push(index);
            } else {
                overflow_rows.push(vec![index]);
            }
        }
        for (row_order, row) in overflow_rows.into_iter().enumerate() {
            let new_track_id = qicut_fresh_project_id(project, &mut object_ids, "paste-track")?;
            let ordinal = row_order + 1;
            let new_track = qicut_project::QiCutTrack {
                id: new_track_id.clone(),
                name: format!("{} Copy {ordinal}", track.name),
                kind: track.kind,
                enabled: true,
                muted: false,
                audio_gain: track.audio_gain,
                audio_pan: track.audio_pan,
                locked: false,
                timeline_height_px: track.timeline_height_px,
                collapsed: track.collapsed,
                audio_role_override: track.audio_role_override,
                clips: Vec::new(),
                captions: Vec::new(),
                caption_header: None,
                caption_language: None,
                caption_label: None,
                caption_notes: Vec::new(),
                caption_regions: Vec::new(),
                caption_styles: Vec::new(),
            };
            for index in &row {
                track_id_by_item[*index] = new_track_id.clone();
            }
            new_track_ids.push(new_track_id);
            new_track_batches.push((new_track, row, source_track_index, row_order));
        }
    }

    let mut room_changed_ids = Vec::new();
    if mode == QiCutTimelinePasteMode::Insert {
        let mut insert_track_ids = track_id_by_item.clone();
        for item in &prepared_captions {
            if !insert_track_ids.contains(&item.destination_track_id) {
                insert_track_ids.push(item.destination_track_id.clone());
            }
        }
        room_changed_ids = qicut_apply_timeline_insert_room(
            project,
            &sequence_id,
            &insert_track_ids,
            &prepared,
            &prepared_captions,
            at_us,
            &mut object_ids,
        )?;
    }

    let mut copies_per_link = HashMap::<String, usize>::new();
    for item in &prepared {
        if let Some(group_id) = item.original_link_group_id.as_ref() {
            *copies_per_link.entry(group_id.clone()).or_default() += 1;
        }
    }
    let mut copied_links = HashMap::<String, String>::new();
    let mut pasted_ids = Vec::with_capacity(prepared.len());
    for item in &mut prepared {
        item.clip.id = qicut_fresh_project_id(project, &mut object_ids, "paste-clip")?;
        item.clip.link_group_id = match item.original_link_group_id.as_ref() {
            Some(group_id) if copies_per_link.get(group_id).copied().unwrap_or_default() >= 2 => {
                if let Some(copy_group) = copied_links.get(group_id) {
                    Some(copy_group.clone())
                } else {
                    let copy_group = qicut_fresh_link_group_id(
                        project,
                        &mut object_ids,
                        &mut existing_link_ids,
                    )?;
                    copied_links.insert(group_id.clone(), copy_group.clone());
                    Some(copy_group)
                }
            }
            _ => None,
        };
        pasted_ids.push(item.clip.id.clone());
    }

    for item in &mut prepared_captions {
        item.cue.id = qicut_fresh_project_id(project, &mut object_ids, "paste-caption")?;
    }
    let pasted_caption_ids = prepared_captions
        .iter()
        .map(|item| item.cue.id.clone())
        .collect::<Vec<_>>();

    let sequence = &mut project.sequences[sequence_index];
    new_track_batches.sort_by(|left, right| {
        right
            .2
            .cmp(&left.2)
            .then_with(|| right.3.cmp(&left.3))
            .then_with(|| left.0.id.cmp(&right.0.id))
    });
    for (mut track, indexes, source_track_index, _) in new_track_batches {
        track.clips.extend(
            indexes
                .into_iter()
                .map(|index| prepared[index].clip.clone()),
        );
        let insertion_index = if track.kind == QiCutTrackKind::Audio {
            source_track_index + 1
        } else {
            source_track_index
        };
        sequence.tracks.insert(insertion_index, track);
    }
    for (index, item) in prepared.into_iter().enumerate() {
        let destination_id = &track_id_by_item[index];
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| &track.id == destination_id)
            .ok_or_else(|| QiCutCoreError::NotFound(destination_id.clone()))?;
        if !new_track_ids.contains(destination_id) {
            track.clips.push(item.clip);
        }
    }

    for item in prepared_captions {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == item.destination_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(item.destination_track_id.clone()))?;
        for style in item.caption_styles {
            if !track.caption_styles.contains(&style) {
                track.caption_styles.push(style);
            }
        }
        track.captions.push(item.cue);
    }

    let mut changed_ids = Vec::with_capacity(
        1 + track_id_by_item.len() + pasted_ids.len() + pasted_caption_ids.len(),
    );
    changed_ids.push(sequence_id);
    for track_id in track_id_by_item.into_iter().chain(new_track_ids) {
        if !changed_ids.contains(&track_id) {
            changed_ids.push(track_id);
        }
    }
    changed_ids.extend(room_changed_ids);
    changed_ids.extend(pasted_caption_ids);
    changed_ids.extend(pasted_ids);
    Ok(changed_ids)
}

fn qicut_apply_timeline_insert_room(
    project: &mut QiCutProject,
    sequence_id: &str,
    destination_track_ids: &[String],
    prepared: &[QiCutPreparedPasteClip],
    prepared_captions: &[QiCutPreparedPasteCaption],
    at_us: u64,
    reserved_ids: &mut HashSet<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    let clip_end_us = prepared.iter().try_fold(at_us, |end_us, item| {
        let duration_us = item.clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clipboard clip has an invalid source range: {}",
                item.clip.id
            ))
        })?;
        let clip_end_us = item.clip.start_us.checked_add(duration_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "pasted clip end exceeds the supported timeline range".to_owned(),
            )
        })?;
        Ok::<u64, QiCutCoreError>(end_us.max(clip_end_us))
    })?;
    let end_us = prepared_captions
        .iter()
        .fold(clip_end_us, |end_us, item| end_us.max(item.cue.end_us));
    let room_us = end_us.checked_sub(at_us).ok_or_else(|| {
        QiCutCoreError::InvalidOperation("paste insert range is invalid".to_owned())
    })?;
    if room_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "paste insert range must have positive duration".to_owned(),
        ));
    }
    let destination_tracks = destination_track_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let split_roots = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let mut linked_groups = HashSet::new();
        let mut roots = Vec::new();
        for track in &sequence.tracks {
            if !destination_tracks.contains(track.id.as_str()) {
                continue;
            }
            for clip in &track.clips {
                let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "track contains an invalid clip range: {}",
                        clip.id
                    ))
                })?;
                let clip_end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "track contains an overflowing clip range: {}",
                        clip.id
                    ))
                })?;
                if at_us <= clip.start_us.saturating_add(10_000)
                    || at_us >= clip_end_us.saturating_sub(10_000)
                {
                    continue;
                }
                match clip.link_group_id.as_ref() {
                    Some(group_id) if linked_groups.insert(group_id.clone()) => {
                        roots.push(clip.id.clone());
                    }
                    Some(_) => {}
                    None => roots.push(clip.id.clone()),
                }
            }
        }
        roots
    };
    let caption_split_roots = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let mut roots = Vec::new();
        for track in &sequence.tracks {
            if !destination_tracks.contains(track.id.as_str())
                || track.kind != QiCutTrackKind::Captions
            {
                continue;
            }
            for cue in &track.captions {
                if at_us > cue.start_us.saturating_add(10_000)
                    && at_us < cue.end_us.saturating_sub(10_000)
                {
                    roots.push((track.id.clone(), cue.clone()));
                }
            }
        }
        roots
    };

    let mut changed_ids = Vec::new();
    for clip_id in split_roots {
        let right_clip_id = qicut_fresh_project_id(project, reserved_ids, "paste-split")?;
        changed_ids.extend(qicut_apply_clip_split(
            project,
            clip_id,
            at_us,
            right_clip_id,
        )?);
    }
    for (track_id, cue) in caption_split_roots {
        let right_id = qicut_fresh_project_id(project, reserved_ids, "paste-caption-split")?;
        let sequence = project
            .sequences
            .iter_mut()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        let cue_index = track
            .captions
            .iter()
            .position(|existing| existing.id == cue.id)
            .ok_or_else(|| QiCutCoreError::NotFound(cue.id.clone()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {track_id}"
            )));
        }
        let original_end_us = track.captions[cue_index].end_us;
        track.captions[cue_index].end_us = at_us;
        let right_cue = QiCutCaptionCue {
            id: right_id.clone(),
            start_us: at_us,
            end_us: original_end_us,
            ..cue
        };
        track.captions.push(right_cue);
        changed_ids.push(track_id);
        changed_ids.push(right_id);
    }

    let move_targets = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let threshold_us = at_us.saturating_sub(10_000);
        let mut seen = HashSet::new();
        let mut targets = Vec::new();
        for track in &sequence.tracks {
            if !destination_tracks.contains(track.id.as_str()) {
                continue;
            }
            for clip in &track.clips {
                if clip.start_us < threshold_us || !seen.insert(clip.id.as_str()) {
                    continue;
                }
                let start_us = clip.start_us.checked_add(room_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "insert ripple exceeds the supported timeline range: {}",
                        clip.id
                    ))
                })?;
                targets.push(QiCutClipMoveTarget {
                    clip_id: clip.id.clone(),
                    start_us,
                });
            }
        }
        targets
    };
    let caption_move_targets = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let threshold_us = at_us.saturating_sub(10_000);
        let mut targets = Vec::new();
        for track in &sequence.tracks {
            if !destination_tracks.contains(track.id.as_str())
                || track.kind != QiCutTrackKind::Captions
            {
                continue;
            }
            for cue in &track.captions {
                if cue.start_us < threshold_us {
                    continue;
                }
                let start_us = cue.start_us.checked_add(room_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "insert ripple exceeds the supported timeline range: {}",
                        cue.id
                    ))
                })?;
                let end_us = cue.end_us.checked_add(room_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "insert ripple exceeds the supported timeline range: {}",
                        cue.id
                    ))
                })?;
                targets.push((track.id.clone(), cue.id.clone(), start_us, end_us));
            }
        }
        targets
    };
    if move_targets.len() + caption_move_targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "insert ripple affects more than {QICUT_EDIT_CLIP_BATCH_LIMIT} direct clips or captions"
        )));
    }
    if !move_targets.is_empty() {
        changed_ids.extend(qicut_apply_clip_moves(
            project,
            sequence_id.to_owned(),
            move_targets,
        )?);
    }
    for (track_id, caption_id, start_us, end_us) in caption_move_targets {
        let sequence = project
            .sequences
            .iter_mut()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {track_id}"
            )));
        }
        let cue = track
            .captions
            .iter_mut()
            .find(|cue| cue.id == caption_id)
            .ok_or_else(|| QiCutCoreError::NotFound(caption_id.clone()))?;
        cue.start_us = start_us;
        cue.end_us = end_us;
        changed_ids.push(caption_id);
    }
    Ok(changed_ids)
}

fn qicut_resolve_destination_track<'a>(
    sequence: &'a qicut_project::QiCutSequence,
    source_track_id: &str,
    source_kind: Option<QiCutTrackKind>,
    source_name: Option<&str>,
    source_ordinal: Option<usize>,
    target_track_id: Option<&str>,
) -> Option<&'a qicut_project::QiCutTrack> {
    let is_compatible =
        |track: &&qicut_project::QiCutTrack| source_kind.is_none_or(|kind| track.kind == kind);
    if let Some(target_track_id) = target_track_id {
        return sequence.tracks.iter().find(|track| {
            track.id == target_track_id && source_kind.is_none_or(|kind| track.kind == kind)
        });
    }
    sequence
        .tracks
        .iter()
        .find(|track| track.id == source_track_id)
        .or_else(|| {
            source_name.and_then(|name| {
                sequence.tracks.iter().find(|track| {
                    track.name == name && source_kind.is_none_or(|kind| track.kind == kind)
                })
            })
        })
        .or_else(|| {
            let kind = source_kind?;
            sequence
                .tracks
                .iter()
                .filter(|track| track.kind == kind)
                .nth(source_ordinal.unwrap_or_default())
        })
        .filter(|track| is_compatible(track))
}

fn qicut_timeline_ranges_overlap(start_a: u64, end_a: u64, start_b: u64, end_b: u64) -> bool {
    start_a < end_b.saturating_sub(10_000) && end_a > start_b.saturating_add(10_000)
}

fn qicut_clip_ranges_overlap(left: &QiCutClip, right: &QiCutClip) -> Result<bool, QiCutCoreError> {
    let left_end = left
        .timeline_duration_us()
        .and_then(|duration| left.start_us.checked_add(duration))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid timeline range: {}",
                left.id
            ))
        })?;
    let right_end = right
        .timeline_duration_us()
        .and_then(|duration| right.start_us.checked_add(duration))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid timeline range: {}",
                right.id
            ))
        })?;
    Ok(qicut_timeline_ranges_overlap(
        left.start_us,
        left_end,
        right.start_us,
        right_end,
    ))
}

fn qicut_fresh_project_id(
    project: &QiCutProject,
    reserved: &mut HashSet<String>,
    purpose: &str,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("qicut-{purpose}-{ordinal}");
        if !qicut_project_contains_id(project, &candidate) && reserved.insert(candidate.clone()) {
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "could not allocate a unique QiCut {purpose} ID"
            ))
        })?;
    }
}

fn qicut_fresh_link_group_id(
    project: &QiCutProject,
    reserved: &mut HashSet<String>,
    existing_link_ids: &mut HashSet<String>,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("qicut-paste-link-{ordinal}");
        if !qicut_project_contains_id(project, &candidate)
            && !existing_link_ids.contains(&candidate)
            && reserved.insert(candidate.clone())
        {
            existing_link_ids.insert(candidate.clone());
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not allocate a unique QiCut paste link ID".to_owned(),
            )
        })?;
    }
}

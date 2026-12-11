//! Track lifecycle edits for QiCut sequences, including cleanup of clip-owned state.

use std::collections::{HashMap, HashSet};

use qicut_project::{QiCutProject, QiCutTimelineMarkerAnchor};

use super::{QiCutCoreError, qicut_timeline_transitions};

pub(super) fn qicut_delete_track(
    project: &mut QiCutProject,
    sequence_id: String,
    track_id: String,
) -> Result<Vec<String>, QiCutCoreError> {
    let (clip_ids, mut link_group_ids, original_clip_links) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        if sequence.tracks.len() <= 1 {
            return Err(QiCutCoreError::InvalidOperation(
                "a sequence must retain at least one track".to_owned(),
            ));
        }
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {track_id}"
            )));
        }
        let clip_ids = track
            .clips
            .iter()
            .map(|clip| clip.id.clone())
            .collect::<Vec<_>>();
        let link_group_ids = track
            .clips
            .iter()
            .filter_map(|clip| clip.link_group_id.clone())
            .collect::<HashSet<_>>();
        let original_clip_links = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .map(|clip| (clip.id.clone(), clip.link_group_id.clone()))
            .collect::<HashMap<_, _>>();
        (clip_ids, link_group_ids, original_clip_links)
    };

    let mut changed_ids =
        qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(project, &clip_ids)?;
    let clips_after_transition_cleanup = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id.as_str())
        .collect::<HashSet<_>>();
    let mut removed_clip_ids = clip_ids.iter().cloned().collect::<HashSet<_>>();
    for (clip_id, link_group_id) in &original_clip_links {
        if !clips_after_transition_cleanup.contains(clip_id.as_str()) {
            removed_clip_ids.insert(clip_id.clone());
            if let Some(link_group_id) = link_group_id {
                link_group_ids.insert(link_group_id.clone());
            }
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    let removed_clip_refs = removed_clip_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let markers_before = sequence.markers.len();
    let removed_marker_ids = sequence
        .markers
        .iter()
        .filter(|marker| {
            matches!(
                &marker.anchor,
                QiCutTimelineMarkerAnchor::Clip { clip_id, .. }
                    if removed_clip_refs.contains(clip_id.as_str())
            )
        })
        .map(|marker| marker.id.clone())
        .collect::<Vec<_>>();
    sequence.markers.retain(|marker| {
        !matches!(
            &marker.anchor,
            QiCutTimelineMarkerAnchor::Clip { clip_id, .. }
                if removed_clip_refs.contains(clip_id.as_str())
        )
    });
    if sequence.markers.len() != markers_before {
        changed_ids.extend(removed_marker_ids);
    }

    for link_group_id in &link_group_ids {
        let remaining_count = sequence
            .tracks
            .iter()
            .filter(|track| track.id != track_id)
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.link_group_id.as_ref() == Some(link_group_id))
            .count();
        if remaining_count == 1 {
            for track in sequence
                .tracks
                .iter_mut()
                .filter(|track| track.id != track_id)
            {
                let mut cleared = false;
                for clip in &mut track.clips {
                    if clip.link_group_id.as_ref() == Some(link_group_id) {
                        clip.link_group_id = None;
                        cleared = true;
                    }
                }
                if cleared {
                    changed_ids.push(track.id.clone());
                }
            }
        }
    }

    if let Some(index) = sequence
        .tracks
        .iter()
        .position(|track| track.id == track_id)
    {
        sequence.tracks.remove(index);
    }
    changed_ids.extend(removed_clip_ids);
    changed_ids.extend([sequence_id, track_id]);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

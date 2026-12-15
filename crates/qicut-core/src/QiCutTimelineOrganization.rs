//! Conservative timeline lane compaction shared by QiCut native UI and MCP.

use std::collections::{BTreeSet, HashSet};

use qicut_project::{QiCutClip, QiCutProject, QiCutSequence, QiCutTrack, QiCutTrackKind};

use super::QiCutCoreError;

#[derive(Clone)]
struct QiCutOrganizationClip {
    clip: QiCutClip,
    start_us: u64,
    end_us: u64,
}

pub(super) fn qicut_organize_tracks(
    project: &mut QiCutProject,
    sequence_id: &str,
    protected_track_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    if protected_track_ids.len() > 2048 {
        return Err(QiCutCoreError::InvalidOperation(
            "track organization accepts at most 2048 protected track IDs".to_owned(),
        ));
    }
    let protected_track_ids = protected_track_ids.iter().collect::<HashSet<_>>();
    if !project
        .sequences
        .iter()
        .any(|sequence| sequence.id == sequence_id)
    {
        return Err(QiCutCoreError::NotFound(sequence_id.to_owned()));
    }
    let mut transition_protected_clip_ids = HashSet::new();
    for transition in project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
    {
        transition_protected_clip_ids.insert(transition.first_clip_id.clone());
        transition_protected_clip_ids.extend(transition.second_clip_id.iter().cloned());
        transition_protected_clip_ids.extend(transition.white_overlay_clip_id.iter().cloned());
        transition_protected_clip_ids.extend(
            transition
                .fade_targets
                .iter()
                .map(|target| target.clip_id.clone()),
        );
        if let Some(split) = &transition.split {
            for clip in [
                Some(&split.original_clip),
                Some(&split.expected_head_clip),
                Some(&split.expected_rest_clip),
                split.original_first_clip.as_ref(),
                split.expected_first_clip.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                transition_protected_clip_ids.insert(clip.id.clone());
            }
            for state in &split.ripple_clips {
                transition_protected_clip_ids.insert(state.original_clip.id.clone());
                transition_protected_clip_ids.insert(state.expected_clip.id.clone());
            }
            for state in &split.linked_splits {
                transition_protected_clip_ids.insert(state.original_clip.id.clone());
                transition_protected_clip_ids.insert(state.expected_head_clip.id.clone());
                transition_protected_clip_ids.insert(state.expected_rest_clip.id.clone());
            }
            for state in &split.linked_outgoing_moves {
                transition_protected_clip_ids.insert(state.original_clip.id.clone());
                transition_protected_clip_ids.insert(state.expected_clip.id.clone());
            }
        }
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before immutable access");
    let primary_video_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.kind == QiCutTrackKind::Video);
    let mut changed_ids = BTreeSet::new();
    let mut plans = Vec::new();
    let mut run_start = 0;

    while run_start < sequence.tracks.len() {
        let Some(first_lane) = qicut_organization_lane(
            project,
            sequence,
            run_start,
            primary_video_track_index,
            &protected_track_ids,
            &transition_protected_clip_ids,
        ) else {
            run_start += 1;
            continue;
        };
        let run_kind = sequence.tracks[run_start].kind;
        let mut lanes = vec![first_lane];
        let mut run_end = run_start + 1;
        while run_end < sequence.tracks.len()
            && sequence.tracks[run_end].kind == run_kind
            && let Some(lane) = qicut_organization_lane(
                project,
                sequence,
                run_end,
                primary_video_track_index,
                &protected_track_ids,
                &transition_protected_clip_ids,
            )
        {
            lanes.push(lane);
            run_end += 1;
        }

        if lanes.len() < 2 {
            run_start = run_end;
            continue;
        }

        let original_lane_count = lanes.len();
        for source_index in (0..original_lane_count - 1).rev() {
            let source_lane = std::mem::take(&mut lanes[source_index]);
            let mut retained = Vec::with_capacity(source_lane.len());
            for item in source_lane {
                let mut destination_index = source_index;
                while destination_index + 1 < original_lane_count
                    && lanes[destination_index + 1]
                        .iter()
                        .all(|other| !qicut_organization_clips_overlap(&item, other))
                {
                    destination_index += 1;
                }
                if destination_index == source_index {
                    retained.push(item);
                } else {
                    lanes[destination_index].push(item);
                }
            }
            lanes[source_index] = retained;
        }

        for lane in &mut lanes {
            lane.sort_by_key(|item| (item.start_us, item.end_us, item.clip.id.clone()));
        }
        let compacted_lanes = lanes
            .into_iter()
            .filter(|lane| !lane.is_empty())
            .collect::<Vec<_>>();
        if compacted_lanes.len() < original_lane_count {
            for track in &sequence.tracks[run_start..run_end] {
                changed_ids.insert(track.id.clone());
                changed_ids.extend(track.clips.iter().map(|clip| clip.id.clone()));
            }
            plans.push((run_start, run_end, compacted_lanes));
        }
        run_start = run_end;
    }

    if plans.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "no compatible timeline tracks can be organized".to_owned(),
        ));
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before mutable access");
    for (run_start, run_end, compacted_lanes) in plans {
        let compacted_lane_count = compacted_lanes.len();
        for (offset, lane) in compacted_lanes.into_iter().enumerate() {
            let track = &mut sequence.tracks[run_start + offset];
            track.clips = lane.into_iter().map(|item| item.clip).collect();
        }
        for track in &mut sequence.tracks[run_start + compacted_lane_count..run_end] {
            track.clips.clear();
            track.collapsed = true;
        }
    }
    changed_ids.insert(sequence_id.to_owned());
    Ok(changed_ids.into_iter().collect())
}

fn qicut_organization_lane(
    project: &QiCutProject,
    sequence: &QiCutSequence,
    track_index: usize,
    primary_video_track_index: Option<usize>,
    protected_track_ids: &HashSet<&String>,
    transition_protected_clip_ids: &HashSet<String>,
) -> Option<Vec<QiCutOrganizationClip>> {
    let track = sequence.tracks.get(track_index)?;
    if primary_video_track_index == Some(track_index)
        || protected_track_ids.contains(&track.id)
        || !qicut_track_has_default_name(track)
        || !track.enabled
        || track.muted
        || track.locked
        || track.collapsed
        || track.timeline_height_px.is_some()
        || track.audio_role_override.is_some()
        || !track.captions.is_empty()
        || track.caption_header.is_some()
        || track.caption_language.is_some()
        || track.caption_label.is_some()
        || !track.caption_notes.is_empty()
        || !track.caption_regions.is_empty()
        || !track.caption_styles.is_empty()
        || track.clips.is_empty()
        || track.kind == QiCutTrackKind::Captions
    {
        return None;
    }

    let mut lane = Vec::with_capacity(track.clips.len());
    for clip in &track.clips {
        if clip.link_group_id.is_some()
            || transition_protected_clip_ids.contains(&clip.id)
            || !clip.motion_presets.is_empty()
            || clip.audio_fade_in_us > 0
            || clip.audio_fade_out_us > 0
            || clip.audio_fade_origin_duration_us > 0
            || clip.audio_fade_offset_us > 0
            || clip.visual_fade_in_us > 0
            || clip.visual_fade_out_us > 0
            || clip.visual_fade_origin_duration_us > 0
            || clip.visual_fade_offset_us > 0
        {
            return None;
        }
        if !qicut_organization_source_matches_track(project, track.kind, clip) {
            return None;
        }
        let duration_us = clip.timeline_duration_us()?;
        let end_us = clip.start_us.checked_add(duration_us)?;
        if end_us <= clip.start_us {
            return None;
        }
        lane.push(QiCutOrganizationClip {
            clip: clip.clone(),
            start_us: clip.start_us,
            end_us,
        });
    }
    lane.sort_by_key(|item| (item.start_us, item.end_us, item.clip.id.clone()));
    if lane
        .windows(2)
        .any(|pair| qicut_organization_clips_overlap(&pair[0], &pair[1]))
    {
        return None;
    }
    Some(lane)
}

fn qicut_organization_source_matches_track(
    project: &QiCutProject,
    track_kind: QiCutTrackKind,
    clip: &QiCutClip,
) -> bool {
    match track_kind {
        QiCutTrackKind::Audio => match &clip.source {
            qicut_project::QiCutClipSource::Asset { asset_id } => project
                .assets
                .iter()
                .find(|asset| asset.id == *asset_id)
                .is_some_and(|asset| match asset.kind {
                    qicut_project::QiCutAssetKind::Audio => true,
                    qicut_project::QiCutAssetKind::Video => asset
                        .media_probe
                        .as_ref()
                        .is_some_and(|probe| !probe.audio_streams.is_empty()),
                    qicut_project::QiCutAssetKind::Image => false,
                }),
            qicut_project::QiCutClipSource::Composition { composition_id } => project
                .compositions
                .iter()
                .find(|composition| composition.id == *composition_id)
                .and_then(|composition| composition.timeline_sequence_id.as_deref())
                .and_then(|sequence_id| {
                    project
                        .sequences
                        .iter()
                        .find(|sequence| sequence.id == sequence_id)
                })
                .is_some_and(|sequence| {
                    sequence.tracks.iter().any(|track| {
                        track.kind == QiCutTrackKind::Audio
                            && track.enabled
                            && !track.muted
                            && track.clips.iter().any(|nested| nested.enabled)
                    })
                }),
        },
        QiCutTrackKind::Video | QiCutTrackKind::Overlay => match &clip.source {
            qicut_project::QiCutClipSource::Asset { asset_id } => project
                .assets
                .iter()
                .find(|asset| asset.id == *asset_id)
                .is_some_and(|asset| {
                    matches!(
                        asset.kind,
                        qicut_project::QiCutAssetKind::Image | qicut_project::QiCutAssetKind::Video
                    )
                }),
            qicut_project::QiCutClipSource::Composition { composition_id } => project
                .compositions
                .iter()
                .any(|composition| composition.id == *composition_id),
        },
        QiCutTrackKind::Captions => false,
    }
}

fn qicut_track_has_default_name(track: &QiCutTrack) -> bool {
    let prefix = match track.kind {
        QiCutTrackKind::Video => "Video ",
        QiCutTrackKind::Audio => "Audio ",
        QiCutTrackKind::Overlay => "Overlay ",
        QiCutTrackKind::Captions => return false,
    };
    track
        .name
        .strip_prefix(prefix)
        .and_then(|ordinal| ordinal.parse::<u32>().ok())
        .is_some_and(|ordinal| ordinal > 0)
}

fn qicut_organization_clips_overlap(
    left: &QiCutOrganizationClip,
    right: &QiCutOrganizationClip,
) -> bool {
    left.start_us < right.end_us && right.start_us < left.end_us
}

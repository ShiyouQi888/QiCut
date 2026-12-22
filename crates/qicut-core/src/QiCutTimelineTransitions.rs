//! Atomic, revisioned timeline fade transitions shared by MCP, desktop, and project history.

use std::collections::{HashMap, HashSet};

use qicut_project::{
    QICUT_TRANSITION_RIPPLE_CLIP_LIMIT, QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAssetKind,
    QiCutBezierCurve, QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutComposition, QiCutEasing,
    QiCutKeyframe, QiCutLayer, QiCutLayerContent, QiCutLayerVisual, QiCutMask,
    QiCutMaskFeatherBasis, QiCutMaskShape, QiCutProject, QiCutRational, QiCutShape,
    QiCutTimelineMovePreset, QiCutTimelineRippleClipState, QiCutTimelineTransition,
    QiCutTimelineTransitionEdge, QiCutTimelineTransitionFadeState,
    QiCutTimelineTransitionFadeTarget, QiCutTimelineTransitionKind,
    QiCutTimelineTransitionLinkedOutgoingMoveState, QiCutTimelineTransitionLinkedSplitState,
    QiCutTimelineTransitionSplitState, QiCutTrack, QiCutTrackKind, QiCutTransformProjection,
    QiCutValue, qicut_timeline_transition_is_current,
    qicut_timeline_transition_overlap_split_is_current,
    qicut_timeline_transition_white_overlay_is_current,
};

use super::QiCutCoreError;

const QICUT_TRANSITION_DURATION_LIMIT_US: u64 = 60_000_000;
const QICUT_TRANSITION_REST_MIN_US: u64 = 40_000;
const QICUT_LINKED_EDGE_ALIGNMENT_TOLERANCE_US: u64 = 1_500;

pub(super) struct QiCutTimelineTransitionRequest {
    pub transition_id: String,
    pub sequence_id: String,
    pub kind: QiCutTimelineTransitionKind,
    pub move_preset: Option<QiCutTimelineMovePreset>,
    pub edge: Option<QiCutTimelineTransitionEdge>,
    pub first_clip_id: String,
    pub second_clip_id: Option<String>,
    pub duration_us: u64,
    pub ripple: bool,
}

fn qicut_transition_error(message: impl Into<String>) -> QiCutCoreError {
    QiCutCoreError::InvalidOperation(message.into())
}

fn qicut_transition_state(clip: &QiCutClip) -> QiCutTimelineTransitionFadeState {
    QiCutTimelineTransitionFadeState {
        audio_fade_in_us: clip.audio_fade_in_us,
        audio_fade_out_us: clip.audio_fade_out_us,
        audio_fade_origin_duration_us: clip.audio_fade_origin_duration_us,
        audio_fade_offset_us: clip.audio_fade_offset_us,
        visual_fade_in_us: clip.visual_fade_in_us,
        visual_fade_out_us: clip.visual_fade_out_us,
        visual_fade_origin_duration_us: clip.visual_fade_origin_duration_us,
        visual_fade_offset_us: clip.visual_fade_offset_us,
    }
}

fn qicut_transition_restore_state(clip: &mut QiCutClip, state: &QiCutTimelineTransitionFadeState) {
    clip.audio_fade_in_us = state.audio_fade_in_us;
    clip.audio_fade_out_us = state.audio_fade_out_us;
    clip.audio_fade_origin_duration_us = state.audio_fade_origin_duration_us;
    clip.audio_fade_offset_us = state.audio_fade_offset_us;
    clip.visual_fade_in_us = state.visual_fade_in_us;
    clip.visual_fade_out_us = state.visual_fade_out_us;
    clip.visual_fade_origin_duration_us = state.visual_fade_origin_duration_us;
    clip.visual_fade_offset_us = state.visual_fade_offset_us;
}

fn qicut_transition_clip<'a>(
    project: &'a QiCutProject,
    sequence_id: &str,
    clip_id: &str,
) -> Option<(
    &'a qicut_project::QiCutSequence,
    &'a qicut_project::QiCutTrack,
    &'a QiCutClip,
)> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)?;
    let (track, clip) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .map(|clip| (track, clip))
    })?;
    Some((sequence, track, clip))
}

fn qicut_transition_replace_clip(
    project: &mut QiCutProject,
    sequence_id: &str,
    replacement: &QiCutClip,
) -> Result<(), QiCutCoreError> {
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let clip = sequence
        .tracks
        .iter_mut()
        .find_map(|track| {
            track
                .clips
                .iter_mut()
                .find(|clip| clip.id == replacement.id)
        })
        .ok_or_else(|| QiCutCoreError::NotFound(replacement.id.clone()))?;
    *clip = replacement.clone();
    Ok(())
}

struct QiCutTransitionRippleRequest<'a> {
    sequence_id: &'a str,
    transition_id: &'a str,
    point_us: u64,
    requested_delta_us: i64,
    track_ids: &'a [String],
    skip_clip_ids: &'a [String],
    existing: &'a [QiCutTimelineRippleClipState],
}

fn qicut_transition_ripple_track_ids(
    project: &QiCutProject,
    sequence_id: &str,
    participant_clip_ids: &[String],
    base_track_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut link_group_ids = HashSet::new();
    for clip_id in participant_clip_ids {
        let clip = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == *clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        if let Some(link_group_id) = clip.link_group_id.as_deref() {
            link_group_ids.insert(link_group_id);
        }
    }
    let mut track_ids = base_track_ids.to_vec();
    for track in &sequence.tracks {
        if track.clips.iter().any(|clip| {
            clip.link_group_id
                .as_deref()
                .is_some_and(|group_id| link_group_ids.contains(group_id))
        }) && !track_ids.contains(&track.id)
        {
            track_ids.push(track.id.clone());
        }
    }
    Ok(track_ids)
}

fn qicut_transition_owned_clip_ids(transition: &QiCutTimelineTransition) -> Vec<String> {
    let mut clip_ids = vec![transition.first_clip_id.clone()];
    if let Some(clip_id) = transition.second_clip_id.as_ref() {
        clip_ids.push(clip_id.clone());
    }
    if let Some(clip_id) = transition.white_overlay_clip_id.as_ref() {
        clip_ids.push(clip_id.clone());
    }
    clip_ids.extend(
        transition
            .fade_targets
            .iter()
            .map(|target| target.clip_id.clone()),
    );
    if let Some(split) = transition.split.as_ref() {
        clip_ids.extend([
            split.expected_head_clip.id.clone(),
            split.expected_rest_clip.id.clone(),
        ]);
        clip_ids.extend(
            split
                .ripple_clips
                .iter()
                .map(|snapshot| snapshot.expected_clip.id.clone()),
        );
        for linked in &split.linked_splits {
            clip_ids.extend([
                linked.expected_head_clip.id.clone(),
                linked.expected_rest_clip.id.clone(),
            ]);
        }
        for linked in &split.linked_outgoing_moves {
            clip_ids.push(linked.expected_clip.id.clone());
        }
    }
    let mut unique = HashSet::with_capacity(clip_ids.len());
    clip_ids.retain(|clip_id| unique.insert(clip_id.clone()));
    clip_ids
}

fn qicut_shift_transition_clip_start(
    clip: &mut QiCutClip,
    delta_us: i64,
) -> Result<(), QiCutCoreError> {
    clip.start_us = if delta_us < 0 {
        clip.start_us
            .checked_sub(delta_us.unsigned_abs())
            .ok_or_else(|| qicut_transition_error("transition snapshot ripple underflowed"))?
    } else {
        clip.start_us
            .checked_add(delta_us as u64)
            .ok_or_else(|| qicut_transition_error("transition snapshot ripple overflowed"))?
    };
    Ok(())
}

fn qicut_shift_transition_snapshots(
    transition: &mut QiCutTimelineTransition,
    delta_us: i64,
) -> Result<(), QiCutCoreError> {
    let Some(split) = transition.split.as_mut() else {
        return Ok(());
    };
    for clip in [
        &mut split.original_clip,
        &mut split.expected_head_clip,
        &mut split.expected_rest_clip,
    ] {
        qicut_shift_transition_clip_start(clip, delta_us)?;
    }
    if let Some(clip) = split.original_first_clip.as_mut() {
        qicut_shift_transition_clip_start(clip, delta_us)?;
    }
    if let Some(clip) = split.expected_first_clip.as_mut() {
        qicut_shift_transition_clip_start(clip, delta_us)?;
    }
    for snapshot in &mut split.ripple_clips {
        qicut_shift_transition_clip_start(&mut snapshot.original_clip, delta_us)?;
        qicut_shift_transition_clip_start(&mut snapshot.expected_clip, delta_us)?;
    }
    for linked in &mut split.linked_splits {
        for clip in [
            &mut linked.original_clip,
            &mut linked.expected_head_clip,
            &mut linked.expected_rest_clip,
        ] {
            qicut_shift_transition_clip_start(clip, delta_us)?;
        }
    }
    for linked in &mut split.linked_outgoing_moves {
        qicut_shift_transition_clip_start(&mut linked.original_clip, delta_us)?;
        qicut_shift_transition_clip_start(&mut linked.expected_clip, delta_us)?;
    }
    Ok(())
}

fn qicut_transition_ripple_clip_starts(
    project: &mut QiCutProject,
    request: QiCutTransitionRippleRequest<'_>,
) -> Result<(Vec<QiCutTimelineRippleClipState>, i64, Vec<String>), QiCutCoreError> {
    let QiCutTransitionRippleRequest {
        sequence_id,
        transition_id,
        point_us,
        requested_delta_us,
        track_ids,
        skip_clip_ids,
        existing,
    } = request;
    let mut unique_tracks = Vec::new();
    for track_id in track_ids {
        if !unique_tracks.contains(track_id) {
            unique_tracks.push(track_id.clone());
        }
    }
    if unique_tracks.is_empty() || requested_delta_us == 0 {
        return Ok((existing.to_vec(), 0, Vec::new()));
    }
    let skip = skip_clip_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut prior_by_clip = HashMap::with_capacity(existing.len());
    for (index, snapshot) in existing.iter().enumerate() {
        if prior_by_clip
            .insert(snapshot.expected_clip.id.as_str(), index)
            .is_some()
        {
            return Err(qicut_transition_error(
                "ripple snapshot contains duplicate clip IDs",
            ));
        }
    }
    let existing_ids = prior_by_clip.keys().copied().collect::<HashSet<_>>();
    let mut shifted_transition_ids = Vec::new();
    loop {
        let current_tracks = unique_tracks.clone();
        let mut expanded = false;
        for transition in project.transitions.iter().filter(|transition| {
            transition.sequence_id == sequence_id && transition.id != transition_id
        }) {
            if shifted_transition_ids.contains(&transition.id) {
                continue;
            }
            let owned_clip_ids = qicut_transition_owned_clip_ids(transition)
                .into_iter()
                .collect::<HashSet<_>>();
            let active_owned = sequence
                .tracks
                .iter()
                .flat_map(|track| {
                    track
                        .clips
                        .iter()
                        .filter(|clip| owned_clip_ids.contains(&clip.id))
                        .map(move |clip| (track, clip))
                })
                .collect::<Vec<_>>();
            let touches_ripple = active_owned.iter().any(|(track, clip)| {
                existing_ids.contains(clip.id.as_str())
                    || (current_tracks.contains(&track.id)
                        && !skip.contains(clip.id.as_str())
                        && clip.start_us >= point_us)
            });
            if !touches_ripple {
                continue;
            }
            if active_owned.len() != owned_clip_ids.len()
                || !qicut_timeline_transition_is_current(project, transition)
            {
                return Err(qicut_transition_error(format!(
                    "saved transition '{}' is incomplete or changed; reconcile it before ripple",
                    transition.id
                )));
            }
            if active_owned.iter().any(|(_, clip)| {
                !existing_ids.contains(clip.id.as_str()) && clip.start_us < point_us
            }) {
                return Err(qicut_transition_error(format!(
                    "ripple boundary intersects saved transition '{}'; move or reconcile that transition first",
                    transition.id
                )));
            }
            let participant_clip_ids = active_owned
                .iter()
                .map(|(_, clip)| clip.id.clone())
                .collect::<Vec<_>>();
            let base_track_ids = active_owned
                .iter()
                .map(|(track, _)| track.id.clone())
                .collect::<Vec<_>>();
            let transition_tracks = qicut_transition_ripple_track_ids(
                project,
                sequence_id,
                &participant_clip_ids,
                &base_track_ids,
            )?;
            for track_id in transition_tracks {
                if !unique_tracks.contains(&track_id) {
                    unique_tracks.push(track_id);
                    expanded = true;
                }
            }
            shifted_transition_ids.push(transition.id.clone());
        }
        if !expanded {
            break;
        }
    }
    let selected_tracks = unique_tracks
        .iter()
        .map(|track_id| {
            sequence
                .tracks
                .iter()
                .find(|track| track.id == *track_id)
                .filter(|track| !track.locked)
                .ok_or_else(|| {
                    qicut_transition_error(format!("ripple track is missing or locked: {track_id}"))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let room_before = |track: &QiCutTrack| -> u64 {
        let mut floor_us = 0_u64;
        let mut first_moving_start_us = None;
        for clip in &track.clips {
            if skip.contains(clip.id.as_str()) {
                continue;
            }
            if clip.start_us >= point_us || prior_by_clip.contains_key(clip.id.as_str()) {
                first_moving_start_us = Some(
                    first_moving_start_us
                        .map_or(clip.start_us, |first: u64| first.min(clip.start_us)),
                );
            } else if let Some(end_us) = clip
                .timeline_duration_us()
                .and_then(|duration| clip.start_us.checked_add(duration))
            {
                floor_us = floor_us.max(end_us);
            }
        }
        first_moving_start_us.map_or(u64::MAX, |first| first.saturating_sub(floor_us))
    };
    let actual_delta_us = if requested_delta_us < 0 {
        let room_us = selected_tracks
            .iter()
            .map(|track| room_before(track))
            .min()
            .unwrap_or(0);
        let maximum_left = i64::try_from(room_us).unwrap_or(i64::MAX);
        requested_delta_us.max(-maximum_left)
    } else {
        requested_delta_us
    };
    if actual_delta_us == 0 {
        return Ok((existing.to_vec(), 0, Vec::new()));
    }
    let mut moved_clip_ids = Vec::new();
    for track in &selected_tracks {
        for clip in &track.clips {
            if (clip.start_us >= point_us || prior_by_clip.contains_key(clip.id.as_str()))
                && !skip.contains(clip.id.as_str())
                && !moved_clip_ids.contains(&clip.id.as_str())
            {
                moved_clip_ids.push(clip.id.as_str());
            }
        }
    }
    let newly_moved_count = moved_clip_ids
        .iter()
        .filter(|clip_id| !prior_by_clip.contains_key(*clip_id))
        .count();
    if existing.len().saturating_add(newly_moved_count) > QICUT_TRANSITION_RIPPLE_CLIP_LIMIT {
        return Err(qicut_transition_error(format!(
            "one transition may ripple at most {QICUT_TRANSITION_RIPPLE_CLIP_LIMIT} downstream clips"
        )));
    }
    for snapshot in existing {
        let current = selected_tracks
            .iter()
            .find(|track| track.id == snapshot.track_id)
            .and_then(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == snapshot.expected_clip.id)
            });
        if current != Some(&snapshot.expected_clip) {
            return Err(qicut_transition_error(format!(
                "ripple-owned clip '{}' changed outside timeline.transition",
                snapshot.expected_clip.id
            )));
        }
    }
    let mut updated = existing.to_vec();
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was checked before ripple mutation");
    for track in sequence
        .tracks
        .iter_mut()
        .filter(|track| unique_tracks.contains(&track.id))
    {
        for clip in &mut track.clips {
            if (clip.start_us < point_us && !prior_by_clip.contains_key(clip.id.as_str()))
                || skip.contains(clip.id.as_str())
            {
                continue;
            }
            let original_clip = clip.clone();
            if actual_delta_us < 0 {
                clip.start_us = clip
                    .start_us
                    .checked_sub(actual_delta_us.unsigned_abs())
                    .ok_or_else(|| qicut_transition_error("ripple time underflowed"))?;
            } else {
                clip.start_us = clip
                    .start_us
                    .checked_add(actual_delta_us as u64)
                    .ok_or_else(|| qicut_transition_error("ripple time overflowed"))?;
            }
            let snapshot = if let Some(index) = prior_by_clip.get(clip.id.as_str()).copied() {
                let snapshot = updated
                    .get_mut(index)
                    .expect("snapshot index was validated");
                if snapshot.track_id != track.id {
                    return Err(qicut_transition_error(format!(
                        "ripple-owned clip '{}' moved to a different track",
                        clip.id
                    )));
                }
                snapshot
            } else {
                updated.push(QiCutTimelineRippleClipState {
                    track_id: track.id.clone(),
                    original_clip,
                    expected_clip: clip.clone(),
                });
                updated
                    .last_mut()
                    .expect("new ripple snapshot was appended")
            };
            snapshot.expected_clip = clip.clone();
        }
    }
    if actual_delta_us == 0 {
        return Ok((updated, 0, Vec::new()));
    }
    for transition in &mut project.transitions {
        if shifted_transition_ids.contains(&transition.id) {
            qicut_shift_transition_snapshots(transition, actual_delta_us)?;
        }
    }
    Ok((updated, actual_delta_us, shifted_transition_ids))
}

fn qicut_transition_clip_modes(project: &QiCutProject, clip: &QiCutClip) -> (bool, bool) {
    match &clip.source {
        QiCutClipSource::Composition { .. } => (true, false),
        QiCutClipSource::Asset { asset_id } => match project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .map(|asset| asset.kind)
        {
            Some(QiCutAssetKind::Video) => (true, true),
            Some(QiCutAssetKind::Image) => (true, false),
            Some(QiCutAssetKind::Audio) | None => (false, true),
        },
    }
}

fn qicut_transition_references_clip(transition: &QiCutTimelineTransition, clip_id: &str) -> bool {
    transition.first_clip_id == clip_id
        || transition.second_clip_id.as_deref() == Some(clip_id)
        || transition
            .fade_targets
            .iter()
            .any(|target| target.clip_id == clip_id)
        || transition.split.as_ref().is_some_and(|split| {
            split.expected_rest_clip.id == clip_id
                || split
                    .linked_outgoing_moves
                    .iter()
                    .any(|move_state| move_state.expected_clip.id == clip_id)
                || split.linked_splits.iter().any(|linked| {
                    linked.expected_head_clip.id == clip_id
                        || linked.expected_rest_clip.id == clip_id
                })
                || split
                    .ripple_clips
                    .iter()
                    .any(|ripple| ripple.expected_clip.id == clip_id)
        })
}

fn qicut_transition_kind_is_overlap(kind: QiCutTimelineTransitionKind) -> bool {
    matches!(
        kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    )
}

fn qicut_transition_fade_targets(
    project: &QiCutProject,
    sequence_id: &str,
    first_clip_id: &str,
    second_clip_id: Option<&str>,
    kind: QiCutTimelineTransitionKind,
    edge: Option<QiCutTimelineTransitionEdge>,
) -> Result<Vec<QiCutTimelineTransitionFadeTarget>, QiCutCoreError> {
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    let mut append_edge = |clip_id: &str,
                           edge_in: bool,
                           include_primary: bool,
                           affect_visual: bool,
                           require_audio_only: bool|
     -> Result<(), QiCutCoreError> {
        let edge_clips =
            qicut_transition_clips_at_linked_edge(project, sequence_id, clip_id, edge_in)?;
        for (track_id, clip) in edge_clips {
            if !include_primary && clip.id == clip_id {
                continue;
            }
            if !seen.insert(clip.id.clone()) {
                return Err(qicut_transition_error(format!(
                    "linked clip '{}' matches more than one transition fade target",
                    clip.id
                )));
            }
            let (has_visual, has_audio) = qicut_transition_clip_modes(project, &clip);
            let affects_audio = has_audio && (!require_audio_only || !has_visual);
            let affects_visual = affect_visual && has_visual;
            if !affects_audio && !affects_visual {
                continue;
            }
            let (_, track, _) = qicut_transition_clip(project, sequence_id, &clip.id)
                .ok_or_else(|| QiCutCoreError::NotFound(clip.id.clone()))?;
            if track.locked {
                return Err(qicut_transition_error(format!(
                    "linked transition track is locked: {track_id}"
                )));
            }
            targets.push(QiCutTimelineTransitionFadeTarget {
                clip_id: clip.id.clone(),
                state: qicut_transition_state(&clip),
                edge_in,
                affects_audio,
                affects_visual,
            });
            if targets.len() > QICUT_TRANSITION_RIPPLE_CLIP_LIMIT {
                return Err(qicut_transition_error(format!(
                    "linked transition exceeds the {QICUT_TRANSITION_RIPPLE_CLIP_LIMIT}-clip limit"
                )));
            }
        }
        Ok(())
    };
    match kind {
        QiCutTimelineTransitionKind::FadeIn => append_edge(first_clip_id, true, true, true, false)?,
        QiCutTimelineTransitionKind::FadeOut => {
            append_edge(first_clip_id, false, true, true, false)?
        }
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite => {
            if let Some(edge) = edge {
                append_edge(
                    first_clip_id,
                    edge == QiCutTimelineTransitionEdge::In,
                    true,
                    true,
                    false,
                )?;
            } else {
                append_edge(first_clip_id, false, true, true, false)?;
                append_edge(
                    second_clip_id.ok_or_else(|| {
                        qicut_transition_error("paired dip transitions require second_clip_id")
                    })?,
                    true,
                    true,
                    true,
                    false,
                )?;
            }
        }
        QiCutTimelineTransitionKind::Dissolve
        | QiCutTimelineTransitionKind::Crossfade
        | QiCutTimelineTransitionKind::Move => {
            append_edge(
                first_clip_id,
                false,
                false,
                kind == QiCutTimelineTransitionKind::Crossfade,
                false,
            )?;
        }
    }
    Ok(targets)
}

fn qicut_transition_clips_at_linked_edge(
    project: &QiCutProject,
    sequence_id: &str,
    clip_id: &str,
    edge_in: bool,
) -> Result<Vec<(String, QiCutClip)>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let (_, primary_track, primary_clip) = qicut_transition_clip(project, sequence_id, clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let primary_edge_us = if edge_in {
        primary_clip.start_us
    } else {
        primary_clip
            .start_us
            .checked_add(qicut_transition_duration(primary_clip)?)
            .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?
    };
    let mut clips = vec![(primary_track.id.clone(), primary_clip.clone())];
    if let Some(group_id) = primary_clip.link_group_id.as_deref() {
        for track in &sequence.tracks {
            for clip in &track.clips {
                if clip.id == clip_id || clip.link_group_id.as_deref() != Some(group_id) {
                    continue;
                }
                let edge_us = if edge_in {
                    clip.start_us
                } else {
                    clip.start_us
                        .checked_add(qicut_transition_duration(clip)?)
                        .ok_or_else(|| {
                            qicut_transition_error("linked clip timeline end overflowed")
                        })?
                };
                if edge_us.abs_diff(primary_edge_us) <= QICUT_LINKED_EDGE_ALIGNMENT_TOLERANCE_US {
                    clips.push((track.id.clone(), clip.clone()));
                    if clips.len() > QICUT_TRANSITION_RIPPLE_CLIP_LIMIT {
                        return Err(qicut_transition_error(format!(
                            "linked transition exceeds the {QICUT_TRANSITION_RIPPLE_CLIP_LIMIT}-clip limit"
                        )));
                    }
                }
            }
        }
    }
    Ok(clips)
}

fn qicut_transition_duration(clip: &QiCutClip) -> Result<u64, QiCutCoreError> {
    clip.timeline_duration_us().ok_or_else(|| {
        qicut_transition_error(format!(
            "clip '{}' has an invalid source range or playback rate",
            clip.id
        ))
    })
}

fn qicut_transition_available(
    duration_us: u64,
    state: &QiCutTimelineTransitionFadeState,
    affects_audio: bool,
    affects_visual: bool,
    edge_in: bool,
) -> u64 {
    let mut available = duration_us;
    if affects_audio {
        available = available.saturating_sub(if edge_in {
            state.audio_fade_out_us
        } else {
            state.audio_fade_in_us
        });
    }
    if affects_visual {
        available = available.min(duration_us.saturating_sub(if edge_in {
            state.visual_fade_out_us
        } else {
            state.visual_fade_in_us
        }));
    }
    available
}

fn qicut_transition_fade_target_available(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
) -> Result<u64, QiCutCoreError> {
    let mut available = u64::MAX;
    for target in &transition.fade_targets {
        let (_, _, clip) = qicut_transition_clip(project, &transition.sequence_id, &target.clip_id)
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        available = available.min(qicut_transition_available(
            qicut_transition_duration(clip)?,
            &target.state,
            target.affects_audio,
            target.affects_visual,
            target.edge_in,
        ));
    }
    Ok(if available == u64::MAX { 0 } else { available })
}

fn qicut_transition_fit_duration(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
    requested_duration_us: u64,
    first_clip: &QiCutClip,
    second_clip: Option<&QiCutClip>,
) -> Result<u64, QiCutCoreError> {
    if requested_duration_us == 0 || requested_duration_us > QICUT_TRANSITION_DURATION_LIMIT_US {
        return Err(qicut_transition_error(
            "transition duration must be between 1 microsecond and 60 seconds",
        ));
    }
    let first_duration = qicut_transition_duration(first_clip)?;
    match transition.kind {
        QiCutTimelineTransitionKind::FadeIn | QiCutTimelineTransitionKind::FadeOut => {
            let edge_in = transition.kind == QiCutTimelineTransitionKind::FadeIn;
            let available = if transition.fade_targets.is_empty() {
                qicut_transition_available(
                    first_duration,
                    &transition.first_fade_state,
                    transition.affects_audio,
                    transition.affects_visual,
                    edge_in,
                )
            } else {
                qicut_transition_fade_target_available(project, transition)?
            };
            let duration = requested_duration_us.min(available);
            if duration == 0 {
                return Err(qicut_transition_error(
                    "the clip has no remaining room for the requested transition fade",
                ));
            }
            Ok(duration)
        }
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite => {
            if transition.second_clip_id.is_none() {
                let edge = transition
                    .edge
                    .ok_or_else(|| qicut_transition_error("single-clip dip is missing its edge"))?;
                let edge_in = edge == QiCutTimelineTransitionEdge::In;
                let available = if transition.fade_targets.is_empty() {
                    qicut_transition_available(
                        first_duration,
                        &transition.first_fade_state,
                        false,
                        true,
                        edge_in,
                    )
                } else {
                    qicut_transition_fade_target_available(project, transition)?
                };
                let duration = requested_duration_us.min(available);
                if duration == 0 {
                    return Err(qicut_transition_error(
                        "the clip edge has no remaining room for the requested dip transition",
                    ));
                }
                return Ok(duration);
            }
            let second_clip = second_clip
                .ok_or_else(|| qicut_transition_error("paired dip is missing its incoming clip"))?;
            let second_state = transition.second_fade_state.as_ref().ok_or_else(|| {
                qicut_transition_error("dip transition is missing its incoming fade state")
            })?;
            let second_duration = qicut_transition_duration(second_clip)?;
            let requested_half = requested_duration_us / 2;
            let half = if transition.fade_targets.is_empty() {
                let first_half = qicut_transition_available(
                    first_duration,
                    &transition.first_fade_state,
                    false,
                    true,
                    false,
                );
                let second_half =
                    qicut_transition_available(second_duration, second_state, false, true, true);
                requested_half.min(first_half).min(second_half)
            } else {
                qicut_transition_fade_target_available(project, transition)?.min(requested_half)
            };
            if half == 0 {
                return Err(qicut_transition_error(
                    "the cut has no remaining room for the requested dip transition",
                ));
            }
            half.checked_mul(2)
                .ok_or_else(|| qicut_transition_error("transition duration overflowed"))
        }
        QiCutTimelineTransitionKind::Dissolve
        | QiCutTimelineTransitionKind::Crossfade
        | QiCutTimelineTransitionKind::Move => {
            let incoming = transition
                .split
                .as_ref()
                .map(|split| &split.original_clip)
                .or(second_clip)
                .ok_or_else(|| {
                    qicut_transition_error("overlap transitions require an incoming clip")
                })?;
            let incoming_clips =
                qicut_transition_overlap_incoming_originals(project, transition, incoming)?;
            let incoming_ids = incoming_clips
                .iter()
                .map(|(clip, _)| clip.id.clone())
                .collect::<HashSet<_>>();
            let (_, first_has_audio) = qicut_transition_clip_modes(project, first_clip);
            let first_affects_audio = match transition.kind {
                QiCutTimelineTransitionKind::Crossfade => true,
                QiCutTimelineTransitionKind::Move => first_has_audio,
                QiCutTimelineTransitionKind::Dissolve => first_has_audio,
                _ => false,
            };
            let first_available = qicut_transition_available(
                first_duration,
                &transition.first_fade_state,
                first_affects_audio,
                false,
                false,
            );
            let mut maximum = first_available;
            let mut source_quantum = 1_u64;
            for (clip, state) in incoming_clips {
                let incoming_duration = qicut_transition_duration(&clip)?;
                let (has_picture, has_audio) = qicut_transition_clip_modes(project, &clip);
                let (head_affects_audio, head_affects_visual) =
                    qicut_transition_overlap_head_channels(transition.kind, has_picture, has_audio);
                let incoming_available = qicut_transition_available(
                    incoming_duration,
                    &state,
                    head_affects_audio,
                    head_affects_visual,
                    true,
                );
                maximum = maximum
                    .min(incoming_available)
                    .min(incoming_duration.saturating_sub(QICUT_TRANSITION_REST_MIN_US));
                let rate = clip.playback_rate;
                let rate_numerator = u64::from(rate.numerator);
                let rate_denominator = u64::from(rate.denominator);
                let clip_quantum =
                    rate_denominator / qicut_transition_gcd(rate_numerator, rate_denominator);
                source_quantum = qicut_transition_lcm(source_quantum, clip_quantum)?;
            }
            if transition.kind == QiCutTimelineTransitionKind::Move {
                let linked_outgoing = if let Some(split) = transition.split.as_ref() {
                    split
                        .linked_outgoing_moves
                        .iter()
                        .map(|move_state| move_state.original_clip.clone())
                        .collect::<Vec<_>>()
                } else if let Some(group_id) = incoming.link_group_id.as_deref() {
                    let cut_us =
                        first_clip
                            .start_us
                            .checked_add(first_duration)
                            .ok_or_else(|| {
                                qicut_transition_error("outgoing clip timeline end overflowed")
                            })?;
                    let mut excluded = incoming_ids;
                    excluded.insert(transition.first_clip_id.clone());
                    qicut_transition_linked_picture_clips_ending_at(
                        project,
                        &transition.sequence_id,
                        group_id,
                        cut_us,
                        &excluded,
                    )?
                    .into_iter()
                    .map(|(_, clip)| clip)
                    .collect()
                } else {
                    Vec::new()
                };
                for clip in linked_outgoing {
                    maximum = maximum.min(qicut_transition_duration(&clip)?);
                }
            }
            if !transition.fade_targets.is_empty() {
                maximum = maximum.min(qicut_transition_fade_target_available(project, transition)?);
            }
            let duration = requested_duration_us.min(maximum);
            let duration = duration - duration % source_quantum;
            if duration == 0 {
                return Err(qicut_transition_error(
                    "the incoming source has no aligned room for an overlap while preserving a 40 ms rest",
                ));
            }
            Ok(duration)
        }
    }
}

fn qicut_transition_lcm(left: u64, right: u64) -> Result<u64, QiCutCoreError> {
    (left / qicut_transition_gcd(left, right))
        .checked_mul(right)
        .ok_or_else(|| qicut_transition_error("linked source split quantum overflowed"))
}

fn qicut_transition_overlap_head_channels(
    kind: QiCutTimelineTransitionKind,
    has_picture: bool,
    has_audio: bool,
) -> (bool, bool) {
    match kind {
        QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move => (
            has_audio,
            kind == QiCutTimelineTransitionKind::Dissolve && has_picture,
        ),
        QiCutTimelineTransitionKind::Crossfade => (has_audio, has_picture),
        _ => (false, false),
    }
}

fn qicut_transition_overlap_incoming_originals(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
    primary: &QiCutClip,
) -> Result<Vec<(QiCutClip, QiCutTimelineTransitionFadeState)>, QiCutCoreError> {
    if let Some(split) = transition.split.as_ref() {
        let mut incoming = vec![(
            split.original_clip.clone(),
            transition.second_fade_state.clone().unwrap_or_default(),
        )];
        incoming.extend(split.linked_splits.iter().map(|linked| {
            (
                linked.original_clip.clone(),
                qicut_transition_state(&linked.original_clip),
            )
        }));
        return Ok(incoming);
    }
    let sequence_id = &transition.sequence_id;
    let aligned = qicut_transition_clips_at_linked_edge(project, sequence_id, &primary.id, true)?;
    let mut incoming = Vec::with_capacity(aligned.len());
    for (_, clip) in aligned {
        incoming.push((clip.clone(), qicut_transition_state(&clip)));
    }
    Ok(incoming)
}

fn qicut_transition_gcd(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}

fn qicut_transition_expected_state(
    state: QiCutTimelineTransitionFadeState,
    clip_duration_us: u64,
    transition: &QiCutTimelineTransition,
    edge_in: bool,
    duration_us: u64,
) -> QiCutTimelineTransitionFadeState {
    qicut_transition_expected_state_for(
        state,
        clip_duration_us,
        edge_in,
        duration_us,
        transition.affects_audio,
        transition.affects_visual,
    )
}

fn qicut_transition_expected_state_for(
    mut state: QiCutTimelineTransitionFadeState,
    clip_duration_us: u64,
    edge_in: bool,
    duration_us: u64,
    affects_audio: bool,
    affects_visual: bool,
) -> QiCutTimelineTransitionFadeState {
    if affects_audio {
        if edge_in {
            state.audio_fade_in_us = duration_us;
        } else {
            state.audio_fade_out_us = duration_us;
        }
        state.audio_fade_origin_duration_us = clip_duration_us;
        state.audio_fade_offset_us = 0;
    }
    if affects_visual {
        if edge_in {
            state.visual_fade_in_us = duration_us;
        } else {
            state.visual_fade_out_us = duration_us;
        }
        state.visual_fade_origin_duration_us = clip_duration_us;
        state.visual_fade_offset_us = 0;
    }
    state
}

fn qicut_transition_fade_target_matches(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
    target: &QiCutTimelineTransitionFadeTarget,
    duration_us: u64,
) -> Result<bool, QiCutCoreError> {
    let (_, _, clip) = qicut_transition_clip(project, &transition.sequence_id, &target.clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
    let expected = qicut_transition_expected_state_for(
        target.state.clone(),
        qicut_transition_duration(clip)?,
        target.edge_in,
        duration_us,
        target.affects_audio,
        target.affects_visual,
    );
    Ok(qicut_transition_state(clip) == expected)
}

fn qicut_transition_apply_fade_target(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
    target: &QiCutTimelineTransitionFadeTarget,
    duration_us: u64,
) -> Result<(), QiCutCoreError> {
    let (_, _, clip) = qicut_transition_clip(project, &transition.sequence_id, &target.clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
    let expected = qicut_transition_expected_state_for(
        target.state.clone(),
        qicut_transition_duration(clip)?,
        target.edge_in,
        duration_us,
        target.affects_audio,
        target.affects_visual,
    );
    qicut_transition_write_state(project, &transition.sequence_id, &target.clip_id, &expected)
}

fn qicut_transition_fade_targets_match(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
    duration_us: u64,
) -> Result<bool, QiCutCoreError> {
    for target in &transition.fade_targets {
        if !qicut_transition_fade_target_matches(project, transition, target, duration_us)? {
            return Ok(false);
        }
    }
    Ok(!transition.fade_targets.is_empty())
}

fn qicut_transition_write_state(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_id: &str,
    state: &QiCutTimelineTransitionFadeState,
) -> Result<(), QiCutCoreError> {
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    if track.locked {
        return Err(qicut_transition_error(format!(
            "track is locked: {}",
            track.id
        )));
    }
    let clip = track
        .clips
        .iter_mut()
        .find(|clip| clip.id == clip_id)
        .expect("clip existence was checked before mutation");
    qicut_transition_restore_state(clip, state);
    Ok(())
}

fn qicut_transition_active_state_matches(
    project: &QiCutProject,
    transition: &QiCutTimelineTransition,
    clip_id: &str,
    edge_in: bool,
    duration_us: u64,
    original: &QiCutTimelineTransitionFadeState,
) -> Result<bool, QiCutCoreError> {
    let (_, _, clip) = qicut_transition_clip(project, &transition.sequence_id, clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let expected = qicut_transition_expected_state(
        original.clone(),
        qicut_transition_duration(clip)?,
        transition,
        edge_in,
        duration_us,
    );
    Ok(qicut_transition_state(clip) == expected)
}

fn qicut_transition_apply_edge(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
    clip_id: &str,
    edge_in: bool,
    duration_us: u64,
    original: &QiCutTimelineTransitionFadeState,
) -> Result<(), QiCutCoreError> {
    let (_, _, clip) = qicut_transition_clip(project, &transition.sequence_id, clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let expected = qicut_transition_expected_state(
        original.clone(),
        qicut_transition_duration(clip)?,
        transition,
        edge_in,
        duration_us,
    );
    qicut_transition_write_state(project, &transition.sequence_id, clip_id, &expected)
}

fn qicut_transition_child_id(project: &QiCutProject, transition_id: &str, suffix: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in transition_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let base = format!("qicut_transition_{suffix}_{hash:016x}");
    if !super::qicut_project_contains_id(project, &base) {
        return base;
    }
    for ordinal in 1_u32..=u32::MAX {
        let candidate = format!("{base}_{ordinal}");
        if !super::qicut_project_contains_id(project, &candidate) {
            return candidate;
        }
    }
    unreachable!("QiCut transition child ID space exhausted")
}

fn qicut_transition_split_source_offset(
    clip: &QiCutClip,
    timeline_duration_us: u64,
) -> Result<u64, QiCutCoreError> {
    let scaled = u128::from(timeline_duration_us)
        .checked_mul(u128::from(clip.playback_rate.numerator))
        .ok_or_else(|| qicut_transition_error("transition source offset overflowed"))?;
    let denominator = u128::from(clip.playback_rate.denominator);
    if scaled % denominator != 0 {
        return Err(qicut_transition_error(
            "transition duration does not map to an integral source microsecond at this playback rate",
        ));
    }
    u64::try_from(scaled / denominator)
        .map_err(|_| qicut_transition_error("transition source offset exceeds the supported range"))
}

fn qicut_transition_make_overlap_clips(
    original: &QiCutClip,
    rest_clip_id: &str,
    cut_us: u64,
    duration_us: u64,
    head_affects_audio: bool,
    head_affects_visual: bool,
) -> Result<(QiCutClip, QiCutClip), QiCutCoreError> {
    let original_duration = qicut_transition_duration(original)?;
    let source_offset = qicut_transition_split_source_offset(original, duration_us)?;
    let source_cut = original
        .source_in_us
        .checked_add(source_offset)
        .filter(|source_cut| *source_cut < original.source_out_us)
        .ok_or_else(|| {
            qicut_transition_error("transition split leaves no source media for the rest")
        })?;
    let head_start_us = cut_us.checked_sub(duration_us).ok_or_else(|| {
        qicut_transition_error("transition head starts before sequence time zero")
    })?;

    let audio_origin = if original.audio_fade_origin_duration_us == 0 {
        original_duration
    } else {
        original.audio_fade_origin_duration_us
    };
    let visual_origin = if original.visual_fade_origin_duration_us == 0 {
        original_duration
    } else {
        original.visual_fade_origin_duration_us
    };
    let mut head = original.clone();
    head.motion_presets.clear();
    head.start_us = head_start_us;
    head.source_out_us = source_cut;
    head.audio_fade_origin_duration_us = audio_origin;
    head.audio_fade_offset_us = original.audio_fade_offset_us;
    head.visual_fade_origin_duration_us = visual_origin;
    head.visual_fade_offset_us = original.visual_fade_offset_us;

    let mut rest = original.clone();
    rest.motion_presets.clear();
    rest.id = rest_clip_id.to_owned();
    rest.start_us = cut_us;
    rest.source_in_us = source_cut;
    rest.audio_fade_origin_duration_us = audio_origin;
    rest.audio_fade_offset_us = original
        .audio_fade_offset_us
        .checked_add(duration_us)
        .ok_or_else(|| qicut_transition_error("audio fade split offset overflowed"))?;
    rest.visual_fade_origin_duration_us = visual_origin;
    rest.visual_fade_offset_us = original
        .visual_fade_offset_us
        .checked_add(duration_us)
        .ok_or_else(|| qicut_transition_error("visual fade split offset overflowed"))?;
    rest.animation_offset_us = original
        .animation_offset_us
        .checked_add(duration_us)
        .ok_or_else(|| qicut_transition_error("animation split offset overflowed"))?;
    super::qicut_clip_animation_prefix(&mut head.animations, rest.animation_offset_us);

    if head_affects_audio {
        head.audio_fade_in_us = duration_us;
        head.audio_fade_out_us = 0;
        head.audio_fade_origin_duration_us = duration_us;
        head.audio_fade_offset_us = 0;
        rest.audio_fade_in_us = 0;
    }
    if head_affects_visual {
        head.visual_fade_in_us = duration_us;
        head.visual_fade_out_us = 0;
        head.visual_fade_origin_duration_us = duration_us;
        head.visual_fade_offset_us = 0;
        rest.visual_fade_in_us = 0;
    }
    Ok((head, rest))
}

#[derive(Clone, Copy)]
enum QiCutTransitionMovePhase {
    Enter,
    Exit,
}

fn qicut_transition_move_easing(
    preset: QiCutTimelineMovePreset,
    phase: QiCutTransitionMovePhase,
) -> QiCutBezierCurve {
    match (preset, phase) {
        (
            QiCutTimelineMovePreset::CameraZoomThrough
            | QiCutTimelineMovePreset::CameraPullBack
            | QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown
            | QiCutTimelineMovePreset::CameraSpin
            | QiCutTimelineMovePreset::CameraSpinBack
            | QiCutTimelineMovePreset::CameraFlashZoom,
            QiCutTransitionMovePhase::Exit,
        ) => {
            return QiCutBezierCurve {
                x1: 0.55,
                y1: 0.0,
                x2: 1.0,
                y2: 0.45,
            };
        }
        (
            QiCutTimelineMovePreset::CameraZoomThrough
            | QiCutTimelineMovePreset::CameraPullBack
            | QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown
            | QiCutTimelineMovePreset::CameraSpin
            | QiCutTimelineMovePreset::CameraSpinBack
            | QiCutTimelineMovePreset::CameraFlashZoom,
            QiCutTransitionMovePhase::Enter,
        ) => {
            return QiCutBezierCurve {
                x1: 0.0,
                y1: 0.55,
                x2: 0.45,
                y2: 1.0,
            };
        }
        (QiCutTimelineMovePreset::CameraBlur, QiCutTransitionMovePhase::Exit) => {
            return QiCutBezierCurve {
                x1: 0.42,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
            };
        }
        (QiCutTimelineMovePreset::CameraBlur, QiCutTransitionMovePhase::Enter) => {
            return QiCutBezierCurve {
                x1: 0.0,
                y1: 0.0,
                x2: 0.58,
                y2: 1.0,
            };
        }
        _ => {}
    }
    let (x1, y1, x2, y2) = match preset {
        QiCutTimelineMovePreset::WipeLeft
        | QiCutTimelineMovePreset::WipeRight
        | QiCutTimelineMovePreset::WipeUp
        | QiCutTimelineMovePreset::WipeDown
        | QiCutTimelineMovePreset::Flip
        | QiCutTimelineMovePreset::Iris
        | QiCutTimelineMovePreset::Diamond => (0.45, 0.0, 0.55, 1.0),
        QiCutTimelineMovePreset::SoftWipe => (0.33, 0.0, 0.2, 1.0),
        QiCutTimelineMovePreset::BlurDissolve | QiCutTimelineMovePreset::FlashDissolve => {
            (0.42, 0.0, 0.58, 1.0)
        }
        _ => (0.65, 0.0, 0.35, 1.0),
    };
    QiCutBezierCurve { x1, y1, x2, y2 }
}

fn qicut_transition_move_properties(
    preset: QiCutTimelineMovePreset,
    phase: QiCutTransitionMovePhase,
) -> Vec<QiCutAnimatedProperty> {
    use QiCutAnimatedProperty as Property;
    match (preset, phase) {
        (
            QiCutTimelineMovePreset::PushLeft
            | QiCutTimelineMovePreset::PushRight
            | QiCutTimelineMovePreset::PushUp
            | QiCutTimelineMovePreset::PushDown,
            _,
        ) => vec![Property::Position],
        (
            QiCutTimelineMovePreset::SlideLeft
            | QiCutTimelineMovePreset::SlideRight
            | QiCutTimelineMovePreset::SlideUp
            | QiCutTimelineMovePreset::SlideDown,
            QiCutTransitionMovePhase::Enter,
        ) => {
            vec![Property::Position]
        }
        (
            QiCutTimelineMovePreset::SlideLeft
            | QiCutTimelineMovePreset::SlideRight
            | QiCutTimelineMovePreset::SlideUp
            | QiCutTimelineMovePreset::SlideDown,
            QiCutTransitionMovePhase::Exit,
        ) => {
            vec![Property::Scale, Property::FilterBrightness]
        }
        (QiCutTimelineMovePreset::RevealLeft, QiCutTransitionMovePhase::Enter) => {
            vec![Property::MaskPosition]
        }
        (QiCutTimelineMovePreset::RevealLeft, QiCutTransitionMovePhase::Exit) => {
            vec![Property::Position]
        }
        (QiCutTimelineMovePreset::Squeeze, _) => {
            vec![Property::Position, Property::Scale]
        }
        (QiCutTimelineMovePreset::Flip, _) => {
            vec![Property::RotationYDeg]
        }
        (
            QiCutTimelineMovePreset::WipeRight
            | QiCutTimelineMovePreset::WipeLeft
            | QiCutTimelineMovePreset::WipeDown
            | QiCutTimelineMovePreset::WipeUp,
            QiCutTransitionMovePhase::Enter,
        ) => {
            vec![Property::MaskPosition]
        }
        (QiCutTimelineMovePreset::SoftWipe, QiCutTransitionMovePhase::Enter) => {
            vec![Property::MaskPosition]
        }
        (
            QiCutTimelineMovePreset::Iris
            | QiCutTimelineMovePreset::Diamond
            | QiCutTimelineMovePreset::SplitOpen
            | QiCutTimelineMovePreset::SplitAcross,
            QiCutTransitionMovePhase::Enter,
        ) => {
            vec![Property::MaskSize]
        }
        (QiCutTimelineMovePreset::BlurDissolve, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Opacity, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::BlurDissolve, QiCutTransitionMovePhase::Exit) => {
            vec![Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::BlurRush, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Opacity, Property::Scale, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::BlurRush, QiCutTransitionMovePhase::Exit) => {
            vec![Property::Scale, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::FlashDissolve, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Opacity, Property::FilterBrightness]
        }
        (QiCutTimelineMovePreset::FlashDissolve, QiCutTransitionMovePhase::Exit) => {
            vec![Property::FilterBrightness]
        }
        (QiCutTimelineMovePreset::ZoomIn, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Opacity, Property::Scale]
        }
        (QiCutTimelineMovePreset::ZoomIn, QiCutTransitionMovePhase::Exit) => {
            vec![Property::Scale, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::ZoomOut, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Opacity, Property::Scale, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::ZoomOut, QiCutTransitionMovePhase::Exit) => {
            vec![Property::Opacity, Property::Scale]
        }
        (QiCutTimelineMovePreset::Spin, _) => {
            vec![Property::Opacity, Property::Scale, Property::RotationDeg]
        }
        (
            QiCutTimelineMovePreset::CameraZoomThrough,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
        ) => vec![Property::Scale, Property::FilterBlurPx],
        (QiCutTimelineMovePreset::CameraPullBack, QiCutTransitionMovePhase::Enter) => {
            vec![Property::Scale, Property::FilterBlurPx]
        }
        (QiCutTimelineMovePreset::CameraPullBack, QiCutTransitionMovePhase::Exit) => {
            vec![Property::Scale, Property::FilterBlurPx, Property::Opacity]
        }
        (
            QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown,
            _,
        ) => vec![Property::Position, Property::Scale, Property::FilterBlurPx],
        (QiCutTimelineMovePreset::CameraSpin | QiCutTimelineMovePreset::CameraSpinBack, _) => vec![
            Property::RotationDeg,
            Property::Scale,
            Property::FilterBlurPx,
        ],
        (QiCutTimelineMovePreset::CameraFlashZoom, _) => {
            vec![
                Property::Scale,
                Property::FilterBlurPx,
                Property::FilterBrightness,
            ]
        }
        (QiCutTimelineMovePreset::CameraBlur, _) => vec![Property::FilterBlurPx],
        (QiCutTimelineMovePreset::CameraShake, _) => {
            vec![Property::Position, Property::Scale, Property::FilterBlurPx]
        }
        _ => Vec::new(),
    }
}

fn qicut_transition_move_uses_mask(preset: QiCutTimelineMovePreset) -> bool {
    matches!(
        preset,
        QiCutTimelineMovePreset::WipeRight
            | QiCutTimelineMovePreset::WipeLeft
            | QiCutTimelineMovePreset::WipeDown
            | QiCutTimelineMovePreset::WipeUp
            | QiCutTimelineMovePreset::SoftWipe
            | QiCutTimelineMovePreset::Iris
            | QiCutTimelineMovePreset::Diamond
            | QiCutTimelineMovePreset::RevealLeft
            | QiCutTimelineMovePreset::SplitOpen
            | QiCutTimelineMovePreset::SplitAcross
    )
}

fn qicut_transition_move_preset_mask(
    preset: QiCutTimelineMovePreset,
    sequence_width: u32,
    sequence_height: u32,
) -> Option<(QiCutMask, QiCutValue, Option<QiCutValue>)> {
    let mut mask = QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: 50.0,
        y_percent: 50.0,
        width_percent: 100.0,
        height_percent: 100.0,
        ..QiCutMask::default()
    };
    match preset {
        QiCutTimelineMovePreset::RevealLeft => {
            Some((mask, QiCutValue::Vector2 { x: 150.0, y: 50.0 }, None))
        }
        QiCutTimelineMovePreset::WipeRight => {
            Some((mask, QiCutValue::Vector2 { x: -50.0, y: 50.0 }, None))
        }
        QiCutTimelineMovePreset::WipeLeft => {
            Some((mask, QiCutValue::Vector2 { x: 150.0, y: 50.0 }, None))
        }
        QiCutTimelineMovePreset::WipeDown => {
            Some((mask, QiCutValue::Vector2 { x: 50.0, y: -50.0 }, None))
        }
        QiCutTimelineMovePreset::WipeUp => {
            Some((mask, QiCutValue::Vector2 { x: 50.0, y: 150.0 }, None))
        }
        QiCutTimelineMovePreset::SoftWipe => {
            mask.shape = QiCutMaskShape::Linear;
            mask.x_percent = 150.0;
            mask.rotation_deg = 90.0;
            // The source CSS gradient is 300% wide with its 40%-60% fade band: 60% of the clip width.
            mask.feather_percent = 60.0;
            mask.feather_basis = QiCutMaskFeatherBasis::Width;
            Some((mask, QiCutValue::Vector2 { x: -50.0, y: 50.0 }, None))
        }
        QiCutTimelineMovePreset::Iris => {
            mask.shape = QiCutMaskShape::Ellipse;
            // CSS circle() percentages use the reference box's normalized diagonal.
            // Express that circle as an aspect-correct ellipse in QiCut's mask model.
            let width = f64::from(sequence_width.max(1));
            let height = f64::from(sequence_height.max(1));
            let normalized_diagonal = ((width * width + height * height) / 2.0).sqrt();
            let diameter = normalized_diagonal * 1.5;
            mask.width_percent = (diameter / width * 100.0).min(1000.0);
            mask.height_percent = (diameter / height * 100.0).min(1000.0);
            Some((
                mask,
                QiCutValue::Vector2 { x: 50.0, y: 50.0 },
                Some(QiCutValue::Vector2 { x: 0.5, y: 0.5 }),
            ))
        }
        QiCutTimelineMovePreset::Diamond => {
            mask.shape = QiCutMaskShape::Diamond;
            mask.width_percent = 200.0;
            mask.height_percent = 200.0;
            Some((
                mask,
                QiCutValue::Vector2 { x: 50.0, y: 50.0 },
                Some(QiCutValue::Vector2 { x: 0.5, y: 0.5 }),
            ))
        }
        QiCutTimelineMovePreset::SplitOpen => {
            Some((mask, QiCutValue::Vector2 { x: 0.0, y: 100.0 }, None))
        }
        QiCutTimelineMovePreset::SplitAcross => {
            Some((mask, QiCutValue::Vector2 { x: 100.0, y: 0.0 }, None))
        }
        _ => None,
    }
}

fn qicut_transition_clip_box_size(
    clip: &QiCutClip,
    sequence_width: u32,
    sequence_height: u32,
) -> (u32, u32) {
    let sequence_width = sequence_width.max(1);
    let sequence_height = sequence_height.max(1);
    let width = clip.visual.width_px.unwrap_or_else(|| {
        clip.visual.height_px.map_or(sequence_width, |height| {
            (f64::from(height) * f64::from(sequence_width) / f64::from(sequence_height))
                .round()
                .clamp(1.0, 16_384.0) as u32
        })
    });
    let height = clip.visual.height_px.unwrap_or_else(|| {
        clip.visual.width_px.map_or(sequence_height, |width| {
            (f64::from(width) * f64::from(sequence_height) / f64::from(sequence_width))
                .round()
                .clamp(1.0, 16_384.0) as u32
        })
    });
    (width, height)
}

fn qicut_transition_move_rest_value(
    clip: &QiCutClip,
    property: QiCutAnimatedProperty,
) -> QiCutValue {
    match property {
        QiCutAnimatedProperty::Position => QiCutValue::Vector2 {
            x: clip.visual.x_px,
            y: clip.visual.y_px,
        },
        QiCutAnimatedProperty::Scale => QiCutValue::Vector2 { x: 1.0, y: 1.0 },
        QiCutAnimatedProperty::RotationDeg => QiCutValue::Scalar {
            value: clip.visual.rotation_deg,
        },
        QiCutAnimatedProperty::RotationYDeg => QiCutValue::Scalar {
            value: clip.visual.transform_3d.rotate_y_deg,
        },
        QiCutAnimatedProperty::Opacity => QiCutValue::Scalar {
            value: clip.visual.opacity,
        },
        QiCutAnimatedProperty::MaskPosition => {
            let mask = clip.visual.mask.unwrap_or_default();
            QiCutValue::Vector2 {
                x: mask.x_percent,
                y: mask.y_percent,
            }
        }
        QiCutAnimatedProperty::MaskSize => {
            let mask = clip.visual.mask.unwrap_or_default();
            QiCutValue::Vector2 {
                x: mask.width_percent,
                y: mask.height_percent,
            }
        }
        QiCutAnimatedProperty::MaskFeatherPercent => QiCutValue::Scalar {
            value: clip.visual.mask.unwrap_or_default().feather_percent,
        },
        QiCutAnimatedProperty::FilterBrightness => QiCutValue::Scalar {
            value: clip
                .visual
                .effects
                .iter()
                .filter_map(|effect| match effect {
                    qicut_project::QiCutEffect::FilterBrightness { factor } => Some(*factor),
                    _ => None,
                })
                .next_back()
                .unwrap_or(1.0),
        },
        QiCutAnimatedProperty::FilterBlurPx => QiCutValue::Scalar { value: 0.0 },
        _ => QiCutValue::Scalar { value: 0.0 },
    }
}

fn qicut_transition_move_preset_value(
    preset: QiCutTimelineMovePreset,
    phase: QiCutTransitionMovePhase,
    property: QiCutAnimatedProperty,
    clip: &QiCutClip,
    sequence_width: u32,
    sequence_height: u32,
) -> Option<QiCutValue> {
    use QiCutAnimatedProperty as Property;
    let entering = matches!(phase, QiCutTransitionMovePhase::Enter);
    let (position_x, position_y) = match preset {
        QiCutTimelineMovePreset::PushLeft | QiCutTimelineMovePreset::SlideLeft => {
            (if entering { 1.0 } else { -1.0 }, 0.0)
        }
        QiCutTimelineMovePreset::PushRight | QiCutTimelineMovePreset::SlideRight => {
            (if entering { -1.0 } else { 1.0 }, 0.0)
        }
        QiCutTimelineMovePreset::PushUp | QiCutTimelineMovePreset::SlideUp => {
            (0.0, if entering { 1.0 } else { -1.0 })
        }
        QiCutTimelineMovePreset::PushDown | QiCutTimelineMovePreset::SlideDown => {
            (0.0, if entering { -1.0 } else { 1.0 })
        }
        QiCutTimelineMovePreset::CameraWhipLeft => (if entering { 0.15 } else { -0.15 }, 0.0),
        QiCutTimelineMovePreset::CameraWhipRight => (if entering { -0.15 } else { 0.15 }, 0.0),
        QiCutTimelineMovePreset::CameraWhipUp => (0.0, if entering { 0.15 } else { -0.15 }),
        QiCutTimelineMovePreset::CameraWhipDown => (0.0, if entering { -0.15 } else { 0.15 }),
        QiCutTimelineMovePreset::RevealLeft if !entering => (-1.0, 0.0),
        _ => (0.0, 0.0),
    };
    // OpenFilm's move catalog uses 100vw/100vh, so displacement is exactly one stage edge.
    let distance_x = f64::from(sequence_width);
    let distance_y = f64::from(sequence_height);
    let (mask_width, mask_height) =
        qicut_transition_clip_box_size(clip, sequence_width, sequence_height);
    match (preset, phase, property) {
        (
            QiCutTimelineMovePreset::PushLeft
            | QiCutTimelineMovePreset::PushRight
            | QiCutTimelineMovePreset::PushUp
            | QiCutTimelineMovePreset::PushDown,
            _,
            Property::Position,
        )
        | (
            QiCutTimelineMovePreset::SlideLeft
            | QiCutTimelineMovePreset::SlideRight
            | QiCutTimelineMovePreset::SlideUp
            | QiCutTimelineMovePreset::SlideDown,
            QiCutTransitionMovePhase::Enter,
            Property::Position,
        )
        | (
            QiCutTimelineMovePreset::RevealLeft,
            QiCutTransitionMovePhase::Exit,
            Property::Position,
        ) => Some(QiCutValue::Vector2 {
            x: clip.visual.x_px + position_x * distance_x,
            y: clip.visual.y_px + position_y * distance_y,
        }),
        (
            QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown,
            _,
            Property::Position,
        ) => Some(QiCutValue::Vector2 {
            x: clip.visual.x_px + position_x * distance_x,
            y: clip.visual.y_px + position_y * distance_y,
        }),
        (
            QiCutTimelineMovePreset::SlideLeft
            | QiCutTimelineMovePreset::SlideRight
            | QiCutTimelineMovePreset::SlideUp
            | QiCutTimelineMovePreset::SlideDown,
            QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 0.92, y: 0.92 }),
        (
            QiCutTimelineMovePreset::SlideLeft
            | QiCutTimelineMovePreset::SlideRight
            | QiCutTimelineMovePreset::SlideUp
            | QiCutTimelineMovePreset::SlideDown,
            QiCutTransitionMovePhase::Exit,
            Property::FilterBrightness,
        ) => Some(QiCutValue::Scalar { value: 0.45 }),
        (QiCutTimelineMovePreset::Squeeze, _, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 0.0, y: 1.0 })
        }
        (QiCutTimelineMovePreset::Squeeze, QiCutTransitionMovePhase::Enter, Property::Position) => {
            Some(QiCutValue::Vector2 {
                x: clip.visual.x_px + f64::from(mask_width) * 0.5,
                y: clip.visual.y_px,
            })
        }
        (QiCutTimelineMovePreset::Squeeze, QiCutTransitionMovePhase::Exit, Property::Position) => {
            Some(QiCutValue::Vector2 {
                x: clip.visual.x_px - f64::from(mask_width) * 0.5,
                y: clip.visual.y_px,
            })
        }
        (
            QiCutTimelineMovePreset::WipeRight
            | QiCutTimelineMovePreset::WipeLeft
            | QiCutTimelineMovePreset::WipeDown
            | QiCutTimelineMovePreset::WipeUp
            | QiCutTimelineMovePreset::RevealLeft,
            QiCutTransitionMovePhase::Enter,
            Property::MaskPosition,
        ) => qicut_transition_move_preset_mask(preset, mask_width, mask_height)
            .map(|(_, start, _)| start),
        (
            QiCutTimelineMovePreset::SoftWipe,
            QiCutTransitionMovePhase::Enter,
            Property::MaskPosition,
        ) => Some(QiCutValue::Vector2 { x: -50.0, y: 50.0 }),
        (
            QiCutTimelineMovePreset::Iris | QiCutTimelineMovePreset::Diamond,
            QiCutTransitionMovePhase::Enter,
            Property::MaskSize,
        ) => Some(QiCutValue::Vector2 { x: 0.0, y: 0.0 }),
        (
            QiCutTimelineMovePreset::SplitOpen,
            QiCutTransitionMovePhase::Enter,
            Property::MaskSize,
        ) => Some(QiCutValue::Vector2 { x: 0.0, y: 100.0 }),
        (
            QiCutTimelineMovePreset::SplitAcross,
            QiCutTransitionMovePhase::Enter,
            Property::MaskSize,
        ) => Some(QiCutValue::Vector2 { x: 100.0, y: 0.0 }),
        (
            QiCutTimelineMovePreset::BlurDissolve,
            QiCutTransitionMovePhase::Enter,
            Property::Opacity,
        )
        | (
            QiCutTimelineMovePreset::BlurRush
            | QiCutTimelineMovePreset::FlashDissolve
            | QiCutTimelineMovePreset::ZoomIn
            | QiCutTimelineMovePreset::ZoomOut
            | QiCutTimelineMovePreset::Spin,
            QiCutTransitionMovePhase::Enter,
            Property::Opacity,
        ) => Some(QiCutValue::Scalar { value: 0.0 }),
        (QiCutTimelineMovePreset::ZoomOut, QiCutTransitionMovePhase::Exit, Property::Opacity)
        | (QiCutTimelineMovePreset::Spin, QiCutTransitionMovePhase::Exit, Property::Opacity) => {
            Some(QiCutValue::Scalar { value: 0.0 })
        }
        (QiCutTimelineMovePreset::BlurDissolve, _, Property::FilterBlurPx) => {
            Some(QiCutValue::Scalar { value: 24.0 })
        }
        (
            QiCutTimelineMovePreset::BlurRush,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 16.0 }),
        (
            QiCutTimelineMovePreset::ZoomIn | QiCutTimelineMovePreset::ZoomOut,
            QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 6.0 }),
        (
            QiCutTimelineMovePreset::ZoomOut,
            QiCutTransitionMovePhase::Enter,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 6.0 }),
        (QiCutTimelineMovePreset::FlashDissolve, _, Property::FilterBrightness) => {
            Some(QiCutValue::Scalar { value: 2.6 })
        }
        (QiCutTimelineMovePreset::BlurRush, QiCutTransitionMovePhase::Enter, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 1.3, y: 1.3 })
        }
        (QiCutTimelineMovePreset::ZoomOut, QiCutTransitionMovePhase::Enter, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 1.6, y: 1.6 })
        }
        (QiCutTimelineMovePreset::BlurRush, QiCutTransitionMovePhase::Exit, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 1.3, y: 1.3 })
        }
        (QiCutTimelineMovePreset::ZoomIn, QiCutTransitionMovePhase::Enter, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 0.6, y: 0.6 })
        }
        (QiCutTimelineMovePreset::ZoomIn, QiCutTransitionMovePhase::Exit, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 1.6, y: 1.6 })
        }
        (QiCutTimelineMovePreset::ZoomOut, QiCutTransitionMovePhase::Exit, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 0.6, y: 0.6 })
        }
        (QiCutTimelineMovePreset::Spin, QiCutTransitionMovePhase::Enter, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 0.4, y: 0.4 })
        }
        (QiCutTimelineMovePreset::Spin, QiCutTransitionMovePhase::Exit, Property::Scale) => {
            Some(QiCutValue::Vector2 { x: 1.8, y: 1.8 })
        }
        (QiCutTimelineMovePreset::Spin, QiCutTransitionMovePhase::Enter, Property::RotationDeg) => {
            Some(QiCutValue::Scalar { value: -120.0 })
        }
        (QiCutTimelineMovePreset::Spin, QiCutTransitionMovePhase::Exit, Property::RotationDeg) => {
            Some(QiCutValue::Scalar { value: 120.0 })
        }
        (
            QiCutTimelineMovePreset::Flip,
            QiCutTransitionMovePhase::Enter,
            Property::RotationYDeg,
        ) => Some(QiCutValue::Scalar { value: -90.0 }),
        (QiCutTimelineMovePreset::Flip, QiCutTransitionMovePhase::Exit, Property::RotationYDeg) => {
            Some(QiCutValue::Scalar { value: 90.0 })
        }
        (
            QiCutTimelineMovePreset::CameraZoomThrough,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 1.8, y: 1.8 }),
        (
            QiCutTimelineMovePreset::CameraZoomThrough,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 14.0 }),
        (
            QiCutTimelineMovePreset::CameraPullBack,
            QiCutTransitionMovePhase::Enter,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 1.6, y: 1.6 }),
        (
            QiCutTimelineMovePreset::CameraPullBack,
            QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 0.7, y: 0.7 }),
        (
            QiCutTimelineMovePreset::CameraPullBack,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 12.0 }),
        (
            QiCutTimelineMovePreset::CameraPullBack,
            QiCutTransitionMovePhase::Exit,
            Property::Opacity,
        ) => Some(QiCutValue::Scalar { value: 0.0 }),
        (
            QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 1.3, y: 1.3 }),
        (
            QiCutTimelineMovePreset::CameraWhipLeft
            | QiCutTimelineMovePreset::CameraWhipRight
            | QiCutTimelineMovePreset::CameraWhipUp
            | QiCutTimelineMovePreset::CameraWhipDown,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 20.0 }),
        (
            QiCutTimelineMovePreset::CameraSpin | QiCutTimelineMovePreset::CameraSpinBack,
            QiCutTransitionMovePhase::Enter,
            Property::RotationDeg,
        ) => Some(QiCutValue::Scalar {
            value: if preset == QiCutTimelineMovePreset::CameraSpin {
                -25.0
            } else {
                25.0
            },
        }),
        (
            QiCutTimelineMovePreset::CameraSpin | QiCutTimelineMovePreset::CameraSpinBack,
            QiCutTransitionMovePhase::Exit,
            Property::RotationDeg,
        ) => Some(QiCutValue::Scalar {
            value: if preset == QiCutTimelineMovePreset::CameraSpin {
                25.0
            } else {
                -25.0
            },
        }),
        (
            QiCutTimelineMovePreset::CameraSpin | QiCutTimelineMovePreset::CameraSpinBack,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 1.7, y: 1.7 }),
        (
            QiCutTimelineMovePreset::CameraSpin | QiCutTimelineMovePreset::CameraSpinBack,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 12.0 }),
        (
            QiCutTimelineMovePreset::CameraFlashZoom,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::Scale,
        ) => Some(QiCutValue::Vector2 { x: 1.3, y: 1.3 }),
        (
            QiCutTimelineMovePreset::CameraFlashZoom,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 6.0 }),
        (
            QiCutTimelineMovePreset::CameraFlashZoom,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBrightness,
        ) => Some(QiCutValue::Scalar { value: 3.5 }),
        (
            QiCutTimelineMovePreset::CameraBlur,
            QiCutTransitionMovePhase::Enter | QiCutTransitionMovePhase::Exit,
            Property::FilterBlurPx,
        ) => Some(QiCutValue::Scalar { value: 22.0 }),
        _ => None,
    }
}

fn qicut_transition_move_track(
    clip: &QiCutClip,
    property: QiCutAnimatedProperty,
    from: QiCutValue,
    to: QiCutValue,
    phase: QiCutTransitionMovePhase,
    duration_us: u64,
    easing: QiCutBezierCurve,
) -> Result<QiCutAnimationTrack, QiCutCoreError> {
    let clip_duration_us = qicut_transition_duration(clip)?;
    let start = match phase {
        QiCutTransitionMovePhase::Enter => clip.animation_offset_us,
        QiCutTransitionMovePhase::Exit => clip
            .animation_offset_us
            .checked_add(clip_duration_us.saturating_sub(duration_us))
            .ok_or_else(|| qicut_transition_error("move animation time overflowed"))?,
    };
    let end = start
        .checked_add(duration_us)
        .ok_or_else(|| qicut_transition_error("move animation time overflowed"))?;
    let midpoint = start.saturating_add(duration_us / 2);
    let keyframes =
        if property == QiCutAnimatedProperty::RotationYDeg && midpoint > start && midpoint < end {
            match phase {
                QiCutTransitionMovePhase::Enter => vec![
                    QiCutKeyframe {
                        at_us: start,
                        value: from.clone(),
                        easing: QiCutEasing::Bezier,
                        bezier: Some(easing),
                    },
                    QiCutKeyframe {
                        at_us: midpoint,
                        value: from,
                        easing: QiCutEasing::Bezier,
                        bezier: Some(easing),
                    },
                    QiCutKeyframe {
                        at_us: end,
                        value: to,
                        easing: QiCutEasing::Linear,
                        bezier: None,
                    },
                ],
                QiCutTransitionMovePhase::Exit => vec![
                    QiCutKeyframe {
                        at_us: start,
                        value: from,
                        easing: QiCutEasing::Bezier,
                        bezier: Some(easing),
                    },
                    QiCutKeyframe {
                        at_us: midpoint,
                        value: to.clone(),
                        easing: QiCutEasing::Bezier,
                        bezier: Some(easing),
                    },
                    QiCutKeyframe {
                        at_us: end,
                        value: to,
                        easing: QiCutEasing::Linear,
                        bezier: None,
                    },
                ],
            }
        } else {
            vec![
                QiCutKeyframe {
                    at_us: start,
                    value: from,
                    easing: QiCutEasing::Bezier,
                    bezier: Some(easing),
                },
                QiCutKeyframe {
                    at_us: end,
                    value: to,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                },
            ]
        };
    Ok(QiCutAnimationTrack {
        property,
        keyframes,
    })
}

fn qicut_transition_camera_shake_tracks(
    clip: &QiCutClip,
    phase: QiCutTransitionMovePhase,
    sequence_width: u32,
    sequence_height: u32,
    duration_us: u64,
) -> Result<Vec<QiCutAnimationTrack>, QiCutCoreError> {
    use QiCutAnimatedProperty as Property;

    let clip_duration_us = qicut_transition_duration(clip)?;
    let start = match phase {
        QiCutTransitionMovePhase::Enter => clip.animation_offset_us,
        QiCutTransitionMovePhase::Exit => clip
            .animation_offset_us
            .checked_add(clip_duration_us.saturating_sub(duration_us))
            .ok_or_else(|| qicut_transition_error("camera shake animation time overflowed"))?,
    };
    let width = f64::from(sequence_width.max(1));
    let height = f64::from(sequence_height.max(1));
    let points: &[(u32, f64, f64, f64, f64)] = match phase {
        QiCutTransitionMovePhase::Exit => &[
            (0, 0.0, 0.0, 1.15, 0.0),
            (25, -0.03, 0.02, 1.15, 0.0),
            (50, 0.03, -0.02, 1.2, 0.0),
            (75, -0.02, -0.01, 1.2, 0.0),
            (100, 0.02, 0.01, 1.25, 6.0),
        ],
        QiCutTransitionMovePhase::Enter => &[
            (0, -0.02, 0.01, 1.25, 6.0),
            (30, 0.02, -0.01, 1.2, 0.0),
            (60, -0.01, 0.01, 1.1, 0.0),
            (100, 0.0, 0.0, 1.0, 0.0),
        ],
    };
    let tracks = [Property::Position, Property::Scale, Property::FilterBlurPx]
        .into_iter()
        .map(|property| -> Result<_, QiCutCoreError> {
            let mut keyframes: Vec<QiCutKeyframe> = Vec::with_capacity(points.len());
            for (percent, x, y, scale, blur) in points {
                let offset_us = ((u128::from(duration_us) * u128::from(*percent)) / 100) as u64;
                let at_us = start.checked_add(offset_us).ok_or_else(|| {
                    qicut_transition_error("camera shake animation time overflowed")
                })?;
                let value = match property {
                    Property::Position => QiCutValue::Vector2 {
                        x: clip.visual.x_px + x * width,
                        y: clip.visual.y_px + y * height,
                    },
                    Property::Scale => QiCutValue::Vector2 {
                        x: *scale,
                        y: *scale,
                    },
                    Property::FilterBlurPx => QiCutValue::Scalar { value: *blur },
                    _ => unreachable!("camera shake only animates position, scale, and blur"),
                };
                if let Some(last) = keyframes.last_mut().filter(|last| last.at_us == at_us) {
                    last.value = value;
                } else {
                    keyframes.push(QiCutKeyframe {
                        at_us,
                        value,
                        easing: QiCutEasing::Linear,
                        bezier: None,
                    });
                }
            }
            Ok(QiCutAnimationTrack {
                property,
                keyframes,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(tracks)
}

fn qicut_transition_move_animations(
    clip: &mut QiCutClip,
    preset: QiCutTimelineMovePreset,
    phase: QiCutTransitionMovePhase,
    sequence_width: u32,
    sequence_height: u32,
    duration_us: u64,
) -> Result<(), QiCutCoreError> {
    if preset == QiCutTimelineMovePreset::Flip {
        clip.visual.transform_3d.projection = QiCutTransformProjection::Orthographic;
    }
    if preset == QiCutTimelineMovePreset::CameraShake {
        let tracks = qicut_transition_camera_shake_tracks(
            clip,
            phase,
            sequence_width,
            sequence_height,
            duration_us,
        )?;
        clip.animations.extend(tracks);
        return Ok(());
    }
    if matches!(phase, QiCutTransitionMovePhase::Enter)
        && qicut_transition_move_uses_mask(preset)
        && clip.visual.mask.is_some()
    {
        return Err(qicut_transition_error(format!(
            "move preset '{}' requires an unmasked incoming clip",
            preset.label()
        )));
    }
    if matches!(phase, QiCutTransitionMovePhase::Enter) {
        let (mask_width, mask_height) =
            qicut_transition_clip_box_size(clip, sequence_width, sequence_height);
        clip.visual.mask = qicut_transition_move_preset_mask(preset, mask_width, mask_height)
            .map(|(mask, _, _)| mask);
    }
    let easing = qicut_transition_move_easing(preset, phase);
    let properties = qicut_transition_move_properties(preset, phase);
    for property in properties {
        let rest = qicut_transition_move_rest_value(clip, property);
        let Some(target) = qicut_transition_move_preset_value(
            preset,
            phase,
            property,
            clip,
            sequence_width,
            sequence_height,
        ) else {
            continue;
        };
        let (from, to) = match phase {
            QiCutTransitionMovePhase::Enter => (target, rest),
            QiCutTransitionMovePhase::Exit => (rest, target),
        };
        clip.animations.push(qicut_transition_move_track(
            clip,
            property,
            from,
            to,
            phase,
            duration_us,
            easing,
        )?);
    }
    Ok(())
}

fn qicut_transition_move_conflicts(
    clip: &QiCutClip,
    preset: QiCutTimelineMovePreset,
    phase: QiCutTransitionMovePhase,
) -> bool {
    let properties = qicut_transition_move_properties(preset, phase);
    clip.animations
        .iter()
        .any(|animation| properties.contains(&animation.property))
        || (preset == QiCutTimelineMovePreset::SoftWipe
            && matches!(phase, QiCutTransitionMovePhase::Enter)
            && clip
                .animations
                .iter()
                .any(|animation| animation.property == QiCutAnimatedProperty::MaskFeatherPercent))
        || (matches!(phase, QiCutTransitionMovePhase::Enter)
            && qicut_transition_move_uses_mask(preset)
            && clip.visual.mask.is_some())
}

fn qicut_transition_add_overlap_head(
    project: &mut QiCutProject,
    transition: &mut QiCutTimelineTransition,
    original_incoming: &QiCutClip,
    duration_us: u64,
    ripple_clips: Vec<QiCutTimelineRippleClipState>,
) -> Result<Vec<String>, QiCutCoreError> {
    let linked_incoming = qicut_transition_clips_at_linked_edge(
        project,
        &transition.sequence_id,
        &original_incoming.id,
        true,
    )?
    .into_iter()
    .filter(|(_, clip)| clip.id != original_incoming.id)
    .collect::<Vec<_>>();
    let (_, anchor_track, outgoing) =
        qicut_transition_clip(project, &transition.sequence_id, &transition.first_clip_id)
            .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
    let anchor_track_id = anchor_track.id.clone();
    let outgoing = outgoing.clone();
    let cut_us = outgoing
        .start_us
        .checked_add(qicut_transition_duration(&outgoing)?)
        .ok_or_else(|| qicut_transition_error("outgoing clip timeline end overflowed"))?;
    let mut excluded_linked_move_ids = HashSet::from([transition.first_clip_id.clone()]);
    excluded_linked_move_ids.insert(original_incoming.id.clone());
    excluded_linked_move_ids.extend(linked_incoming.iter().map(|(_, clip)| clip.id.clone()));
    let linked_outgoing_candidates = if transition.kind == QiCutTimelineTransitionKind::Move {
        original_incoming
            .link_group_id
            .as_deref()
            .map(|group_id| {
                qicut_transition_linked_picture_clips_ending_at(
                    project,
                    &transition.sequence_id,
                    group_id,
                    cut_us,
                    &excluded_linked_move_ids,
                )
            })
            .transpose()?
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let (sequence, source_track, _) =
        qicut_transition_clip(project, &transition.sequence_id, &original_incoming.id)
            .ok_or_else(|| QiCutCoreError::NotFound(original_incoming.id.clone()))?;
    let source_track_id = source_track.id.clone();
    let sequence_id = sequence.id.clone();
    let sequence_width = sequence.width;
    let sequence_height = sequence.height;
    let (_, first_has_audio) = qicut_transition_clip_modes(project, &outgoing);
    let (incoming_has_picture, incoming_has_audio) =
        qicut_transition_clip_modes(project, original_incoming);
    let first_affects_audio = match transition.kind {
        QiCutTimelineTransitionKind::Dissolve => first_has_audio,
        QiCutTimelineTransitionKind::Crossfade => true,
        QiCutTimelineTransitionKind::Move => first_has_audio,
        _ => false,
    };
    let head_affects_audio = match transition.kind {
        QiCutTimelineTransitionKind::Dissolve => incoming_has_audio,
        QiCutTimelineTransitionKind::Crossfade => true,
        QiCutTimelineTransitionKind::Move => incoming_has_audio,
        _ => false,
    };
    let head_affects_visual =
        transition.kind == QiCutTimelineTransitionKind::Dissolve && incoming_has_picture;
    let head_track_kind = if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move
    ) {
        QiCutTrackKind::Overlay
    } else {
        QiCutTrackKind::Audio
    };
    let head_track_id = qicut_transition_child_id(project, &transition.id, "overlap_track");
    let rest_clip_id = qicut_transition_child_id(project, &transition.id, "overlap_rest");
    let primary_link_group_id = original_incoming
        .link_group_id
        .clone()
        .unwrap_or_else(|| qicut_transition_child_id(project, &transition.id, "overlap_link"));
    let (mut head_clip, mut rest_clip) = qicut_transition_make_overlap_clips(
        original_incoming,
        &rest_clip_id,
        cut_us,
        duration_us,
        head_affects_audio,
        head_affects_visual,
    )?;
    head_clip.link_group_id = Some(primary_link_group_id.clone());
    rest_clip.link_group_id = Some(primary_link_group_id);
    let transition_name = match transition.kind {
        QiCutTimelineTransitionKind::Dissolve => format!("QiCut Dissolve {}", transition.id),
        QiCutTimelineTransitionKind::Move => format!("QiCut Move {}", transition.id),
        _ => format!("QiCut Audio Crossfade {}", transition.id),
    };
    let head_above_anchor = matches!(
        transition.kind,
        QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move
    );
    let mut expected_first_clip = None;
    if transition.kind == QiCutTimelineTransitionKind::Move {
        let preset = transition.move_preset.ok_or_else(|| {
            qicut_transition_error("move transitions require a supported move preset")
        })?;
        qicut_transition_move_animations(
            &mut head_clip,
            preset,
            QiCutTransitionMovePhase::Enter,
            sequence_width,
            sequence_height,
            duration_us,
        )?;
        let outgoing_duration = qicut_transition_duration(&outgoing)?;
        let mut expected = outgoing.clone();
        qicut_transition_move_animations(
            &mut expected,
            preset,
            QiCutTransitionMovePhase::Exit,
            sequence_width,
            sequence_height,
            duration_us,
        )?;
        if first_affects_audio {
            let mut state = transition.first_fade_state.clone();
            state.audio_fade_out_us = duration_us;
            state.audio_fade_origin_duration_us = outgoing_duration;
            state.audio_fade_offset_us = 0;
            qicut_transition_restore_state(&mut expected, &state);
        }
        expected_first_clip = Some(expected);
    }
    let mut linked_splits = Vec::with_capacity(linked_incoming.len());
    let mut linked_changed_ids = Vec::new();
    let mut linked_outgoing_moves = Vec::new();
    let split = QiCutTimelineTransitionSplitState {
        source_track_id: source_track_id.clone(),
        anchor_track_id: anchor_track_id.clone(),
        head_above_anchor,
        head_track_id: head_track_id.clone(),
        head_track_kind,
        first_affects_audio,
        head_affects_audio,
        head_affects_visual,
        original_clip: original_incoming.clone(),
        expected_head_clip: head_clip.clone(),
        expected_rest_clip: rest_clip.clone(),
        original_first_clip: (transition.kind == QiCutTimelineTransitionKind::Move)
            .then_some(outgoing.clone()),
        expected_first_clip: expected_first_clip.clone(),
        ripple_clips,
        linked_splits: Vec::new(),
        linked_outgoing_moves: Vec::new(),
    };
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before overlap insertion");
    let source_track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == source_track_id)
        .expect("source track was validated before overlap insertion");
    let incoming_index = source_track
        .clips
        .iter()
        .position(|clip| clip.id == original_incoming.id)
        .expect("incoming clip was validated before overlap insertion");
    source_track.clips[incoming_index] = rest_clip;
    let anchor_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == anchor_track_id)
        .expect("anchor track was validated before overlap insertion");
    let head_track_index = if head_above_anchor {
        anchor_index
    } else {
        anchor_index + 1
    };
    let transition_track = QiCutTrack {
        id: head_track_id.clone(),
        name: transition_name,
        kind: head_track_kind,
        enabled: true,
        muted: false,
        audio_gain: 1.0,
        audio_pan: 0.0,
        locked: false,
        timeline_height_px: None,
        collapsed: false,
        audio_role_override: None,
        clips: vec![head_clip],
        captions: Vec::new(),
        caption_header: None,
        caption_language: None,
        caption_label: None,
        caption_notes: Vec::new(),
        caption_regions: Vec::new(),
        caption_styles: Vec::new(),
    };
    sequence.tracks.insert(head_track_index, transition_track);
    for (ordinal, (linked_source_track_id, linked_original)) in
        linked_incoming.into_iter().enumerate()
    {
        let ordinal = u32::try_from(ordinal + 1)
            .map_err(|_| qicut_transition_error("linked split ordinal exceeds supported range"))?;
        let (linked_split, changed) = qicut_transition_add_linked_overlap_head(
            project,
            transition,
            &linked_source_track_id,
            &linked_original,
            cut_us,
            duration_us,
            ordinal,
        )?;
        linked_splits.push(linked_split);
        linked_changed_ids.extend(changed);
    }
    if transition.kind == QiCutTimelineTransitionKind::Move {
        for (track_id, original) in linked_outgoing_candidates {
            let (_, track, _) = qicut_transition_clip(project, &sequence_id, &original.id)
                .ok_or_else(|| QiCutCoreError::NotFound(original.id.clone()))?;
            if track.locked {
                return Err(qicut_transition_error(format!(
                    "linked outgoing picture track is locked: {track_id}"
                )));
            }
            let preset = transition.move_preset.ok_or_else(|| {
                qicut_transition_error("move transitions require a supported move preset")
            })?;
            if qicut_transition_move_conflicts(&original, preset, QiCutTransitionMovePhase::Exit) {
                return Err(qicut_transition_error(format!(
                    "linked outgoing picture clip '{}' already has an animation required by move preset '{}'",
                    original.id,
                    preset.label()
                )));
            }
            let mut expected = original.clone();
            qicut_transition_move_animations(
                &mut expected,
                preset,
                QiCutTransitionMovePhase::Exit,
                sequence_width,
                sequence_height,
                duration_us,
            )?;
            qicut_transition_replace_clip(project, &sequence_id, &expected)?;
            linked_changed_ids.push(original.id.clone());
            linked_outgoing_moves.push(QiCutTimelineTransitionLinkedOutgoingMoveState {
                track_id,
                original_clip: original,
                expected_clip: expected,
            });
        }
    }
    if let Some(expected) = expected_first_clip.as_ref() {
        qicut_transition_replace_clip(project, &sequence_id, expected)?;
    } else if first_affects_audio {
        let (_, _, outgoing) =
            qicut_transition_clip(project, &transition.sequence_id, &transition.first_clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
        let outgoing_duration = qicut_transition_duration(outgoing)?;
        let mut outgoing_state = transition.first_fade_state.clone();
        outgoing_state.audio_fade_out_us = duration_us;
        outgoing_state.audio_fade_origin_duration_us = outgoing_duration;
        outgoing_state.audio_fade_offset_us = 0;
        qicut_transition_write_state(
            project,
            &transition.sequence_id,
            &transition.first_clip_id,
            &outgoing_state,
        )?;
    }
    transition.affects_audio = first_affects_audio || head_affects_audio;
    transition.affects_visual =
        head_affects_visual || transition.kind == QiCutTimelineTransitionKind::Move;
    transition.second_clip_id = Some(original_incoming.id.clone());
    let mut split = split;
    split.linked_splits = linked_splits;
    split.linked_outgoing_moves = linked_outgoing_moves;
    transition.split = Some(split);
    let mut changed_ids = vec![
        source_track_id,
        anchor_track_id,
        head_track_id,
        original_incoming.id.clone(),
        rest_clip_id,
    ];
    changed_ids.extend(linked_changed_ids);
    Ok(changed_ids)
}

fn qicut_transition_add_linked_overlap_head(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
    source_track_id: &str,
    original: &QiCutClip,
    cut_us: u64,
    duration_us: u64,
    ordinal: u32,
) -> Result<(QiCutTimelineTransitionLinkedSplitState, Vec<String>), QiCutCoreError> {
    let (sequence, source_track, _) =
        qicut_transition_clip(project, &transition.sequence_id, &original.id)
            .ok_or_else(|| QiCutCoreError::NotFound(original.id.clone()))?;
    if source_track.id != source_track_id {
        return Err(qicut_transition_error(format!(
            "linked source clip '{}' moved during transition preparation",
            original.id
        )));
    }
    if source_track.locked {
        return Err(qicut_transition_error(format!(
            "linked source track is locked: {source_track_id}"
        )));
    }
    let sequence_id = sequence.id.clone();
    let (has_picture, has_audio) = qicut_transition_clip_modes(project, original);
    if !has_picture && !has_audio {
        return Err(qicut_transition_error(format!(
            "linked source clip '{}' has no transition-capable media channel",
            original.id
        )));
    }
    let (head_affects_audio, head_affects_visual) =
        qicut_transition_overlap_head_channels(transition.kind, has_picture, has_audio);
    let head_track_kind = if has_picture {
        QiCutTrackKind::Overlay
    } else {
        QiCutTrackKind::Audio
    };
    let (anchor_track_id, head_above_anchor) = qicut_transition_linked_anchor_track(
        project,
        &sequence_id,
        source_track_id,
        cut_us,
        has_picture,
    )?;
    let head_track_id = qicut_transition_child_id(
        project,
        &transition.id,
        &format!("overlap_linked_{ordinal}_track"),
    );
    let rest_clip_id = qicut_transition_child_id(
        project,
        &transition.id,
        &format!("overlap_linked_{ordinal}_rest"),
    );
    let (mut head_clip, rest_clip) = qicut_transition_make_overlap_clips(
        original,
        &rest_clip_id,
        cut_us,
        duration_us,
        head_affects_audio,
        head_affects_visual,
    )?;
    if transition.kind == QiCutTimelineTransitionKind::Move && has_picture {
        let preset = transition.move_preset.ok_or_else(|| {
            qicut_transition_error("move transitions require a supported move preset")
        })?;
        if qicut_transition_move_conflicts(original, preset, QiCutTransitionMovePhase::Enter) {
            return Err(qicut_transition_error(format!(
                "linked incoming picture clip '{}' already has an animation required by move preset '{}'",
                original.id,
                preset.label()
            )));
        }
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        qicut_transition_move_animations(
            &mut head_clip,
            preset,
            QiCutTransitionMovePhase::Enter,
            sequence.width,
            sequence.height,
            duration_us,
        )?;
    }
    let head_track_name = format!(
        "QiCut {:?} {} Linked {ordinal}",
        transition.kind, transition.id
    );
    let split = QiCutTimelineTransitionLinkedSplitState {
        source_track_id: source_track_id.to_owned(),
        anchor_track_id: anchor_track_id.clone(),
        head_above_anchor,
        head_track_id: head_track_id.clone(),
        head_track_name: head_track_name.clone(),
        head_track_kind,
        head_affects_audio,
        head_affects_visual,
        original_clip: original.clone(),
        expected_head_clip: head_clip.clone(),
        expected_rest_clip: rest_clip.clone(),
    };
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked overlap insertion");
    let source_track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == source_track_id)
        .expect("linked source track was validated before overlap insertion");
    let source_index = source_track
        .clips
        .iter()
        .position(|clip| clip.id == original.id)
        .expect("linked source clip was validated before overlap insertion");
    source_track.clips[source_index] = rest_clip;
    let anchor_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == anchor_track_id)
        .expect("linked anchor track was validated before overlap insertion");
    let insert_index = if head_above_anchor {
        anchor_index
    } else {
        anchor_index + 1
    };
    sequence.tracks.insert(
        insert_index,
        QiCutTrack {
            id: head_track_id.clone(),
            name: head_track_name,
            kind: head_track_kind,
            enabled: true,
            muted: false,
            audio_gain: 1.0,
            audio_pan: 0.0,
            locked: false,
            timeline_height_px: None,
            collapsed: false,
            audio_role_override: None,
            clips: vec![head_clip],
            captions: Vec::new(),
            caption_header: None,
            caption_language: None,
            caption_label: None,
            caption_notes: Vec::new(),
            caption_regions: Vec::new(),
            caption_styles: Vec::new(),
        },
    );
    Ok((
        split,
        vec![
            source_track_id.to_owned(),
            anchor_track_id,
            head_track_id,
            original.id.clone(),
            rest_clip_id,
        ],
    ))
}

fn qicut_transition_linked_anchor_track(
    project: &QiCutProject,
    sequence_id: &str,
    source_track_id: &str,
    cut_us: u64,
    has_picture: bool,
) -> Result<(String, bool), QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let compatible = |kind| {
        matches!(
            (has_picture, kind),
            (true, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                | (false, QiCutTrackKind::Audio)
        )
    };
    for track in &sequence.tracks {
        if !compatible(track.kind) || track.id == source_track_id || track.locked {
            continue;
        }
        for clip in &track.clips {
            let (clip_has_picture, _) = qicut_transition_clip_modes(project, clip);
            if clip_has_picture != has_picture {
                continue;
            }
            let end_us = clip
                .start_us
                .checked_add(qicut_transition_duration(clip)?)
                .ok_or_else(|| qicut_transition_error("linked anchor clip end overflowed"))?;
            if end_us.abs_diff(cut_us) <= QICUT_LINKED_EDGE_ALIGNMENT_TOLERANCE_US {
                return Ok((track.id.clone(), has_picture));
            }
        }
    }
    let source_track = sequence
        .tracks
        .iter()
        .find(|track| track.id == source_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(source_track_id.to_owned()))?;
    Ok((source_track.id.clone(), has_picture))
}

fn qicut_transition_linked_picture_clips_ending_at(
    project: &QiCutProject,
    sequence_id: &str,
    group_id: &str,
    cut_us: u64,
    excluded_clip_ids: &HashSet<String>,
) -> Result<Vec<(String, QiCutClip)>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut matches = Vec::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            if excluded_clip_ids.contains(&clip.id)
                || clip.link_group_id.as_deref() != Some(group_id)
            {
                continue;
            }
            let (has_picture, _) = qicut_transition_clip_modes(project, clip);
            if !has_picture {
                continue;
            }
            let end_us = clip
                .start_us
                .checked_add(qicut_transition_duration(clip)?)
                .ok_or_else(|| qicut_transition_error("linked outgoing clip end overflowed"))?;
            if end_us.abs_diff(cut_us) <= QICUT_LINKED_EDGE_ALIGNMENT_TOLERANCE_US {
                matches.push((track.id.clone(), clip.clone()));
                if matches.len() > QICUT_TRANSITION_RIPPLE_CLIP_LIMIT {
                    return Err(qicut_transition_error(format!(
                        "linked transition exceeds the {QICUT_TRANSITION_RIPPLE_CLIP_LIMIT}-clip limit"
                    )));
                }
            }
        }
    }
    Ok(matches)
}

fn qicut_transition_remove_overlap_head(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
    restore_outgoing: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let split = transition.split.as_ref().ok_or_else(|| {
        qicut_transition_error("overlap transition is missing its split snapshot")
    })?;
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == transition.sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition.sequence_id.clone()))?;
    let source_track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == split.source_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(split.source_track_id.clone()))?;
    let rest_index = source_track
        .clips
        .iter()
        .position(|clip| clip.id == split.expected_rest_clip.id)
        .ok_or_else(|| QiCutCoreError::NotFound(split.expected_rest_clip.id.clone()))?;
    source_track.clips[rest_index] = split.original_clip.clone();
    let head_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == split.head_track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(split.head_track_id.clone()))?;
    sequence.tracks.remove(head_track_index);
    let mut changed_ids = vec![
        split.source_track_id.clone(),
        split.anchor_track_id.clone(),
        split.head_track_id.clone(),
        split.expected_rest_clip.id.clone(),
        split.original_clip.id.clone(),
    ];
    for linked in &split.linked_splits {
        let source_track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == linked.source_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(linked.source_track_id.clone()))?;
        let rest_index = source_track
            .clips
            .iter()
            .position(|clip| clip.id == linked.expected_rest_clip.id)
            .ok_or_else(|| QiCutCoreError::NotFound(linked.expected_rest_clip.id.clone()))?;
        source_track.clips[rest_index] = linked.original_clip.clone();
        let head_track_index = sequence
            .tracks
            .iter()
            .position(|track| track.id == linked.head_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(linked.head_track_id.clone()))?;
        sequence.tracks.remove(head_track_index);
        changed_ids.extend([
            linked.source_track_id.clone(),
            linked.anchor_track_id.clone(),
            linked.head_track_id.clone(),
            linked.expected_rest_clip.id.clone(),
            linked.original_clip.id.clone(),
        ]);
    }
    if restore_outgoing {
        for move_state in &split.linked_outgoing_moves {
            qicut_transition_replace_clip(
                project,
                &transition.sequence_id,
                &move_state.original_clip,
            )?;
            changed_ids.push(move_state.original_clip.id.clone());
        }
        if let Some(original) = split.original_first_clip.as_ref() {
            qicut_transition_replace_clip(project, &transition.sequence_id, original)?;
            changed_ids.push(transition.first_clip_id.clone());
        } else if split.first_affects_audio {
            qicut_transition_write_state(
                project,
                &transition.sequence_id,
                &transition.first_clip_id,
                &transition.first_fade_state,
            )?;
            changed_ids.push(transition.first_clip_id.clone());
        }
        for target in &transition.fade_targets {
            qicut_transition_write_state(
                project,
                &transition.sequence_id,
                &target.clip_id,
                &target.state,
            )?;
            changed_ids.push(target.clip_id.clone());
        }
    }
    Ok(changed_ids)
}

fn qicut_transition_add_white_overlay(
    project: &mut QiCutProject,
    transition: &mut QiCutTimelineTransition,
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == transition.sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition.sequence_id.clone()))?;
    let outgoing = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == transition.first_clip_id)
                .map(|clip| (track.id.clone(), clip))
        })
        .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
    let source_track_id = outgoing.0;
    let cut_us = outgoing
        .1
        .start_us
        .checked_add(qicut_transition_duration(outgoing.1)?)
        .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?;
    let half_duration_us = transition.duration_us / 2;
    let overlay_start_us = match transition.edge {
        Some(QiCutTimelineTransitionEdge::In) => outgoing.1.start_us,
        Some(QiCutTimelineTransitionEdge::Out) => cut_us
            .checked_sub(transition.duration_us)
            .ok_or_else(|| qicut_transition_error("dip-to-white start time underflowed"))?,
        None => cut_us
            .checked_sub(half_duration_us)
            .ok_or_else(|| qicut_transition_error("dip-to-white start time underflowed"))?,
    };
    let track_id = qicut_transition_child_id(project, &transition.id, "white_track");
    let clip_id = qicut_transition_child_id(project, &transition.id, "white_clip");
    let composition_id = qicut_transition_child_id(project, &transition.id, "white_composition");
    let layer_id = qicut_transition_child_id(project, &transition.id, "white_layer");
    let width = sequence.width;
    let height = sequence.height;
    let composition_name = format!("QiCut Dip to White {}", transition.id);
    let composition = QiCutComposition {
        id: composition_id.clone(),
        name: composition_name.clone(),
        width,
        height,
        duration_us: transition.duration_us,
        layers: vec![QiCutLayer {
            id: layer_id.clone(),
            name: "QiCut White Frame".to_owned(),
            content: QiCutLayerContent::Shape {
                shape: QiCutShape::Rectangle,
                fill: "#ffffff".to_owned(),
            },
            visual: QiCutLayerVisual {
                width_px: Some(width),
                height_px: Some(height),
                ..QiCutLayerVisual::default()
            },
            animations: Vec::new(),
            text_animation: None,
            render_shadow_only: false,
        }],
        source_document_path: None,
        timeline_sequence_id: None,
        provenance: None,
        timeline_track_origins: Vec::new(),
    };
    let overlay_clip = QiCutClip {
        id: clip_id.clone(),
        link_group_id: None,
        source: QiCutClipSource::Composition {
            composition_id: composition_id.clone(),
        },
        start_us: overlay_start_us,
        source_in_us: 0,
        source_out_us: transition.duration_us,
        playback_rate: QiCutRational {
            numerator: 1,
            denominator: 1,
        },
        enabled: true,
        audio_gain: 1.0,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: half_duration_us,
        visual_fade_out_us: half_duration_us,
        visual_fade_origin_duration_us: transition.duration_us,
        visual_fade_offset_us: 0,
        visual: QiCutClipVisual::default(),
        animations: Vec::new(),
        motion_presets: Vec::new(),
        animation_offset_us: 0,
    };
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == transition.sequence_id)
        .expect("sequence was validated before white-overlay insertion");
    let source_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == source_track_id)
        .expect("source track was validated before white-overlay insertion");
    sequence.tracks.insert(
        source_track_index + 1,
        QiCutTrack {
            id: track_id.clone(),
            name: composition_name,
            kind: QiCutTrackKind::Overlay,
            enabled: true,
            muted: false,
            audio_gain: 1.0,
            audio_pan: 0.0,
            locked: false,
            timeline_height_px: None,
            collapsed: false,
            audio_role_override: None,
            clips: vec![overlay_clip],
            captions: Vec::new(),
            caption_header: None,
            caption_language: None,
            caption_label: None,
            caption_notes: Vec::new(),
            caption_regions: Vec::new(),
            caption_styles: Vec::new(),
        },
    );
    project.compositions.push(composition);
    transition.white_overlay_track_id = Some(track_id.clone());
    transition.white_overlay_clip_id = Some(clip_id.clone());
    transition.white_overlay_composition_id = Some(composition_id.clone());
    transition.white_overlay_layer_id = Some(layer_id.clone());
    Ok(vec![track_id, clip_id, composition_id, layer_id])
}

fn qicut_transition_resize_white_overlay(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
    duration_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let track_id = transition
        .white_overlay_track_id
        .as_deref()
        .ok_or_else(|| qicut_transition_error("dip_white is missing its overlay track"))?;
    let clip_id = transition
        .white_overlay_clip_id
        .as_deref()
        .ok_or_else(|| qicut_transition_error("dip_white is missing its overlay clip"))?;
    let composition_id = transition
        .white_overlay_composition_id
        .as_deref()
        .ok_or_else(|| qicut_transition_error("dip_white is missing its overlay composition"))?;
    let outgoing =
        qicut_transition_clip(project, &transition.sequence_id, &transition.first_clip_id)
            .map(|(_, _, clip)| clip)
            .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
    let cut_us = outgoing
        .start_us
        .checked_add(qicut_transition_duration(outgoing)?)
        .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?;
    let half_duration_us = duration_us / 2;
    let start_us = match transition.edge {
        Some(QiCutTimelineTransitionEdge::In) => outgoing.start_us,
        Some(QiCutTimelineTransitionEdge::Out) => cut_us
            .checked_sub(duration_us)
            .ok_or_else(|| qicut_transition_error("dip-to-white start time underflowed"))?,
        None => cut_us
            .checked_sub(half_duration_us)
            .ok_or_else(|| qicut_transition_error("dip-to-white start time underflowed"))?,
    };
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == transition.sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition.sequence_id.clone()))?;
    let track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(track_id.to_owned()))?;
    if track.locked {
        return Err(qicut_transition_error(format!(
            "track is locked: {track_id}"
        )));
    }
    let clip = track
        .clips
        .iter_mut()
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    clip.start_us = start_us;
    clip.source_out_us = duration_us;
    clip.visual_fade_in_us = half_duration_us;
    clip.visual_fade_out_us = half_duration_us;
    clip.visual_fade_origin_duration_us = duration_us;
    let composition = project
        .compositions
        .iter_mut()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.to_owned()))?;
    composition.duration_us = duration_us;
    Ok(vec![
        track_id.to_owned(),
        clip_id.to_owned(),
        composition_id.to_owned(),
    ])
}

fn qicut_transition_remove_white_overlay(
    project: &mut QiCutProject,
    transition: &QiCutTimelineTransition,
) -> Result<Vec<String>, QiCutCoreError> {
    if !qicut_timeline_transition_white_overlay_is_current(project, transition) {
        return Err(qicut_transition_error(
            "the generated dip-to-white overlay changed outside timeline.transition; refusing to delete it",
        ));
    }
    let track_id = transition
        .white_overlay_track_id
        .as_deref()
        .expect("current overlay has a track ID")
        .to_owned();
    let clip_id = transition
        .white_overlay_clip_id
        .as_deref()
        .expect("current overlay has a clip ID")
        .to_owned();
    let composition_id = transition
        .white_overlay_composition_id
        .as_deref()
        .expect("current overlay has a composition ID")
        .to_owned();
    let layer_id = transition
        .white_overlay_layer_id
        .as_deref()
        .expect("current overlay has a layer ID")
        .to_owned();
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == transition.sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition.sequence_id.clone()))?;
    let track_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == track_id)
        .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
    sequence.tracks.remove(track_index);
    let composition_index = project
        .compositions
        .iter()
        .position(|composition| composition.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
    project.compositions.remove(composition_index);
    Ok(vec![track_id, clip_id, composition_id, layer_id])
}

pub(super) fn qicut_remove_white_overlays_for_sequence(
    project: &mut QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, QiCutCoreError> {
    let overlays = project
        .transitions
        .iter()
        .filter(|transition| {
            transition.sequence_id == sequence_id
                && transition.kind == QiCutTimelineTransitionKind::DipWhite
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut changed_ids = Vec::new();
    for transition in overlays {
        if qicut_timeline_transition_white_overlay_is_current(project, &transition) {
            changed_ids.extend(qicut_transition_remove_white_overlay(project, &transition)?);
        }
    }
    Ok(changed_ids)
}

pub(super) fn qicut_apply_transition(
    project: &mut QiCutProject,
    request: QiCutTimelineTransitionRequest,
) -> Result<Vec<String>, QiCutCoreError> {
    let QiCutTimelineTransitionRequest {
        transition_id,
        sequence_id,
        kind,
        move_preset,
        edge,
        first_clip_id,
        second_clip_id,
        duration_us,
        ripple,
    } = request;
    if transition_id.is_empty()
        || transition_id.len() > 128
        || transition_id.chars().any(char::is_control)
    {
        return Err(qicut_transition_error(
            "transition_id must contain 1-128 printable characters",
        ));
    }
    if (kind == QiCutTimelineTransitionKind::Move) != move_preset.is_some() {
        return Err(qicut_transition_error(
            "move transitions require exactly one supported move_preset",
        ));
    }
    if edge.is_some()
        && !matches!(
            kind,
            QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
        )
    {
        return Err(qicut_transition_error(
            "edge is supported only for single-clip dip transitions",
        ));
    }
    if ripple && !qicut_transition_kind_is_overlap(kind) {
        return Err(qicut_transition_error(
            "ripple is available only for overlap transitions",
        ));
    }
    if super::qicut_project_contains_id(project, &transition_id) {
        return Err(qicut_transition_error(format!(
            "object ID already exists: {transition_id}"
        )));
    }
    if project.transitions.len() >= 100_000 {
        return Err(qicut_transition_error(
            "project has reached its 100000 timeline-transition limit",
        ));
    }
    let (_, first_track, first_clip) = qicut_transition_clip(project, &sequence_id, &first_clip_id)
        .ok_or_else(|| QiCutCoreError::NotFound(first_clip_id.clone()))?;
    if first_track.locked {
        return Err(qicut_transition_error(format!(
            "track is locked: {}",
            first_track.id
        )));
    }
    let (affects_visual, affects_audio) = qicut_transition_clip_modes(project, first_clip);
    if !affects_visual && !affects_audio {
        return Err(qicut_transition_error(
            "the selected clip cannot carry audio or visual fades",
        ));
    }
    let first_fade_state = qicut_transition_state(first_clip);
    let mut second_fade_state = None;
    match kind {
        QiCutTimelineTransitionKind::FadeIn | QiCutTimelineTransitionKind::FadeOut => {
            if second_clip_id.is_some() || edge.is_some() {
                return Err(qicut_transition_error(
                    "single-clip fades do not accept second_clip_id or edge",
                ));
            }
            if project
                .transitions
                .iter()
                .any(|transition| qicut_transition_references_clip(transition, &first_clip_id))
            {
                return Err(qicut_transition_error(
                    "the selected clip already participates in another transition",
                ));
            }
        }
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite => {
            if !affects_visual || first_track.kind == QiCutTrackKind::Audio {
                return Err(qicut_transition_error("dip requires a picture clip"));
            }
            match (second_clip_id.as_ref(), edge) {
                (Some(second_id), None) => {
                    if second_id == &first_clip_id {
                        return Err(qicut_transition_error("dip requires two different clips"));
                    }
                    let (_, second_track, second_clip) =
                        qicut_transition_clip(project, &sequence_id, second_id)
                            .ok_or_else(|| QiCutCoreError::NotFound(second_id.to_owned()))?;
                    if second_track.locked {
                        return Err(qicut_transition_error(format!(
                            "track is locked: {}",
                            second_track.id
                        )));
                    }
                    if !qicut_transition_clip_modes(project, second_clip).0
                        || second_track.kind == QiCutTrackKind::Audio
                    {
                        return Err(qicut_transition_error("dip requires two picture clips"));
                    }
                    let first_end = first_clip
                        .start_us
                        .checked_add(qicut_transition_duration(first_clip)?)
                        .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?;
                    if first_end != second_clip.start_us {
                        return Err(qicut_transition_error(
                            "dip clips must meet exactly at the same cut time",
                        ));
                    }
                    if first_track.id != second_track.id {
                        return Err(qicut_transition_error(
                            "dip clips must be on the same picture track",
                        ));
                    }
                    if project.transitions.iter().any(|transition| {
                        qicut_transition_references_clip(transition, &first_clip_id)
                            || qicut_transition_references_clip(transition, second_id)
                    }) {
                        return Err(qicut_transition_error(
                            "one of the selected clips already participates in another transition",
                        ));
                    }
                    second_fade_state = Some(qicut_transition_state(second_clip));
                }
                (None, Some(_)) => {
                    if project.transitions.iter().any(|transition| {
                        qicut_transition_references_clip(transition, &first_clip_id)
                    }) {
                        return Err(qicut_transition_error(
                            "the selected clip already participates in another transition",
                        ));
                    }
                }
                (Some(_), Some(_)) => {
                    return Err(qicut_transition_error(
                        "single-clip dip transitions do not accept second_clip_id",
                    ));
                }
                (None, None) => {
                    return Err(qicut_transition_error(
                        "dip requires either an adjacent clip pair or an explicit single-clip edge",
                    ));
                }
            }
        }
        QiCutTimelineTransitionKind::Dissolve
        | QiCutTimelineTransitionKind::Crossfade
        | QiCutTimelineTransitionKind::Move => {
            let second_id = second_clip_id.as_ref().ok_or_else(|| {
                qicut_transition_error("overlap transitions require second_clip_id")
            })?;
            if second_id == &first_clip_id {
                return Err(qicut_transition_error(
                    "overlap transitions require two different clips",
                ));
            }
            let (_, second_track, second_clip) =
                qicut_transition_clip(project, &sequence_id, second_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(second_id.clone()))?;
            if second_track.locked {
                return Err(qicut_transition_error(format!(
                    "track is locked: {}",
                    second_track.id
                )));
            }
            let (second_has_picture, second_has_audio) =
                qicut_transition_clip_modes(project, second_clip);
            let is_picture_dissolve = kind == QiCutTimelineTransitionKind::Dissolve;
            let is_picture_move = kind == QiCutTimelineTransitionKind::Move;
            if (is_picture_dissolve || is_picture_move)
                && (!affects_visual
                    || !second_has_picture
                    || first_track.kind == QiCutTrackKind::Audio
                    || second_track.kind == QiCutTrackKind::Audio)
            {
                return Err(qicut_transition_error(
                    "picture dissolve and move transitions require picture clips on video or overlay tracks",
                ));
            }
            let incoming_is_audio_asset = matches!(
                &second_clip.source,
                QiCutClipSource::Asset { asset_id }
                    if project.assets.iter().any(|asset| {
                        asset.id == *asset_id && asset.kind == QiCutAssetKind::Audio
                    })
            );
            if !is_picture_dissolve
                && !is_picture_move
                && (!affects_audio
                    || !second_has_audio
                    || first_track.kind != QiCutTrackKind::Audio
                    || second_track.kind != QiCutTrackKind::Audio
                    || !matches!(
                        &first_clip.source,
                        QiCutClipSource::Asset { asset_id }
                            if project.assets.iter().any(|asset| {
                                asset.id == *asset_id && asset.kind == QiCutAssetKind::Audio
                            })
                    )
                    || !incoming_is_audio_asset)
            {
                return Err(qicut_transition_error(
                    "crossfade requires two registered audio assets on audio tracks",
                ));
            }
            if is_picture_move {
                let preset = move_preset.ok_or_else(|| {
                    qicut_transition_error("move transitions require a supported move preset")
                })?;
                if qicut_transition_move_conflicts(
                    first_clip,
                    preset,
                    QiCutTransitionMovePhase::Exit,
                ) || qicut_transition_move_conflicts(
                    second_clip,
                    preset,
                    QiCutTransitionMovePhase::Enter,
                ) {
                    return Err(qicut_transition_error(format!(
                        "move preset '{}' conflicts with an existing animation or mask on a selected clip",
                        preset.label()
                    )));
                }
            }
            let first_end = first_clip
                .start_us
                .checked_add(qicut_transition_duration(first_clip)?)
                .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?;
            if first_end != second_clip.start_us {
                return Err(qicut_transition_error(
                    "overlap transitions require clips that meet exactly at the same cut time",
                ));
            }
            if project.transitions.iter().any(|transition| {
                qicut_transition_references_clip(transition, &first_clip_id)
                    || qicut_transition_references_clip(transition, second_id)
            }) {
                return Err(qicut_transition_error(
                    "one of the selected clips already participates in another transition",
                ));
            }
            second_fade_state = Some(qicut_transition_state(second_clip));
        }
    }
    let fade_targets = qicut_transition_fade_targets(
        project,
        &sequence_id,
        &first_clip_id,
        second_clip_id.as_deref(),
        kind,
        edge,
    )?;
    if fade_targets.iter().any(|target| {
        project
            .transitions
            .iter()
            .any(|existing| qicut_transition_references_clip(existing, &target.clip_id))
    }) {
        return Err(qicut_transition_error(
            "a transition target already participates in another saved transition",
        ));
    }
    let mut transition = QiCutTimelineTransition {
        id: transition_id.clone(),
        sequence_id: sequence_id.clone(),
        kind,
        move_preset,
        edge,
        first_clip_id: first_clip_id.clone(),
        second_clip_id: second_clip_id.clone(),
        requested_duration_us: duration_us,
        duration_us: 0,
        affects_audio: matches!(
            kind,
            QiCutTimelineTransitionKind::FadeIn | QiCutTimelineTransitionKind::FadeOut
        ) && affects_audio,
        affects_visual: matches!(
            kind,
            QiCutTimelineTransitionKind::FadeIn | QiCutTimelineTransitionKind::FadeOut
        ) && affects_visual,
        first_fade_state,
        second_fade_state,
        fade_targets,
        white_overlay_track_id: None,
        white_overlay_clip_id: None,
        white_overlay_composition_id: None,
        white_overlay_layer_id: None,
        split: None,
    };
    if matches!(
        kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) {
        transition.affects_audio = false;
        transition.affects_visual = true;
    }
    if matches!(
        kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) {
        transition.affects_visual = matches!(
            kind,
            QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move
        );
        transition.affects_audio = match kind {
            QiCutTimelineTransitionKind::Dissolve | QiCutTimelineTransitionKind::Move => {
                affects_audio
            }
            QiCutTimelineTransitionKind::Crossfade => true,
            _ => false,
        };
    }
    let second_clip = second_clip_id
        .as_deref()
        .and_then(|clip_id| qicut_transition_clip(project, &sequence_id, clip_id))
        .map(|(_, _, clip)| clip);
    transition.duration_us =
        qicut_transition_fit_duration(project, &transition, duration_us, first_clip, second_clip)?;
    let is_dip = matches!(
        kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    );
    let first_edge_in = kind == QiCutTimelineTransitionKind::FadeIn
        || edge == Some(QiCutTimelineTransitionEdge::In);
    let edge_duration_us = if is_dip {
        if edge.is_some() {
            transition.duration_us
        } else {
            transition.duration_us / 2
        }
    } else {
        transition.duration_us
    };
    let mut changed_ids = vec![
        sequence_id.clone(),
        first_clip_id.clone(),
        transition_id.clone(),
    ];
    changed_ids.extend(
        transition
            .fade_targets
            .iter()
            .map(|target| target.clip_id.clone()),
    );
    if matches!(
        kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) {
        let original_incoming = second_clip_id
            .as_deref()
            .and_then(|clip_id| qicut_transition_clip(project, &sequence_id, clip_id))
            .map(|(_, _, clip)| clip.clone())
            .ok_or_else(|| {
                qicut_transition_error("overlap transition lost its incoming clip before splitting")
            })?;
        let transition_duration_us = transition.duration_us;
        let mut ripple_clips = Vec::new();
        if ripple {
            let incoming_end_us = original_incoming
                .start_us
                .checked_add(qicut_transition_duration(&original_incoming)?)
                .ok_or_else(|| qicut_transition_error("incoming clip timeline end overflowed"))?;
            let skip_clip_ids = vec![original_incoming.id.clone()];
            let (_, outgoing_track, _) =
                qicut_transition_clip(project, &sequence_id, &first_clip_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(first_clip_id.clone()))?;
            let (_, incoming_track, _) =
                qicut_transition_clip(project, &sequence_id, &original_incoming.id)
                    .ok_or_else(|| QiCutCoreError::NotFound(original_incoming.id.clone()))?;
            let base_track_ids = vec![outgoing_track.id.clone(), incoming_track.id.clone()];
            let participant_clip_ids = vec![first_clip_id.clone(), original_incoming.id.clone()];
            let track_ids = qicut_transition_ripple_track_ids(
                project,
                &sequence_id,
                &participant_clip_ids,
                &base_track_ids,
            )?;
            let (snapshots, actual_delta_us, ripple_transition_ids) =
                qicut_transition_ripple_clip_starts(
                    project,
                    QiCutTransitionRippleRequest {
                        sequence_id: &sequence_id,
                        transition_id: &transition_id,
                        point_us: incoming_end_us,
                        requested_delta_us: -i64::try_from(transition_duration_us).map_err(
                            |_| qicut_transition_error("transition duration exceeds ripple range"),
                        )?,
                        track_ids: &track_ids,
                        skip_clip_ids: &skip_clip_ids,
                        existing: &[],
                    },
                )?;
            ripple_clips = snapshots;
            changed_ids.extend(ripple_transition_ids);
            if actual_delta_us != 0 {
                changed_ids.extend(
                    ripple_clips
                        .iter()
                        .map(|snapshot| snapshot.expected_clip.id.clone()),
                );
            }
        }
        for target in &transition.fade_targets {
            qicut_transition_apply_fade_target(
                project,
                &transition,
                target,
                transition_duration_us,
            )?;
        }
        changed_ids.extend(qicut_transition_add_overlap_head(
            project,
            &mut transition,
            &original_incoming,
            transition_duration_us,
            ripple_clips,
        )?);
        changed_ids.extend(
            transition
                .fade_targets
                .iter()
                .map(|target| target.clip_id.clone()),
        );
    } else if !transition.fade_targets.is_empty() {
        for target in &transition.fade_targets {
            qicut_transition_apply_fade_target(project, &transition, target, edge_duration_us)?;
        }
    } else {
        qicut_transition_apply_edge(
            project,
            &transition,
            &first_clip_id,
            first_edge_in,
            edge_duration_us,
            &transition.first_fade_state,
        )?;
        if let (Some(second_id), Some(second_state)) = (
            second_clip_id.as_deref(),
            transition.second_fade_state.as_ref(),
        ) {
            qicut_transition_apply_edge(
                project,
                &transition,
                second_id,
                true,
                edge_duration_us,
                second_state,
            )?;
        }
    }
    if let Some(second_id) = second_clip_id {
        changed_ids.push(second_id);
    }
    if kind == QiCutTimelineTransitionKind::DipWhite {
        changed_ids.extend(qicut_transition_add_white_overlay(
            project,
            &mut transition,
        )?);
    }
    project.transitions.push(transition);
    Ok(changed_ids)
}

pub(super) fn qicut_resize_transition(
    project: &mut QiCutProject,
    transition_id: String,
    requested_duration_us: u64,
    ripple: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let transition_index = project
        .transitions
        .iter()
        .position(|transition| transition.id == transition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition_id.clone()))?;
    let mut transition = project.transitions[transition_index].clone();
    if ripple && !qicut_transition_kind_is_overlap(transition.kind) {
        return Err(qicut_transition_error(
            "ripple is available only for overlap transitions",
        ));
    }
    let first_clip =
        qicut_transition_clip(project, &transition.sequence_id, &transition.first_clip_id)
            .map(|(_, _, clip)| clip)
            .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
    let second_clip = transition
        .second_clip_id
        .as_deref()
        .and_then(|clip_id| qicut_transition_clip(project, &transition.sequence_id, clip_id))
        .map(|(_, _, clip)| clip);
    if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) {
        if !qicut_timeline_transition_is_current(project, &transition) {
            return Err(qicut_transition_error(
                "overlap split, fades, or transition track changed outside timeline.transition; inspect and reconcile before resizing",
            ));
        }
        let new_duration = qicut_transition_fit_duration(
            project,
            &transition,
            requested_duration_us,
            first_clip,
            second_clip,
        )?;
        let original_incoming = transition
            .split
            .as_ref()
            .expect("current overlap transition has a split snapshot")
            .original_clip
            .clone();
        let split = transition
            .split
            .as_ref()
            .expect("current overlap transition has a split snapshot");
        let mut ripple_clips = split.ripple_clips.clone();
        let mut rippled_ids = Vec::new();
        let mut ripple_transition_ids = Vec::new();
        if ripple {
            let rest_end_us = split
                .expected_rest_clip
                .start_us
                .checked_add(qicut_transition_duration(&split.expected_rest_clip)?)
                .ok_or_else(|| qicut_transition_error("incoming rest timeline end overflowed"))?;
            let requested_delta_us = i64::try_from(transition.duration_us)
                .and_then(|old_duration| {
                    i64::try_from(new_duration).map(|new_duration| old_duration - new_duration)
                })
                .map_err(|_| qicut_transition_error("transition duration exceeds ripple range"))?;
            let skip_clip_ids = vec![
                split.expected_head_clip.id.clone(),
                split.expected_rest_clip.id.clone(),
            ];
            let base_track_ids = vec![split.anchor_track_id.clone(), split.source_track_id.clone()];
            let participant_clip_ids = vec![
                transition.first_clip_id.clone(),
                split.expected_head_clip.id.clone(),
            ];
            let track_ids = qicut_transition_ripple_track_ids(
                project,
                &transition.sequence_id,
                &participant_clip_ids,
                &base_track_ids,
            )?;
            let (updated, actual_delta_us, updated_transition_ids) =
                qicut_transition_ripple_clip_starts(
                    project,
                    QiCutTransitionRippleRequest {
                        sequence_id: &transition.sequence_id,
                        transition_id: &transition.id,
                        point_us: rest_end_us,
                        requested_delta_us,
                        track_ids: &track_ids,
                        skip_clip_ids: &skip_clip_ids,
                        existing: &ripple_clips,
                    },
                )?;
            ripple_clips = updated;
            ripple_transition_ids = updated_transition_ids;
            if actual_delta_us != 0 {
                rippled_ids.extend(
                    ripple_clips
                        .iter()
                        .map(|snapshot| snapshot.expected_clip.id.clone()),
                );
            }
        }
        let mut changed_ids = qicut_transition_remove_overlap_head(project, &transition, true)?;
        changed_ids.extend(rippled_ids);
        changed_ids.extend(ripple_transition_ids);
        transition.requested_duration_us = requested_duration_us;
        transition.duration_us = new_duration;
        for target in &transition.fade_targets {
            qicut_transition_apply_fade_target(project, &transition, target, new_duration)?;
        }
        changed_ids.extend(qicut_transition_add_overlap_head(
            project,
            &mut transition,
            &original_incoming,
            new_duration,
            ripple_clips,
        )?);
        changed_ids.extend(
            transition
                .fade_targets
                .iter()
                .map(|target| target.clip_id.clone()),
        );
        project.transitions[transition_index] = transition.clone();
        changed_ids.extend([
            transition.sequence_id,
            transition.first_clip_id,
            transition_id,
        ]);
        if let Some(second_id) = transition.second_clip_id {
            changed_ids.push(second_id);
        }
        return Ok(changed_ids);
    }
    if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && transition.edge.is_none()
    {
        let incoming = second_clip.ok_or_else(|| {
            qicut_transition_error(
                "dip transition requires its incoming clip to remain in the sequence",
            )
        })?;
        let outgoing_end = first_clip
            .start_us
            .checked_add(qicut_transition_duration(first_clip)?)
            .ok_or_else(|| qicut_transition_error("clip timeline end overflowed"))?;
        if outgoing_end != incoming.start_us {
            return Err(qicut_transition_error(
                "dip clips must remain adjacent before resizing",
            ));
        }
        let (_, outgoing_track, _) =
            qicut_transition_clip(project, &transition.sequence_id, &transition.first_clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(transition.first_clip_id.clone()))?;
        let incoming_id = transition.second_clip_id.as_deref().expect("checked above");
        let (_, incoming_track, _) =
            qicut_transition_clip(project, &transition.sequence_id, incoming_id)
                .ok_or_else(|| QiCutCoreError::NotFound(incoming_id.to_owned()))?;
        if outgoing_track.id != incoming_track.id {
            return Err(qicut_transition_error(
                "dip clips must remain on the same picture track before resizing",
            ));
        }
    }
    if transition.kind == QiCutTimelineTransitionKind::DipWhite
        && !qicut_timeline_transition_is_current(project, &transition)
    {
        return Err(qicut_transition_error(
            "dip_white overlay or clip fades changed outside timeline.transition; inspect and reconcile before resizing",
        ));
    }
    let old_edge_duration = if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && transition.edge.is_none()
    {
        transition.duration_us / 2
    } else {
        transition.duration_us
    };
    let first_edge_in = transition.kind == QiCutTimelineTransitionKind::FadeIn
        || transition.edge == Some(QiCutTimelineTransitionEdge::In);
    let fade_targets_are_current = if transition.fade_targets.is_empty() {
        let first_is_current = qicut_transition_active_state_matches(
            project,
            &transition,
            &transition.first_clip_id,
            first_edge_in,
            old_edge_duration,
            &transition.first_fade_state,
        )?;
        let second_is_current = if let (Some(second_id), Some(second_state)) = (
            transition.second_clip_id.as_deref(),
            transition.second_fade_state.as_ref(),
        ) {
            qicut_transition_active_state_matches(
                project,
                &transition,
                second_id,
                true,
                old_edge_duration,
                second_state,
            )?
        } else {
            true
        };
        first_is_current && second_is_current
    } else {
        qicut_transition_fade_targets_match(project, &transition, old_edge_duration)?
    };
    if !fade_targets_are_current {
        return Err(qicut_transition_error(
            "transition-owned fade changed outside timeline.transition; inspect and resolve it before resizing",
        ));
    }
    let new_duration = qicut_transition_fit_duration(
        project,
        &transition,
        requested_duration_us,
        first_clip,
        second_clip,
    )?;
    let edge_duration = if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && transition.edge.is_none()
    {
        new_duration / 2
    } else {
        new_duration
    };
    if transition.fade_targets.is_empty() {
        qicut_transition_apply_edge(
            project,
            &transition,
            &transition.first_clip_id,
            first_edge_in,
            edge_duration,
            &transition.first_fade_state,
        )?;
        if let (Some(second_id), Some(second_state)) = (
            transition.second_clip_id.as_deref(),
            transition.second_fade_state.as_ref(),
        ) {
            qicut_transition_apply_edge(
                project,
                &transition,
                second_id,
                true,
                edge_duration,
                second_state,
            )?;
        }
    } else {
        for target in &transition.fade_targets {
            qicut_transition_apply_fade_target(project, &transition, target, edge_duration)?;
        }
    }
    let mut changed_ids = Vec::new();
    if transition.kind == QiCutTimelineTransitionKind::DipWhite {
        changed_ids.extend(qicut_transition_resize_white_overlay(
            project,
            &transition,
            new_duration,
        )?);
    }
    transition.requested_duration_us = requested_duration_us;
    transition.duration_us = new_duration;
    project.transitions[transition_index] = transition.clone();
    changed_ids.extend([
        transition.sequence_id,
        transition.first_clip_id,
        transition_id,
    ]);
    if let Some(second_id) = transition.second_clip_id {
        changed_ids.push(second_id);
    }
    changed_ids.extend(
        transition
            .fade_targets
            .iter()
            .map(|target| target.clip_id.clone()),
    );
    Ok(changed_ids)
}

pub(super) fn qicut_remove_transition(
    project: &mut QiCutProject,
    transition_id: String,
    ripple: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let transition_index = project
        .transitions
        .iter()
        .position(|transition| transition.id == transition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(transition_id.clone()))?;
    let transition = project.transitions[transition_index].clone();
    if ripple && !qicut_transition_kind_is_overlap(transition.kind) {
        return Err(qicut_transition_error(
            "ripple is available only for overlap transitions",
        ));
    }
    if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) {
        if !qicut_timeline_transition_is_current(project, &transition) {
            return Err(qicut_transition_error(
                "overlap split, fades, or transition track changed outside timeline.transition; refusing to overwrite the newer edit",
            ));
        }
        let mut rippled_ids = Vec::new();
        let mut ripple_transition_ids = Vec::new();
        if ripple {
            let split = transition
                .split
                .as_ref()
                .expect("current overlap transition has a split snapshot");
            let rest_end_us = split
                .expected_rest_clip
                .start_us
                .checked_add(qicut_transition_duration(&split.expected_rest_clip)?)
                .ok_or_else(|| qicut_transition_error("incoming rest timeline end overflowed"))?;
            let requested_delta_us = i64::try_from(transition.duration_us)
                .map_err(|_| qicut_transition_error("transition duration exceeds ripple range"))?;
            let skip_clip_ids = vec![
                split.expected_head_clip.id.clone(),
                split.expected_rest_clip.id.clone(),
            ];
            let base_track_ids = vec![split.anchor_track_id.clone(), split.source_track_id.clone()];
            let participant_clip_ids = vec![
                transition.first_clip_id.clone(),
                split.expected_head_clip.id.clone(),
            ];
            let track_ids = qicut_transition_ripple_track_ids(
                project,
                &transition.sequence_id,
                &participant_clip_ids,
                &base_track_ids,
            )?;
            let (updated, actual_delta_us, updated_transition_ids) =
                qicut_transition_ripple_clip_starts(
                    project,
                    QiCutTransitionRippleRequest {
                        sequence_id: &transition.sequence_id,
                        transition_id: &transition.id,
                        point_us: rest_end_us,
                        requested_delta_us,
                        track_ids: &track_ids,
                        skip_clip_ids: &skip_clip_ids,
                        existing: &split.ripple_clips,
                    },
                )?;
            ripple_transition_ids = updated_transition_ids;
            if actual_delta_us != 0 {
                rippled_ids.extend(
                    updated
                        .iter()
                        .map(|snapshot| snapshot.expected_clip.id.clone()),
                );
            }
        }
        let mut changed_ids = qicut_transition_remove_overlap_head(project, &transition, true)?;
        changed_ids.extend(rippled_ids);
        changed_ids.extend(ripple_transition_ids);
        project.transitions.remove(transition_index);
        changed_ids.extend([
            transition.sequence_id,
            transition.first_clip_id,
            transition_id,
        ]);
        if let Some(second_id) = transition.second_clip_id {
            changed_ids.push(second_id);
        }
        return Ok(changed_ids);
    }
    if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && !qicut_timeline_transition_is_current(project, &transition)
    {
        return Err(qicut_transition_error(
            "dip clips, fades, or overlay changed outside timeline.transition; refusing to overwrite the newer edit",
        ));
    }
    let edge_duration = if matches!(
        transition.kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    ) && transition.edge.is_none()
    {
        transition.duration_us / 2
    } else {
        transition.duration_us
    };
    let first_edge_in = transition.kind == QiCutTimelineTransitionKind::FadeIn
        || transition.edge == Some(QiCutTimelineTransitionEdge::In);
    let fade_targets_are_current = if transition.fade_targets.is_empty() {
        let first_is_current = qicut_transition_active_state_matches(
            project,
            &transition,
            &transition.first_clip_id,
            first_edge_in,
            edge_duration,
            &transition.first_fade_state,
        )?;
        let second_is_current = if let (Some(second_id), Some(second_state)) = (
            transition.second_clip_id.as_deref(),
            transition.second_fade_state.as_ref(),
        ) {
            qicut_transition_active_state_matches(
                project,
                &transition,
                second_id,
                true,
                edge_duration,
                second_state,
            )?
        } else {
            true
        };
        first_is_current && second_is_current
    } else {
        qicut_transition_fade_targets_match(project, &transition, edge_duration)?
    };
    if !fade_targets_are_current {
        return Err(qicut_transition_error(
            "transition-owned fade changed outside timeline.transition; refusing to overwrite the newer edit",
        ));
    }
    if transition.fade_targets.is_empty() {
        qicut_transition_write_state(
            project,
            &transition.sequence_id,
            &transition.first_clip_id,
            &transition.first_fade_state,
        )?;
        if let (Some(second_id), Some(second_state)) = (
            transition.second_clip_id.as_deref(),
            transition.second_fade_state.as_ref(),
        ) {
            qicut_transition_write_state(
                project,
                &transition.sequence_id,
                second_id,
                second_state,
            )?;
        }
    } else {
        for target in &transition.fade_targets {
            qicut_transition_write_state(
                project,
                &transition.sequence_id,
                &target.clip_id,
                &target.state,
            )?;
        }
    }
    let mut changed_ids = vec![
        transition.sequence_id.clone(),
        transition.first_clip_id.clone(),
        transition_id.clone(),
    ];
    if let Some(second_id) = transition.second_clip_id.as_ref() {
        changed_ids.push(second_id.clone());
    }
    changed_ids.extend(
        transition
            .fade_targets
            .iter()
            .map(|target| target.clip_id.clone()),
    );
    if transition.kind == QiCutTimelineTransitionKind::DipWhite {
        changed_ids.extend(qicut_transition_remove_white_overlay(project, &transition)?);
    }
    project.transitions.remove(transition_index);
    Ok(changed_ids)
}

/// Detach transition records when clips are deleted and restore any surviving
/// clip edge that still exactly matches the transition-owned envelope.
pub(super) fn qicut_remove_transitions_referencing_clips(
    project: &mut QiCutProject,
    clip_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    let affected = project
        .transitions
        .iter()
        .filter(|transition| {
            clip_ids
                .iter()
                .any(|clip_id| qicut_transition_references_clip(transition, clip_id))
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut removed_ids = Vec::with_capacity(affected.len());
    for transition in affected {
        if matches!(
            transition.kind,
            QiCutTimelineTransitionKind::Dissolve
                | QiCutTimelineTransitionKind::Crossfade
                | QiCutTimelineTransitionKind::Move
        ) {
            let transition_is_current = qicut_timeline_transition_is_current(project, &transition);
            let split_is_current =
                qicut_timeline_transition_overlap_split_is_current(project, &transition);
            if split_is_current {
                removed_ids.extend(qicut_transition_remove_overlap_head(
                    project,
                    &transition,
                    transition_is_current,
                )?);
            } else if !clip_ids.contains(&transition.first_clip_id)
                && let Some(split) = transition.split.as_ref()
            {
                let mut first_edge = transition.clone();
                first_edge.affects_audio = split.first_affects_audio;
                first_edge.affects_visual = false;
                if split.first_affects_audio
                    && qicut_transition_active_state_matches(
                        project,
                        &first_edge,
                        &transition.first_clip_id,
                        false,
                        transition.duration_us,
                        &transition.first_fade_state,
                    )?
                {
                    qicut_transition_write_state(
                        project,
                        &transition.sequence_id,
                        &transition.first_clip_id,
                        &transition.first_fade_state,
                    )?;
                    removed_ids.push(transition.first_clip_id.clone());
                }
            }
            project
                .transitions
                .retain(|entry| entry.id != transition.id);
            removed_ids.push(transition.id);
            continue;
        }
        let edge_duration_us = if matches!(
            transition.kind,
            QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
        ) {
            transition.duration_us / 2
        } else {
            transition.duration_us
        };
        if transition.fade_targets.is_empty() {
            if !clip_ids.contains(&transition.first_clip_id)
                && qicut_transition_active_state_matches(
                    project,
                    &transition,
                    &transition.first_clip_id,
                    transition.kind == QiCutTimelineTransitionKind::FadeIn,
                    edge_duration_us,
                    &transition.first_fade_state,
                )?
            {
                qicut_transition_write_state(
                    project,
                    &transition.sequence_id,
                    &transition.first_clip_id,
                    &transition.first_fade_state,
                )?;
            }
            if let (Some(second_id), Some(second_state)) = (
                transition.second_clip_id.as_deref(),
                transition.second_fade_state.as_ref(),
            ) && !clip_ids.iter().any(|clip_id| clip_id == second_id)
                && qicut_transition_active_state_matches(
                    project,
                    &transition,
                    second_id,
                    true,
                    edge_duration_us,
                    second_state,
                )?
            {
                qicut_transition_write_state(
                    project,
                    &transition.sequence_id,
                    second_id,
                    second_state,
                )?;
            }
        } else {
            for target in &transition.fade_targets {
                if !clip_ids.contains(&target.clip_id)
                    && qicut_transition_fade_target_matches(
                        project,
                        &transition,
                        target,
                        edge_duration_us,
                    )?
                {
                    qicut_transition_write_state(
                        project,
                        &transition.sequence_id,
                        &target.clip_id,
                        &target.state,
                    )?;
                    removed_ids.push(target.clip_id.clone());
                }
            }
        }
        if transition.kind == QiCutTimelineTransitionKind::DipWhite
            && qicut_timeline_transition_white_overlay_is_current(project, &transition)
        {
            removed_ids.extend(qicut_transition_remove_white_overlay(project, &transition)?);
        }
        project
            .transitions
            .retain(|entry| entry.id != transition.id);
        removed_ids.push(transition.id);
    }
    Ok(removed_ids)
}

pub(super) fn qicut_resolve_transition_clip_delete_ids(
    project: &QiCutProject,
    clip_ids: &[String],
) -> Vec<String> {
    let mut resolved = Vec::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        let replacement = project.transitions.iter().find_map(|transition| {
            if !matches!(
                transition.kind,
                QiCutTimelineTransitionKind::Dissolve
                    | QiCutTimelineTransitionKind::Crossfade
                    | QiCutTimelineTransitionKind::Move
            ) || !qicut_timeline_transition_overlap_split_is_current(project, transition)
            {
                return None;
            }
            let split = transition.split.as_ref()?;
            if split.expected_rest_clip.id == *clip_id {
                return Some(split.original_clip.id.clone());
            }
            split
                .linked_splits
                .iter()
                .find(|linked| linked.expected_rest_clip.id == *clip_id)
                .map(|linked| linked.original_clip.id.clone())
        });
        let id = replacement.unwrap_or_else(|| clip_id.clone());
        if !resolved.contains(&id) {
            resolved.push(id);
        }
    }
    resolved
}

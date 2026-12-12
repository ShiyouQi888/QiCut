//! Atomic media replacement for one timeline clip.

use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutProject, QiCutRational,
    QiCutTrack, QiCutTrackKind,
};

use super::QiCutCoreError;

pub(super) fn qicut_clip_asset_replacement_available(
    project: &QiCutProject,
    clip_id: &str,
    asset_id: &str,
) -> bool {
    let Some((track, clip)) = qicut_clip_location(project, clip_id) else {
        return false;
    };
    let Some(replacement) = project.assets.iter().find(|asset| asset.id == asset_id) else {
        return false;
    };
    !track.locked
        && clip
            .timeline_duration_us()
            .is_some_and(|duration_us| duration_us > 0)
        && !qicut_is_same_clip_asset(project, clip, replacement)
        && qicut_replacement_asset_matches_track(track, replacement)
}

pub(super) fn qicut_apply_clip_asset_replacement(
    project: &mut QiCutProject,
    clip_id: &str,
    asset_id: &str,
) -> Result<Vec<String>, QiCutCoreError> {
    let Some((sequence_index, track_index, clip_index)) = project
        .sequences
        .iter()
        .enumerate()
        .find_map(|(sequence_index, sequence)| {
            sequence
                .tracks
                .iter()
                .enumerate()
                .find_map(|(track_index, track)| {
                    track
                        .clips
                        .iter()
                        .position(|clip| clip.id == clip_id)
                        .map(|clip_index| (sequence_index, track_index, clip_index))
                })
        })
    else {
        return Err(QiCutCoreError::NotFound(clip_id.to_owned()));
    };

    let sequence_id = project.sequences[sequence_index].id.clone();
    let track_id = project.sequences[sequence_index].tracks[track_index]
        .id
        .clone();
    let track = &project.sequences[sequence_index].tracks[track_index];
    let original_clip = track.clips[clip_index].clone();
    if track.locked {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "track is locked: {track_id}"
        )));
    }

    let replacement_asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .cloned()
        .ok_or_else(|| QiCutCoreError::NotFound(asset_id.to_owned()))?;
    if qicut_is_same_clip_asset(project, &original_clip, &replacement_asset) {
        return Err(QiCutCoreError::InvalidOperation(
            "replacement media is already used by the selected clip".to_owned(),
        ));
    }
    if !qicut_replacement_asset_matches_track(track, &replacement_asset) {
        return Err(QiCutCoreError::InvalidOperation(
            "replacement media must match the clip track: picture tracks accept video or image assets; audio tracks accept audio assets or videos with an audio stream".to_owned(),
        ));
    }

    let old_duration_us = original_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(
            "selected clip has an invalid source range or playback rate".to_owned(),
        )
    })?;
    if old_duration_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "selected clip has no timeline duration".to_owned(),
        ));
    }

    let is_still_image = replacement_asset.kind == QiCutAssetKind::Image;
    let playback_rate = if is_still_image {
        QiCutRational::ONE
    } else {
        original_clip.playback_rate
    };
    if !playback_rate.is_valid_playback_rate() {
        return Err(QiCutCoreError::InvalidOperation(
            "selected clip has an invalid playback rate".to_owned(),
        ));
    }

    let source_out_us = if is_still_image {
        old_duration_us
    } else {
        let wanted_source_us = qicut_source_duration_for_timeline(old_duration_us, playback_rate)?;
        replacement_asset
            .duration_us
            .filter(|duration_us| *duration_us > 0)
            .map_or(wanted_source_us, |duration_us| {
                wanted_source_us.min(duration_us)
            })
    };
    if source_out_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "replacement media has no usable source duration".to_owned(),
        ));
    }

    let mut replacement_clip = original_clip;
    replacement_clip.source = QiCutClipSource::Asset {
        asset_id: replacement_asset.id,
    };
    replacement_clip.source_in_us = 0;
    replacement_clip.source_out_us = source_out_us;
    replacement_clip.playback_rate = playback_rate;
    if is_still_image {
        replacement_clip.audio_gain = 1.0;
    }

    let new_duration_us = replacement_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(
            "replacement media produces an invalid clip duration".to_owned(),
        )
    })?;
    if new_duration_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "replacement media produces an empty clip".to_owned(),
        ));
    }
    qicut_retime_replacement_animations(&mut replacement_clip, old_duration_us, new_duration_us)?;
    qicut_update_replacement_fades(&mut replacement_clip, new_duration_us)?;

    project.sequences[sequence_index].tracks[track_index].clips[clip_index] = replacement_clip;
    Ok(vec![sequence_id, track_id, clip_id.to_owned()])
}

fn qicut_clip_location<'a>(
    project: &'a QiCutProject,
    clip_id: &str,
) -> Option<(&'a QiCutTrack, &'a QiCutClip)> {
    project.sequences.iter().find_map(|sequence| {
        sequence.tracks.iter().find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .map(|clip| (track, clip))
        })
    })
}

fn qicut_replacement_asset_matches_track(track: &QiCutTrack, asset: &QiCutAsset) -> bool {
    match track.kind {
        QiCutTrackKind::Video | QiCutTrackKind::Overlay => {
            matches!(asset.kind, QiCutAssetKind::Video | QiCutAssetKind::Image)
        }
        QiCutTrackKind::Audio => match asset.kind {
            QiCutAssetKind::Audio => true,
            QiCutAssetKind::Video => asset
                .media_probe
                .as_ref()
                .is_some_and(|probe| !probe.audio_streams.is_empty()),
            QiCutAssetKind::Image => false,
        },
        QiCutTrackKind::Captions => false,
    }
}

fn qicut_is_same_clip_asset(
    project: &QiCutProject,
    clip: &QiCutClip,
    replacement: &QiCutAsset,
) -> bool {
    let QiCutClipSource::Asset { asset_id } = &clip.source else {
        return false;
    };
    project
        .assets
        .iter()
        .find(|asset| asset.id == *asset_id)
        .is_some_and(|current| {
            current.id == replacement.id
                || current.relative_path == replacement.relative_path
                || current
                    .linked_source_path
                    .as_ref()
                    .zip(replacement.linked_source_path.as_ref())
                    .is_some_and(|(current_path, replacement_path)| {
                        current_path == replacement_path
                    })
        })
}

fn qicut_source_duration_for_timeline(
    timeline_duration_us: u64,
    playback_rate: QiCutRational,
) -> Result<u64, QiCutCoreError> {
    let scaled = u128::from(timeline_duration_us)
        .checked_mul(u128::from(playback_rate.numerator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "replacement source duration exceeds the supported range".to_owned(),
            )
        })?;
    let rounded = scaled
        .checked_add(u128::from(playback_rate.denominator / 2))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "replacement source duration exceeds the supported range".to_owned(),
            )
        })?
        / u128::from(playback_rate.denominator);
    u64::try_from(rounded).map_err(|_| {
        QiCutCoreError::InvalidOperation(
            "replacement source duration exceeds the supported range".to_owned(),
        )
    })
}

fn qicut_retime_replacement_animations(
    clip: &mut QiCutClip,
    old_duration_us: u64,
    new_duration_us: u64,
) -> Result<(), QiCutCoreError> {
    if old_duration_us == new_duration_us {
        return Ok(());
    }
    let animation_offset_us = clip.animation_offset_us;
    let animation_end_us = animation_offset_us
        .checked_add(new_duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "replacement clip animation range exceeds the supported range".to_owned(),
            )
        })?;
    let mut replacement_keyframes = Vec::with_capacity(clip.animations.len());
    for animation in &clip.animations {
        let mut keyframes = animation.keyframes.clone();
        let mut previous_time_us = None;
        for keyframe in &mut keyframes {
            if keyframe.at_us > animation_offset_us {
                let local_time_us = keyframe.at_us - animation_offset_us;
                let scaled_time_us = u128::from(local_time_us)
                    .checked_mul(u128::from(new_duration_us))
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "replacement clip animation time exceeds the supported range"
                                .to_owned(),
                        )
                    })?
                    / u128::from(old_duration_us);
                keyframe.at_us = animation_offset_us
                    .checked_add(u64::try_from(scaled_time_us).map_err(|_| {
                        QiCutCoreError::InvalidOperation(
                            "replacement clip animation time exceeds the supported range"
                                .to_owned(),
                        )
                    })?)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "replacement clip animation time exceeds the supported range"
                                .to_owned(),
                        )
                    })?;
            }
            if previous_time_us.is_some_and(|previous_time_us| keyframe.at_us <= previous_time_us) {
                return Err(QiCutCoreError::InvalidOperation(
                    "replacement duration would collapse animation keyframes onto one timestamp"
                        .to_owned(),
                ));
            }
            if keyframe.at_us > animation_end_us {
                return Err(QiCutCoreError::InvalidOperation(
                    "replacement duration would place an animation keyframe beyond the clip end"
                        .to_owned(),
                ));
            }
            previous_time_us = Some(keyframe.at_us);
        }
        replacement_keyframes.push(keyframes);
    }
    for (animation, keyframes) in clip.animations.iter_mut().zip(replacement_keyframes) {
        animation.keyframes = keyframes;
    }
    clip.motion_presets.clear();
    Ok(())
}

fn qicut_update_replacement_fades(
    clip: &mut QiCutClip,
    duration_us: u64,
) -> Result<(), QiCutCoreError> {
    clip.audio_fade_in_us = clip.audio_fade_in_us.min(duration_us);
    clip.audio_fade_out_us = clip.audio_fade_out_us.min(duration_us);
    clip.visual_fade_in_us = clip.visual_fade_in_us.min(duration_us);
    clip.visual_fade_out_us = clip.visual_fade_out_us.min(duration_us);
    clip.audio_fade_origin_duration_us = clip
        .audio_fade_offset_us
        .checked_add(duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "replacement audio fade range exceeds the supported range".to_owned(),
            )
        })?
        .max(clip.audio_fade_in_us)
        .max(clip.audio_fade_out_us);
    clip.visual_fade_origin_duration_us = clip
        .visual_fade_offset_us
        .checked_add(duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "replacement picture fade range exceeds the supported range".to_owned(),
            )
        })?
        .max(clip.visual_fade_in_us)
        .max(clip.visual_fade_out_us);
    Ok(())
}

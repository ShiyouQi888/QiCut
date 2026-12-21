use std::collections::HashSet;

use qicut_project::{
    QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutProject, QiCutSequence, QiCutTrack,
    QiCutTrackKind,
};

const QICUT_TIMELINE_GAIN_MIN_DB: f64 = -60.0;
const QICUT_TIMELINE_GAIN_MAX: f64 = 5.0;
const QICUT_TIMELINE_GAIN_DB_STEP: f64 = 0.1;
const QICUT_TIMELINE_GAIN_UNITY_SNAP_PX: i32 = 2;

pub(super) fn qicut_audio_gain_line_offset(gain: f64, area_height_px: i32) -> i32 {
    let area_height_px = area_height_px.max(1);
    if !gain.is_finite() || gain <= 0.0 {
        return area_height_px;
    }
    let normalized = (gain.min(QICUT_TIMELINE_GAIN_MAX) / QICUT_TIMELINE_GAIN_MAX)
        .cbrt()
        .clamp(0.0, 1.0);
    ((1.0 - normalized) * f64::from(area_height_px)).round() as i32
}

pub(super) fn qicut_audio_gain_from_line_offset(offset_px: i32, area_height_px: i32) -> f64 {
    let area_height_px = area_height_px.max(1);
    let offset_px = offset_px.clamp(0, area_height_px);
    if offset_px == area_height_px {
        return 0.0;
    }
    if qicut_audio_gain_line_offset(1.0, area_height_px).abs_diff(offset_px)
        <= QICUT_TIMELINE_GAIN_UNITY_SNAP_PX as u32
    {
        return 1.0;
    }
    let normalized = 1.0 - f64::from(offset_px) / f64::from(area_height_px);
    let volume = QICUT_TIMELINE_GAIN_MAX * normalized.powi(3);
    let gain_db = if volume <= 0.0 {
        QICUT_TIMELINE_GAIN_MIN_DB
    } else {
        (20.0 * volume.log10()).clamp(
            QICUT_TIMELINE_GAIN_MIN_DB,
            20.0 * QICUT_TIMELINE_GAIN_MAX.log10(),
        )
    };
    let gain_db = (gain_db / QICUT_TIMELINE_GAIN_DB_STEP).round() * QICUT_TIMELINE_GAIN_DB_STEP;
    if gain_db <= QICUT_TIMELINE_GAIN_MIN_DB {
        0.0
    } else {
        ((10.0_f64.powf(gain_db / 20.0) * 1_000.0).round() / 1_000.0)
            .clamp(0.0, QICUT_TIMELINE_GAIN_MAX)
    }
}

pub(super) fn qicut_audio_gain_label(gain: f64) -> String {
    if !gain.is_finite() || gain <= 0.0 {
        return "−∞ dB".to_owned();
    }
    let gain_db = 20.0 * gain.log10();
    if gain_db > 0.05 {
        format!("+{gain_db:.1} dB")
    } else if gain_db < -0.05 {
        format!("−{:.1} dB", gain_db.abs())
    } else {
        "0.0 dB".to_owned()
    }
}

pub(super) fn qicut_audio_gain_band_top(
    track_kind: QiCutTrackKind,
    clip_top: i32,
    clip_bottom: i32,
) -> i32 {
    let clip_height = clip_bottom.saturating_sub(clip_top).max(0);
    match track_kind {
        QiCutTrackKind::Audio => clip_top,
        QiCutTrackKind::Video => clip_bottom
            .saturating_sub((clip_height / 3).max(15))
            .max(clip_top),
        QiCutTrackKind::Overlay | QiCutTrackKind::Captions => clip_bottom,
    }
}

pub(super) fn qicut_clip_has_timeline_audio(
    project: &QiCutProject,
    track: &QiCutTrack,
    clip: &QiCutClip,
) -> bool {
    matches!(
        track.kind,
        QiCutTrackKind::Audio | QiCutTrackKind::Video | QiCutTrackKind::Overlay
    ) && qicut_clip_source_has_audio(project, clip, &mut HashSet::new(), 0)
}

fn qicut_clip_source_has_audio(
    project: &QiCutProject,
    clip: &QiCutClip,
    visited_sequences: &mut HashSet<String>,
    depth: usize,
) -> bool {
    match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .is_some_and(|asset| match asset.kind {
                QiCutAssetKind::Audio => true,
                QiCutAssetKind::Video => asset
                    .media_probe
                    .as_ref()
                    .is_some_and(|probe| !probe.audio_streams.is_empty()),
                QiCutAssetKind::Image => false,
            }),
        QiCutClipSource::Composition { composition_id } => project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)
            .and_then(|composition| composition.timeline_sequence_id.as_deref())
            .is_some_and(|sequence_id| {
                qicut_sequence_has_audio(
                    project,
                    sequence_id,
                    visited_sequences,
                    depth.saturating_add(1),
                )
            }),
    }
}

fn qicut_sequence_has_audio(
    project: &QiCutProject,
    sequence_id: &str,
    visited_sequences: &mut HashSet<String>,
    depth: usize,
) -> bool {
    if depth > 32 || !visited_sequences.insert(sequence_id.to_owned()) {
        return false;
    }
    let has_audio = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .is_some_and(|sequence: &QiCutSequence| {
            sequence.tracks.iter().any(|track| {
                track.enabled
                    && matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Video)
                    && track.clips.iter().any(|clip| {
                        clip.enabled
                            && qicut_clip_source_has_audio(project, clip, visited_sequences, depth)
                    })
            })
        });
    visited_sequences.remove(sequence_id);
    has_audio
}

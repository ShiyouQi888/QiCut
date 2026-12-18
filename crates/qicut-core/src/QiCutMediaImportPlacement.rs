use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use qicut_project::{
    QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutProject, QiCutRational, QiCutTrackKind,
    qicut_snap_clip_start_for_duration,
};

use crate::{QiCutMediaImportBatchEntry, QiCutTrackClipBatch};

/// Optional pointer or AI-selected placement for an atomic media import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QiCutMediaImportPlacementOptions {
    /// Preferred timeline track. Strict MCP requests reject incompatible media; desktop drops may
    /// route mixed media to their matching tracks while retaining the pointer time.
    pub track_id: Option<String>,
    /// First imported clip start. Later imports on the same target track continue after it.
    pub start_us: Option<u64>,
    /// Reject rather than fall back when an entry cannot use `track_id`.
    pub require_track: bool,
    /// Optional snap radius for the first imported clip placed on each track.
    pub snap_tolerance_us: Option<u64>,
}

/// Placement information for one imported asset.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct QiCutMediaImportPlacement {
    pub asset_id: String,
    pub clip_id: String,
    pub track_id: String,
    pub start_us: u64,
    pub duration_us: u64,
}

/// One atomic import's timeline edit and the resolved placement of each entry.
#[derive(Clone, Debug)]
pub struct QiCutMediaImportTimelinePlan {
    pub batches: Vec<QiCutTrackClipBatch>,
    pub placements: Vec<QiCutMediaImportPlacement>,
}

/// Resolve an import batch into deterministic, compatible timeline clips without mutating the
/// project. The caller passes the plan to the same core import transaction that registers assets.
pub fn qicut_plan_media_import_timeline(
    project: &QiCutProject,
    sequence_id: &str,
    entries: &[QiCutMediaImportBatchEntry],
    expected_revision: u64,
    clip_id_prefix: &str,
    options: &QiCutMediaImportPlacementOptions,
) -> Result<QiCutMediaImportTimelinePlan, String> {
    if entries.is_empty() || entries.len() > 32 {
        return Err("timeline media import must contain between 1 and 32 entries".to_owned());
    }
    if clip_id_prefix.is_empty()
        || clip_id_prefix.len() > 96
        || !clip_id_prefix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("clip ID prefix must use 1-96 ASCII letters, digits, '_' or '-'".to_owned());
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("sequence not found: {sequence_id}"))?;
    let preferred_track = options
        .track_id
        .as_deref()
        .and_then(|track_id| sequence.tracks.iter().find(|track| track.id == track_id));
    if options.require_track && options.track_id.is_some() && preferred_track.is_none() {
        return Err(format!(
            "timeline track not found: {}",
            options.track_id.as_deref().unwrap_or_default()
        ));
    }
    if options.require_track
        && let Some(track) = preferred_track
        && (!track.enabled || track.locked)
    {
        return Err(format!(
            "timeline track '{}' is disabled or locked",
            track.id
        ));
    }

    let mut next_start_us = HashMap::new();
    let mut clips_by_track: BTreeMap<String, Vec<QiCutClip>> = BTreeMap::new();
    let mut placements = Vec::with_capacity(entries.len());

    for (index, entry) in entries.iter().enumerate() {
        let expected_kind = if entry.kind == QiCutAssetKind::Audio {
            QiCutTrackKind::Audio
        } else {
            QiCutTrackKind::Video
        };
        let compatible = |track: &qicut_project::QiCutTrack| {
            track.enabled
                && !track.locked
                && (track.kind == expected_kind
                    || (expected_kind == QiCutTrackKind::Video
                        && track.kind == QiCutTrackKind::Overlay))
        };

        let preferred = preferred_track.filter(|track| compatible(track));
        if options.require_track && options.track_id.is_some() && preferred.is_none() {
            return Err(format!(
                "timeline track '{}' cannot accept {:?} media",
                options.track_id.as_deref().unwrap_or_default(),
                entry.kind
            ));
        }
        let target_track = preferred
            .or_else(|| sequence.tracks.iter().find(|track| compatible(track)))
            .ok_or_else(|| {
                format!("no editable {expected_kind:?} or overlay track is available")
            })?;

        let duration_us = entry.duration_us.unwrap_or(5_000_000).max(1);
        let is_first_on_track = !next_start_us.contains_key(&target_track.id);
        let mut start_us = *next_start_us
            .entry(target_track.id.clone())
            .or_insert_with(|| {
                options.start_us.unwrap_or_else(|| {
                    target_track
                        .clips
                        .iter()
                        .filter_map(|clip| {
                            clip.timeline_duration_us()
                                .and_then(|duration| clip.start_us.checked_add(duration))
                        })
                        .max()
                        .unwrap_or(0)
                })
            });
        if is_first_on_track
            && options.start_us.is_some()
            && let Some(tolerance_us) = options.snap_tolerance_us
        {
            start_us =
                qicut_snap_clip_start_for_duration(sequence, duration_us, start_us, tolerance_us)
                    .unwrap_or(start_us);
        }
        let end_us = start_us
            .checked_add(duration_us)
            .ok_or_else(|| "imported clip duration exceeds the timeline range".to_owned())?;
        let clip_id = format!("clip_{clip_id_prefix}_{expected_revision:x}_{index:x}");
        let clip = QiCutClip {
            id: clip_id.clone(),
            link_group_id: None,
            source: QiCutClipSource::Asset {
                asset_id: entry.asset_id.clone(),
            },
            start_us,
            source_in_us: 0,
            source_out_us: duration_us,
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
            visual_fade_in_us: 0,
            visual_fade_out_us: 0,
            visual_fade_origin_duration_us: 0,
            visual_fade_offset_us: 0,
            visual: Default::default(),
            animations: Vec::new(),
            motion_presets: Vec::new(),
            animation_offset_us: 0,
        };
        clips_by_track
            .entry(target_track.id.clone())
            .or_default()
            .push(clip);
        next_start_us.insert(target_track.id.clone(), end_us);
        placements.push(QiCutMediaImportPlacement {
            asset_id: entry.asset_id.clone(),
            clip_id,
            track_id: target_track.id.clone(),
            start_us,
            duration_us,
        });
    }

    Ok(QiCutMediaImportTimelinePlan {
        batches: clips_by_track
            .into_iter()
            .map(|(track_id, clips)| QiCutTrackClipBatch { track_id, clips })
            .collect(),
        placements,
    })
}

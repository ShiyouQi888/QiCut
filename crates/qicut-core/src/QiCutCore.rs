//! QiCut project store and transactional editing operations.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

pub use qicut_project::QiCutCtfLutBakeQuality;
use qicut_project::{
    QICUT_CANVAS_BOARD_LIMIT, QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX, QICUT_PRODUCT_MARKER,
    QICUT_REVIEW_REPLY_LIMIT, QICUT_SCHEMA_VERSION, QICUT_TRACK_HEIGHT_MAX_PX,
    QICUT_TRACK_HEIGHT_MIN_PX, QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset,
    QiCutAssetDimensions, QiCutAssetKind, QiCutAssetMediaProbe, QiCutAssetMetadata,
    QiCutAssetProvenance, QiCutBlendMode, QiCutCanvasBoard, QiCutCanvasEdit, QiCutCanvasNodeKind,
    QiCutCaptionCue, QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutColorAdjust,
    QiCutColorAdjustField, QiCutColorCurveChannel, QiCutColorCurveKind, QiCutColorGradeLayer,
    QiCutColorWheel, QiCutColorWheelPatch, QiCutColorWheels, QiCutColorWheelsPatch,
    QiCutComposition, QiCutCornerRadii, QiCutCrop, QiCutCustomMaskCss, QiCutDiagnostic,
    QiCutEasing, QiCutEffect, QiCutFontStyle, QiCutKeyframe, QiCutLayer, QiCutLayerAnimationPreset,
    QiCutLayerContent, QiCutLayerVisual, QiCutLut, QiCutLutInterpolation, QiCutLutSourceFormat,
    QiCutMask, QiCutMaskFade, QiCutMaskStroke, QiCutMediaFolder, QiCutProject, QiCutProjectFont,
    QiCutRational, QiCutReviewAnnotation, QiCutReviewReply, QiCutSequence, QiCutTextAnimation,
    QiCutTimelineMarker, QiCutTimelineMovePreset, QiCutTimelineTransitionEdge,
    QiCutTimelineTransitionKind, QiCutTrack, QiCutTrackKind, QiCutTransformAnchor,
    qicut_apply_canvas_edits, qicut_apply_clip_motion_preset, qicut_canvas_id_is_valid,
    qicut_canvas_node_asset_ids, qicut_clear_clip_motion_preset,
    qicut_convert_ctf_lut_to_cube_with_quality, qicut_ctf_direct_lut3d_interpolation,
    qicut_effect_is_valid, qicut_forget_clip_motion_properties, qicut_parse_cube_lut,
    qicut_snap_clip_start,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::NamedTempFile;
use thiserror::Error;

#[path = "QiCutCompositionKeyframes.rs"]
mod qicut_composition_keyframes;
#[path = "QiCutCompound.rs"]
mod qicut_compound;
#[path = "QiCutMediaImportPlacement.rs"]
mod qicut_media_import_placement;
#[path = "QiCutMediaLinks.rs"]
mod qicut_media_links;
#[path = "QiCutProjectCreate.rs"]
mod qicut_project_create;
#[path = "QiCutProjectPackage.rs"]
mod qicut_project_package;
#[path = "QiCutProjectPresence.rs"]
mod qicut_project_presence;
#[path = "QiCutProjectVersions.rs"]
mod qicut_project_versions;
#[path = "QiCutSavedTimeline.rs"]
mod qicut_saved_timeline;
pub use qicut_project_create::{QiCutProjectCreateReport, qicut_create_project_directory};
pub use qicut_saved_timeline::{
    QiCutRemappedSavedTimeline, QiCutSavedTimelineDependencies, QiCutSavedTimelinePayload,
    qicut_capture_saved_page, qicut_capture_saved_timeline,
    qicut_capture_saved_timeline_with_captions, qicut_remap_saved_timeline,
};
#[path = "QiCutSequenceReframe.rs"]
mod qicut_sequence_reframe;
#[path = "QiCutTimelineClipboard.rs"]
mod qicut_timeline_clipboard;
#[path = "QiCutTimelineLinkage.rs"]
mod qicut_timeline_linkage;
#[path = "QiCutTimelineMagnet.rs"]
mod qicut_timeline_magnet;
#[path = "QiCutTimelineMagnetMove.rs"]
mod qicut_timeline_magnet_move;
#[path = "QiCutTimelineMagnetRate.rs"]
mod qicut_timeline_magnet_rate;
#[path = "QiCutTimelineOrganization.rs"]
mod qicut_timeline_organization;
#[path = "QiCutTimelineRangeEdit.rs"]
mod qicut_timeline_range_edit;
#[path = "QiCutTimelineReplace.rs"]
mod qicut_timeline_replace;
#[path = "QiCutTimelineRoll.rs"]
mod qicut_timeline_roll;
#[path = "QiCutTimelineSettle.rs"]
mod qicut_timeline_settle;
#[path = "QiCutTimelineTracks.rs"]
mod qicut_timeline_tracks;
#[path = "QiCutTimelineTransitions.rs"]
mod qicut_timeline_transitions;
pub use qicut_media_import_placement::{
    QiCutMediaImportPlacement, QiCutMediaImportPlacementOptions, QiCutMediaImportTimelinePlan,
    qicut_plan_media_import_timeline,
};
pub use qicut_media_links::{
    QiCutMediaLinkError, QiCutMediaLocationSummary, QiCutUserMediaLocationStore,
};
pub use qicut_project_package::{
    QiCutProjectPackageError, QiCutProjectPackageExport, QiCutProjectPackageImport,
};
pub use qicut_project_presence::{
    QiCutProjectPresenceError, QiCutProjectPresenceParticipant, QiCutProjectPresenceSession,
    qicut_list_project_presence,
};
pub use qicut_project_versions::{
    QiCutProjectVersionBranchCatalog, QiCutProjectVersionBranchInfo,
    QiCutProjectVersionBranchSwitchResult, QiCutProjectVersionDiffPage,
    QiCutProjectVersionDiffSummary, QiCutProjectVersionFileChange,
    QiCutProjectVersionFileChangeKind, QiCutProjectVersionFileKind, QiCutProjectVersionFileState,
    QiCutProjectVersionGcFile, QiCutProjectVersionGcPreview, QiCutProjectVersionGcReport,
    QiCutProjectVersionInfo,
};
pub use qicut_timeline_clipboard::{
    qicut_timeline_clipboard, qicut_timeline_clipboard_with_captions,
};
pub use qicut_timeline_settle::QiCutTimelineRiderTrackPreview;

pub const QICUT_MANIFEST_NAME: &str = "QiCut.project.json";
pub const QICUT_DESKTOP_CONTEXT_FILE_NAME: &str = "QiCut-DesktopContext.json";
const QICUT_HISTORY_LIMIT: usize = 100;
const QICUT_RECEIPT_LIMIT: usize = 10_000;
const QICUT_HISTORY_FILE_NAME: &str = "QiCut-History.json";
const QICUT_TRANSACTION_FILE_NAME: &str = "QiCut-Transaction.json";
const QICUT_MIGRATION_REPORT_FILE_NAME: &str = "QiCut-Migration-Report.json";
const QICUT_PROJECT_LOCK_FILE_NAME: &str = "QiCut-Project.lock";
const QICUT_HISTORY_SCHEMA_VERSION: u32 = 1;
const QICUT_TRANSACTION_SCHEMA_VERSION: u32 = 1;
const QICUT_EDIT_CLIP_BATCH_LIMIT: usize = 999;
const QICUT_TIMELINE_RIPPLE_TOUCH_US: u64 = 1_000;
const QICUT_TIMELINE_CLIPBOARD_BYTE_LIMIT: usize = 16 << 20;
const QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT: usize = 32;

pub fn qicut_clip_asset_replacement_available(
    project: &QiCutProject,
    clip_id: &str,
    asset_id: &str,
) -> bool {
    qicut_timeline_replace::qicut_clip_asset_replacement_available(project, clip_id, asset_id)
}

fn qicut_linkage_enabled_default() -> bool {
    true
}
const QICUT_EDIT_ASSET_RELINK_BATCH_LIMIT: usize = 32;

#[derive(Clone, Debug)]
pub struct QiCutMediaImportRequest {
    pub asset_id: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    pub expected_revision: u64,
    pub operation_id: String,
    pub provenance: Option<QiCutAssetProvenance>,
    pub media_dimensions: Option<QiCutAssetDimensions>,
    pub media_probe: Option<QiCutAssetMediaProbe>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFreezeFrameMode {
    Insert,
    Overwrite,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelineDeleteMode {
    Gap,
    Magnet,
    Ripple,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutFreezeFrameRequest {
    pub sequence_id: String,
    pub track_id: String,
    pub source_clip_id: String,
    pub freeze_clip_id: String,
    pub playhead_us: u64,
    pub duration_us: u64,
    pub mode: QiCutFreezeFrameMode,
    /// The imported still already contains the selected clip's rendered visual state.
    #[serde(default)]
    pub baked_visual: bool,
}

/// Attribute families available to OpenFilm-style copy/paste operations.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum QiCutClipAttributeGroup {
    Place,
    Blend,
    Mask,
    Volume,
    Fade,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipAttributePlace {
    pub x_px: f64,
    pub y_px: f64,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub rotation_deg: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipAttributeBlend {
    pub opacity: f64,
    pub mode: QiCutBlendMode,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipAttributeMask {
    pub mask: Option<QiCutMask>,
    pub custom_mask_css: Option<QiCutCustomMaskCss>,
    pub border_radius_percent: Option<QiCutCornerRadii>,
    pub fade: Option<QiCutMaskFade>,
    pub stroke: Option<QiCutMaskStroke>,
}

/// Clipboard snapshot for clip placement, blend, mask, volume, and fade attributes.
///
/// This intentionally excludes animation keyframes, color grades, effects, source ranges,
/// speed, and clip identity so pasting cannot replace unrelated target state.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipAttributeSnapshot {
    pub project_id: String,
    pub source_clip_id: String,
    pub picture: bool,
    pub sound: bool,
    pub place: QiCutClipAttributePlace,
    pub blend: QiCutClipAttributeBlend,
    pub mask: Option<QiCutClipAttributeMask>,
    pub audio_gain: f64,
    pub visual_fade_in_us: u64,
    pub visual_fade_out_us: u64,
    pub audio_fade_in_us: u64,
    pub audio_fade_out_us: u64,
}

impl QiCutClipAttributeSnapshot {
    pub fn available_groups(&self) -> Vec<QiCutClipAttributeGroup> {
        let mut groups = Vec::with_capacity(5);
        if self.picture {
            groups.push(QiCutClipAttributeGroup::Place);
            groups.push(QiCutClipAttributeGroup::Blend);
            if self.mask.is_some() {
                groups.push(QiCutClipAttributeGroup::Mask);
            }
        }
        if self.sound {
            groups.push(QiCutClipAttributeGroup::Volume);
        }
        groups.push(QiCutClipAttributeGroup::Fade);
        groups
    }
}

/// Capture the current state of one timeline clip for the desktop clipboard and MCP tool.
pub fn qicut_capture_clip_attribute_snapshot(
    project: &QiCutProject,
    source_clip_id: &str,
) -> Result<QiCutClipAttributeSnapshot, QiCutCoreError> {
    let (clip, track_kind) = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == source_clip_id)
                .map(|clip| (clip, track.kind))
        })
        .ok_or_else(|| QiCutCoreError::NotFound(source_clip_id.to_owned()))?;
    let (picture, sound) = qicut_clip_attribute_media_capabilities(project, clip, track_kind);
    let duration_us = clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "clip has an invalid source range: {source_clip_id}"
        ))
    })?;
    let (visual_fade_in_us, visual_fade_out_us) = qicut_clip_visible_fades(
        clip.visual_fade_in_us,
        clip.visual_fade_out_us,
        clip.visual_fade_origin_duration_us,
        clip.visual_fade_offset_us,
        duration_us,
    );
    let (audio_fade_in_us, audio_fade_out_us) = qicut_clip_visible_fades(
        clip.audio_fade_in_us,
        clip.audio_fade_out_us,
        clip.audio_fade_origin_duration_us,
        clip.audio_fade_offset_us,
        duration_us,
    );
    let mask = (clip.visual.mask.is_some()
        || clip.visual.custom_mask_css.is_some()
        || clip.visual.border_radius_percent.is_some()
        || clip.visual.mask_fade.is_some()
        || clip.visual.mask_stroke.is_some())
    .then(|| QiCutClipAttributeMask {
        mask: clip.visual.mask,
        custom_mask_css: clip.visual.custom_mask_css.clone(),
        border_radius_percent: clip.visual.border_radius_percent,
        fade: clip.visual.mask_fade,
        stroke: clip.visual.mask_stroke.clone(),
    });
    Ok(QiCutClipAttributeSnapshot {
        project_id: project.project_id.clone(),
        source_clip_id: source_clip_id.to_owned(),
        picture,
        sound,
        place: QiCutClipAttributePlace {
            x_px: clip.visual.x_px,
            y_px: clip.visual.y_px,
            width_px: clip.visual.width_px,
            height_px: clip.visual.height_px,
            rotation_deg: clip.visual.rotation_deg,
        },
        blend: QiCutClipAttributeBlend {
            opacity: clip.visual.opacity,
            mode: clip.visual.blend_mode,
        },
        mask,
        audio_gain: clip.audio_gain,
        visual_fade_in_us,
        visual_fade_out_us,
        audio_fade_in_us,
        audio_fade_out_us,
    })
}

fn qicut_clip_attribute_media_capabilities(
    project: &QiCutProject,
    clip: &QiCutClip,
    track_kind: QiCutTrackKind,
) -> (bool, bool) {
    match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .map(|asset| match asset.kind {
                QiCutAssetKind::Video => (true, true),
                QiCutAssetKind::Audio => (false, true),
                QiCutAssetKind::Image => (true, false),
            })
            .unwrap_or_else(|| match track_kind {
                QiCutTrackKind::Video | QiCutTrackKind::Overlay => (true, true),
                QiCutTrackKind::Audio => (false, true),
                QiCutTrackKind::Captions => (false, false),
            }),
        QiCutClipSource::Composition { .. } => (true, true),
    }
}

fn qicut_clip_visible_fades(
    fade_in_us: u64,
    fade_out_us: u64,
    origin_duration_us: u64,
    offset_us: u64,
    clip_duration_us: u64,
) -> (u64, u64) {
    let fade_in_us = fade_in_us.saturating_sub(offset_us).min(clip_duration_us);
    let origin_duration_us = if origin_duration_us == 0 {
        clip_duration_us.saturating_add(offset_us)
    } else {
        origin_duration_us
    };
    let fade_out_start_us = origin_duration_us
        .saturating_sub(fade_out_us)
        .saturating_sub(offset_us)
        .min(clip_duration_us);
    let fade_out_end_us = origin_duration_us
        .saturating_sub(offset_us)
        .min(clip_duration_us);
    (
        fade_in_us,
        fade_out_end_us.saturating_sub(fade_out_start_us),
    )
}

fn qicut_fit_clip_attribute_fades(
    fade_in_us: u64,
    fade_out_us: u64,
    duration_us: u64,
) -> (u64, u64) {
    let total = u128::from(fade_in_us) + u128::from(fade_out_us);
    if total <= u128::from(duration_us) || total == 0 {
        return (fade_in_us, fade_out_us);
    }
    let fitted_fade_in = (u128::from(fade_in_us) * u128::from(duration_us) / total) as u64;
    (fitted_fade_in, duration_us.saturating_sub(fitted_fade_in))
}

fn qicut_copy_clip_attributes_batch(
    project: &mut QiCutProject,
    attributes: QiCutClipAttributeSnapshot,
    target_clip_ids: Vec<String>,
    groups: Vec<QiCutClipAttributeGroup>,
) -> Result<Vec<String>, QiCutCoreError> {
    if attributes.project_id != project.project_id {
        return Err(QiCutCoreError::InvalidOperation(
            "clip attributes can only be pasted into the project they were copied from".to_owned(),
        ));
    }
    if target_clip_ids.is_empty() || target_clip_ids.len() > 1_024 {
        return Err(QiCutCoreError::InvalidOperation(
            "clip attribute paste must target between 1 and 1024 clips".to_owned(),
        ));
    }
    if groups.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "select at least one clip attribute group to paste".to_owned(),
        ));
    }
    let mut selected_groups = HashSet::with_capacity(groups.len());
    let available_groups = attributes.available_groups();
    for group in groups {
        if !selected_groups.insert(group) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "duplicate clip attribute group: {group:?}"
            )));
        }
        if !available_groups.contains(&group) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "source clip has no {group:?} attributes to paste"
            )));
        }
    }

    let mut seen_targets = HashSet::with_capacity(target_clip_ids.len());
    for target_clip_id in &target_clip_ids {
        if !seen_targets.insert(target_clip_id.clone()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "duplicate clip attribute target: {target_clip_id}"
            )));
        }
    }
    let target_clip_ids = target_clip_ids
        .into_iter()
        .filter(|clip_id| clip_id != &attributes.source_clip_id)
        .collect::<Vec<_>>();
    if target_clip_ids.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "choose at least one target clip other than the copied source".to_owned(),
        ));
    }

    let mut targets = Vec::with_capacity(target_clip_ids.len());
    for target_clip_id in target_clip_ids {
        let Some((sequence_index, track_index, clip_index, track_kind, duration_us)) = project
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
                            .enumerate()
                            .find(|(_, clip)| clip.id == target_clip_id)
                            .map(|(clip_index, clip)| {
                                (
                                    sequence_index,
                                    track_index,
                                    clip_index,
                                    track.kind,
                                    clip.timeline_duration_us(),
                                )
                            })
                    })
            })
        else {
            return Err(QiCutCoreError::NotFound(target_clip_id));
        };
        let track = &project.sequences[sequence_index].tracks[track_index];
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let duration_us = duration_us.ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid source range: {target_clip_id}"
            ))
        })?;
        let clip = &track.clips[clip_index];
        let (picture, sound) = qicut_clip_attribute_media_capabilities(project, clip, track_kind);
        targets.push((
            sequence_index,
            track_index,
            clip_index,
            duration_us,
            picture,
            sound,
            target_clip_id,
        ));
    }

    let mut changed_ids = Vec::with_capacity(targets.len() * 3);
    for (sequence_index, track_index, clip_index, duration_us, picture, sound, target_clip_id) in
        targets
    {
        let sequence = &mut project.sequences[sequence_index];
        let track = &mut sequence.tracks[track_index];
        let clip = &mut track.clips[clip_index];
        let mut did_apply = false;
        if picture
            && attributes.picture
            && selected_groups.contains(&QiCutClipAttributeGroup::Place)
        {
            clip.visual.x_px = attributes.place.x_px;
            clip.visual.y_px = attributes.place.y_px;
            clip.visual.width_px = attributes.place.width_px;
            clip.visual.height_px = attributes.place.height_px;
            clip.visual.rotation_deg = attributes.place.rotation_deg;
            did_apply = true;
        }
        if picture
            && attributes.picture
            && selected_groups.contains(&QiCutClipAttributeGroup::Blend)
        {
            clip.visual.opacity = attributes.blend.opacity;
            clip.visual.blend_mode = attributes.blend.mode;
            did_apply = true;
        }
        if picture
            && attributes.picture
            && selected_groups.contains(&QiCutClipAttributeGroup::Mask)
            && let Some(mask) = attributes.mask.as_ref()
        {
            clip.visual.mask = mask.mask;
            clip.visual.custom_mask_css = mask.custom_mask_css.clone();
            clip.visual.border_radius_percent = mask.border_radius_percent;
            clip.visual.mask_fade = mask.fade;
            clip.visual.mask_stroke = mask.stroke.clone();
            did_apply = true;
        }
        if sound && attributes.sound && selected_groups.contains(&QiCutClipAttributeGroup::Volume) {
            clip.audio_gain = attributes.audio_gain;
            did_apply = true;
        }
        if selected_groups.contains(&QiCutClipAttributeGroup::Fade) {
            let visual_fades = if attributes.picture {
                (attributes.visual_fade_in_us, attributes.visual_fade_out_us)
            } else {
                (attributes.audio_fade_in_us, attributes.audio_fade_out_us)
            };
            let audio_fades = if attributes.sound {
                (attributes.audio_fade_in_us, attributes.audio_fade_out_us)
            } else {
                (attributes.visual_fade_in_us, attributes.visual_fade_out_us)
            };
            if picture && (attributes.picture || attributes.sound) {
                let (fade_in_us, fade_out_us) =
                    qicut_fit_clip_attribute_fades(visual_fades.0, visual_fades.1, duration_us);
                clip.visual_fade_in_us = fade_in_us;
                clip.visual_fade_out_us = fade_out_us;
                clip.visual_fade_origin_duration_us = duration_us;
                clip.visual_fade_offset_us = 0;
                did_apply = true;
            }
            if sound && (attributes.sound || attributes.picture) {
                let (fade_in_us, fade_out_us) =
                    qicut_fit_clip_attribute_fades(audio_fades.0, audio_fades.1, duration_us);
                clip.audio_fade_in_us = fade_in_us;
                clip.audio_fade_out_us = fade_out_us;
                clip.audio_fade_origin_duration_us = duration_us;
                clip.audio_fade_offset_us = 0;
                did_apply = true;
            }
        }
        if did_apply {
            changed_ids.extend([sequence.id.clone(), track.id.clone(), target_clip_id]);
        }
    }
    if changed_ids.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "none of the selected clips can receive the chosen attribute groups".to_owned(),
        ));
    }
    Ok(changed_ids)
}

/// A pre-probed source prepared for one entry in an atomic managed-media import.
#[derive(Clone, Debug)]
pub struct QiCutMediaImportBatchEntry {
    pub asset_id: String,
    pub source_path: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    /// Optional project-bin destination assigned in the same import transaction.
    pub folder_id: Option<String>,
    pub media_dimensions: Option<QiCutAssetDimensions>,
    pub media_probe: Option<QiCutAssetMediaProbe>,
    pub provenance: Option<QiCutAssetProvenance>,
}

#[derive(Clone, Debug)]
pub struct QiCutMediaTimelineImport {
    pub sequence_id: String,
    pub clipboard: QiCutTimelineClipboard,
    pub at_us: u64,
    pub target_track_id: Option<String>,
    pub mode: QiCutTimelinePasteMode,
    pub luts: Vec<QiCutBundledLutImport>,
    pub compositions: Vec<QiCutComposition>,
    pub sequences: Vec<QiCutSequence>,
    pub transitions: Vec<qicut_project::QiCutTimelineTransition>,
    pub fonts: Vec<QiCutBundledLutImport>,
}

#[derive(Clone, Debug)]
pub struct QiCutBundledLutImport {
    pub lut_id: String,
    pub source_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutMediaAssetInfo {
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    pub dimensions: Option<QiCutAssetDimensions>,
    pub media_probe: Option<QiCutAssetMediaProbe>,
}

/// One pre-probed linked-media replacement in an atomic asset relink operation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutLinkedAssetRelink {
    pub asset_id: String,
    pub source_path: String,
    pub kind: QiCutAssetKind,
    pub duration_us: Option<u64>,
    #[serde(default)]
    pub media_dimensions: Option<QiCutAssetDimensions>,
    #[serde(default)]
    pub media_probe: Option<QiCutAssetMediaProbe>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutClipMoveTarget {
    pub clip_id: String,
    pub start_us: u64,
}

/// Plan the final start times for a main-track magnet move without changing the project.
pub fn qicut_plan_timeline_magnet_move(
    project: &QiCutProject,
    sequence_id: &str,
    targets: &[QiCutClipMoveTarget],
    destination_track_id: Option<&str>,
    pointer_us: u64,
    linkage: bool,
) -> Result<Vec<QiCutClipMoveTarget>, QiCutCoreError> {
    qicut_timeline_magnet_move::qicut_plan_clip_magnet_moves(
        project,
        sequence_id,
        targets,
        destination_track_id,
        pointer_us,
        linkage,
    )
}

pub fn qicut_plan_timeline_linkage_move(
    project: &QiCutProject,
    sequence_id: &str,
    targets: &[QiCutClipMoveTarget],
    linkage: bool,
) -> Result<Vec<QiCutClipMoveTarget>, QiCutCoreError> {
    qicut_timeline_linkage::qicut_plan_clip_riding_moves(project, sequence_id, targets, linkage)
}

/// Preview the lanes selected by the same rider settlement used when committing a move.
pub fn qicut_plan_timeline_rider_track_preview(
    project: &QiCutProject,
    sequence_id: &str,
    selected_targets: &[QiCutClipMoveTarget],
    planned_targets: &[QiCutClipMoveTarget],
    destination_track_id: Option<&str>,
    linkage: bool,
) -> Result<Vec<QiCutTimelineRiderTrackPreview>, QiCutCoreError> {
    qicut_timeline_settle::qicut_plan_rider_track_preview(
        project,
        sequence_id,
        selected_targets,
        planned_targets,
        destination_track_id,
        linkage,
    )
}

/// Resolve the main-track boundary where a newly placed clip should enter.
pub fn qicut_resolve_timeline_magnet_insert_us(
    clips: &[QiCutClip],
    pointer_us: u64,
) -> Result<u64, QiCutCoreError> {
    qicut_timeline_magnet_move::qicut_resolve_magnet_insert_us(clips, pointer_us)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutClipTrimTarget {
    pub clip_id: String,
    /// Source in for start-edge trims or source out for end-edge trims.
    pub source_edge_us: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutClipDuplicateTarget {
    pub clip_id: String,
    pub duplicate_clip_id: String,
    pub start_us: u64,
}

/// One entry in a portable, project-scoped timeline clipboard.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutTimelineClipboardItem {
    pub clip_id: String,
    pub track_id: String,
    /// Source lane type/name and its ordinal among lanes of the same type for cross-sequence paste.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_kind: Option<QiCutTrackKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_ordinal: Option<usize>,
    /// The position when copied; paste uses this to preserve spacing.
    pub start_us: u64,
    /// Used to restore a clip cut after the copy; live clips are resolved from the current project.
    pub snapshot: QiCutClip,
}

/// A snapshot-based timeline clipboard that can cross MCP process boundaries.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutTimelineClipboard {
    pub project_id: String,
    pub sequence_id: String,
    pub items: Vec<QiCutTimelineClipboardItem>,
    /// Native WebVTT cues copied from caption lanes. Missing in clip-only clipboard payloads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<QiCutTimelineClipboardCaption>,
}

/// One native timed caption cue in a portable timeline clipboard.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutTimelineClipboardCaption {
    pub caption_id: String,
    pub track_id: String,
    /// Source lane type/name and its ordinal among lanes of the same type for cross-sequence paste.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_kind: Option<QiCutTrackKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_ordinal: Option<usize>,
    /// The position when copied; paste uses this to preserve spacing across clips and cues.
    pub start_us: u64,
    /// Used to restore a cue cut after copying.
    pub snapshot: QiCutCaptionCue,
    /// Track-level WebVTT styles needed when pasting to a different caption lane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption_styles: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QiCutTimelinePasteMode {
    #[default]
    Place,
    Insert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutRippleTrimEdge {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QiCutClipTrimEdge {
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QiCutTimelineKeyframeRef {
    pub track_id: String,
    pub clip_id: String,
    pub property: QiCutAnimatedProperty,
    pub at_us: u64,
}

/// One clip's property-track replacements in an atomic multi-clip animation edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QiCutTimelineClipKeyframesBatch {
    pub clip_id: String,
    pub animations: Vec<QiCutAnimationTrack>,
}

/// One target's clip-specific visual result in an atomic plugin-workbench action.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutClipWorkbenchTarget {
    pub clip_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual: Option<QiCutClipVisual>,
}

/// One composition layer's property-track replacements in an atomic animation edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QiCutCompositionLayerKeyframesBatch {
    pub layer_id: String,
    pub animations: Vec<QiCutAnimationTrack>,
}

/// One precise upsert or removal in an atomic composition-layer keyframe patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum QiCutCompositionKeyframeMutation {
    Upsert {
        layer_id: String,
        property: QiCutAnimatedProperty,
        keyframe: Box<QiCutKeyframe>,
    },
    Remove {
        layer_id: String,
        property: QiCutAnimatedProperty,
        at_us: u64,
    },
}

/// Reference to one existing composition-layer keyframe for a common-delta move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QiCutCompositionKeyframeRef {
    pub layer_id: String,
    pub property: QiCutAnimatedProperty,
    pub at_us: u64,
}

/// A non-destructive set or exact removal in an atomic timeline keyframe patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum QiCutTimelineKeyframeMutation {
    Upsert {
        clip_id: String,
        property: QiCutAnimatedProperty,
        keyframe: Box<QiCutKeyframe>,
    },
    Remove {
        clip_id: String,
        property: QiCutAnimatedProperty,
        at_us: u64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum QiCutEditCommand {
    Undo,
    Redo,
    /// Restore every field from an immutable QiCut project version as one undoable edit.
    ReplaceProjectSnapshot {
        snapshot: Box<QiCutProject>,
    },
    ReplaceProjectContent {
        assets: Vec<QiCutAsset>,
        #[serde(default)]
        fonts: Vec<QiCutProjectFont>,
        luts: Vec<qicut_project::QiCutLut>,
        sequences: Vec<qicut_project::QiCutSequence>,
        compositions: Vec<QiCutComposition>,
    },
    CreateSequence {
        sequence: QiCutSequence,
    },
    UpdateSequence {
        sequence_id: String,
        name: String,
        width: u32,
        height: u32,
        frame_rate: qicut_project::QiCutRational,
        audio_sample_rate: u32,
    },
    /// Change one sequence's canvas and fit its picture clips into the new frame.
    ReframeSequence {
        sequence_id: String,
        width: u32,
        height: u32,
    },
    DeleteSequence {
        sequence_id: String,
    },
    RegisterAsset {
        asset: QiCutAsset,
    },
    RegisterProjectFont {
        font: QiCutProjectFont,
    },
    RemoveProjectFont {
        font_id: String,
    },
    RegisterAssets {
        assets: Vec<QiCutAsset>,
    },
    ImportAssetsAndAddClips {
        assets: Vec<QiCutAsset>,
        sequence_id: String,
        batches: Vec<QiCutTrackClipBatch>,
    },
    /// Register bundled media and paste its editable timeline snapshot in one transaction.
    ImportAssetsAndPasteTimeline {
        assets: Vec<QiCutAsset>,
        luts: Vec<QiCutLut>,
        compositions: Vec<QiCutComposition>,
        sequences: Vec<QiCutSequence>,
        transitions: Vec<qicut_project::QiCutTimelineTransition>,
        fonts: Vec<QiCutProjectFont>,
        sequence_id: String,
        clipboard: QiCutTimelineClipboard,
        at_us: u64,
        target_track_id: Option<String>,
        mode: QiCutTimelinePasteMode,
    },
    ImportAssetsAndCommunityTracks {
        assets: Vec<QiCutAsset>,
        sequence_id: String,
        anchor_track_id: String,
        position_us: u64,
        tracks: Vec<QiCutTrack>,
        compositions: Vec<QiCutComposition>,
    },
    ImportAssetAndFreezeFrame {
        asset: QiCutAsset,
        freeze: QiCutFreezeFrameRequest,
    },
    RemoveAsset {
        asset_id: String,
    },
    RemoveAssets {
        asset_ids: Vec<String>,
    },
    SetAssetMetadata {
        asset_id: String,
        metadata: QiCutAssetMetadata,
    },
    CreateMediaFolder {
        folder: QiCutMediaFolder,
    },
    RenameMediaFolder {
        folder_id: String,
        name: String,
    },
    MoveMediaFolder {
        folder_id: String,
        new_parent_id: Option<String>,
    },
    DeleteMediaFolder {
        folder_id: String,
    },
    MoveAssetsToMediaFolder {
        asset_ids: Vec<String>,
        folder_id: Option<String>,
    },
    SetAssetMediaProbe {
        asset_id: String,
        media_probe: QiCutAssetMediaProbe,
        #[serde(default)]
        duration_us: Option<u64>,
        #[serde(default)]
        media_dimensions: Option<QiCutAssetDimensions>,
    },
    RegisterLut {
        lut: QiCutLut,
    },
    SetProjectOutputColorTransform {
        lut_id: Option<String>,
    },
    SetColorGradeLayer {
        layer: QiCutColorGradeLayer,
    },
    CreateColorGradeLayerAndAttach {
        layer: QiCutColorGradeLayer,
        clip_ids: Vec<String>,
    },
    DetachColorGradeLayerPreserving {
        clip_ids: Vec<String>,
        layer_id: String,
    },
    RemoveColorGradeLayer {
        layer_id: String,
    },
    SetClipsColorGradeLayer {
        clip_ids: Vec<String>,
        layer_id: String,
        attached: bool,
    },
    RemoveLut {
        lut_id: String,
    },
    RelinkAsset {
        asset_id: String,
        relative_path: String,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
        #[serde(default)]
        media_dimensions: Option<QiCutAssetDimensions>,
        #[serde(default)]
        media_probe: Option<QiCutAssetMediaProbe>,
    },
    RelinkLinkedAsset {
        asset_id: String,
        relative_path: String,
        source_path: String,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
        #[serde(default)]
        media_dimensions: Option<QiCutAssetDimensions>,
        #[serde(default)]
        media_probe: Option<QiCutAssetMediaProbe>,
    },
    RelinkLinkedAssets {
        relinks: Vec<QiCutLinkedAssetRelink>,
    },
    AddClips {
        sequence_id: String,
        track_id: String,
        clips: Vec<QiCutClip>,
    },
    AddClipsToTracks {
        sequence_id: String,
        batches: Vec<QiCutTrackClipBatch>,
    },
    AddTimelineContentToTracks {
        sequence_id: String,
        clip_batches: Vec<QiCutTrackClipBatch>,
        caption_batches: Vec<QiCutTrackCaptionBatch>,
        #[serde(default)]
        transition_batches: Vec<QiCutTrackTransitionBatch>,
    },
    /// Import content into empty tracks and restore their state in the same transaction.
    AddTimelineContentWithTrackStates {
        sequence_id: String,
        clip_batches: Vec<QiCutTrackClipBatch>,
        caption_batches: Vec<QiCutTrackCaptionBatch>,
        transition_batches: Vec<QiCutTrackTransitionBatch>,
        track_states: Vec<QiCutImportedTrackState>,
    },
    AddClip {
        sequence_id: String,
        track_id: String,
        clip: QiCutClip,
        #[serde(default)]
        magnet: bool,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    LinkClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        link_group_id: String,
    },
    UnlinkClips {
        sequence_id: String,
        clip_ids: Vec<String>,
    },
    DuplicateClip {
        clip_id: String,
        duplicate_clip_id: String,
        start_us: u64,
    },
    DuplicateClips {
        sequence_id: String,
        targets: Vec<QiCutClipDuplicateTarget>,
    },
    PasteTimelineClips {
        sequence_id: String,
        clipboard: QiCutTimelineClipboard,
        at_us: u64,
        target_track_id: Option<String>,
        #[serde(default)]
        mode: QiCutTimelinePasteMode,
    },
    TrimClip {
        clip_id: String,
        source_in_us: u64,
        source_out_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    TrimClipStart {
        clip_id: String,
        source_in_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    TrimClips {
        sequence_id: String,
        edge: QiCutClipTrimEdge,
        targets: Vec<QiCutClipTrimTarget>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    RollTimelineCut {
        sequence_id: String,
        left_clip_id: String,
        right_clip_id: String,
        timeline_delta_us: i64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    RippleTrimClipEnd {
        clip_id: String,
        timeline_delta_us: i64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    RippleTrimClipStart {
        clip_id: String,
        timeline_delta_us: i64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    RippleTrimToPlayhead {
        clip_id: String,
        edge: QiCutRippleTrimEdge,
        playhead_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    SlipClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        timeline_delta_us: i64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    SetClipPlaybackRate {
        clip_id: String,
        playback_rate: QiCutRational,
        #[serde(default)]
        magnet: bool,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    SetClipPlaybackRateAtEdge {
        clip_id: String,
        playback_rate: QiCutRational,
        edge: QiCutClipTrimEdge,
        #[serde(default)]
        magnet: bool,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    ReplaceClipAsset {
        clip_id: String,
        asset_id: String,
    },
    MoveClip {
        clip_id: String,
        start_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MoveClipToTrack {
        clip_id: String,
        destination_track_id: String,
        start_us: u64,
        #[serde(default)]
        snap_tolerance_us: Option<u64>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MoveClips {
        sequence_id: String,
        targets: Vec<QiCutClipMoveTarget>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MoveClipsToTrack {
        sequence_id: String,
        destination_track_id: String,
        targets: Vec<QiCutClipMoveTarget>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MagnetMoveClip {
        clip_id: String,
        #[serde(default)]
        destination_track_id: Option<String>,
        start_us: u64,
        pointer_us: u64,
        #[serde(default)]
        snap_tolerance_us: Option<u64>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MagnetMoveClips {
        sequence_id: String,
        #[serde(default)]
        destination_track_id: Option<String>,
        targets: Vec<QiCutClipMoveTarget>,
        pointer_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    CloseGap {
        sequence_id: String,
        track_id: String,
        gap_start_us: u64,
        gap_end_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    CloseTrackGaps {
        sequence_id: String,
        track_id: String,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    CloseMainTrackGaps {
        sequence_id: String,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    FillClipGaps {
        sequence_id: String,
        clip_ids: Vec<String>,
    },
    DetachAudio {
        sequence_id: String,
        clip_ids: Vec<String>,
    },
    CutTimelineRange {
        sequence_id: String,
        start_us: u64,
        end_us: u64,
    },
    CutTimelineRanges {
        sequence_id: String,
        ranges: Vec<(u64, u64)>,
    },
    DeleteClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    DeleteTimelineSelection {
        sequence_id: String,
        clip_ids: Vec<String>,
        caption_batches: Vec<QiCutTrackCaptionDeleteBatch>,
        mode: QiCutTimelineDeleteMode,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MagnetDeleteClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    RippleDeleteClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    MoveClipSnapped {
        clip_id: String,
        start_us: u64,
        tolerance_us: u64,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    SplitClip {
        clip_id: String,
        split_at_us: u64,
        right_clip_id: String,
    },
    DeleteClip {
        clip_id: String,
        #[serde(default = "qicut_linkage_enabled_default")]
        linkage: bool,
    },
    SetTrackState {
        track_id: String,
        enabled: Option<bool>,
        muted: Option<bool>,
        locked: Option<bool>,
        collapsed: Option<bool>,
    },
    SetTrackAudioMix {
        track_id: String,
        gain: Option<f64>,
        pan: Option<f64>,
    },
    SetTrackAudioRole {
        track_id: String,
        role: Option<qicut_project::QiCutAudioRole>,
    },
    SetTrackHeight {
        sequence_id: String,
        track_id: String,
        height_px: Option<u16>,
    },
    SetTimelineMarker {
        sequence_id: String,
        marker: QiCutTimelineMarker,
    },
    RemoveTimelineMarker {
        sequence_id: String,
        marker_id: String,
    },
    CreateTrack {
        sequence_id: String,
        track_id: String,
        name: String,
        kind: QiCutTrackKind,
        index: Option<usize>,
    },
    CreateCaptionTrack {
        sequence_id: String,
        track: QiCutTrack,
        index: Option<usize>,
    },
    DeleteTrack {
        sequence_id: String,
        track_id: String,
    },
    SetCaptionCue {
        sequence_id: String,
        track_id: String,
        cue: QiCutCaptionCue,
    },
    SetCaptionCueAndStyles {
        sequence_id: String,
        track_id: String,
        cue: QiCutCaptionCue,
        styles: Vec<String>,
    },
    SetCaptionCuesAndStyles {
        sequence_id: String,
        track_id: String,
        cues: Vec<QiCutCaptionCue>,
        styles: Vec<String>,
    },
    DeleteCaptionCue {
        sequence_id: String,
        track_id: String,
        caption_id: String,
    },
    DeleteCaptionCues {
        sequence_id: String,
        track_id: String,
        caption_ids: Vec<String>,
    },
    SetReviewAnnotation {
        annotation: QiCutReviewAnnotation,
    },
    DeleteReviewAnnotation {
        annotation_id: String,
    },
    SetReviewReply {
        annotation_id: String,
        reply: QiCutReviewReply,
    },
    DeleteReviewReply {
        annotation_id: String,
        reply_id: String,
    },
    ReplaceTrackCaptions {
        sequence_id: String,
        track_id: String,
        captions: Vec<QiCutCaptionCue>,
        #[serde(default)]
        caption_header: Option<String>,
        #[serde(default)]
        caption_language: Option<String>,
        #[serde(default)]
        caption_label: Option<String>,
        #[serde(default)]
        caption_notes: Vec<String>,
        #[serde(default)]
        caption_regions: Vec<String>,
        #[serde(default)]
        caption_styles: Vec<String>,
    },
    SetCaptionStyles {
        sequence_id: String,
        track_id: String,
        styles: Vec<String>,
    },
    CreateCanvasBoard {
        board: QiCutCanvasBoard,
    },
    DeleteCanvasBoard {
        board_id: String,
    },
    EditCanvasBoard {
        board_id: String,
        edits: Vec<QiCutCanvasEdit>,
    },
    AddCanvasCutToTimeline {
        board_id: String,
        cut_node_id: String,
        sequence_id: String,
        track_id: String,
        start_us: u64,
        still_duration_us: u64,
    },
    MoveTrack {
        sequence_id: String,
        track_id: String,
        destination_index: usize,
    },
    OrganizeTracks {
        sequence_id: String,
        #[serde(default)]
        protected_track_ids: Vec<String>,
    },
    SetClipState {
        clip_id: String,
        enabled: Option<bool>,
        audio_gain: Option<f64>,
        #[serde(default)]
        audio_pan: Option<f64>,
    },
    SetClipsEnabled {
        clip_ids: Vec<String>,
        enabled: bool,
    },
    SetClipAudioFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    SetClipVisualFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    SetClipFades {
        clip_id: String,
        fade_in_us: Option<u64>,
        fade_out_us: Option<u64>,
    },
    ApplyTimelineTransition {
        transition_id: String,
        sequence_id: String,
        kind: QiCutTimelineTransitionKind,
        move_preset: Option<QiCutTimelineMovePreset>,
        #[serde(default)]
        edge: Option<QiCutTimelineTransitionEdge>,
        first_clip_id: String,
        second_clip_id: Option<String>,
        duration_us: u64,
        ripple: bool,
    },
    ResizeTimelineTransition {
        transition_id: String,
        duration_us: u64,
        ripple: bool,
    },
    RemoveTimelineTransition {
        transition_id: String,
        ripple: bool,
    },
    SetClipVisual {
        clip_id: String,
        visual: QiCutClipVisual,
    },
    SetClipCrop {
        clip_id: String,
        crop: QiCutCrop,
    },
    SetClipMask {
        clip_id: String,
        mask: Option<QiCutMask>,
    },
    SetClipMaskFade {
        clip_id: String,
        fade: Option<QiCutMaskFade>,
    },
    SetClipMaskStroke {
        clip_id: String,
        stroke: Option<QiCutMaskStroke>,
    },
    SetClipAnchor {
        clip_id: String,
        anchor: QiCutTransformAnchor,
    },
    SetClipEffects {
        clip_id: String,
        effects: Vec<QiCutEffect>,
    },
    AppendClipEffects {
        clip_id: String,
        effects: Vec<QiCutEffect>,
    },
    ApplyClipWorkbench {
        clip_id: String,
        effects: Vec<QiCutEffect>,
        animations: Vec<QiCutAnimationTrack>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visual: Option<QiCutClipVisual>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visual_fade_in_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visual_fade_out_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio_fade_in_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio_fade_out_us: Option<u64>,
    },
    ApplyClipWorkbenchBatch {
        targets: Vec<QiCutClipWorkbenchTarget>,
        effects: Vec<QiCutEffect>,
        animations: Vec<QiCutAnimationTrack>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visual_fade_in_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visual_fade_out_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio_fade_in_us: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        audio_fade_out_us: Option<u64>,
    },
    SetClipInputColorTransform {
        clip_id: String,
        lut_id: Option<String>,
    },
    SetClipOutputColorTransform {
        clip_id: String,
        lut_id: Option<String>,
    },
    SetClipColorAdjust {
        clip_id: String,
        color_adjust: QiCutColorAdjust,
    },
    SetClipColorWheels {
        clip_id: String,
        color_wheels: QiCutColorWheels,
    },
    SetClipsColorAdjust {
        clip_ids: Vec<String>,
        color_adjust: QiCutColorAdjust,
    },
    PatchClipsColorAdjustField {
        clip_ids: Vec<String>,
        field: QiCutColorAdjustField,
        value: f64,
    },
    SetClipsColorWheels {
        clip_ids: Vec<String>,
        color_wheels: QiCutColorWheels,
    },
    PatchClipsColorWheels {
        clip_ids: Vec<String>,
        patch: QiCutColorWheelsPatch,
    },
    AddClipsColorCurve {
        clip_ids: Vec<String>,
        curve_kind: QiCutColorCurveKind,
    },
    PatchClipsColorCurve {
        clip_ids: Vec<String>,
        /// Zero addresses the most recently appended effect of the matching curve family.
        curve_ordinal_from_end: u32,
        channel: QiCutColorCurveChannel,
        points: Vec<[f64; 2]>,
    },
    ApplyOpenFilmFilterBatch {
        clip_ids: Vec<String>,
        filter_effect: QiCutEffect,
    },
    CopyClipColorAdjust {
        source_clip_id: String,
        target_clip_ids: Vec<String>,
    },
    /// Paste selected OpenFilm-compatible attribute groups from a frozen copy snapshot.
    PasteClipAttributes {
        attributes: QiCutClipAttributeSnapshot,
        target_clip_ids: Vec<String>,
        groups: Vec<QiCutClipAttributeGroup>,
    },
    CopyClipColorGrade {
        source_clip_id: String,
        target_clip_ids: Vec<String>,
    },
    ResetClipColorGrade {
        clip_ids: Vec<String>,
    },
    SetClipKeyframes {
        clip_id: String,
        property: QiCutAnimatedProperty,
        keyframes: Vec<QiCutKeyframe>,
    },
    SetClipKeyframe {
        clip_id: String,
        property: QiCutAnimatedProperty,
        keyframe: QiCutKeyframe,
    },
    RemoveClipKeyframe {
        clip_id: String,
        property: QiCutAnimatedProperty,
        at_us: u64,
    },
    SetClipKeyframesBatch {
        clip_id: String,
        animations: Vec<QiCutAnimationTrack>,
    },
    SetTimelineKeyframesBatch {
        sequence_id: String,
        targets: Vec<QiCutTimelineClipKeyframesBatch>,
    },
    PatchTimelineKeyframes {
        sequence_id: String,
        edits: Vec<QiCutTimelineKeyframeMutation>,
    },
    ApplyClipMotionPreset {
        clip_id: String,
        preset_id: String,
        duration_us: Option<u64>,
    },
    ClearClipMotionPreset {
        clip_id: String,
        slot: qicut_project::QiCutClipMotionSlot,
    },
    MoveTimelineKeyframes {
        sequence_id: String,
        keyframes: Vec<QiCutTimelineKeyframeRef>,
        delta_us: i64,
    },
    CreateComposition {
        composition: QiCutComposition,
    },
    CreateCompositionClip {
        sequence_id: String,
        track_id: String,
        composition_id: String,
        clip_id: String,
        name: String,
        start_us: u64,
        duration_us: u64,
    },
    ImportCommunityPageClip {
        sequence_id: String,
        track_id: String,
        composition: QiCutComposition,
        clip_id: String,
        start_us: u64,
    },
    ImportOpenFilmTemplateClip {
        sequence_id: String,
        track_id: String,
        /// Create the specified overlay lane in this same atomic operation if it does not exist.
        #[serde(default)]
        create_overlay_track: bool,
        composition: QiCutComposition,
        #[serde(default)]
        fonts: Vec<qicut_project::QiCutProjectFont>,
        clip_id: String,
        start_us: u64,
    },
    CompoundTimelineClips {
        sequence_id: String,
        clip_ids: Vec<String>,
        composition_id: String,
        nested_sequence_id: String,
        compound_clip_id: String,
        name: String,
    },
    DissolveCompoundClip {
        sequence_id: String,
        clip_id: String,
    },
    DeleteComposition {
        composition_id: String,
    },
    AddLayer {
        composition_id: String,
        layer: QiCutLayer,
    },
    DeleteLayer {
        composition_id: String,
        layer_id: String,
    },
    MoveLayer {
        composition_id: String,
        layer_id: String,
        destination_index: usize,
    },
    SetLayerVisual {
        layer_id: String,
        visual: QiCutLayerVisual,
    },
    SetLayerCrop {
        layer_id: String,
        crop: QiCutCrop,
    },
    SetLayerMask {
        layer_id: String,
        mask: Option<QiCutMask>,
    },
    SetLayerMaskFade {
        layer_id: String,
        fade: Option<QiCutMaskFade>,
    },
    SetLayerMaskStroke {
        layer_id: String,
        stroke: Option<QiCutMaskStroke>,
    },
    SetLayerAnchor {
        layer_id: String,
        anchor: QiCutTransformAnchor,
    },
    SetLayerContent {
        layer_id: String,
        content: QiCutLayerContent,
    },
    SetLayerTextStyle {
        layer_id: String,
        content: QiCutLayerContent,
        visual: QiCutLayerVisual,
    },
    SetTextAnimation {
        layer_id: String,
        animation: Option<QiCutTextAnimation>,
    },
    SetKeyframes {
        composition_id: String,
        layer_id: String,
        property: QiCutAnimatedProperty,
        keyframes: Vec<QiCutKeyframe>,
    },
    SetCompositionKeyframesBatch {
        composition_id: String,
        targets: Vec<QiCutCompositionLayerKeyframesBatch>,
    },
    PatchCompositionKeyframes {
        composition_id: String,
        edits: Vec<QiCutCompositionKeyframeMutation>,
    },
    MoveCompositionKeyframes {
        composition_id: String,
        keyframes: Vec<QiCutCompositionKeyframeRef>,
        delta_us: i64,
    },
    SetLayerKeyframe {
        composition_id: String,
        layer_id: String,
        property: QiCutAnimatedProperty,
        keyframe: QiCutKeyframe,
    },
    RemoveLayerKeyframe {
        composition_id: String,
        layer_id: String,
        property: QiCutAnimatedProperty,
        at_us: u64,
    },
    ApplyLayerAnimationPreset {
        composition_id: String,
        layer_id: String,
        preset: QiCutLayerAnimationPreset,
        start_us: u64,
        end_us: u64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutImportedTrackState {
    pub track_id: String,
    pub enabled: bool,
    pub muted: bool,
    pub locked: bool,
    pub audio_role_override: Option<qicut_project::QiCutAudioRole>,
}

/// A collection of media clips to append to one track in an atomic multi-track edit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutTrackClipBatch {
    pub track_id: String,
    pub clips: Vec<QiCutClip>,
}

/// Project edits for one imported multi-track community template.
#[derive(Clone, Debug)]
pub struct QiCutCommunityTrackImport {
    pub sequence_id: String,
    pub anchor_track_id: String,
    pub position_us: u64,
    pub tracks: Vec<QiCutTrack>,
    pub compositions: Vec<QiCutComposition>,
}

enum QiCutMediaImportTarget {
    Register,
    AddClips {
        sequence_id: String,
        batches: Vec<QiCutTrackClipBatch>,
    },
    PasteTimeline {
        sequence_id: String,
        clipboard: QiCutTimelineClipboard,
        at_us: u64,
        target_track_id: Option<String>,
        mode: QiCutTimelinePasteMode,
        luts: Vec<QiCutBundledLutImport>,
        compositions: Vec<QiCutComposition>,
        sequences: Vec<QiCutSequence>,
        transitions: Vec<qicut_project::QiCutTimelineTransition>,
        fonts: Vec<QiCutBundledLutImport>,
    },
    CommunityTemplate(QiCutCommunityTrackImport),
}

/// A batch of timed captions and matching style rules to append to one caption track.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutTrackCaptionBatch {
    pub track_id: String,
    pub captions: Vec<QiCutCaptionCue>,
    pub styles: Vec<String>,
    #[serde(default)]
    pub document_header: Option<String>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

/// Caption cue IDs removed from one captions track as part of a mixed timeline selection.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct QiCutTrackCaptionDeleteBatch {
    pub track_id: String,
    pub caption_ids: Vec<String>,
}

/// One supported paired transition to apply after imported clips have been appended.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct QiCutTrackTransitionBatch {
    pub transition_id: String,
    pub kind: QiCutTimelineTransitionKind,
    pub first_clip_id: String,
    pub second_clip_id: String,
    pub duration_us: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutMutationResult {
    pub operation_id: String,
    pub revision_before: u64,
    pub revision_after: u64,
    pub changed_ids: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutHistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_depth: usize,
    pub redo_depth: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutProjectMigrationReport {
    pub project_id: String,
    pub source_schema_version: u32,
    pub target_schema_version: u32,
    pub changes: Vec<String>,
    pub backup_files: Vec<String>,
    pub migrated_history_snapshots: usize,
}

#[derive(Debug, Error)]
pub enum QiCutCoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("project JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("manifest filename must be {QICUT_MANIFEST_NAME}")]
    InvalidManifestName,
    #[error("project validation failed: {diagnostics:?}")]
    InvalidProject { diagnostics: Vec<QiCutDiagnostic> },
    #[error("project package error: {0}")]
    ProjectPackage(#[from] qicut_project_package::QiCutProjectPackageError),
    #[error("project revision conflict: expected {expected}, actual {actual}")]
    RevisionConflict { expected: u64, actual: u64 },
    #[error("operation_id was already used with a different command")]
    OperationIdReused,
    #[error("invalid operation: {0}")]
    InvalidOperation(String),
    #[error("asset path must be a safe project-relative file path: {0}")]
    UnsafeAssetPath(String),
    #[error("asset file is missing or resolves outside the project directory: {0}")]
    InvalidAssetPath(String),
    #[error("render output must be a file directly inside the project exports directory: {0}")]
    UnsafeOutputPath(String),
    #[error("render output path resolves outside the project exports directory: {0}")]
    InvalidOutputPath(String),
    #[error("thumbnail cache file name is unsafe: {0}")]
    UnsafeCachePath(String),
    #[error("thumbnail cache path is not a regular file inside the project cache: {0}")]
    InvalidCachePath(String),
    #[error("object not found: {0}")]
    NotFound(String),
    #[error("project state lock is poisoned")]
    Poisoned,
    #[error("durable project history is invalid: {0}")]
    HistoryStateInvalid(String),
    #[error("an interrupted project transaction conflicts with the current manifest")]
    TransactionRecoveryConflict,
    #[error(
        "project manifest changed outside the QiCut lock; refresh the snapshot before retrying"
    )]
    ExternalProjectChange,
}

impl QiCutCoreError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "IO_ERROR",
            Self::Json(_) => "PROJECT_PARSE_ERROR",
            Self::InvalidManifestName => "INVALID_MANIFEST_NAME",
            Self::InvalidProject { .. } => "INVALID_PROJECT",
            Self::ProjectPackage(_) => "PROJECT_PACKAGE_ERROR",
            Self::RevisionConflict { .. } => "REVISION_CONFLICT",
            Self::OperationIdReused => "OPERATION_ID_REUSED",
            Self::InvalidOperation(_) => "INVALID_OPERATION",
            Self::UnsafeAssetPath(_) | Self::InvalidAssetPath(_) => "ASSET_PATH_ERROR",
            Self::UnsafeOutputPath(_) | Self::InvalidOutputPath(_) => "OUTPUT_PATH_ERROR",
            Self::UnsafeCachePath(_) | Self::InvalidCachePath(_) => "CACHE_PATH_ERROR",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Poisoned => "INTERNAL",
            Self::HistoryStateInvalid(_) => "HISTORY_STATE_ERROR",
            Self::TransactionRecoveryConflict => "TRANSACTION_RECOVERY_CONFLICT",
            Self::ExternalProjectChange => "EXTERNAL_PROJECT_CHANGE",
        }
    }
}

#[derive(Clone)]
pub struct QiCutProjectStore {
    manifest_path: Arc<PathBuf>,
    state: Arc<Mutex<QiCutStoreState>>,
}

struct QiCutStoreState {
    project: QiCutProject,
    receipts: HashMap<String, QiCutCachedReceipt>,
    receipt_order: VecDeque<String>,
    undo_stack: Vec<QiCutProject>,
    redo_stack: Vec<QiCutProject>,
    needs_recovery: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutCachedReceipt {
    fingerprint: String,
    result: QiCutMutationResult,
}

fn qicut_cached_project_snapshot_receipt(
    state: &QiCutStoreState,
    operation_id: &str,
    snapshot: &QiCutProject,
) -> Result<Option<QiCutMutationResult>, QiCutCoreError> {
    let Some(receipt) = state.receipts.get(operation_id) else {
        return Ok(None);
    };
    let command = QiCutEditCommand::ReplaceProjectSnapshot {
        snapshot: Box::new(snapshot.clone()),
    };
    if receipt.fingerprint != serde_json::to_string(&command)? {
        return Err(QiCutCoreError::OperationIdReused);
    }
    Ok(Some(receipt.result.clone()))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutPersistentHistory {
    schema_version: u32,
    project_id: String,
    project_revision: u64,
    undo_stack: Vec<QiCutProject>,
    redo_stack: Vec<QiCutProject>,
    receipts: HashMap<String, QiCutCachedReceipt>,
    receipt_order: VecDeque<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutTransactionJournal {
    schema_version: u32,
    base_project: QiCutProject,
    candidate_project: QiCutProject,
    history: QiCutPersistentHistory,
}

impl QiCutProjectStore {
    pub fn open(manifest_path: impl AsRef<Path>) -> Result<Self, QiCutCoreError> {
        let path = manifest_path.as_ref();
        require_qicut_manifest_name(path)?;
        let manifest_path = fs::canonicalize(path)?;
        let project_root = manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_lock = qicut_acquire_project_lock(project_root)?;
        Self::open_with_lock(manifest_path, project_lock)
    }

    fn open_with_lock(
        manifest_path: PathBuf,
        _project_lock: fs::File,
    ) -> Result<Self, QiCutCoreError> {
        let project = qicut_load_current_project(&manifest_path)?;
        let history = qicut_load_history(&manifest_path, &project)?;

        Ok(Self {
            manifest_path: Arc::new(manifest_path),
            state: Arc::new(Mutex::new(QiCutStoreState {
                project,
                receipts: history.receipts,
                receipt_order: history.receipt_order,
                undo_stack: history.undo_stack,
                redo_stack: history.redo_stack,
                needs_recovery: false,
            })),
        })
    }

    pub fn create(
        manifest_path: impl AsRef<Path>,
        project: QiCutProject,
    ) -> Result<Self, QiCutCoreError> {
        let requested_path = manifest_path.as_ref();
        require_qicut_manifest_name(requested_path)?;
        let requested_parent = requested_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(requested_parent)?;
        let project_root = fs::canonicalize(requested_parent)?;
        let path = project_root.join(QICUT_MANIFEST_NAME);
        let project_lock = qicut_acquire_project_lock(&project_root)?;
        if path.exists() {
            return Err(QiCutCoreError::InvalidOperation(
                "project manifest already exists".to_owned(),
            ));
        }
        validate_project(&project)?;
        atomic_write_project(&path, &project)?;
        Self::open_with_lock(path, project_lock)
    }

    pub fn snapshot(&self) -> Result<QiCutProject, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        Ok(state.project.clone())
    }

    pub fn history_state(&self) -> Result<QiCutHistoryState, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        Ok(QiCutHistoryState {
            can_undo: !state.undo_stack.is_empty(),
            can_redo: !state.redo_stack.is_empty(),
            undo_depth: state.undo_stack.len(),
            redo_depth: state.redo_stack.len(),
        })
    }

    /// Save a whole-project version, including managed and explicitly linked media bytes.
    /// This does not change the project revision; the expected revision pins the captured state.
    pub fn save_project_version(
        &self,
        name: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        if let Some(existing) = qicut_project_versions::qicut_find_project_version_operation(
            self.project_root()?,
            &state.project.project_id,
            name,
            expected_revision,
            operation_id,
        )? {
            return Ok(existing);
        }
        if state.project.revision != expected_revision {
            return Err(QiCutCoreError::RevisionConflict {
                expected: expected_revision,
                actual: state.project.revision,
            });
        }
        let mut asset_sources = BTreeMap::new();
        for asset in &state.project.assets {
            let source = if let Some(linked_source) = &asset.linked_source_path {
                qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
                    .and_then(|locations| locations.resolve_authorized_file(linked_source))
                    .map_err(|_| QiCutCoreError::InvalidAssetPath(asset.relative_path.clone()))?
            } else {
                qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?
            };
            asset_sources.insert(asset.id.clone(), source);
        }
        qicut_project_versions::qicut_save_project_version(
            self.project_root()?,
            &state.project,
            &asset_sources,
            name,
            operation_id,
        )
    }

    /// List saved whole-project versions. Deleted versions are hidden unless requested.
    pub fn list_project_versions(
        &self,
        include_deleted: bool,
    ) -> Result<Vec<QiCutProjectVersionInfo>, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        qicut_project_versions::qicut_list_project_versions(
            self.project_root()?,
            &state.project.project_id,
            include_deleted,
        )
    }

    /// List named version branches and identify the branch used by subsequent version saves.
    pub fn list_project_version_branches(
        &self,
    ) -> Result<QiCutProjectVersionBranchCatalog, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        qicut_project_versions::qicut_list_project_version_branches(
            self.project_root()?,
            &state.project.project_id,
        )
    }

    /// Create a named branch from an active verified version without changing the current edit.
    pub fn create_project_version_branch(
        &self,
        name: &str,
        base_version_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<QiCutProjectVersionBranchInfo, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        if let Some(existing) = qicut_project_versions::qicut_find_project_version_branch_operation(
            self.project_root()?,
            &state.project.project_id,
            name,
            base_version_id,
            operation_id,
        )? {
            return Ok(existing);
        }
        if state.project.revision != expected_revision {
            return Err(QiCutCoreError::RevisionConflict {
                expected: expected_revision,
                actual: state.project.revision,
            });
        }
        qicut_project_versions::qicut_create_project_version_branch(
            self.project_root()?,
            &state.project.project_id,
            name,
            base_version_id,
            operation_id,
        )
    }

    /// Switch the active version branch and restore its head through one undoable transaction.
    pub fn switch_project_version_branch(
        &self,
        branch_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<QiCutProjectVersionBranchSwitchResult, QiCutCoreError> {
        let (branch, project_id, snapshot, replayed_mutation, current_revision) = {
            let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
            let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
            self.refresh_state_from_disk(&mut state)?;
            let (branch, active_branch_id) = qicut_project_versions::qicut_project_version_branch(
                self.project_root()?,
                &state.project.project_id,
                branch_id,
            )?;
            if active_branch_id == branch_id {
                return Ok(QiCutProjectVersionBranchSwitchResult {
                    active_branch_id,
                    branch_name: branch.name,
                    restored_version_id: branch.head_version_id,
                    mutation: None,
                });
            }
            let Some(head_version_id) = branch.head_version_id.as_deref() else {
                if state.project.revision != expected_revision {
                    return Err(QiCutCoreError::RevisionConflict {
                        expected: expected_revision,
                        actual: state.project.revision,
                    });
                }
                qicut_project_versions::qicut_set_active_project_version_branch(
                    self.project_root()?,
                    &state.project.project_id,
                    branch_id,
                    None,
                )?;
                return Ok(QiCutProjectVersionBranchSwitchResult {
                    active_branch_id: branch_id.to_owned(),
                    branch_name: branch.name,
                    restored_version_id: None,
                    mutation: None,
                });
            };
            let snapshot = qicut_project_versions::qicut_read_project_version(
                self.project_root()?,
                &state.project.project_id,
                head_version_id,
            )?;
            validate_project(&snapshot)?;
            let replayed_mutation =
                qicut_cached_project_snapshot_receipt(&state, operation_id, &snapshot)?;
            (
                branch,
                state.project.project_id.clone(),
                snapshot,
                replayed_mutation,
                state.project.revision,
            )
        };
        let Some(head_version_id) = branch.head_version_id.as_deref() else {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "a version branch lost its head during checkout".to_owned(),
            ));
        };
        if let Some(mutation) = replayed_mutation {
            if current_revision == mutation.revision_after {
                let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
                let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
                self.refresh_state_from_disk(&mut state)?;
                if state.project.revision == mutation.revision_after {
                    qicut_project_versions::qicut_set_active_project_version_branch(
                        self.project_root()?,
                        &project_id,
                        branch_id,
                        Some(head_version_id),
                    )?;
                }
            }
            return Ok(QiCutProjectVersionBranchSwitchResult {
                active_branch_id: branch_id.to_owned(),
                branch_name: branch.name,
                restored_version_id: Some(head_version_id.to_owned()),
                mutation: Some(mutation),
            });
        }
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::ReplaceProjectSnapshot {
                snapshot: Box::new(snapshot),
            },
        )?;
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        qicut_project_versions::qicut_set_active_project_version_branch(
            self.project_root()?,
            &project_id,
            branch_id,
            Some(head_version_id),
        )?;
        Ok(QiCutProjectVersionBranchSwitchResult {
            active_branch_id: branch_id.to_owned(),
            branch_name: branch.name,
            restored_version_id: Some(head_version_id.to_owned()),
            mutation: Some(mutation),
        })
    }

    /// Compare two saved project versions by manifest and registered media, LUT, and font files.
    /// Both snapshots and all referenced files are verified before a bounded diff page is returned.
    pub fn compare_project_versions(
        &self,
        from_version_id: &str,
        to_version_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<QiCutProjectVersionDiffPage, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        let project_id = state.project.project_id.clone();
        drop(state);
        qicut_project_versions::qicut_compare_project_versions(
            self.project_root()?,
            &project_id,
            from_version_id,
            to_version_id,
            offset,
            limit,
        )
    }

    /// Preview permanent cleanup of recoverable deleted versions and orphaned version files.
    /// The returned plan ID is a compare-and-swap token for the subsequent explicit purge.
    pub fn preview_project_version_gc(
        &self,
        version_ids: Option<&[String]>,
        offset: usize,
        limit: usize,
    ) -> Result<QiCutProjectVersionGcPreview, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        let project_id = state.project.project_id.clone();
        drop(state);
        qicut_project_versions::qicut_preview_project_version_gc(
            self.project_root()?,
            &project_id,
            version_ids,
            offset,
            limit,
        )
    }

    /// Permanently remove only the exact, stale-checked version-GC preview after explicit consent.
    pub fn garbage_collect_project_versions(
        &self,
        plan_id: &str,
        version_ids: &[String],
        confirm_permanent_deletion: bool,
    ) -> Result<QiCutProjectVersionGcReport, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        let project_id = state.project.project_id.clone();
        drop(state);
        qicut_project_versions::qicut_gc_project_versions(
            self.project_root()?,
            &project_id,
            plan_id,
            version_ids,
            confirm_permanent_deletion,
        )
    }

    /// Restore one saved version through the normal revision-checked undo transaction.
    pub fn restore_project_version(
        &self,
        version_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<QiCutMutationResult, QiCutCoreError> {
        let (snapshot, branch_id, replayed_mutation, current_revision) = {
            let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
            let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
            self.refresh_state_from_disk(&mut state)?;
            let snapshot = qicut_project_versions::qicut_read_project_version(
                self.project_root()?,
                &state.project.project_id,
                version_id,
            )?;
            validate_project(&snapshot)?;
            let branch_id = qicut_project_versions::qicut_list_project_versions(
                self.project_root()?,
                &state.project.project_id,
                false,
            )?
            .into_iter()
            .find(|version| version.version_id == version_id)
            .map(|version| version.branch_id)
            .ok_or_else(|| QiCutCoreError::NotFound(version_id.to_owned()))?;
            let replayed_mutation =
                qicut_cached_project_snapshot_receipt(&state, operation_id, &snapshot)?;
            (
                snapshot,
                branch_id,
                replayed_mutation,
                state.project.revision,
            )
        };
        if let Some(mutation) = replayed_mutation {
            if current_revision == mutation.revision_after {
                let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
                let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
                self.refresh_state_from_disk(&mut state)?;
                if state.project.revision == mutation.revision_after {
                    qicut_project_versions::qicut_set_active_project_version_branch(
                        self.project_root()?,
                        &state.project.project_id,
                        &branch_id,
                        Some(version_id),
                    )?;
                }
            }
            return Ok(mutation);
        }
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::ReplaceProjectSnapshot {
                snapshot: Box::new(snapshot),
            },
        )?;
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        qicut_project_versions::qicut_set_active_project_version_branch(
            self.project_root()?,
            &state.project.project_id,
            &branch_id,
            Some(version_id),
        )?;
        Ok(mutation)
    }

    /// Soft-delete a saved version while retaining its manifest and media for recovery.
    pub fn delete_project_version(
        &self,
        version_id: &str,
    ) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
        self.set_project_version_deleted(version_id, true)
    }

    /// Recover a soft-deleted version without changing the current project revision.
    pub fn recover_project_version(
        &self,
        version_id: &str,
    ) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
        self.set_project_version_deleted(version_id, false)
    }

    fn set_project_version_deleted(
        &self,
        version_id: &str,
        deleted: bool,
    ) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;
        qicut_project_versions::qicut_set_project_version_deleted(
            self.project_root()?,
            &state.project.project_id,
            version_id,
            deleted,
        )
    }

    fn project_root(&self) -> Result<&Path, QiCutCoreError> {
        self.manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)
    }

    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }

    pub fn migration_report(&self) -> Result<Option<QiCutProjectMigrationReport>, QiCutCoreError> {
        let project_id = self
            .state
            .lock()
            .map_err(|_| QiCutCoreError::Poisoned)?
            .project
            .project_id
            .clone();
        let path = self.project_root()?.join(QICUT_MIGRATION_REPORT_FILE_NAME);
        if !qicut_state_file_exists(&path)? {
            return Ok(None);
        }
        let report: QiCutProjectMigrationReport = serde_json::from_slice(&fs::read(path)?)?;
        Ok((report.project_id == project_id).then_some(report))
    }

    /// Export the current project and all registered media/LUTs as one verified portable package.
    pub fn export_project_package(
        &self,
        package_path: impl AsRef<Path>,
    ) -> Result<QiCutProjectPackageExport, QiCutCoreError> {
        let mut project = self.snapshot()?;
        validate_project(&project)?;
        let mut file_sources =
            Vec::with_capacity(project.assets.len() + project.luts.len() + project.fonts.len());
        for asset in &mut project.assets {
            let source_path = self.resolve_asset_path(&asset.relative_path)?;
            if !asset.relative_path.starts_with("media/") {
                return Err(QiCutCoreError::InvalidAssetPath(
                    asset.relative_path.clone(),
                ));
            }
            asset.linked_source_path = None;
            file_sources.push((asset.relative_path.clone(), source_path));
        }
        for lut in &project.luts {
            if !lut.relative_path.starts_with("media/") {
                return Err(QiCutCoreError::InvalidAssetPath(lut.relative_path.clone()));
            }
            file_sources.push((
                lut.relative_path.clone(),
                qicut_resolve_asset_path(&self.manifest_path, &lut.relative_path)?,
            ));
        }
        for font in &project.fonts {
            if !font.relative_path.starts_with("media/fonts/") {
                return Err(QiCutCoreError::InvalidAssetPath(font.relative_path.clone()));
            }
            file_sources.push((
                font.relative_path.clone(),
                qicut_resolve_asset_path(&self.manifest_path, &font.relative_path)?,
            ));
        }
        qicut_project_package::qicut_write_project_package(
            package_path.as_ref(),
            &project,
            &file_sources,
        )
        .map_err(Into::into)
    }

    /// Verify and import a portable project package into a new project directory.
    pub fn import_project_package(
        package_path: impl AsRef<Path>,
        destination_directory: impl AsRef<Path>,
    ) -> Result<QiCutProjectPackageImport, QiCutCoreError> {
        let qicut_project_package::QiCutProjectPackageExtract {
            staging,
            mut project,
            mut report,
        } = qicut_project_package::qicut_extract_project_package(
            package_path.as_ref(),
            destination_directory.as_ref(),
        )?;
        project.project_id = qicut_project_package::qicut_fresh_import_project_id()?;
        for asset in &mut project.assets {
            asset.linked_source_path = None;
        }
        validate_project(&project)?;

        let staged_manifest = staging.path().join(QICUT_MANIFEST_NAME);
        fs::remove_file(&staged_manifest)?;
        {
            let _store = Self::create(&staged_manifest, project.clone())?;
        }
        let destination = report.destination_directory.clone();
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(QiCutCoreError::InvalidOperation(
                    "project package destination already exists".to_owned(),
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(QiCutCoreError::Io(error)),
        }
        let staging_path = staging.keep();
        if let Err(error) = fs::rename(&staging_path, &destination) {
            if staging_path.starts_with(
                destination
                    .parent()
                    .ok_or(QiCutCoreError::InvalidManifestName)?,
            ) {
                let _ = fs::remove_dir_all(&staging_path);
            }
            return Err(QiCutCoreError::Io(error));
        }
        report.manifest_path = destination.join(QICUT_MANIFEST_NAME);
        report.project_id = project.project_id;
        Ok(report)
    }

    /// Resolve a single safe child directory under `projects/` for MCP package imports.
    pub fn resolve_project_package_import_directory(
        &self,
        directory_name: &str,
    ) -> Result<PathBuf, QiCutCoreError> {
        let valid = !directory_name.is_empty()
            && directory_name.len() <= 96
            && directory_name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte));
        if !valid {
            return Err(QiCutCoreError::UnsafeOutputPath(directory_name.to_owned()));
        }
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let projects_directory = project_root.join("projects");
        fs::create_dir_all(&projects_directory)?;
        let projects_directory = fs::canonicalize(projects_directory)?;
        if !projects_directory.starts_with(project_root) || !projects_directory.is_dir() {
            return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
        }
        let destination = projects_directory.join(directory_name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(QiCutCoreError::Io(error)),
        }
        Ok(destination)
    }

    fn refresh_state_from_disk(&self, state: &mut QiCutStoreState) -> Result<(), QiCutCoreError> {
        let project = qicut_load_current_project(&self.manifest_path)?;
        if state.needs_recovery || state.project != project {
            let history = qicut_load_history(&self.manifest_path, &project)?;
            state.project = project;
            state.receipts = history.receipts;
            state.receipt_order = history.receipt_order;
            state.undo_stack = history.undo_stack;
            state.redo_stack = history.redo_stack;
            state.needs_recovery = false;
        }
        Ok(())
    }

    pub fn resolve_asset_path(&self, relative_path: &str) -> Result<PathBuf, QiCutCoreError> {
        let source = self
            .state
            .lock()
            .map_err(|_| QiCutCoreError::Poisoned)?
            .project
            .assets
            .iter()
            .find(|asset| asset.relative_path == relative_path)
            .and_then(|asset| asset.linked_source_path.clone());
        if let Some(source) = source {
            return qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
                .and_then(|locations| locations.resolve_authorized_file(source))
                .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.to_owned()));
        }
        qicut_resolve_asset_path(&self.manifest_path, relative_path)
    }

    pub fn import_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        kind: QiCutAssetKind,
        duration_us: Option<u64>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        self.import_media_file_inner(
            source_path,
            QiCutMediaImportRequest {
                asset_id: asset_id.to_owned(),
                kind,
                duration_us,
                expected_revision,
                operation_id: operation_id.to_owned(),
                provenance: None,
                media_dimensions: None,
                media_probe: None,
            },
            None,
        )
    }

    pub fn import_media_file_with_provenance(
        &self,
        source_path: impl AsRef<Path>,
        request: QiCutMediaImportRequest,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        self.import_media_file_inner(source_path, request, None)
    }

    /// Import a generated still image and insert or overwrite a freeze frame in one undoable transaction.
    pub fn import_media_file_with_freeze_frame(
        &self,
        source_path: impl AsRef<Path>,
        request: QiCutMediaImportRequest,
        freeze: QiCutFreezeFrameRequest,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        self.import_media_file_inner(source_path, request, Some(freeze))
    }

    /// Import up to 32 already-probed local files with one project revision and undo step.
    /// Files copied before a failed transaction are removed before returning the error.
    pub fn import_media_files(
        &self,
        entries: Vec<QiCutMediaImportBatchEntry>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        self.import_media_files_inner(
            entries,
            QiCutMediaImportTarget::Register,
            expected_revision,
            operation_id,
        )
    }

    /// Import up to 32 files and append their clips in the same undoable project transaction.
    pub fn import_media_files_with_clips(
        &self,
        entries: Vec<QiCutMediaImportBatchEntry>,
        sequence_id: String,
        batches: Vec<QiCutTrackClipBatch>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        self.import_media_files_inner(
            entries,
            QiCutMediaImportTarget::AddClips {
                sequence_id,
                batches,
            },
            expected_revision,
            operation_id,
        )
    }

    /// Import bundled files and paste their remapped timeline snapshot in one undoable edit.
    pub fn import_media_files_with_timeline(
        &self,
        entries: Vec<QiCutMediaImportBatchEntry>,
        timeline: QiCutMediaTimelineImport,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        self.import_media_files_inner(
            entries,
            QiCutMediaImportTarget::PasteTimeline {
                sequence_id: timeline.sequence_id,
                clipboard: timeline.clipboard,
                at_us: timeline.at_us,
                target_track_id: timeline.target_track_id,
                mode: timeline.mode,
                luts: timeline.luts,
                compositions: timeline.compositions,
                sequences: timeline.sequences,
                transitions: timeline.transitions,
                fonts: timeline.fonts,
            },
            expected_revision,
            operation_id,
        )
    }

    /// Import managed template images and all page, track, and composition edits in one undo step.
    pub fn import_media_files_with_community_tracks(
        &self,
        entries: Vec<QiCutMediaImportBatchEntry>,
        import: QiCutCommunityTrackImport,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        self.import_media_files_inner(
            entries,
            QiCutMediaImportTarget::CommunityTemplate(import),
            expected_revision,
            operation_id,
        )
    }

    fn import_media_files_inner(
        &self,
        entries: Vec<QiCutMediaImportBatchEntry>,
        target: QiCutMediaImportTarget,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        if (entries.is_empty()
            && !matches!(
                target,
                QiCutMediaImportTarget::CommunityTemplate(_)
                    | QiCutMediaImportTarget::PasteTimeline { .. }
            ))
            || entries.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "media import batch must contain 1-{QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT} files"
            )));
        }

        let mut created_files = Vec::with_capacity(entries.len());
        let import_result = (|| {
            let mut incoming_ids = HashSet::with_capacity(entries.len());
            let mut prepared_entries = Vec::with_capacity(entries.len());
            let mut assets = Vec::with_capacity(entries.len());
            for entry in entries {
                qicut_validate_asset_id(&entry.asset_id)?;
                if !incoming_ids.insert(entry.asset_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media import batch repeats asset ID '{}'",
                        entry.asset_id
                    )));
                }
                if entry
                    .media_dimensions
                    .is_some_and(|dimensions| !dimensions.is_valid())
                {
                    return Err(QiCutCoreError::InvalidOperation(
                        "media dimensions must both be nonzero".to_owned(),
                    ));
                }
                let source = qicut_canonicalize_local_media_source(Path::new(&entry.source_path))?;
                let extension = source
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .filter(|extension| {
                        !extension.is_empty()
                            && extension.len() <= 12
                            && extension
                                .bytes()
                                .all(|character| character.is_ascii_alphanumeric())
                    })
                    .map(str::to_ascii_lowercase);
                let filename = extension.map_or_else(
                    || entry.asset_id.clone(),
                    |extension| format!("{}.{extension}", entry.asset_id),
                );
                let relative_path = format!("media/{filename}");
                prepared_entries.push((entry, source, filename, relative_path));
            }

            let project_root = self
                .manifest_path
                .parent()
                .ok_or(QiCutCoreError::InvalidManifestName)?;
            let media_directory_path = project_root.join("media");
            fs::create_dir_all(&media_directory_path)?;
            let media_directory = fs::canonicalize(media_directory_path)?;
            if !media_directory.starts_with(project_root) || !media_directory.is_dir() {
                return Err(QiCutCoreError::InvalidAssetPath("media".to_owned()));
            }

            for (entry, source, filename, relative_path) in prepared_entries {
                let destination = media_directory.join(&filename);
                if destination.exists() {
                    let canonical_destination = fs::canonicalize(&destination)?;
                    if !canonical_destination.starts_with(&media_directory)
                        || !canonical_destination.is_file()
                        || !qicut_files_equal(&source, &canonical_destination)?
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "managed media path already contains different content: {relative_path}"
                        )));
                    }
                } else {
                    let mut temporary = NamedTempFile::new_in(&media_directory)?;
                    let mut source_file = fs::File::open(&source)?;
                    std::io::copy(&mut source_file, temporary.as_file_mut())?;
                    temporary.as_file().sync_all()?;
                    temporary
                        .persist_noclobber(&destination)
                        .map_err(|error| QiCutCoreError::Io(error.error))?;
                    created_files.push(destination);
                }
                assets.push(QiCutAsset {
                    id: entry.asset_id,
                    relative_path,
                    kind: entry.kind,
                    duration_us: entry.duration_us,
                    folder_id: entry.folder_id,
                    metadata: Default::default(),
                    linked_source_path: None,
                    provenance: entry.provenance,
                    media_dimensions: entry.media_dimensions,
                    media_probe: entry.media_probe,
                });
            }

            let command = match target {
                QiCutMediaImportTarget::Register => QiCutEditCommand::RegisterAssets {
                    assets: assets.clone(),
                },
                QiCutMediaImportTarget::AddClips {
                    sequence_id,
                    batches,
                } => QiCutEditCommand::ImportAssetsAndAddClips {
                    assets: assets.clone(),
                    sequence_id,
                    batches,
                },
                QiCutMediaImportTarget::PasteTimeline {
                    sequence_id,
                    clipboard,
                    at_us,
                    target_track_id,
                    mode,
                    luts,
                    compositions,
                    sequences,
                    transitions,
                    fonts,
                } => {
                    let mut prepared_luts = Vec::with_capacity(luts.len());
                    if luts.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT {
                        return Err(QiCutCoreError::InvalidOperation(
                            "Too many bundled LUTs".to_owned(),
                        ));
                    }
                    let lut_directory = media_directory.join("luts");
                    fs::create_dir_all(&lut_directory)?;
                    let lut_directory = fs::canonicalize(lut_directory)?;
                    if !lut_directory.starts_with(&media_directory) {
                        return Err(QiCutCoreError::InvalidAssetPath("media/luts".to_owned()));
                    }
                    let mut ids = HashSet::new();
                    for lut in luts {
                        qicut_validate_asset_id(&lut.lut_id)?;
                        if !ids.insert(lut.lut_id.clone()) {
                            return Err(QiCutCoreError::InvalidOperation(
                                "Duplicate bundled LUT ID".to_owned(),
                            ));
                        }
                        let source = qicut_canonicalize_local_media_source(&lut.source_path)?;
                        if fs::metadata(&source)?.len() > 128 * 1024 * 1024 {
                            return Err(QiCutCoreError::InvalidOperation(
                                "Bundled LUT exceeds 128 MiB".to_owned(),
                            ));
                        }
                        let text = fs::read_to_string(&source)?;
                        let metadata = qicut_parse_cube_lut(&text)
                            .map_err(QiCutCoreError::InvalidOperation)?;
                        let destination = lut_directory.join(format!("{}.cube", lut.lut_id));
                        let relative_path = format!("media/luts/{}.cube", lut.lut_id);
                        if destination.exists() {
                            if !qicut_files_equal(&source, &destination)? {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "Managed LUT already exists: {relative_path}"
                                )));
                            }
                        } else {
                            let mut temporary = NamedTempFile::new_in(&lut_directory)?;
                            temporary.write_all(text.as_bytes())?;
                            temporary.as_file().sync_all()?;
                            temporary
                                .persist_noclobber(&destination)
                                .map_err(|error| QiCutCoreError::Io(error.error))?;
                            created_files.push(destination);
                        }
                        prepared_luts.push(QiCutLut {
                            id: lut.lut_id,
                            title: metadata.title,
                            source_format: Some(QiCutLutSourceFormat::Cube),
                            interpolation: QiCutLutInterpolation::Tetrahedral,
                            relative_path,
                            size: metadata.size,
                        });
                    }
                    let mut prepared_fonts = Vec::with_capacity(fonts.len());
                    if fonts.len() > 64 {
                        return Err(QiCutCoreError::InvalidOperation(
                            "Too many bundled fonts".to_owned(),
                        ));
                    }
                    let font_directory = media_directory.join("fonts");
                    fs::create_dir_all(&font_directory)?;
                    let font_directory = fs::canonicalize(font_directory)?;
                    if !font_directory.starts_with(&media_directory) {
                        return Err(QiCutCoreError::InvalidAssetPath("media/fonts".to_owned()));
                    }
                    for font in fonts {
                        qicut_validate_asset_id(&font.lut_id)?;
                        let source = qicut_canonicalize_local_media_source(&font.source_path)?;
                        let extension = source
                            .extension()
                            .and_then(|value| value.to_str())
                            .map(str::to_ascii_lowercase)
                            .filter(|value| matches!(value.as_str(), "ttf" | "otf"))
                            .ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "Bundled font must be TTF or OTF".to_owned(),
                                )
                            })?;
                        let metadata = fs::metadata(&source)?;
                        if metadata.len() == 0 || metadata.len() > 32 * 1024 * 1024 {
                            return Err(QiCutCoreError::InvalidOperation(
                                "Invalid bundled font size".to_owned(),
                            ));
                        }
                        let mut database = fontdb::Database::new();
                        database.load_font_file(&source).map_err(|error| {
                            QiCutCoreError::InvalidOperation(format!(
                                "Invalid bundled font: {error}"
                            ))
                        })?;
                        let faces = database.faces().collect::<Vec<_>>();
                        if faces.len() != 1 {
                            return Err(QiCutCoreError::InvalidOperation(
                                "Bundled font must contain one face".to_owned(),
                            ));
                        }
                        let face = faces[0];
                        let family = face
                            .families
                            .first()
                            .map(|(family, _)| family.trim().to_owned())
                            .filter(|family| !family.is_empty())
                            .ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "Bundled font has no family".to_owned(),
                                )
                            })?;
                        let style = match face.style {
                            fontdb::Style::Normal => QiCutFontStyle::Normal,
                            fontdb::Style::Italic => QiCutFontStyle::Italic,
                            fontdb::Style::Oblique => QiCutFontStyle::Oblique,
                        };
                        let relative_path = format!("media/fonts/{}.{extension}", font.lut_id);
                        let destination =
                            font_directory.join(format!("{}.{extension}", font.lut_id));
                        if destination.exists() {
                            if !qicut_files_equal(&source, &destination)? {
                                return Err(QiCutCoreError::InvalidOperation(
                                    "Bundled font destination already exists".to_owned(),
                                ));
                            }
                        } else {
                            let mut temporary = NamedTempFile::new_in(&font_directory)?;
                            std::io::copy(&mut fs::File::open(source)?, temporary.as_file_mut())?;
                            temporary.as_file().sync_all()?;
                            temporary
                                .persist_noclobber(&destination)
                                .map_err(|error| QiCutCoreError::Io(error.error))?;
                            created_files.push(destination);
                        }
                        prepared_fonts.push(QiCutProjectFont {
                            id: font.lut_id,
                            relative_path,
                            family,
                            weight: face.weight.0.clamp(1, 1000),
                            style,
                            openfilm_sources: Vec::new(),
                        });
                    }
                    QiCutEditCommand::ImportAssetsAndPasteTimeline {
                        assets: assets.clone(),
                        luts: prepared_luts,
                        compositions,
                        sequences,
                        transitions,
                        fonts: prepared_fonts,
                        sequence_id,
                        clipboard,
                        at_us,
                        target_track_id,
                        mode,
                    }
                }
                QiCutMediaImportTarget::CommunityTemplate(import) => {
                    QiCutEditCommand::ImportAssetsAndCommunityTracks {
                        assets: assets.clone(),
                        sequence_id: import.sequence_id,
                        anchor_track_id: import.anchor_track_id,
                        position_us: import.position_us,
                        tracks: import.tracks,
                        compositions: import.compositions,
                    }
                }
            };
            let mutation = self.apply(operation_id, expected_revision, command)?;
            Ok((assets, mutation))
        })();

        if import_result.is_err() {
            for created_file in created_files {
                let _ = fs::remove_file(created_file);
            }
        }
        import_result
    }

    fn import_media_file_inner(
        &self,
        source_path: impl AsRef<Path>,
        request: QiCutMediaImportRequest,
        freeze: Option<QiCutFreezeFrameRequest>,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if request
            .media_dimensions
            .is_some_and(|dimensions| !dimensions.is_valid())
        {
            return Err(QiCutCoreError::InvalidOperation(
                "media dimensions must both be nonzero".to_owned(),
            ));
        }
        if request.operation_id.is_empty() || request.operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_asset_id(&request.asset_id)?;
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                !extension.is_empty()
                    && extension.len() <= 12
                    && extension
                        .bytes()
                        .all(|character| character.is_ascii_alphanumeric())
            })
            .map(str::to_ascii_lowercase);
        let filename = extension.map_or_else(
            || request.asset_id.clone(),
            |extension| format!("{}.{extension}", request.asset_id),
        );
        let relative_path = format!("media/{filename}");
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let requested_directory = project_root.join("media");
        fs::create_dir_all(&requested_directory)?;
        let media_directory = fs::canonicalize(requested_directory)?;
        if !media_directory.starts_with(project_root) || !media_directory.is_dir() {
            return Err(QiCutCoreError::InvalidAssetPath(relative_path));
        }
        let destination = media_directory.join(filename);
        let mut created_file = false;
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&media_directory)
                || !canonical_destination.is_file()
                || !qicut_files_equal(&source, &canonical_destination)?
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "managed media path already contains different content: {relative_path}"
                )));
            }
        } else {
            let mut temporary = NamedTempFile::new_in(&media_directory)?;
            let mut source_file = fs::File::open(&source)?;
            std::io::copy(&mut source_file, temporary.as_file_mut())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&destination)
                .map_err(|error| QiCutCoreError::Io(error.error))?;
            created_file = true;
        }

        let asset = QiCutAsset {
            id: request.asset_id.clone(),
            relative_path,
            kind: request.kind,
            duration_us: request.duration_us,
            folder_id: None,
            metadata: Default::default(),
            linked_source_path: None,
            provenance: request.provenance,
            media_dimensions: request.media_dimensions,
            media_probe: request.media_probe,
        };
        let command = freeze.map_or_else(
            || QiCutEditCommand::RegisterAsset {
                asset: asset.clone(),
            },
            |freeze| QiCutEditCommand::ImportAssetAndFreezeFrame {
                asset: asset.clone(),
                freeze,
            },
        );
        let mutation = self.apply(&request.operation_id, request.expected_revision, command);
        match mutation {
            Ok(mutation) => Ok((asset, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    /// Import a TTF/OTF face into managed project storage and register it transactionally.
    pub fn import_project_font_file(
        &self,
        source_path: impl AsRef<Path>,
        font_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutProjectFont, QiCutMutationResult), QiCutCoreError> {
        qicut_validate_asset_id(font_id)?;
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "project font imports require a .ttf or .otf file".to_owned(),
                )
            })?;
        if !matches!(extension.as_str(), "ttf" | "otf") {
            return Err(QiCutCoreError::InvalidOperation(
                "project font imports require a .ttf or .otf file; WOFF, WOFF2, and font collections are not supported yet".to_owned(),
            ));
        }
        let metadata = fs::metadata(&source)?;
        if metadata.len() == 0 || metadata.len() > 32 * 1024 * 1024 {
            return Err(QiCutCoreError::InvalidOperation(
                "project font must be between 1 byte and 33554432 bytes".to_owned(),
            ));
        }
        let mut font_database = fontdb::Database::new();
        font_database.load_font_file(&source).map_err(|error| {
            QiCutCoreError::InvalidOperation(format!("font could not be parsed: {error}"))
        })?;
        let faces = font_database.faces().collect::<Vec<_>>();
        if faces.len() != 1 {
            return Err(QiCutCoreError::InvalidOperation(
                "project font import requires a file containing exactly one usable face".to_owned(),
            ));
        }
        let face = &faces[0];
        let family = face
            .families
            .first()
            .map(|(family, _)| family.trim().to_owned())
            .filter(|family| !family.is_empty())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "font file does not declare a usable family name".to_owned(),
                )
            })?;
        let style = match face.style {
            fontdb::Style::Normal => QiCutFontStyle::Normal,
            fontdb::Style::Italic => QiCutFontStyle::Italic,
            fontdb::Style::Oblique => QiCutFontStyle::Oblique,
        };
        let relative_path = format!("media/fonts/{font_id}.{extension}");
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let requested_directory = project_root.join("media").join("fonts");
        fs::create_dir_all(&requested_directory)?;
        let font_directory = fs::canonicalize(requested_directory)?;
        if !font_directory.starts_with(project_root) || !font_directory.is_dir() {
            return Err(QiCutCoreError::InvalidAssetPath(relative_path));
        }
        let destination = font_directory.join(format!("{font_id}.{extension}"));
        let mut created_file = false;
        if destination.exists() {
            let canonical = fs::canonicalize(&destination)
                .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.clone()))?;
            if !canonical.starts_with(&font_directory)
                || !canonical.is_file()
                || !qicut_files_equal(&source, &canonical)?
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "managed font path already contains different content: {relative_path}"
                )));
            }
        } else {
            let mut temporary = NamedTempFile::new_in(&font_directory)?;
            let mut source_file = fs::File::open(&source)?;
            std::io::copy(&mut source_file, temporary.as_file_mut())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&destination)
                .map_err(|error| QiCutCoreError::Io(error.error))?;
            created_file = true;
        }
        let font = QiCutProjectFont {
            id: font_id.to_owned(),
            relative_path,
            family,
            weight: face.weight.0.clamp(1, 1000),
            style,
            openfilm_sources: Vec::new(),
        };
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RegisterProjectFont { font: font.clone() },
        );
        match mutation {
            Ok(mutation) => Ok((font, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    /// Validate a `.cube` file or convert a supported CTF/CLF transform, then store an immutable
    /// project-managed `.cube` copy and register it through the normal edit journal.
    pub fn import_lut_file(
        &self,
        source_path: impl AsRef<Path>,
        lut_id: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        self.import_lut_file_with_quality(
            source_path,
            lut_id,
            expected_revision,
            operation_id,
            QiCutCtfLutBakeQuality::Balanced,
        )
    }

    pub fn import_lut_file_with_quality(
        &self,
        source_path: impl AsRef<Path>,
        lut_id: &str,
        expected_revision: u64,
        operation_id: &str,
        quality: QiCutCtfLutBakeQuality,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let source_format = source
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "3D LUT imports require a .cube, .ctf, or .clf file".to_owned(),
                )
            })?;
        if !matches!(source_format.as_str(), "cube" | "ctf" | "clf") {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "3D LUT imports require a .cube, .ctf, or .clf file (found .{source_format})"
            )));
        }
        let import_format = match source_format.as_str() {
            "cube" => QiCutLutSourceFormat::Cube,
            "ctf" => QiCutLutSourceFormat::Ctf,
            "clf" => QiCutLutSourceFormat::Clf,
            _ => unreachable!("the source format is checked above"),
        };
        let metadata = fs::metadata(&source)?;
        if metadata.len() > 64 * 1024 * 1024 {
            return Err(QiCutCoreError::InvalidOperation(
                "3D LUT exceeds the 67108864 byte limit".to_owned(),
            ));
        }
        let source_text = fs::read_to_string(source)?;
        let (cube_text, interpolation) = match source_format.as_str() {
            "cube" => (source_text, QiCutLutInterpolation::Tetrahedral),
            "ctf" | "clf" => {
                let interpolation =
                    qicut_ctf_direct_lut3d_interpolation(&source_text, &source_format)
                        .map_err(QiCutCoreError::InvalidOperation)?;
                let cube = qicut_convert_ctf_lut_to_cube_with_quality(
                    &source_text,
                    &source_format,
                    quality,
                )
                .map_err(QiCutCoreError::InvalidOperation)?;
                (cube, interpolation)
            }
            _ => unreachable!("the source format is checked above"),
        };
        self.import_lut_text_with_source_format(
            lut_id,
            &cube_text,
            Some(import_format),
            interpolation,
            expected_revision,
            operation_id,
        )
    }

    pub fn import_lut_text(
        &self,
        lut_id: &str,
        cube_text: &str,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        self.import_lut_text_with_source_format(
            lut_id,
            cube_text,
            None,
            QiCutLutInterpolation::Tetrahedral,
            expected_revision,
            operation_id,
        )
    }

    /// Register already-converted cube data while retaining the source CTF/CLF format metadata.
    pub fn import_lut_cube_text(
        &self,
        lut_id: &str,
        cube_text: &str,
        source_format: QiCutLutSourceFormat,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        self.import_lut_text_with_source_format(
            lut_id,
            cube_text,
            Some(source_format),
            QiCutLutInterpolation::Tetrahedral,
            expected_revision,
            operation_id,
        )
    }

    pub fn import_lut_cube_text_with_interpolation(
        &self,
        lut_id: &str,
        cube_text: &str,
        source_format: QiCutLutSourceFormat,
        interpolation: QiCutLutInterpolation,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        self.import_lut_text_with_source_format(
            lut_id,
            cube_text,
            Some(source_format),
            interpolation,
            expected_revision,
            operation_id,
        )
    }

    fn import_lut_text_with_source_format(
        &self,
        lut_id: &str,
        cube_text: &str,
        source_format: Option<QiCutLutSourceFormat>,
        interpolation: QiCutLutInterpolation,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutLut, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_asset_id(lut_id)?;
        let metadata = qicut_parse_cube_lut(cube_text).map_err(QiCutCoreError::InvalidOperation)?;
        let relative_path = format!("media/luts/{lut_id}.cube");
        let manifest_parent = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(manifest_parent)?;
        let requested_directory = project_root.join("media").join("luts");
        fs::create_dir_all(&requested_directory)?;
        let lut_directory = fs::canonicalize(requested_directory)?;
        if !lut_directory.starts_with(&project_root) || !lut_directory.is_dir() {
            return Err(QiCutCoreError::InvalidAssetPath(relative_path));
        }
        let destination = lut_directory.join(format!("{lut_id}.cube"));
        let mut created_file = false;
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&lut_directory)
                || !canonical_destination.is_file()
                || fs::read_to_string(&canonical_destination)? != cube_text
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "managed LUT path already contains different content: {relative_path}"
                )));
            }
        } else {
            let mut temporary = NamedTempFile::new_in(&lut_directory)?;
            temporary.write_all(cube_text.as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist_noclobber(&destination)
                .map_err(|error| QiCutCoreError::Io(error.error))?;
            created_file = true;
        }

        let lut = QiCutLut {
            id: lut_id.to_owned(),
            title: metadata.title,
            source_format,
            interpolation,
            relative_path,
            size: metadata.size,
        };
        match self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RegisterLut { lut: lut.clone() },
        ) {
            Ok(mutation) => Ok((lut, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    /// Canonicalize a user-selected media file before probing it. This prevents FFprobe from
    /// receiving URLs, UNC paths, or symlinks that point to network shares.
    pub fn canonicalize_local_media_source(
        &self,
        source_path: impl AsRef<Path>,
    ) -> Result<PathBuf, QiCutCoreError> {
        qicut_canonicalize_local_media_source(source_path.as_ref())
    }

    /// Canonicalize and verify a selected media file against the current user's linked locations.
    pub fn authorize_linked_media_source(
        &self,
        source_path: impl AsRef<Path>,
    ) -> Result<PathBuf, QiCutCoreError> {
        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
            .and_then(|locations| locations.resolve_authorized_file(&source))
            .map_err(|_| {
                QiCutCoreError::InvalidOperation(
                    "media link source is outside the current user's authorized locations"
                        .to_owned(),
                )
            })
    }

    /// Register a local source in place without copying it into the project. Every read later
    /// rechecks the source against the current user's authorized location list.
    pub fn link_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        media: QiCutMediaAssetInfo,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_project_asset_id(asset_id)?;
        let source = self.authorize_linked_media_source(source_path)?;
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                !extension.is_empty()
                    && extension.len() <= 12
                    && extension
                        .bytes()
                        .all(|character| character.is_ascii_alphanumeric())
            })
            .map(str::to_ascii_lowercase);
        let filename = extension.map_or_else(
            || asset_id.to_owned(),
            |extension| format!("{asset_id}.{extension}"),
        );
        let asset = QiCutAsset {
            id: asset_id.to_owned(),
            relative_path: format!("media/linked/{filename}"),
            kind: media.kind,
            duration_us: media.duration_us,
            folder_id: None,
            metadata: Default::default(),
            linked_source_path: Some(source.to_string_lossy().into_owned()),
            provenance: None,
            media_dimensions: media.dimensions,
            media_probe: media.media_probe.clone(),
        };
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RegisterAsset {
                asset: asset.clone(),
            },
        )?;
        Ok((asset, mutation))
    }

    /// Retarget an existing stable asset ID to another explicitly authorized local file without
    /// copying it. The prior path remains in the durable undo snapshot.
    pub fn relink_linked_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        media: QiCutMediaAssetInfo,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        qicut_validate_project_asset_id(asset_id)?;
        let source = self.authorize_linked_media_source(source_path)?;
        let current = self.snapshot()?;
        let previous = current
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| QiCutCoreError::NotFound(asset_id.to_owned()))?;
        if previous.kind != media.kind {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "replacement media kind must remain {:?} for asset {asset_id}",
                previous.kind
            )));
        }
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| {
                !extension.is_empty()
                    && extension.len() <= 12
                    && extension
                        .bytes()
                        .all(|character| character.is_ascii_alphanumeric())
            })
            .map(str::to_ascii_lowercase);
        let filename = extension.map_or_else(
            || asset_id.to_owned(),
            |extension| format!("{asset_id}.{extension}"),
        );
        let relative_path = format!("media/linked/{filename}");
        let mut asset = previous.clone();
        asset.relative_path.clone_from(&relative_path);
        asset.duration_us = media.duration_us;
        asset.linked_source_path = Some(source.to_string_lossy().into_owned());
        asset.media_dimensions = media.dimensions.or(previous.media_dimensions);
        asset.media_probe = media.media_probe.clone();
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RelinkLinkedAsset {
                asset_id: asset_id.to_owned(),
                relative_path,
                source_path: source.to_string_lossy().into_owned(),
                kind: media.kind,
                duration_us: media.duration_us,
                media_dimensions: asset.media_dimensions,
                media_probe: asset.media_probe.clone(),
            },
        )?;
        Ok((asset, mutation))
    }

    /// Retarget up to 32 stable asset IDs in one revision, transaction, and undo step.
    pub fn relink_linked_media_files(
        &self,
        relinks: Vec<QiCutLinkedAssetRelink>,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<QiCutAsset>, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        if relinks.is_empty() || relinks.len() > QICUT_EDIT_ASSET_RELINK_BATCH_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "linked asset relink batch must contain 1-{QICUT_EDIT_ASSET_RELINK_BATCH_LIMIT} entries"
            )));
        }
        let current = self.snapshot()?;
        let mut asset_ids = HashSet::<String>::with_capacity(relinks.len());
        let mut prepared = Vec::with_capacity(relinks.len());
        let mut updated_assets = Vec::with_capacity(relinks.len());
        for mut relink in relinks {
            qicut_validate_project_asset_id(&relink.asset_id)?;
            if !asset_ids.insert(relink.asset_id.clone()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked asset relink batch repeats asset ID '{}'",
                    relink.asset_id
                )));
            }
            let source = self.authorize_linked_media_source(&relink.source_path)?;
            let previous = current
                .assets
                .iter()
                .find(|asset| asset.id == relink.asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(relink.asset_id.clone()))?;
            if previous.kind != relink.kind {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "replacement media kind must remain {:?} for asset {}",
                    previous.kind, relink.asset_id
                )));
            }
            if relink
                .media_dimensions
                .is_some_and(|dimensions| !dimensions.is_valid())
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "media dimensions must both be nonzero".to_owned(),
                ));
            }
            let relative_path = qicut_linked_media_relative_path(&relink.asset_id, &source);
            let source_path = source.to_string_lossy().into_owned();
            relink.source_path.clone_from(&source_path);
            relink.media_dimensions = relink.media_dimensions.or(previous.media_dimensions);
            let mut asset = previous.clone();
            asset.relative_path = relative_path;
            asset.duration_us = relink.duration_us;
            asset.linked_source_path = Some(source_path);
            asset.media_dimensions = relink.media_dimensions;
            asset.media_probe = relink.media_probe.clone();
            updated_assets.push(asset);
            prepared.push(relink);
        }
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RelinkLinkedAssets { relinks: prepared },
        )?;
        Ok((updated_assets, mutation))
    }

    /// Copy replacement media into immutable managed storage and reconnect its stable asset ID.
    /// The previous file stays available so durable undo can restore its manifest path.
    pub fn relink_media_file(
        &self,
        source_path: impl AsRef<Path>,
        asset_id: &str,
        media: QiCutMediaAssetInfo,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(QiCutAsset, QiCutMutationResult), QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        let current = self.snapshot()?;
        let previous = current
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| QiCutCoreError::NotFound(asset_id.to_owned()))?;
        qicut_validate_project_asset_id(asset_id)?;
        if previous.kind != media.kind {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "replacement media kind must remain {:?} for asset {asset_id}",
                previous.kind
            )));
        }

        let source = qicut_canonicalize_local_media_source(source_path.as_ref())?;
        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let (relative_path, destination, created_file) =
            qicut_copy_managed_media(&source, project_root, asset_id)?;
        let asset = QiCutAsset {
            id: asset_id.to_owned(),
            relative_path: relative_path.clone(),
            kind: media.kind,
            duration_us: media.duration_us,
            folder_id: previous.folder_id.clone(),
            metadata: previous.metadata.clone(),
            linked_source_path: None,
            provenance: previous.provenance.clone(),
            media_dimensions: media.dimensions.or(previous.media_dimensions),
            media_probe: media.media_probe.clone(),
        };
        let mutation = self.apply(
            operation_id,
            expected_revision,
            QiCutEditCommand::RelinkAsset {
                asset_id: asset_id.to_owned(),
                relative_path,
                kind: media.kind,
                duration_us: media.duration_us,
                media_dimensions: asset.media_dimensions,
                media_probe: asset.media_probe.clone(),
            },
        );
        match mutation {
            Ok(mutation) => Ok((asset, mutation)),
            Err(error) => {
                if created_file {
                    let _ = fs::remove_file(destination);
                }
                Err(error)
            }
        }
    }

    pub fn resolve_export_path(&self, relative_path: &str) -> Result<PathBuf, QiCutCoreError> {
        let mut components = Path::new(relative_path).components();
        let is_safe = !relative_path.contains('\\')
            && !relative_path.contains(':')
            && matches!(components.next(), Some(Component::Normal(name)) if name == "exports")
            && matches!(components.next(), Some(Component::Normal(_)))
            && components.next().is_none();
        if !is_safe {
            return Err(QiCutCoreError::UnsafeOutputPath(relative_path.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let requested_directory = project_root.join("exports");
        fs::create_dir_all(&requested_directory)?;
        let export_directory = fs::canonicalize(requested_directory)?;
        if !export_directory.starts_with(project_root) || !export_directory.is_dir() {
            return Err(QiCutCoreError::InvalidOutputPath(relative_path.to_owned()));
        }

        let filename = Path::new(relative_path)
            .file_name()
            .ok_or_else(|| QiCutCoreError::UnsafeOutputPath(relative_path.to_owned()))?;
        let output_path = export_directory.join(filename);
        if output_path.exists() {
            let canonical_output = fs::canonicalize(&output_path)?;
            if !canonical_output.starts_with(&export_directory) || !canonical_output.is_file() {
                return Err(QiCutCoreError::InvalidOutputPath(relative_path.to_owned()));
            }
        }
        Ok(output_path)
    }

    /// Resolve one QiCut thumbnail cache file below the project root. Only QiCut-generated
    /// hexadecimal cache names and the PNG/JSON pair are accepted.
    pub fn resolve_thumbnail_cache_path(&self, file_name: &str) -> Result<PathBuf, QiCutCoreError> {
        let valid_extension = [".png", ".json"]
            .into_iter()
            .find(|extension| file_name.ends_with(extension));
        let valid_name = valid_extension.is_some_and(|extension| {
            file_name
                .strip_prefix("QiCut-Thumbnail-")
                .and_then(|stem| stem.strip_suffix(extension))
                .is_some_and(|key| {
                    key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        });
        if !valid_name {
            return Err(QiCutCoreError::UnsafeCachePath(file_name.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(project_root)?;
        let requested_directory = project_root.join("cache").join("thumbnails");
        fs::create_dir_all(&requested_directory)?;
        let cache_directory = fs::canonicalize(requested_directory)?;
        if !cache_directory.starts_with(&project_root) || !cache_directory.is_dir() {
            return Err(QiCutCoreError::InvalidCachePath(file_name.to_owned()));
        }

        let cache_path = cache_directory.join(file_name);
        match fs::symlink_metadata(&cache_path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
                Ok(cache_path)
            }
            Ok(_) => Err(QiCutCoreError::InvalidCachePath(file_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(cache_path),
            Err(error) => Err(QiCutCoreError::Io(error)),
        }
    }

    /// Resolve one QiCut waveform cache file below the project root.
    pub fn resolve_waveform_cache_path(&self, file_name: &str) -> Result<PathBuf, QiCutCoreError> {
        let valid_name = file_name
            .strip_prefix("QiCut-Waveform-")
            .and_then(|stem| stem.strip_suffix(".json"))
            .is_some_and(|key| key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit()));
        if !valid_name {
            return Err(QiCutCoreError::UnsafeCachePath(file_name.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(project_root)?;
        let requested_directory = project_root.join("cache").join("waveforms");
        fs::create_dir_all(&requested_directory)?;
        let cache_directory = fs::canonicalize(requested_directory)?;
        if !cache_directory.starts_with(&project_root) || !cache_directory.is_dir() {
            return Err(QiCutCoreError::InvalidCachePath(file_name.to_owned()));
        }

        let cache_path = cache_directory.join(file_name);
        match fs::symlink_metadata(&cache_path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
                Ok(cache_path)
            }
            Ok(_) => Err(QiCutCoreError::InvalidCachePath(file_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(cache_path),
            Err(error) => Err(QiCutCoreError::Io(error)),
        }
    }

    /// Resolve one QiCut proxy media file below the project cache. Only QiCut-generated
    /// hexadecimal MP4/WebM or cutout MOV names are accepted; existing symlinks are rejected.
    pub fn resolve_proxy_cache_path(&self, file_name: &str) -> Result<PathBuf, QiCutCoreError> {
        let valid_extension = [".mp4", ".webm", ".mov"]
            .into_iter()
            .find(|extension| file_name.ends_with(extension));
        let valid_name = valid_extension.is_some_and(|extension| {
            file_name
                .strip_prefix("QiCut-Proxy-")
                .and_then(|stem| stem.strip_suffix(extension))
                .is_some_and(|key| {
                    let expected_length = if extension == ".mov" { 64 } else { 16 };
                    key.len() == expected_length && key.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
        });
        if !valid_name {
            return Err(QiCutCoreError::UnsafeCachePath(file_name.to_owned()));
        }

        let project_root = self
            .manifest_path
            .parent()
            .ok_or(QiCutCoreError::InvalidManifestName)?;
        let project_root = fs::canonicalize(project_root)?;
        let requested_directory = project_root.join("cache").join("proxies");
        fs::create_dir_all(&requested_directory)?;
        let cache_directory = fs::canonicalize(requested_directory)?;
        if !cache_directory.starts_with(&project_root) || !cache_directory.is_dir() {
            return Err(QiCutCoreError::InvalidCachePath(file_name.to_owned()));
        }

        let cache_path = cache_directory.join(file_name);
        match fs::symlink_metadata(&cache_path) {
            Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
                Ok(cache_path)
            }
            Ok(_) => Err(QiCutCoreError::InvalidCachePath(file_name.to_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(cache_path),
            Err(error) => Err(QiCutCoreError::Io(error)),
        }
    }

    pub fn apply(
        &self,
        operation_id: &str,
        expected_revision: u64,
        command: QiCutEditCommand,
    ) -> Result<QiCutMutationResult, QiCutCoreError> {
        if operation_id.is_empty() || operation_id.len() > 128 {
            return Err(QiCutCoreError::InvalidOperation(
                "operation_id must contain 1-128 characters".to_owned(),
            ));
        }
        let fingerprint = serde_json::to_string(&command)?;
        let mut state = self.state.lock().map_err(|_| QiCutCoreError::Poisoned)?;
        let _project_lock = qicut_acquire_project_lock(self.project_root()?)?;
        self.refresh_state_from_disk(&mut state)?;

        if let Some(receipt) = state.receipts.get(operation_id) {
            if receipt.fingerprint == fingerprint {
                return Ok(receipt.result.clone());
            }
            return Err(QiCutCoreError::OperationIdReused);
        }
        if state.project.revision != expected_revision {
            return Err(QiCutCoreError::RevisionConflict {
                expected: expected_revision,
                actual: state.project.revision,
            });
        }
        if let QiCutEditCommand::ReframeSequence {
            sequence_id,
            width,
            height,
        } = &command
        {
            let sequence = state
                .project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            if sequence.width == *width && sequence.height == *height {
                return qicut_record_noop_receipt(
                    &self.manifest_path,
                    &mut state,
                    operation_id,
                    fingerprint,
                );
            }
        }
        if let QiCutEditCommand::MoveMediaFolder {
            folder_id,
            new_parent_id,
        } = &command
        {
            let folder = state
                .project
                .media_folders
                .iter()
                .find(|folder| folder.id == *folder_id)
                .ok_or_else(|| QiCutCoreError::NotFound(folder_id.clone()))?;
            if folder.parent_id == *new_parent_id {
                return qicut_record_noop_receipt(
                    &self.manifest_path,
                    &mut state,
                    operation_id,
                    fingerprint,
                );
            }
        }
        match &command {
            QiCutEditCommand::ReplaceProjectSnapshot { snapshot } => {
                if snapshot.project_id != state.project.project_id {
                    return Err(QiCutCoreError::InvalidOperation(
                        "a project version can only restore into its original project".to_owned(),
                    ));
                }
                validate_project(snapshot)?;
                for asset in &snapshot.assets {
                    if asset.linked_source_path.is_some() {
                        return Err(QiCutCoreError::InvalidOperation(
                            "project version snapshots must contain managed media".to_owned(),
                        ));
                    }
                    qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
                }
                for lut in &snapshot.luts {
                    qicut_resolve_asset_path(&self.manifest_path, &lut.relative_path)?;
                }
                for font in &snapshot.fonts {
                    qicut_resolve_asset_path(&self.manifest_path, &font.relative_path)?;
                }
            }
            QiCutEditCommand::RegisterAsset { asset } => {
                if let Some(source) = &asset.linked_source_path {
                    qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
                        .and_then(|locations| locations.resolve_authorized_file(source))
                        .map_err(|_| {
                            QiCutCoreError::InvalidAssetPath(asset.relative_path.clone())
                        })?;
                } else {
                    qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
                }
            }
            QiCutEditCommand::RegisterAssets { assets }
            | QiCutEditCommand::ImportAssetsAndAddClips { assets, .. } => {
                if assets.is_empty() || assets.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media import batch must contain 1-{QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT} files"
                    )));
                }
                for asset in assets {
                    qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
                }
            }
            QiCutEditCommand::ImportAssetsAndCommunityTracks { assets, .. } => {
                if assets.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "community template media batch may contain at most {QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT} files"
                    )));
                }
                for asset in assets {
                    qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
                }
            }
            QiCutEditCommand::ImportAssetAndFreezeFrame { asset, .. } => {
                qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
            }
            QiCutEditCommand::RegisterProjectFont { font } => {
                qicut_resolve_asset_path(&self.manifest_path, &font.relative_path)?;
            }
            QiCutEditCommand::RegisterLut { lut } => {
                qicut_resolve_asset_path(&self.manifest_path, &lut.relative_path)?;
            }
            QiCutEditCommand::ImportAssetsAndPasteTimeline {
                assets,
                luts,
                fonts,
                ..
            } => {
                if assets.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT {
                    return Err(QiCutCoreError::InvalidOperation(
                        "Invalid bundled media count".to_owned(),
                    ));
                }
                for asset in assets {
                    qicut_resolve_asset_path(&self.manifest_path, &asset.relative_path)?;
                }
                for lut in luts {
                    qicut_resolve_asset_path(&self.manifest_path, &lut.relative_path)?;
                }
                for font in fonts {
                    qicut_resolve_asset_path(&self.manifest_path, &font.relative_path)?;
                }
            }
            QiCutEditCommand::RelinkAsset { relative_path, .. } => {
                qicut_resolve_asset_path(&self.manifest_path, relative_path)?;
            }
            QiCutEditCommand::RelinkLinkedAsset { source_path, .. } => {
                qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
                    .and_then(|locations| locations.resolve_authorized_file(source_path))
                    .map_err(|_| QiCutCoreError::InvalidAssetPath(source_path.clone()))?;
            }
            QiCutEditCommand::RelinkLinkedAssets { relinks } => {
                let locations = qicut_media_links::QiCutUserMediaLocationStore::for_current_user()
                    .map_err(|error| {
                        QiCutCoreError::InvalidOperation(format!(
                            "cannot read current-user media-link locations: {error}"
                        ))
                    })?;
                for relink in relinks {
                    locations
                        .resolve_authorized_file(&relink.source_path)
                        .map_err(|_| {
                            QiCutCoreError::InvalidAssetPath(relink.source_path.clone())
                        })?;
                }
            }
            _ => {}
        }

        let revision_before = state.project.revision;
        let current_project = state.project.clone();
        let (mut candidate, mut changed_ids, history_action) = match command {
            QiCutEditCommand::Undo => {
                let previous = state.undo_stack.last().cloned().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "there is no project change to undo".to_owned(),
                    )
                })?;
                let changed_ids = vec![previous.project_id.clone()];
                (previous, changed_ids, QiCutHistoryAction::Undo)
            }
            QiCutEditCommand::Redo => {
                let next = state.redo_stack.last().cloned().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "there is no project change to redo".to_owned(),
                    )
                })?;
                let changed_ids = vec![next.project_id.clone()];
                (next, changed_ids, QiCutHistoryAction::Redo)
            }
            command => {
                let mut candidate = current_project.clone();
                let changed_ids = apply_command(&mut candidate, command)?;
                (candidate, changed_ids, QiCutHistoryAction::Edit)
            }
        };
        if history_action == QiCutHistoryAction::Edit {
            changed_ids.extend(qicut_sync_compound_timeline_durations(&mut candidate)?);
        }
        candidate.revision = candidate
            .revision
            .max(revision_before)
            .checked_add(1)
            .ok_or_else(|| QiCutCoreError::InvalidOperation("revision overflow".to_owned()))?;
        validate_project(&candidate)?;

        let mut undo_stack = state.undo_stack.clone();
        let mut redo_stack = state.redo_stack.clone();
        match history_action {
            QiCutHistoryAction::Edit => {
                qicut_push_history(&mut undo_stack, current_project.clone());
                redo_stack.clear();
            }
            QiCutHistoryAction::Undo => {
                undo_stack.pop();
                qicut_push_history(&mut redo_stack, current_project.clone());
            }
            QiCutHistoryAction::Redo => {
                redo_stack.pop();
                qicut_push_history(&mut undo_stack, current_project.clone());
            }
        }

        let result = QiCutMutationResult {
            operation_id: operation_id.to_owned(),
            revision_before,
            revision_after: candidate.revision,
            changed_ids,
        };
        let mut receipts = state.receipts.clone();
        let mut receipt_order = state.receipt_order.clone();
        receipt_order.push_back(operation_id.to_owned());
        receipts.insert(
            operation_id.to_owned(),
            QiCutCachedReceipt {
                fingerprint,
                result: result.clone(),
            },
        );
        while receipt_order.len() > QICUT_RECEIPT_LIMIT {
            if let Some(expired) = receipt_order.pop_front() {
                receipts.remove(&expired);
            }
        }
        let history = QiCutPersistentHistory {
            schema_version: QICUT_HISTORY_SCHEMA_VERSION,
            project_id: candidate.project_id.clone(),
            project_revision: candidate.revision,
            undo_stack,
            redo_stack,
            receipts,
            receipt_order,
        };
        let journal = QiCutTransactionJournal {
            schema_version: QICUT_TRANSACTION_SCHEMA_VERSION,
            base_project: current_project,
            candidate_project: candidate,
            history,
        };

        if qicut_read_project(&self.manifest_path)? != journal.base_project {
            return Err(QiCutCoreError::ExternalProjectChange);
        }

        state.needs_recovery = true;
        qicut_atomic_write_json(&qicut_transaction_path(&self.manifest_path), &journal)?;
        atomic_write_project(&self.manifest_path, &journal.candidate_project)?;
        qicut_atomic_write_json(&qicut_history_path(&self.manifest_path), &journal.history)?;
        fs::remove_file(qicut_transaction_path(&self.manifest_path))?;

        state.project = journal.candidate_project;
        state.undo_stack = journal.history.undo_stack;
        state.redo_stack = journal.history.redo_stack;
        state.receipts = journal.history.receipts;
        state.receipt_order = journal.history.receipt_order;
        state.needs_recovery = false;
        Ok(result)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutHistoryAction {
    Edit,
    Undo,
    Redo,
}

/// Acquire the shared project lock for a bounded project-local metadata operation.
///
/// Callers that update project files outside the transactional manifest must hold this guard
/// for the full operation so they serialize with desktop and MCP project edits.
pub fn qicut_acquire_project_lock(project_root: &Path) -> Result<fs::File, QiCutCoreError> {
    let lock_path = project_root.join(QICUT_PROJECT_LOCK_FILE_NAME);
    qicut_state_file_exists(&lock_path)?;
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock_file.lock().map_err(QiCutCoreError::Io)?;
    Ok(lock_file)
}

fn qicut_history_path(manifest_path: &Path) -> PathBuf {
    manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(QICUT_HISTORY_FILE_NAME)
}

fn qicut_transaction_path(manifest_path: &Path) -> PathBuf {
    manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(QICUT_TRANSACTION_FILE_NAME)
}

/// Caller holds the project lock. Reuse the decoded manifest unless recovery rewrites it.
fn qicut_load_current_project(manifest_path: &Path) -> Result<QiCutProject, QiCutCoreError> {
    let project = qicut_migrate_legacy_project_files(manifest_path)?;
    if qicut_state_file_exists(&qicut_transaction_path(manifest_path))? {
        qicut_recover_pending_transaction(manifest_path)?;
        return qicut_read_project(manifest_path);
    }
    Ok(project)
}

fn qicut_migrate_legacy_project_files(
    manifest_path: &Path,
) -> Result<QiCutProject, QiCutCoreError> {
    let manifest_bytes = fs::read(manifest_path)?;
    let (project, manifest_source_version, mut changes) =
        qicut_migrate_legacy_project_bytes(&manifest_bytes)?;
    let manifest_changed = !changes.is_empty();
    if !manifest_changed {
        return Ok(project);
    }
    let history_path = qicut_history_path(manifest_path);
    let mut history_value = if qicut_state_file_exists(&history_path)? {
        Some(serde_json::from_slice::<Value>(&fs::read(&history_path)?)?)
    } else {
        None
    };
    let mut migrated_history_snapshots = 0_usize;
    if let Some(history) = history_value.as_mut() {
        for stack_name in ["undo_stack", "redo_stack"] {
            let Some(snapshots) = history.get_mut(stack_name).and_then(Value::as_array_mut) else {
                return Err(QiCutCoreError::HistoryStateInvalid(format!(
                    "{stack_name} is missing or is not an array"
                )));
            };
            for snapshot in snapshots {
                let (migrated, source_version, snapshot_changes) =
                    qicut_migrate_legacy_project_value(snapshot.clone())?;
                if !snapshot_changes.is_empty() {
                    *snapshot = serde_json::to_value(&migrated)?;
                    migrated_history_snapshots += 1;
                    changes.extend(
                        snapshot_changes
                            .into_iter()
                            .map(|change| format!("history {stack_name} snapshot: {change}")),
                    );
                    if source_version != manifest_source_version {
                        changes.push(format!(
                            "history {stack_name} snapshot schema {source_version} migrated alongside the project"
                        ));
                    }
                }
            }
        }
    }
    let history_changed = migrated_history_snapshots > 0;
    if !manifest_changed && !history_changed {
        return Ok(project);
    }

    validate_project(&project)?;
    if let Some(history) = history_value.as_ref() {
        let history: QiCutPersistentHistory = serde_json::from_value(history.clone())?;
        qicut_validate_history(&history, &project)?;
    }

    let mut backup_files = Vec::new();
    if manifest_changed {
        backup_files.push(qicut_write_migration_backup(
            manifest_path,
            &manifest_bytes,
        )?);
    }
    if history_changed {
        let history_bytes = fs::read(&history_path)?;
        backup_files.push(qicut_write_migration_backup(&history_path, &history_bytes)?);
    }
    let report_path = manifest_path
        .parent()
        .ok_or(QiCutCoreError::InvalidManifestName)?
        .join(QICUT_MIGRATION_REPORT_FILE_NAME);
    let previous_report = if qicut_state_file_exists(&report_path)? {
        let previous: QiCutProjectMigrationReport =
            serde_json::from_slice(&fs::read(&report_path)?)?;
        (previous.project_id == project.project_id).then_some(previous)
    } else {
        None
    };
    let report = if let Some(previous) = previous_report {
        let mut all_changes = previous.changes;
        all_changes.extend(changes);
        let mut all_backups = previous.backup_files;
        all_backups.extend(backup_files);
        QiCutProjectMigrationReport {
            project_id: project.project_id.clone(),
            source_schema_version: previous.source_schema_version,
            target_schema_version: QICUT_SCHEMA_VERSION,
            changes: all_changes,
            backup_files: all_backups,
            migrated_history_snapshots: previous
                .migrated_history_snapshots
                .saturating_add(migrated_history_snapshots),
        }
    } else {
        QiCutProjectMigrationReport {
            project_id: project.project_id.clone(),
            source_schema_version: manifest_source_version,
            target_schema_version: QICUT_SCHEMA_VERSION,
            changes,
            backup_files,
            migrated_history_snapshots,
        }
    };
    qicut_atomic_write_json(&report_path, &report)?;
    if history_changed {
        let history = history_value.ok_or_else(|| {
            QiCutCoreError::HistoryStateInvalid(
                "migration lost the persistent history document".to_owned(),
            )
        })?;
        qicut_atomic_write_json(&history_path, &history)?;
    }
    atomic_write_project(manifest_path, &project)?;
    Ok(project)
}

fn qicut_migrate_legacy_project_bytes(
    bytes: &[u8],
) -> Result<(QiCutProject, u32, Vec<String>), QiCutCoreError> {
    if let Ok(project) = serde_json::from_slice::<QiCutProject>(bytes)
        && project.schema_version == QICUT_SCHEMA_VERSION
    {
        return Ok((project, QICUT_SCHEMA_VERSION, Vec::new()));
    }
    let value: Value = serde_json::from_slice(bytes)?;
    qicut_migrate_legacy_project_value(value)
}

fn qicut_migrate_legacy_project_value(
    mut value: Value,
) -> Result<(QiCutProject, u32, Vec<String>), QiCutCoreError> {
    let object = value.as_object_mut().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("project manifest must be a JSON object".to_owned())
    })?;
    let source_schema_version = match object.get("schema_version") {
        None => 0,
        Some(version) => version
            .as_u64()
            .and_then(|version| u32::try_from(version).ok())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "project schema_version must be an unsigned 32-bit integer".to_owned(),
                )
            })?,
    };
    if source_schema_version > QICUT_SCHEMA_VERSION {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project schema {source_schema_version} is newer than QiCut supports ({}); refusing to downgrade it",
            QICUT_SCHEMA_VERSION
        )));
    }
    if source_schema_version == QICUT_SCHEMA_VERSION {
        let project: QiCutProject = serde_json::from_value(value)?;
        return Ok((project, source_schema_version, Vec::new()));
    }

    let expected_format = qicut_project::QICUT_FORMAT_ID;
    match object.get("format_id") {
        Some(Value::String(format_id)) if format_id == expected_format => {}
        None if object.contains_key("project_id")
            && object.contains_key("assets")
            && object.contains_key("sequences")
            && object.contains_key("compositions") =>
        {
            object.insert(
                "format_id".to_owned(),
                Value::String(expected_format.to_owned()),
            );
        }
        _ => {
            return Err(QiCutCoreError::InvalidOperation(
                "unversioned manifest does not match the QiCut project shape".to_owned(),
            ));
        }
    }
    let migration_canvas_id = value
        .get("canvases")
        .is_none()
        .then(|| qicut_migration_canvas_id(&value));
    let object = value.as_object_mut().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("project manifest must be a JSON object".to_owned())
    })?;
    object.insert(
        "schema_version".to_owned(),
        Value::Number(QICUT_SCHEMA_VERSION.into()),
    );
    let mut changes = vec![format!(
        "upgraded unversioned QiCut manifest from schema {source_schema_version} to {QICUT_SCHEMA_VERSION}"
    )];
    if !object.contains_key("revision") {
        object.insert("revision".to_owned(), Value::Number(0.into()));
        changes.push("initialized missing project revision to 0".to_owned());
    }
    if !object.contains_key("luts") {
        object.insert("luts".to_owned(), Value::Array(Vec::new()));
        changes.push("initialized the LUT registry".to_owned());
    }
    if !object.contains_key("canvases") {
        let canvas_id = migration_canvas_id.ok_or_else(|| {
            QiCutCoreError::InvalidOperation("QiCut migration canvas ID is unavailable".to_owned())
        })?;
        let canvases = serde_json::to_value(vec![QiCutCanvasBoard::empty(canvas_id, "Canvas 1")])?;
        object.insert("canvases".to_owned(), canvases);
        changes.push("created the default native Canvas board".to_owned());
    }
    if !object.contains_key("review_annotations") {
        object.insert("review_annotations".to_owned(), Value::Array(Vec::new()));
        changes.push("initialized Review annotations".to_owned());
    }
    let project: QiCutProject = serde_json::from_value(value)?;
    Ok((project, source_schema_version, changes))
}

fn qicut_migration_canvas_id(value: &Value) -> String {
    fn collect_ids(value: &Value, ids: &mut HashSet<String>) {
        match value {
            Value::Array(values) => {
                for value in values {
                    collect_ids(value, ids);
                }
            }
            Value::Object(object) => {
                for (key, value) in object {
                    if matches!(key.as_str(), "id" | "project_id")
                        && let Some(id) = value.as_str()
                    {
                        ids.insert(id.to_owned());
                    }
                    collect_ids(value, ids);
                }
            }
            _ => {}
        }
    }

    let mut ids = HashSet::new();
    collect_ids(value, &mut ids);
    let base = "qicut_migration_canvas";
    if !ids.contains(base) {
        return base.to_owned();
    }
    for suffix in 1_u32..=u32::MAX {
        let candidate = format!("{base}_{suffix}");
        if !ids.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!("QiCut migration exhausted the bounded Canvas ID space")
}

fn qicut_write_migration_backup(path: &Path, bytes: &[u8]) -> Result<String, QiCutCoreError> {
    let parent = path.parent().ok_or(QiCutCoreError::InvalidManifestName)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for attempt in 0..16_u8 {
        let filename = format!("QiCut-MigrationBackup-{timestamp}-{attempt}.json");
        let backup_path = parent.join(&filename);
        let mut temporary = NamedTempFile::new_in(parent)?;
        temporary.write_all(bytes)?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&backup_path) {
            Ok(_) => return Ok(filename),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(QiCutCoreError::Io(error.error)),
        }
    }
    Err(QiCutCoreError::InvalidOperation(
        "could not allocate a unique project migration backup name".to_owned(),
    ))
}

fn qicut_read_project(path: &Path) -> Result<QiCutProject, QiCutCoreError> {
    let contents = fs::read(path)?;
    Ok(serde_json::from_slice(&contents)?)
}

fn qicut_load_history(
    manifest_path: &Path,
    project: &QiCutProject,
) -> Result<QiCutPersistentHistory, QiCutCoreError> {
    let history_path = qicut_history_path(manifest_path);
    if !qicut_state_file_exists(&history_path)? {
        return Ok(QiCutPersistentHistory {
            schema_version: QICUT_HISTORY_SCHEMA_VERSION,
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            receipts: HashMap::new(),
            receipt_order: VecDeque::new(),
        });
    }
    let bytes = fs::read(&history_path)?;
    let history: QiCutPersistentHistory = serde_json::from_slice(&bytes)?;
    qicut_validate_history(&history, project)?;
    Ok(history)
}

fn qicut_validate_history(
    history: &QiCutPersistentHistory,
    project: &QiCutProject,
) -> Result<(), QiCutCoreError> {
    if history.schema_version != QICUT_HISTORY_SCHEMA_VERSION
        || history.project_id != project.project_id
        || history.project_revision != project.revision
        || history.undo_stack.len() > QICUT_HISTORY_LIMIT
        || history.redo_stack.len() > QICUT_HISTORY_LIMIT
        || history.receipts.len() > QICUT_RECEIPT_LIMIT
        || history.receipt_order.len() != history.receipts.len()
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "metadata, revision, or retention bounds do not match the manifest".to_owned(),
        ));
    }

    for snapshot in history.undo_stack.iter().chain(&history.redo_stack) {
        if snapshot.project_id != project.project_id
            || snapshot.format_id != project.format_id
            || snapshot.schema_version != project.schema_version
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "history snapshot has incompatible project identity or schema".to_owned(),
            ));
        }
    }

    let mut ordered_ids = HashSet::with_capacity(history.receipt_order.len());
    for operation_id in &history.receipt_order {
        if !ordered_ids.insert(operation_id)
            || operation_id.is_empty()
            || operation_id.len() > 128
            || !history.receipts.contains_key(operation_id)
            || history.receipts.get(operation_id).is_some_and(|receipt| {
                receipt.result.operation_id != *operation_id
                    || receipt.result.revision_before > receipt.result.revision_after
                    || (receipt.result.revision_before == receipt.result.revision_after
                        && !receipt.result.changed_ids.is_empty())
                    || receipt.result.revision_after > project.revision
                    || receipt.fingerprint.is_empty()
            })
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "operation receipts are duplicated or inconsistent".to_owned(),
            ));
        }
    }
    Ok(())
}

/// Persist an idempotency receipt for an edit that already matches the requested state.
/// No project revision or undo snapshot is created, but retrying the same operation ID is stable.
fn qicut_record_noop_receipt(
    manifest_path: &Path,
    state: &mut QiCutStoreState,
    operation_id: &str,
    fingerprint: String,
) -> Result<QiCutMutationResult, QiCutCoreError> {
    let revision = state.project.revision;
    let result = QiCutMutationResult {
        operation_id: operation_id.to_owned(),
        revision_before: revision,
        revision_after: revision,
        changed_ids: Vec::new(),
    };
    let mut receipts = state.receipts.clone();
    let mut receipt_order = state.receipt_order.clone();
    receipt_order.push_back(operation_id.to_owned());
    receipts.insert(
        operation_id.to_owned(),
        QiCutCachedReceipt {
            fingerprint,
            result: result.clone(),
        },
    );
    while receipt_order.len() > QICUT_RECEIPT_LIMIT {
        if let Some(expired) = receipt_order.pop_front() {
            receipts.remove(&expired);
        }
    }
    let history = QiCutPersistentHistory {
        schema_version: QICUT_HISTORY_SCHEMA_VERSION,
        project_id: state.project.project_id.clone(),
        project_revision: revision,
        undo_stack: state.undo_stack.clone(),
        redo_stack: state.redo_stack.clone(),
        receipts: receipts.clone(),
        receipt_order: receipt_order.clone(),
    };
    qicut_validate_history(&history, &state.project)?;
    if qicut_read_project(manifest_path)? != state.project {
        return Err(QiCutCoreError::ExternalProjectChange);
    }
    qicut_atomic_write_json(&qicut_history_path(manifest_path), &history)?;
    state.receipts = receipts;
    state.receipt_order = receipt_order;
    Ok(result)
}

fn qicut_recover_pending_transaction(manifest_path: &Path) -> Result<(), QiCutCoreError> {
    let transaction_path = qicut_transaction_path(manifest_path);
    if !qicut_state_file_exists(&transaction_path)? {
        return Ok(());
    }
    let journal: QiCutTransactionJournal = serde_json::from_slice(&fs::read(&transaction_path)?)?;
    let candidate = &journal.candidate_project;
    let expected_revision = journal.base_project.revision.checked_add(1);
    if journal.schema_version != QICUT_TRANSACTION_SCHEMA_VERSION
        || journal.base_project.project_id != candidate.project_id
        || expected_revision != Some(candidate.revision)
    {
        return Err(QiCutCoreError::TransactionRecoveryConflict);
    }
    validate_project(candidate)?;
    qicut_validate_history(&journal.history, candidate)?;

    let current = qicut_read_project(manifest_path)?;
    if current != journal.base_project && current != journal.candidate_project {
        return Err(QiCutCoreError::TransactionRecoveryConflict);
    }
    atomic_write_project(manifest_path, candidate)?;
    qicut_atomic_write_json(&qicut_history_path(manifest_path), &journal.history)?;
    fs::remove_file(transaction_path)?;
    Ok(())
}

fn qicut_state_file_exists(path: &Path) -> Result<bool, QiCutCoreError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(QiCutCoreError::HistoryStateInvalid(format!(
            "QiCut state path must be a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(QiCutCoreError::Io(error)),
    }
}

fn qicut_push_history(stack: &mut Vec<QiCutProject>, project: QiCutProject) {
    if stack.len() == QICUT_HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(project);
}

fn qicut_project_contains_id(project: &QiCutProject, candidate: &str) -> bool {
    project.project_id == candidate
        || project.assets.iter().any(|asset| asset.id == candidate)
        || project.luts.iter().any(|lut| lut.id == candidate)
        || project
            .color_grade_layers
            .iter()
            .any(|layer| layer.id == candidate)
        || project.fonts.iter().any(|font| font.id == candidate)
        || project.sequences.iter().any(|sequence| {
            sequence.id == candidate
                || sequence.markers.iter().any(|marker| marker.id == candidate)
                || sequence.tracks.iter().any(|track| {
                    track.id == candidate
                        || track.clips.iter().any(|clip| clip.id == candidate)
                        || track.captions.iter().any(|cue| cue.id == candidate)
                })
        })
        || project.compositions.iter().any(|composition| {
            composition.id == candidate
                || composition.layers.iter().any(|layer| layer.id == candidate)
        })
        || project.review_annotations.iter().any(|annotation| {
            annotation.id == candidate
                || annotation.replies.iter().any(|reply| reply.id == candidate)
        })
        || project
            .transitions
            .iter()
            .any(|transition| transition.id == candidate)
        || project.canvases.iter().any(|board| {
            board.id == candidate
                || board.nodes.iter().any(|node| node.id == candidate)
                || board.edges.iter().any(|edge| edge.id == candidate)
        })
}

fn qicut_project_all_ids(project: &QiCutProject) -> HashSet<String> {
    let mut ids = HashSet::new();
    ids.insert(project.project_id.clone());
    ids.extend(project.assets.iter().map(|asset| asset.id.clone()));
    ids.extend(project.luts.iter().map(|lut| lut.id.clone()));
    ids.extend(
        project
            .color_grade_layers
            .iter()
            .map(|layer| layer.id.clone()),
    );
    ids.extend(project.fonts.iter().map(|font| font.id.clone()));
    for sequence in &project.sequences {
        ids.insert(sequence.id.clone());
        ids.extend(sequence.markers.iter().map(|marker| marker.id.clone()));
        for track in &sequence.tracks {
            ids.insert(track.id.clone());
            ids.extend(track.clips.iter().map(|clip| clip.id.clone()));
            ids.extend(track.captions.iter().map(|cue| cue.id.clone()));
        }
    }
    for composition in &project.compositions {
        ids.insert(composition.id.clone());
        ids.extend(composition.layers.iter().map(|layer| layer.id.clone()));
    }
    for annotation in &project.review_annotations {
        ids.insert(annotation.id.clone());
        ids.extend(annotation.replies.iter().map(|reply| reply.id.clone()));
    }
    ids.extend(
        project
            .transitions
            .iter()
            .map(|transition| transition.id.clone()),
    );
    for board in &project.canvases {
        ids.insert(board.id.clone());
        ids.extend(board.nodes.iter().map(|node| node.id.clone()));
        ids.extend(board.edges.iter().map(|edge| edge.id.clone()));
    }
    ids
}

fn qicut_asset_reference_count(project: &QiCutProject, asset_id: &str) -> usize {
    let clip_references = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter(|clip| {
            matches!(
                &clip.source,
                QiCutClipSource::Asset { asset_id: referenced } if referenced == asset_id
            )
        })
        .count();
    let layer_references = project
        .compositions
        .iter()
        .flat_map(|composition| &composition.layers)
        .filter(|layer| {
            matches!(
                &layer.content,
                QiCutLayerContent::Asset { asset_id: referenced } if referenced == asset_id
            )
        })
        .count();
    let canvas_references = project
        .canvases
        .iter()
        .flat_map(|board| &board.nodes)
        .flat_map(|node| qicut_canvas_node_asset_ids(&node.kind))
        .filter(|referenced| *referenced == asset_id)
        .count();
    clip_references + layer_references + canvas_references
}

fn qicut_canvas_cut_clip_id(board_id: &str, cut_node_id: &str, ordinal: usize) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in board_id.bytes().chain([0]).chain(cut_node_id.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("canvas_cut_{hash:016x}_{ordinal:04}")
}

fn require_qicut_manifest_name(path: &Path) -> Result<(), QiCutCoreError> {
    if path.file_name().and_then(|name| name.to_str()) == Some(QICUT_MANIFEST_NAME) {
        Ok(())
    } else {
        Err(QiCutCoreError::InvalidManifestName)
    }
}

fn qicut_effect_is_color_grade(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::Brightness { .. }
            | QiCutEffect::Contrast { .. }
            | QiCutEffect::Saturation { .. }
            | QiCutEffect::Gamma { .. }
            | QiCutEffect::Hue { .. }
            | QiCutEffect::FilterBrightness { .. }
            | QiCutEffect::FilterContrast { .. }
            | QiCutEffect::FilterSaturation { .. }
            | QiCutEffect::FilterGrayscale { .. }
            | QiCutEffect::FilterSepia { .. }
            | QiCutEffect::FilterInvert { .. }
            | QiCutEffect::OpenFilmFilter { .. }
            | QiCutEffect::RgbCurves { .. }
            | QiCutEffect::HueCurves { .. }
            | QiCutEffect::ColorMatch { .. }
            | QiCutEffect::Lut3d { .. }
    )
}

fn qicut_resolve_asset_path(
    manifest_path: &Path,
    relative_path: &str,
) -> Result<PathBuf, QiCutCoreError> {
    let is_safe = !relative_path.is_empty()
        && !relative_path.contains('\\')
        && !relative_path.contains(':')
        && Path::new(relative_path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if !is_safe {
        return Err(QiCutCoreError::UnsafeAssetPath(relative_path.to_owned()));
    }

    let project_root = manifest_path
        .parent()
        .ok_or(QiCutCoreError::InvalidManifestName)?;
    let candidate = project_root.join(relative_path);
    let canonical = fs::canonicalize(&candidate)
        .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.to_owned()))?;
    if !canonical.starts_with(project_root) || !canonical.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(relative_path.to_owned()));
    }
    Ok(canonical)
}

fn qicut_linked_media_relative_path(asset_id: &str, source: &Path) -> String {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            !extension.is_empty()
                && extension.len() <= 12
                && extension
                    .bytes()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_lowercase);
    let filename = extension.map_or_else(
        || asset_id.to_owned(),
        |extension| format!("{asset_id}.{extension}"),
    );
    format!("media/linked/{filename}")
}

fn qicut_validate_asset_id(asset_id: &str) -> Result<(), QiCutCoreError> {
    if asset_id.is_empty()
        || asset_id.len() > 64
        || !asset_id
            .bytes()
            .all(|character| character.is_ascii_alphanumeric() || b"_-".contains(&character))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "asset IDs must contain 1-64 ASCII letters, digits, '_' or '-'".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_project_asset_id(asset_id: &str) -> Result<(), QiCutCoreError> {
    if asset_id.is_empty()
        || asset_id.len() > 128
        || !asset_id
            .bytes()
            .all(|character| character.is_ascii_alphanumeric() || b"._-".contains(&character))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "asset ID cannot be used in a managed media filename".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_is_network_path(path: &Path) -> bool {
    let value = path.to_string_lossy();
    if value.starts_with("//") {
        return true;
    }
    let Some(rest) = value.strip_prefix("\\\\") else {
        return false;
    };
    if let Some(rest) = rest.strip_prefix("?\\") {
        return rest
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC\\"));
    }
    true
}

fn qicut_canonicalize_local_media_source(source_path: &Path) -> Result<PathBuf, QiCutCoreError> {
    if !source_path.is_absolute() || qicut_is_network_path(source_path) {
        return Err(QiCutCoreError::InvalidOperation(
            "media sources require an absolute local file path".to_owned(),
        ));
    }
    let source = fs::canonicalize(source_path)
        .map_err(|_| QiCutCoreError::InvalidAssetPath(source_path.display().to_string()))?;
    if qicut_is_network_path(&source) {
        return Err(QiCutCoreError::InvalidOperation(
            "network paths are not supported for media sources".to_owned(),
        ));
    }
    if !source.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(
            source.display().to_string(),
        ));
    }
    Ok(source)
}

fn qicut_copy_managed_media(
    source: &Path,
    project_root: &Path,
    asset_id: &str,
) -> Result<(String, PathBuf, bool), QiCutCoreError> {
    let project_root = fs::canonicalize(project_root)?;
    let media_directory = project_root.join("media");
    fs::create_dir_all(&media_directory)?;
    let media_directory = fs::canonicalize(media_directory)?;
    if !media_directory.starts_with(&project_root) || !media_directory.is_dir() {
        return Err(QiCutCoreError::InvalidAssetPath("media".to_owned()));
    }

    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            !extension.is_empty()
                && extension.len() <= 12
                && extension
                    .bytes()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_lowercase);
    let digest = qicut_file_digest(source)?;
    let stem = format!("{asset_id}-{digest:016x}");
    let suffix = extension
        .as_deref()
        .map_or_else(String::new, |extension| format!(".{extension}"));
    let mut collision_suffix = 0_u64;
    loop {
        let filename = if collision_suffix == 0 {
            format!("{stem}{suffix}")
        } else {
            format!("{stem}-{collision_suffix}{suffix}")
        };
        let relative_path = format!("media/{filename}");
        let destination = media_directory.join(filename);
        if destination.exists() {
            let canonical_destination = fs::canonicalize(&destination)?;
            if !canonical_destination.starts_with(&media_directory)
                || !canonical_destination.is_file()
            {
                return Err(QiCutCoreError::InvalidAssetPath(relative_path));
            }
            if qicut_files_equal(source, &canonical_destination)? {
                return Ok((relative_path, canonical_destination, false));
            }
            collision_suffix = collision_suffix.checked_add(1).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "managed media filename collision limit exceeded".to_owned(),
                )
            })?;
            continue;
        }

        let mut temporary = NamedTempFile::new_in(&media_directory)?;
        let mut source_file = fs::File::open(source)?;
        std::io::copy(&mut source_file, temporary.as_file_mut())?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&destination) {
            Ok(_) => return Ok((relative_path, destination, true)),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                drop(error.file);
                let canonical_destination = fs::canonicalize(&destination)
                    .map_err(|_| QiCutCoreError::InvalidAssetPath(relative_path.clone()))?;
                if !canonical_destination.starts_with(&media_directory)
                    || !canonical_destination.is_file()
                {
                    return Err(QiCutCoreError::InvalidAssetPath(relative_path));
                }
                if qicut_files_equal(source, &canonical_destination)? {
                    return Ok((relative_path, canonical_destination, false));
                }
                collision_suffix = collision_suffix.checked_add(1).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "managed media filename collision limit exceeded".to_owned(),
                    )
                })?;
                continue;
            }
            Err(error) => return Err(QiCutCoreError::Io(error.error)),
        }
    }
}

fn qicut_file_digest(path: &Path) -> Result<u64, QiCutCoreError> {
    let mut file = fs::File::open(path)?;
    let mut digest = 0xcbf29ce484222325_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(digest);
        }
        for byte in &buffer[..count] {
            digest ^= u64::from(*byte);
            digest = digest.wrapping_mul(0x100000001b3);
        }
    }
}

fn validate_project(project: &QiCutProject) -> Result<(), QiCutCoreError> {
    let diagnostics = project.diagnostics();
    if diagnostics.is_empty() {
        Ok(())
    } else {
        Err(QiCutCoreError::InvalidProject { diagnostics })
    }
}

fn qicut_sync_compound_timeline_durations(
    project: &mut QiCutProject,
) -> Result<Vec<String>, QiCutCoreError> {
    let mut updates = Vec::new();
    for composition in &project.compositions {
        let Some(sequence_id) = composition.timeline_sequence_id.as_deref() else {
            continue;
        };
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let duration_us = sequence
            .tracks
            .iter()
            .flat_map(|track| {
                track
                    .clips
                    .iter()
                    .filter_map(|clip| {
                        clip.timeline_duration_us()
                            .and_then(|duration| clip.start_us.checked_add(duration))
                    })
                    .chain(track.captions.iter().map(|cue| cue.end_us))
            })
            .max()
            .unwrap_or(0)
            .max(composition.duration_us);
        if duration_us > composition.duration_us {
            updates.push((composition.id.clone(), composition.duration_us, duration_us));
        }
    }
    let mut changed_ids = Vec::new();
    for (composition_id, previous_duration_us, duration_us) in updates {
        let composition = project
            .compositions
            .iter_mut()
            .find(|composition| composition.id == composition_id)
            .expect("compound composition was collected from the project");
        composition.duration_us = duration_us;
        changed_ids.push(composition_id.clone());
        for sequence in &mut project.sequences {
            for track in &mut sequence.tracks {
                for clip in &mut track.clips {
                    if matches!(&clip.source, QiCutClipSource::Composition { composition_id: id } if id == &composition_id)
                        && clip.source_in_us == 0
                        && clip.source_out_us == previous_duration_us
                        && clip.playback_rate == QiCutRational::ONE
                    {
                        clip.source_out_us = duration_us;
                        changed_ids.push(clip.id.clone());
                        changed_ids.push(track.id.clone());
                    }
                }
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_files_equal(left: &Path, right: &Path) -> Result<bool, QiCutCoreError> {
    let mut left_file = fs::File::open(left)?;
    let mut right_file = fs::File::open(right)?;
    let mut left_buffer = [0_u8; 64 * 1024];
    let mut right_buffer = [0_u8; 64 * 1024];
    loop {
        let left_count = left_file.read(&mut left_buffer)?;
        let right_count = right_file.read(&mut right_buffer)?;
        if left_count != right_count || left_buffer[..left_count] != right_buffer[..right_count] {
            return Ok(false);
        }
        if left_count == 0 {
            return Ok(true);
        }
    }
}

fn atomic_write_project(path: &Path, project: &QiCutProject) -> Result<(), QiCutCoreError> {
    qicut_atomic_write_json(path, project)
}

// Batch the serializer's token-sized writes before syncing and replacing the file.
// Explicit flushing propagates delayed I/O failures to the transaction caller.
fn qicut_write_json_buffered<T: Serialize>(
    sink: impl Write,
    value: &T,
    compact: bool,
) -> Result<(), QiCutCoreError> {
    let mut writer = std::io::BufWriter::with_capacity(128 * 1024, sink);
    if compact {
        serde_json::to_writer(&mut writer, value)?;
    } else {
        serde_json::to_writer_pretty(&mut writer, value)?;
    }
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod qicut_storage_tests {
    use super::*;

    #[test]
    fn qicut_recovery_replaces_previously_decoded_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("QiCut.project.json");
        let base = QiCutProject::empty("test", "Before");
        atomic_write_project(&path, &base).unwrap();
        let mut candidate = base.clone();
        candidate.name = "After".into();
        candidate.revision += 1;
        let mut history = qicut_load_history(&path, &candidate).unwrap();
        history.undo_stack.push(base.clone());
        let journal = QiCutTransactionJournal {
            schema_version: QICUT_TRANSACTION_SCHEMA_VERSION,
            base_project: base,
            candidate_project: candidate.clone(),
            history,
        };
        let transaction = qicut_transaction_path(&path);
        qicut_atomic_write_json(&transaction, &journal).unwrap();
        assert_eq!(fs::read_to_string(&transaction).unwrap().lines().count(), 1);
        let store = QiCutProjectStore::open(&path).unwrap();
        assert_eq!(store.snapshot().unwrap(), candidate);
        assert!(!transaction.exists());
        assert_eq!(store.history_state().unwrap().undo_depth, 1);
        assert_eq!(
            fs::read_to_string(qicut_history_path(&path))
                .unwrap()
                .lines()
                .count(),
            1
        );
        assert!(fs::read_to_string(path).unwrap().lines().count() > 1);
    }

    #[test]
    fn qicut_legacy_and_future_schema_checks_survive_direct_decode() {
        let mut value = serde_json::to_value(QiCutProject::empty("test", "Legacy")).unwrap();
        value["schema_version"] = serde_json::json!(QICUT_SCHEMA_VERSION + 1);
        assert!(qicut_migrate_legacy_project_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
        value.as_object_mut().unwrap().remove("schema_version");
        value.as_object_mut().unwrap().remove("revision");
        let (project, version, changes) =
            qicut_migrate_legacy_project_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(version, 0);
        assert_eq!(project.revision, 0);
        assert!(!changes.is_empty());
    }

    #[derive(Default)]
    struct QiCutSink {
        bytes: Vec<u8>,
        writes: usize,
        fail_flush: bool,
    }

    impl Write for QiCutSink {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.writes += 1;
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            if self.fail_flush {
                return Err(std::io::Error::other("flush failed"));
            }
            Ok(())
        }
    }

    #[test]
    fn qicut_large_history_batches_writes_without_changing_bytes() {
        let history = vec![serde_json::json!({"name":"剪辑", "frames":[1,2,3]}); 10000];
        let mut original = QiCutSink::default();
        serde_json::to_writer_pretty(&mut original, &history).unwrap();
        original.write_all(b"\n").unwrap();
        let mut buffered = QiCutSink::default();
        qicut_write_json_buffered(&mut buffered, &history, false).unwrap();
        assert_eq!(original.bytes, buffered.bytes);
        assert!(buffered.writes > 1 && buffered.writes * 100 < original.writes);
        println!(
            "{} bytes, {} writes reduced to {}",
            buffered.bytes.len(),
            original.writes,
            buffered.writes
        );
    }

    #[test]
    fn qicut_storage_propagates_flush_errors_before_commit() {
        let sink = QiCutSink {
            fail_flush: true,
            ..Default::default()
        };
        assert!(matches!(
            qicut_write_json_buffered(sink, &42, true),
            Err(QiCutCoreError::Io(_))
        ));
    }
}

fn qicut_atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), QiCutCoreError> {
    let parent = path.parent().ok_or(QiCutCoreError::InvalidManifestName)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    // Journals and undo stacks duplicate large snapshots. Only the editable
    // manifest and human-readable reports need pretty printing.
    let compact = matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(QICUT_HISTORY_FILE_NAME | QICUT_TRANSACTION_FILE_NAME)
    );
    qicut_write_json_buffered(temporary.as_file_mut(), value, compact)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| QiCutCoreError::Io(error.error))?;
    Ok(())
}

#[derive(Clone)]
struct QiCutClipBatchTarget {
    sequence_index: usize,
    track_index: usize,
    clip_index: usize,
    sequence_id: String,
    track_id: String,
    clip_id: String,
}

fn qicut_clip_batch_targets(
    project: &QiCutProject,
    clip_ids: &[String],
    color_operation: &str,
) -> Result<Vec<QiCutClipBatchTarget>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > 1_024 {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "a {color_operation} batch edit must target between 1 and 1024 clips"
        )));
    }
    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut targets = Vec::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        if !requested_ids.insert(clip_id.clone()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "duplicate {color_operation} target: {clip_id}"
            )));
        }
        let mut location = None;
        for (sequence_index, sequence) in project.sequences.iter().enumerate() {
            for (track_index, track) in sequence.tracks.iter().enumerate() {
                if let Some(clip_index) = track.clips.iter().position(|clip| clip.id == *clip_id) {
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "{color_operation} cannot edit locked track {}",
                            track.id
                        )));
                    }
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "{color_operation} requires video or overlay clips: {clip_id}"
                        )));
                    }
                    location = Some(QiCutClipBatchTarget {
                        sequence_index,
                        track_index,
                        clip_index,
                        sequence_id: sequence.id.clone(),
                        track_id: track.id.clone(),
                        clip_id: clip_id.clone(),
                    });
                    break;
                }
            }
            if location.is_some() {
                break;
            }
        }
        targets.push(location.ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?);
    }
    Ok(targets)
}

fn qicut_clip_batch_changed_ids(targets: &[QiCutClipBatchTarget]) -> Vec<String> {
    let mut seen_changed_ids = BTreeSet::new();
    let mut changed_ids = Vec::with_capacity(targets.len().saturating_mul(3));
    for target in targets {
        for id in [&target.sequence_id, &target.track_id, &target.clip_id] {
            if seen_changed_ids.insert(id.clone()) {
                changed_ids.push(id.clone());
            }
        }
    }
    changed_ids
}

fn qicut_set_clips_enabled(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    enabled: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip enable batch must target 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut seen_ids = HashSet::with_capacity(clip_ids.len());
    let mut targets = Vec::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        if !seen_ids.insert(clip_id.clone()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "duplicate clip enable target: {clip_id}"
            )));
        }
        let mut location = None;
        for (sequence_index, sequence) in project.sequences.iter().enumerate() {
            for (track_index, track) in sequence.tracks.iter().enumerate() {
                if let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id) {
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "clip enable batch cannot edit locked track {}",
                            track.id
                        )));
                    }
                    location = Some((
                        sequence_index,
                        track_index,
                        clip_index,
                        sequence.id.clone(),
                        track.id.clone(),
                        clip_id.clone(),
                    ));
                    break;
                }
            }
            if location.is_some() {
                break;
            }
        }
        targets.push(location.ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?);
    }

    let mut changed_ids = Vec::with_capacity(targets.len().saturating_mul(3));
    let mut seen_changed_ids = HashSet::with_capacity(targets.len().saturating_mul(3));
    for (sequence_index, track_index, clip_index, sequence_id, track_id, clip_id) in targets {
        project.sequences[sequence_index].tracks[track_index].clips[clip_index].enabled = enabled;
        for id in [sequence_id, track_id, clip_id] {
            if seen_changed_ids.insert(id.clone()) {
                changed_ids.push(id);
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_set_clip_color_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    color_operation: &str,
    update: impl Fn(&mut QiCutClip),
) -> Result<Vec<String>, QiCutCoreError> {
    let targets = qicut_clip_batch_targets(project, &clip_ids, color_operation)?;
    let changed_ids = qicut_clip_batch_changed_ids(&targets);
    for target in targets {
        update(
            &mut project.sequences[target.sequence_index].tracks[target.track_index].clips
                [target.clip_index],
        );
    }
    Ok(changed_ids)
}

fn qicut_color_curve_effect_matches(effect: &QiCutEffect, curve_kind: QiCutColorCurveKind) -> bool {
    matches!(
        (effect, curve_kind),
        (QiCutEffect::RgbCurves { .. }, QiCutColorCurveKind::Rgb)
            | (QiCutEffect::HueCurves { .. }, QiCutColorCurveKind::Hue)
    )
}

fn qicut_color_curve_effect_index_from_end(
    effects: &[QiCutEffect],
    curve_kind: QiCutColorCurveKind,
    curve_ordinal_from_end: u32,
) -> Option<usize> {
    effects
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, effect)| qicut_color_curve_effect_matches(effect, curve_kind))
        .nth(curve_ordinal_from_end as usize)
        .map(|(index, _)| index)
}

fn qicut_replace_color_curve_points(
    effect: &mut QiCutEffect,
    channel: QiCutColorCurveChannel,
    points: &[[f64; 2]],
) -> bool {
    match (effect, channel) {
        (QiCutEffect::RgbCurves { master, .. }, QiCutColorCurveChannel::RgbMaster) => {
            *master = points.to_vec();
        }
        (QiCutEffect::RgbCurves { red, .. }, QiCutColorCurveChannel::RgbRed) => {
            *red = points.to_vec();
        }
        (QiCutEffect::RgbCurves { green, .. }, QiCutColorCurveChannel::RgbGreen) => {
            *green = points.to_vec();
        }
        (QiCutEffect::RgbCurves { blue, .. }, QiCutColorCurveChannel::RgbBlue) => {
            *blue = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::HueHue) => {
            curves.hue_hue = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::HueSat) => {
            curves.hue_sat = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::HueLum) => {
            curves.hue_lum = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::LumSat) => {
            curves.lum_sat = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::SatSat) => {
            curves.sat_sat = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::LumLum) => {
            curves.lum_lum = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::SatLum) => {
            curves.sat_lum = points.to_vec();
        }
        (QiCutEffect::HueCurves { curves }, QiCutColorCurveChannel::HueFx) => {
            curves.hue_fx = points.to_vec();
        }
        _ => return false,
    }
    true
}

fn qicut_add_clip_color_curve_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    curve_kind: QiCutColorCurveKind,
) -> Result<Vec<String>, QiCutCoreError> {
    let targets = qicut_clip_batch_targets(project, &clip_ids, "color curve add")?;
    for target in &targets {
        let clip = &project.sequences[target.sequence_index].tracks[target.track_index].clips
            [target.clip_index];
        if clip.visual.effects.len() >= 64 {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip {} already has the maximum of 64 effects",
                clip.id
            )));
        }
    }
    let changed_ids = qicut_clip_batch_changed_ids(&targets);
    for target in targets {
        let clip = &mut project.sequences[target.sequence_index].tracks[target.track_index].clips
            [target.clip_index];
        clip.visual.effects.push(match curve_kind {
            QiCutColorCurveKind::Rgb => QiCutEffect::qicut_identity_rgb_curves(),
            QiCutColorCurveKind::Hue => QiCutEffect::qicut_identity_hue_curves(),
        });
    }
    Ok(changed_ids)
}

fn qicut_patch_clip_color_curve_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    curve_ordinal_from_end: u32,
    channel: QiCutColorCurveChannel,
    points: Vec<[f64; 2]>,
) -> Result<Vec<String>, QiCutCoreError> {
    if curve_ordinal_from_end >= 64 {
        return Err(QiCutCoreError::InvalidOperation(
            "curve_ordinal_from_end must be between 0 and 63".to_owned(),
        ));
    }
    if !(2..=32).contains(&points.len()) {
        return Err(QiCutCoreError::InvalidOperation(
            "a curve patch must contain 2-32 control points".to_owned(),
        ));
    }
    let curve_kind = channel.qicut_curve_kind();
    let mut probe = match curve_kind {
        QiCutColorCurveKind::Rgb => QiCutEffect::qicut_identity_rgb_curves(),
        QiCutColorCurveKind::Hue => QiCutEffect::qicut_identity_hue_curves(),
    };
    if !qicut_replace_color_curve_points(&mut probe, channel, &points)
        || !qicut_effect_is_valid(&probe)
    {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "control points are invalid for the {channel:?} curve"
        )));
    }

    let targets = qicut_clip_batch_targets(project, &clip_ids, "color curve patch")?;
    let mut effect_indices = Vec::with_capacity(targets.len());
    for target in &targets {
        let clip = &project.sequences[target.sequence_index].tracks[target.track_index].clips
            [target.clip_index];
        let Some(effect_index) = qicut_color_curve_effect_index_from_end(
            &clip.visual.effects,
            curve_kind,
            curve_ordinal_from_end,
        ) else {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip {} does not contain color curve ordinal {curve_ordinal_from_end} from the end",
                clip.id
            )));
        };
        let mut candidate = clip.visual.effects[effect_index].clone();
        if !qicut_replace_color_curve_points(&mut candidate, channel, &points)
            || !qicut_effect_is_valid(&candidate)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "control points are invalid for clip {}'s {channel:?} curve",
                clip.id
            )));
        }
        effect_indices.push(effect_index);
    }

    let changed_ids = qicut_clip_batch_changed_ids(&targets);
    for (target, effect_index) in targets.into_iter().zip(effect_indices) {
        let clip = &mut project.sequences[target.sequence_index].tracks[target.track_index].clips
            [target.clip_index];
        if !qicut_replace_color_curve_points(
            &mut clip.visual.effects[effect_index],
            channel,
            &points,
        ) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip {} no longer has the requested curve channel",
                clip.id
            )));
        }
    }
    Ok(changed_ids)
}

fn qicut_patch_clip_color_adjust_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    field: QiCutColorAdjustField,
    value: f64,
) -> Result<Vec<String>, QiCutCoreError> {
    let (minimum, maximum) = match field {
        QiCutColorAdjustField::Temperature
        | QiCutColorAdjustField::Tint
        | QiCutColorAdjustField::Contrast
        | QiCutColorAdjustField::Highlights
        | QiCutColorAdjustField::Shadows
        | QiCutColorAdjustField::Saturation => (-100.0, 100.0),
        QiCutColorAdjustField::Exposure => (-4.0, 4.0),
    };
    if !value.is_finite() || !(minimum..=maximum).contains(&value) {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "color adjustment field {field:?} must be finite and within {minimum}..={maximum}"
        )));
    }
    qicut_set_clip_color_batch(
        project,
        clip_ids,
        "color adjustment patch",
        |clip| match field {
            QiCutColorAdjustField::Temperature => clip.visual.color_adjust.temperature = value,
            QiCutColorAdjustField::Tint => clip.visual.color_adjust.tint = value,
            QiCutColorAdjustField::Exposure => clip.visual.color_adjust.exposure = value,
            QiCutColorAdjustField::Contrast => clip.visual.color_adjust.contrast = value,
            QiCutColorAdjustField::Highlights => clip.visual.color_adjust.highlights = value,
            QiCutColorAdjustField::Shadows => clip.visual.color_adjust.shadows = value,
            QiCutColorAdjustField::Saturation => clip.visual.color_adjust.saturation = value,
        },
    )
}

fn qicut_patch_clip_color_wheels_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    patch: QiCutColorWheelsPatch,
) -> Result<Vec<String>, QiCutCoreError> {
    let zones = [
        ("shadows", patch.shadows, 0.2, 1.8),
        ("midtones", patch.midtones, 0.1, 1.9),
        ("highlights", patch.highlights, 0.2, 1.8),
    ];
    let mut has_value = false;
    for (zone, zone_patch, minimum, maximum) in zones {
        let Some(zone_patch) = zone_patch else {
            continue;
        };
        let values = [
            zone_patch.red,
            zone_patch.green,
            zone_patch.blue,
            zone_patch.master,
        ];
        if values.iter().all(Option::is_none) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "color wheel patch for {zone} must set at least one channel"
            )));
        }
        for value in values.into_iter().flatten() {
            has_value = true;
            if !value.is_finite() || !(minimum..=maximum).contains(&value) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "color wheel patch for {zone} must be finite and within {minimum}..={maximum}"
                )));
            }
        }
    }
    if !has_value {
        return Err(QiCutCoreError::InvalidOperation(
            "a color wheel patch must set at least one channel".to_owned(),
        ));
    }

    qicut_set_clip_color_batch(project, clip_ids, "color wheel patch", |clip| {
        let apply = |wheel: &mut QiCutColorWheel, changes: QiCutColorWheelPatch| {
            if let Some(value) = changes.red {
                wheel.red = value;
            }
            if let Some(value) = changes.green {
                wheel.green = value;
            }
            if let Some(value) = changes.blue {
                wheel.blue = value;
            }
            if let Some(value) = changes.master {
                wheel.master = value;
            }
        };
        if let Some(changes) = patch.shadows {
            apply(&mut clip.visual.color_wheels.shadows, changes);
        }
        if let Some(changes) = patch.midtones {
            apply(&mut clip.visual.color_wheels.midtones, changes);
        }
        if let Some(changes) = patch.highlights {
            apply(&mut clip.visual.color_wheels.highlights, changes);
        }
    })
}
fn qicut_apply_openfilm_filter_batch(
    project: &mut QiCutProject,
    clip_ids: Vec<String>,
    filter_effect: QiCutEffect,
) -> Result<Vec<String>, QiCutCoreError> {
    if !matches!(&filter_effect, QiCutEffect::OpenFilmFilter { .. }) {
        return Err(QiCutCoreError::InvalidOperation(
            "batch preset application requires a self-contained OpenFilm filter".to_owned(),
        ));
    }
    if clip_ids.is_empty() || clip_ids.len() > 1_024 {
        return Err(QiCutCoreError::InvalidOperation(
            "an OpenFilm filter batch must target between 1 and 1024 clips".to_owned(),
        ));
    }

    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut targets = Vec::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        if !requested_ids.insert(clip_id.clone()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "duplicate OpenFilm filter target: {clip_id}"
            )));
        }
        let mut location = None;
        for (sequence_index, sequence) in project.sequences.iter().enumerate() {
            for (track_index, track) in sequence.tracks.iter().enumerate() {
                if let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id) {
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "OpenFilm filters cannot edit locked track {}",
                            track.id
                        )));
                    }
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "OpenFilm filters require video or overlay clips: {clip_id}"
                        )));
                    }
                    let clip = &track.clips[clip_index];
                    match &clip.source {
                        QiCutClipSource::Asset { asset_id } => {
                            let asset =
                                project
                                    .assets
                                    .iter()
                                    .find(|asset| asset.id == *asset_id)
                                    .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                            if asset.kind == QiCutAssetKind::Audio {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "OpenFilm filters require video or image assets: {clip_id}"
                                )));
                            }
                        }
                        QiCutClipSource::Composition { composition_id } => {
                            if !project
                                .compositions
                                .iter()
                                .any(|composition| composition.id == *composition_id)
                            {
                                return Err(QiCutCoreError::NotFound(composition_id.clone()));
                            }
                        }
                    }
                    if clip.visual.effects.len() >= 64 {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "clip already has the maximum of 64 effects: {clip_id}"
                        )));
                    }
                    location = Some((
                        sequence_index,
                        track_index,
                        clip_index,
                        sequence.id.clone(),
                        track.id.clone(),
                        clip_id.clone(),
                    ));
                    break;
                }
            }
            if location.is_some() {
                break;
            }
        }
        targets.push(location.ok_or(QiCutCoreError::NotFound(clip_id))?);
    }

    let mut seen_changed_ids = BTreeSet::new();
    let mut changed_ids = Vec::with_capacity(targets.len().saturating_mul(3));
    for (sequence_index, track_index, clip_index, sequence_id, track_id, clip_id) in targets {
        project.sequences[sequence_index].tracks[track_index].clips[clip_index]
            .visual
            .effects
            .push(filter_effect.clone());
        for id in [sequence_id, track_id, clip_id] {
            if seen_changed_ids.insert(id.clone()) {
                changed_ids.push(id);
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_upsert_keyframe_at(keyframes: &mut Vec<QiCutKeyframe>, keyframe: QiCutKeyframe) {
    if let Some(existing) = keyframes
        .iter_mut()
        .find(|existing| existing.at_us == keyframe.at_us)
    {
        *existing = keyframe;
    } else {
        keyframes.push(keyframe);
    }
    keyframes.sort_by_key(|frame| frame.at_us);
}

fn qicut_remove_keyframe_at(keyframes: &mut Vec<QiCutKeyframe>, at_us: u64) -> bool {
    let Some(index) = keyframes
        .iter()
        .position(|keyframe| keyframe.at_us == at_us)
    else {
        return false;
    };
    keyframes.remove(index);
    true
}

fn apply_command(
    project: &mut QiCutProject,
    command: QiCutEditCommand,
) -> Result<Vec<String>, QiCutCoreError> {
    match command {
        QiCutEditCommand::Undo | QiCutEditCommand::Redo => Err(QiCutCoreError::InvalidOperation(
            "history commands must run through the project store".to_owned(),
        )),
        QiCutEditCommand::ReplaceProjectSnapshot { snapshot } => {
            if snapshot.project_id != project.project_id {
                return Err(QiCutCoreError::InvalidOperation(
                    "a project version can only restore into its original project".to_owned(),
                ));
            }
            let project_id = project.project_id.clone();
            let revision = project.revision;
            *project = *snapshot;
            project.project_id = project_id.clone();
            project.revision = revision;
            Ok(vec![project_id])
        }
        QiCutEditCommand::ReplaceProjectContent {
            assets,
            fonts,
            luts,
            sequences,
            compositions,
        } => {
            project.assets = assets;
            for font in fonts {
                if !project.fonts.iter().any(|existing| existing.id == font.id) {
                    project.fonts.push(font);
                }
            }
            project.luts = luts;
            project.color_management = Default::default();
            project.sequences = sequences;
            project.compositions = compositions;
            project.transitions.clear();
            project.canvases.clear();
            let canvas_id = (1..=1_000_000_u32)
                .map(|index| format!("canvas_import_{index}"))
                .find(|candidate| !qicut_project_contains_id(project, candidate))
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "could not assign a unique Canvas board ID".to_owned(),
                    )
                })?;
            project
                .canvases
                .push(QiCutCanvasBoard::empty(canvas_id, "Canvas 1"));
            project.review_annotations.clear();
            Ok(vec![project.project_id.clone()])
        }
        QiCutEditCommand::CreateSequence { sequence } => {
            let sequence_id = sequence.id.clone();
            if qicut_project_contains_id(project, &sequence_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {sequence_id}"
                )));
            }
            project.sequences.push(sequence);
            Ok(vec![sequence_id])
        }
        QiCutEditCommand::UpdateSequence {
            sequence_id,
            name,
            width,
            height,
            frame_rate,
            audio_sample_rate,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            sequence.name = name;
            sequence.width = width;
            sequence.height = height;
            sequence.frame_rate = frame_rate;
            sequence.audio_sample_rate = audio_sample_rate;
            Ok(vec![sequence_id])
        }
        QiCutEditCommand::ReframeSequence {
            sequence_id,
            width,
            height,
        } => {
            qicut_sequence_reframe::qicut_reframe_sequence(project, &sequence_id, width, height)
                .map_err(QiCutCoreError::InvalidOperation)?;
            Ok(vec![sequence_id])
        }
        QiCutEditCommand::DeleteSequence { sequence_id } => {
            if project.sequences.len() <= 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a project must retain at least one sequence".to_owned(),
                ));
            }
            let index = project
                .sequences
                .iter()
                .position(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let mut transition_changed_ids =
                qicut_timeline_transitions::qicut_remove_white_overlays_for_sequence(
                    project,
                    &sequence_id,
                )?;
            project.sequences.remove(index);
            let removed_annotation_ids = project
                .review_annotations
                .iter()
                .filter(|annotation| annotation.sequence_id == sequence_id)
                .flat_map(|annotation| {
                    std::iter::once(annotation.id.clone())
                        .chain(annotation.replies.iter().map(|reply| reply.id.clone()))
                })
                .collect::<Vec<_>>();
            project
                .review_annotations
                .retain(|annotation| annotation.sequence_id != sequence_id);
            project
                .transitions
                .retain(|transition| transition.sequence_id != sequence_id);
            transition_changed_ids.push(sequence_id);
            transition_changed_ids.extend(removed_annotation_ids);
            Ok(transition_changed_ids)
        }
        QiCutEditCommand::RegisterAsset { asset } => {
            let changed_id = asset.id.clone();
            project.assets.push(asset);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::RegisterProjectFont { font } => {
            qicut_validate_project_asset_id(&font.id)?;
            if qicut_project_contains_id(project, &font.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    font.id
                )));
            }
            let changed_id = font.id.clone();
            project.fonts.push(font);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::RemoveProjectFont { font_id } => {
            qicut_validate_project_asset_id(&font_id)?;
            let index = project
                .fonts
                .iter()
                .position(|font| font.id == font_id)
                .ok_or_else(|| QiCutCoreError::NotFound(font_id.clone()))?;
            project.fonts.remove(index);
            Ok(vec![font_id])
        }
        QiCutEditCommand::RegisterAssets { assets } => {
            if assets.is_empty() || assets.len() > QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "media import batch must contain 1-{QICUT_EDIT_ASSET_IMPORT_BATCH_LIMIT} files"
                )));
            }
            let mut incoming_ids = HashSet::with_capacity(assets.len());
            for asset in &assets {
                qicut_validate_asset_id(&asset.id)?;
                if !incoming_ids.insert(asset.id.as_str())
                    || qicut_project_contains_id(project, &asset.id)
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset ID already exists or repeats in batch: {}",
                        asset.id
                    )));
                }
            }
            let changed_ids = assets.iter().map(|asset| asset.id.clone()).collect();
            project.assets.extend(assets);
            Ok(changed_ids)
        }
        QiCutEditCommand::ImportAssetsAndAddClips {
            assets,
            sequence_id,
            batches,
        } => {
            let mut changed_ids =
                apply_command(project, QiCutEditCommand::RegisterAssets { assets })?;
            changed_ids.extend(apply_command(
                project,
                QiCutEditCommand::AddClipsToTracks {
                    sequence_id,
                    batches,
                },
            )?);
            Ok(changed_ids)
        }
        QiCutEditCommand::ImportAssetsAndPasteTimeline {
            assets,
            luts,
            compositions,
            sequences,
            transitions,
            fonts,
            sequence_id,
            clipboard,
            at_us,
            target_track_id,
            mode,
        } => {
            let mut changed_ids = if assets.is_empty() {
                Vec::new()
            } else {
                apply_command(project, QiCutEditCommand::RegisterAssets { assets })?
            };
            for lut in luts {
                changed_ids.extend(apply_command(
                    project,
                    QiCutEditCommand::RegisterLut { lut },
                )?);
            }
            for font in fonts {
                changed_ids.extend(apply_command(
                    project,
                    QiCutEditCommand::RegisterProjectFont { font },
                )?);
            }
            for sequence in sequences {
                changed_ids.extend(apply_command(
                    project,
                    QiCutEditCommand::CreateSequence { sequence },
                )?);
            }
            for composition in compositions {
                changed_ids.extend(apply_command(
                    project,
                    QiCutEditCommand::CreateComposition { composition },
                )?);
            }
            project.transitions.extend(transitions);
            changed_ids.extend(
                qicut_timeline_clipboard::qicut_apply_timeline_clipboard_paste(
                    project,
                    sequence_id,
                    clipboard,
                    at_us,
                    target_track_id,
                    mode,
                )?,
            );
            Ok(changed_ids)
        }
        QiCutEditCommand::ImportAssetsAndCommunityTracks {
            assets,
            sequence_id,
            anchor_track_id,
            position_us,
            mut tracks,
            compositions,
        } => {
            const COMMUNITY_TRACK_LIMIT: usize = 32;
            const COMMUNITY_COMPOSITION_LIMIT: usize = 256;
            if tracks.is_empty() || tracks.len() > COMMUNITY_TRACK_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(
                    "community template must add 1 to 32 video tracks".to_owned(),
                ));
            }
            if compositions.len() > COMMUNITY_COMPOSITION_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(
                    "community template may add at most 256 native compositions".to_owned(),
                ));
            }
            let mut changed_ids = if assets.is_empty() {
                Vec::new()
            } else {
                apply_command(project, QiCutEditCommand::RegisterAssets { assets })?
            };
            let mut reserved_ids = qicut_project_all_ids(project);
            let sequence_index = project
                .sequences
                .iter()
                .position(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let anchor_index = project.sequences[sequence_index]
                .tracks
                .iter()
                .position(|track| track.id == anchor_track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(anchor_track_id.clone()))?;
            let anchor = &project.sequences[sequence_index].tracks[anchor_index];
            if anchor.locked
                || !matches!(anchor.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "community templates require an unlocked video or overlay anchor track"
                        .to_owned(),
                ));
            }
            for mut composition in compositions {
                if composition.duration_us == 0
                    || composition.timeline_sequence_id.is_some()
                    || !composition.timeline_track_origins.is_empty()
                    || composition.layers.is_empty()
                    || !composition.provenance.as_ref().is_some_and(|provenance| {
                        provenance
                            .source
                            .starts_with("qicut://library/openfilm/community/")
                    })
                    || !reserved_ids.insert(composition.id.clone())
                {
                    return Err(QiCutCoreError::InvalidOperation(
                        "community template page must be a unique native composition with community provenance".to_owned(),
                    ));
                }
                for (layer_index, layer) in composition.layers.iter_mut().enumerate() {
                    let layer_id = (1..=1_000_000_u32)
                        .map(|suffix| {
                            format!("qicut_community_template_layer_{layer_index}_{suffix}")
                        })
                        .find(|candidate| reserved_ids.insert(candidate.clone()))
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "could not assign a unique community template layer ID".to_owned(),
                            )
                        })?;
                    layer.id = layer_id;
                    changed_ids.push(layer.id.clone());
                }
                changed_ids.push(composition.id.clone());
                project.compositions.push(composition);
            }
            for track in &mut tracks {
                if track.kind != QiCutTrackKind::Video
                    || track.clips.is_empty()
                    || !track.captions.is_empty()
                    || !reserved_ids.insert(track.id.clone())
                {
                    return Err(QiCutCoreError::InvalidOperation(
                        "community template tracks must have unique IDs and contain video clips"
                            .to_owned(),
                    ));
                }
                track.locked = false;
                for clip in &mut track.clips {
                    if !reserved_ids.insert(clip.id.clone()) {
                        return Err(QiCutCoreError::InvalidOperation(
                            "community template contains a duplicate clip ID".to_owned(),
                        ));
                    }
                    clip.start_us = position_us.checked_add(clip.start_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "community template start time exceeds the supported range".to_owned(),
                        )
                    })?;
                    if clip
                        .timeline_duration_us()
                        .is_none_or(|duration| clip.start_us.checked_add(duration).is_none())
                    {
                        return Err(QiCutCoreError::InvalidOperation(
                            "community template clip end time exceeds the supported range"
                                .to_owned(),
                        ));
                    }
                    changed_ids.push(clip.id.clone());
                }
                changed_ids.push(track.id.clone());
            }
            let sequence = &mut project.sequences[sequence_index];
            for (offset, track) in tracks.into_iter().enumerate() {
                sequence.tracks.insert(anchor_index + offset, track);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::ImportAssetAndFreezeFrame { asset, freeze } => {
            let asset_id = asset.id.clone();
            let mut changed_ids =
                apply_command(project, QiCutEditCommand::RegisterAsset { asset })?;
            changed_ids.extend(qicut_apply_freeze_frame_insert(project, &asset_id, freeze)?);
            Ok(changed_ids)
        }
        QiCutEditCommand::RemoveAsset { asset_id } => {
            qicut_validate_project_asset_id(&asset_id)?;
            let asset_index = project
                .assets
                .iter()
                .position(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            let reference_count = qicut_asset_reference_count(project, &asset_id);
            if reference_count > 0 {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "cannot remove asset {asset_id}: it is still referenced by {reference_count} timeline, composition, or Canvas item(s)"
                )));
            }
            project.assets.remove(asset_index);
            Ok(vec![asset_id])
        }
        QiCutEditCommand::RemoveAssets { asset_ids } => {
            const ASSET_REMOVE_BATCH_LIMIT: usize = 32;
            if asset_ids.is_empty() || asset_ids.len() > ASSET_REMOVE_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "asset removal batch must contain 1-{ASSET_REMOVE_BATCH_LIMIT} assets"
                )));
            }
            let mut requested = HashSet::with_capacity(asset_ids.len());
            for asset_id in &asset_ids {
                qicut_validate_project_asset_id(asset_id)?;
                if !requested.insert(asset_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset removal batch repeats ID: {asset_id}"
                    )));
                }
                if !project.assets.iter().any(|asset| asset.id == *asset_id) {
                    return Err(QiCutCoreError::NotFound(asset_id.clone()));
                }
                let reference_count = qicut_asset_reference_count(project, asset_id);
                if reference_count > 0 {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "cannot remove asset {asset_id}: it is still referenced by {reference_count} timeline, composition, or Canvas item(s)"
                    )));
                }
            }
            project
                .assets
                .retain(|asset| !requested.contains(asset.id.as_str()));
            Ok(asset_ids)
        }
        QiCutEditCommand::SetAssetMetadata {
            asset_id,
            mut metadata,
        } => {
            qicut_validate_project_asset_id(&asset_id)?;
            metadata.display_name = metadata.display_name.take().and_then(|name| {
                let name = name.trim().to_owned();
                (!name.is_empty()).then_some(name)
            });
            for tag in &mut metadata.tags {
                *tag = tag.trim().to_owned();
            }
            metadata
                .validate()
                .map_err(QiCutCoreError::InvalidOperation)?;
            let asset = project
                .assets
                .iter_mut()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            asset.metadata = metadata;
            Ok(vec![asset_id])
        }
        QiCutEditCommand::CreateMediaFolder { mut folder } => {
            folder.name = folder.name.trim().to_owned();
            folder
                .validate()
                .map_err(QiCutCoreError::InvalidOperation)?;
            if project.media_folders.len() >= qicut_project::QICUT_MEDIA_FOLDER_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "a project may contain at most {} media folders",
                    qicut_project::QICUT_MEDIA_FOLDER_LIMIT
                )));
            }
            if project
                .media_folders
                .iter()
                .any(|existing| existing.id == folder.id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "media folder ID already exists: {}",
                    folder.id
                )));
            }
            if let Some(parent_id) = folder.parent_id.as_ref()
                && !project
                    .media_folders
                    .iter()
                    .any(|existing| existing.id == *parent_id)
            {
                return Err(QiCutCoreError::NotFound(parent_id.clone()));
            }
            let id = folder.id.clone();
            project.media_folders.push(folder);
            Ok(vec![id])
        }
        QiCutEditCommand::RenameMediaFolder { folder_id, name } => {
            let folder = project
                .media_folders
                .iter_mut()
                .find(|folder| folder.id == folder_id)
                .ok_or_else(|| QiCutCoreError::NotFound(folder_id.clone()))?;
            let mut candidate = folder.clone();
            candidate.name = name.trim().to_owned();
            candidate
                .validate()
                .map_err(QiCutCoreError::InvalidOperation)?;
            folder.name = candidate.name;
            Ok(vec![folder_id])
        }
        QiCutEditCommand::MoveMediaFolder {
            folder_id,
            new_parent_id,
        } => {
            let folder_index = project
                .media_folders
                .iter()
                .position(|folder| folder.id == folder_id)
                .ok_or_else(|| QiCutCoreError::NotFound(folder_id.clone()))?;
            if let Some(parent_id) = new_parent_id.as_ref()
                && !project
                    .media_folders
                    .iter()
                    .any(|folder| folder.id == *parent_id)
            {
                return Err(QiCutCoreError::NotFound(parent_id.clone()));
            }
            let folder_name = project.media_folders[folder_index].name.clone();
            if project.media_folders.iter().any(|folder| {
                folder.id != *folder_id
                    && folder.parent_id.as_ref() == new_parent_id.as_ref()
                    && folder.name.trim().to_lowercase() == folder_name.trim().to_lowercase()
            }) {
                return Err(QiCutCoreError::InvalidOperation(
                    "a folder with this name already exists at the destination".to_owned(),
                ));
            }

            let folders_by_id = project
                .media_folders
                .iter()
                .map(|folder| (folder.id.as_str(), folder))
                .collect::<HashMap<_, _>>();
            let mut parent_depth = 0_usize;
            let mut ancestor = new_parent_id.as_deref();
            for _ in 0..qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT {
                let Some(ancestor_id) = ancestor else {
                    break;
                };
                if ancestor_id == folder_id {
                    return Err(QiCutCoreError::InvalidOperation(
                        "a folder cannot be moved into itself or one of its descendants".to_owned(),
                    ));
                }
                parent_depth = parent_depth.saturating_add(1);
                ancestor = folders_by_id
                    .get(ancestor_id)
                    .and_then(|folder| folder.parent_id.as_deref());
            }

            let mut subtree_depth = 1_usize;
            for candidate in &project.media_folders {
                let mut current = Some(candidate.id.as_str());
                let mut candidate_depth = 0_usize;
                for _ in 0..qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT {
                    if current == Some(folder_id.as_str()) {
                        subtree_depth = subtree_depth.max(candidate_depth.saturating_add(1));
                        break;
                    }
                    let Some(current_id) = current else {
                        break;
                    };
                    current = folders_by_id
                        .get(current_id)
                        .and_then(|folder| folder.parent_id.as_deref());
                    candidate_depth = candidate_depth.saturating_add(1);
                }
            }
            if parent_depth.saturating_add(subtree_depth)
                > qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "moving this folder would exceed the {}-level nesting limit",
                    qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT
                )));
            }

            project.media_folders[folder_index]
                .parent_id
                .clone_from(&new_parent_id);
            Ok(vec![folder_id.clone()])
        }
        QiCutEditCommand::DeleteMediaFolder { folder_id } => {
            let folder_index = project
                .media_folders
                .iter()
                .position(|folder| folder.id == folder_id)
                .ok_or_else(|| QiCutCoreError::NotFound(folder_id.clone()))?;
            if project
                .media_folders
                .iter()
                .any(|folder| folder.parent_id.as_ref() == Some(&folder_id))
                || project
                    .assets
                    .iter()
                    .any(|asset| asset.folder_id.as_ref() == Some(&folder_id))
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "move the folder's assets and child folders before deleting it".to_owned(),
                ));
            }
            project.media_folders.remove(folder_index);
            Ok(vec![folder_id])
        }
        QiCutEditCommand::MoveAssetsToMediaFolder {
            asset_ids,
            folder_id,
        } => {
            const MEDIA_FOLDER_MOVE_LIMIT: usize = 256;
            if asset_ids.is_empty() || asset_ids.len() > MEDIA_FOLDER_MOVE_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "media folder assignment must contain 1-{MEDIA_FOLDER_MOVE_LIMIT} assets"
                )));
            }
            if let Some(folder_id) = folder_id.as_ref()
                && !project
                    .media_folders
                    .iter()
                    .any(|folder| folder.id == *folder_id)
            {
                return Err(QiCutCoreError::NotFound(folder_id.clone()));
            }
            let mut unique = HashSet::with_capacity(asset_ids.len());
            for asset_id in &asset_ids {
                qicut_validate_project_asset_id(asset_id)?;
                if !unique.insert(asset_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media folder assignment repeats asset ID: {asset_id}"
                    )));
                }
                if !project.assets.iter().any(|asset| asset.id == *asset_id) {
                    return Err(QiCutCoreError::NotFound(asset_id.clone()));
                }
            }
            for asset in &mut project.assets {
                if unique.contains(asset.id.as_str()) {
                    asset.folder_id.clone_from(&folder_id);
                }
            }
            Ok(asset_ids)
        }
        QiCutEditCommand::SetAssetMediaProbe {
            asset_id,
            media_probe,
            duration_us,
            media_dimensions,
        } => {
            qicut_validate_project_asset_id(&asset_id)?;
            media_probe
                .validate()
                .map_err(QiCutCoreError::InvalidOperation)?;
            let asset = project
                .assets
                .iter_mut()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            let has_expected_stream = match asset.kind {
                QiCutAssetKind::Video | QiCutAssetKind::Image => {
                    !media_probe.video_streams.is_empty()
                }
                QiCutAssetKind::Audio => !media_probe.audio_streams.is_empty(),
            };
            if !has_expected_stream {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "the refreshed probe no longer contains the registered {:?} stream for asset {asset_id}",
                    asset.kind
                )));
            }
            asset.media_probe = Some(media_probe);
            asset.duration_us = duration_us;
            asset.media_dimensions = media_dimensions;
            Ok(vec![asset_id])
        }
        QiCutEditCommand::RegisterLut { lut } => {
            if qicut_project_contains_id(project, &lut.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    lut.id
                )));
            }
            let changed_id = lut.id.clone();
            project.luts.push(lut);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::SetProjectOutputColorTransform { lut_id } => {
            if let Some(lut_id) = lut_id.as_ref()
                && !project.luts.iter().any(|lut| lut.id == *lut_id)
            {
                return Err(QiCutCoreError::NotFound(lut_id.clone()));
            }
            project.color_management.output_transform_lut_id = lut_id.clone();
            Ok(vec![project.project_id.clone()])
        }
        QiCutEditCommand::SetColorGradeLayer { layer } => {
            if let Some(index) = project
                .color_grade_layers
                .iter()
                .position(|existing| existing.id == layer.id)
            {
                project.color_grade_layers[index] = layer.clone();
            } else {
                if qicut_project_contains_id(project, &layer.id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists: {}",
                        layer.id
                    )));
                }
                project.color_grade_layers.push(layer.clone());
            }
            Ok(vec![layer.id])
        }
        QiCutEditCommand::CreateColorGradeLayerAndAttach { layer, clip_ids } => {
            if clip_ids.is_empty() || clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "shared color-grade creation requires 1-1024 clip IDs".to_owned(),
                ));
            }
            if qicut_project_contains_id(project, &layer.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    layer.id
                )));
            }
            let mut seen = HashSet::with_capacity(clip_ids.len());
            for clip_id in &clip_ids {
                if !seen.insert(clip_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate shared color-grade target: {clip_id}"
                    )));
                }
                let target = project
                    .sequences
                    .iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .find_map(|track| {
                        track
                            .clips
                            .iter()
                            .find(|clip| clip.id == *clip_id)
                            .map(|clip| (track, clip))
                    })
                    .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                if target.0.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        target.0.id
                    )));
                }
                if !matches!(
                    target.0.kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "shared color grades require video or overlay clips: {clip_id}"
                    )));
                }
                if target.1.visual.color_grade_layer_ids.len() >= 64 {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "clip already has the maximum number of shared color grades: {clip_id}"
                    )));
                }
            }

            let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3 + 1);
            changed_ids.push(layer.id.clone());
            project.color_grade_layers.push(layer.clone());
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        continue;
                    }
                    for clip in &mut track.clips {
                        if seen.contains(clip.id.as_str()) {
                            clip.visual.color_grade_layer_ids.push(layer.id.clone());
                            changed_ids.extend([
                                sequence.id.clone(),
                                track.id.clone(),
                                clip.id.clone(),
                            ]);
                        }
                    }
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::DetachColorGradeLayerPreserving { clip_ids, layer_id } => {
            if clip_ids.is_empty() || clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "shared color-grade detach requires 1-1024 clip IDs".to_owned(),
                ));
            }
            let grade = project
                .color_grade_layers
                .iter()
                .find(|layer| layer.id == layer_id)
                .map(|layer| layer.grade.clone())
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            let mut seen = HashSet::with_capacity(clip_ids.len());
            for clip_id in &clip_ids {
                if !seen.insert(clip_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate shared color-grade target: {clip_id}"
                    )));
                }
                let target = project
                    .sequences
                    .iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .find_map(|track| {
                        track
                            .clips
                            .iter()
                            .find(|clip| clip.id == *clip_id)
                            .map(|clip| (track, clip))
                    })
                    .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                if target.0.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        target.0.id
                    )));
                }
                if !matches!(
                    target.0.kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "shared color grades require video or overlay clips: {clip_id}"
                    )));
                }
                if target.1.visual.color_grade_layer_ids.last() != Some(&layer_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "detach '{layer_id}' from the last shared-grade position to preserve order: {clip_id}"
                    )));
                }
                if target.1.visual.color_adjust != Default::default()
                    || *target.1.visual.color_wheels != Default::default()
                    || !target.1.visual.effects.is_empty()
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "clip-local grading must be empty before preserving a shared-grade detach: {clip_id}"
                    )));
                }
            }

            let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3);
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        continue;
                    }
                    for clip in &mut track.clips {
                        if !seen.contains(clip.id.as_str()) {
                            continue;
                        }
                        clip.visual.color_adjust = grade.color_adjust.clone();
                        *clip.visual.color_wheels = grade.color_wheels;
                        clip.visual.effects = grade.color_effects.clone();
                        clip.visual.color_grade_layer_ids.pop();
                        changed_ids.extend([
                            sequence.id.clone(),
                            track.id.clone(),
                            clip.id.clone(),
                        ]);
                    }
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::RemoveColorGradeLayer { layer_id } => {
            if project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .any(|clip| clip.visual.color_grade_layer_ids.contains(&layer_id))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "shared color-grade layer is still attached to clips: {layer_id}"
                )));
            }
            let index = project
                .color_grade_layers
                .iter()
                .position(|layer| layer.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            project.color_grade_layers.remove(index);
            Ok(vec![layer_id])
        }
        QiCutEditCommand::SetClipsColorGradeLayer {
            clip_ids,
            layer_id,
            attached,
        } => {
            if clip_ids.is_empty() || clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "shared color-grade operations require 1-1024 clip IDs".to_owned(),
                ));
            }
            if !project
                .color_grade_layers
                .iter()
                .any(|layer| layer.id == layer_id)
            {
                return Err(QiCutCoreError::NotFound(layer_id));
            }
            let mut seen = HashSet::with_capacity(clip_ids.len());
            for clip_id in &clip_ids {
                if !seen.insert(clip_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate shared color-grade target: {clip_id}"
                    )));
                }
                let target = project
                    .sequences
                    .iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .find_map(|track| {
                        track
                            .clips
                            .iter()
                            .find(|clip| clip.id == *clip_id)
                            .map(|clip| (track, clip))
                    })
                    .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                if target.0.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        target.0.id
                    )));
                }
                if !matches!(
                    target.0.kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "shared color grades require video or overlay clips: {clip_id}"
                    )));
                }
            }

            let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3);
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        continue;
                    }
                    for clip in &mut track.clips {
                        if !seen.contains(clip.id.as_str()) {
                            continue;
                        }
                        let was_attached = clip
                            .visual
                            .color_grade_layer_ids
                            .iter()
                            .any(|existing| existing == &layer_id);
                        if attached && !was_attached {
                            clip.visual.color_grade_layer_ids.push(layer_id.clone());
                        } else if !attached && was_attached {
                            clip.visual
                                .color_grade_layer_ids
                                .retain(|existing| existing != &layer_id);
                        } else {
                            continue;
                        }
                        changed_ids.extend([
                            sequence.id.clone(),
                            track.id.clone(),
                            clip.id.clone(),
                        ]);
                    }
                }
            }
            if changed_ids.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "shared color-grade membership is already in the requested state".to_owned(),
                ));
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::RemoveLut { lut_id } => {
            if project.color_management.output_transform_lut_id.as_ref() == Some(&lut_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "LUT is still used as the project output color transform: {lut_id}"
                )));
            }
            if project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .flat_map(|clip| &clip.visual.effects)
                .any(|effect| matches!(effect, QiCutEffect::Lut3d { lut_id: used } | QiCutEffect::ColorInputTransform { lut_id: used } | QiCutEffect::ColorOutputTransform { lut_id: used } if used == &lut_id))
                || project.color_grade_layers.iter().any(|layer| {
                    layer.grade.color_effects.iter().any(
                        |effect| matches!(effect, QiCutEffect::Lut3d { lut_id: used } if used == &lut_id),
                    )
                })
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "3D LUT is still used by one or more clips: {lut_id}"
                )));
            }
            let index = project
                .luts
                .iter()
                .position(|lut| lut.id == lut_id)
                .ok_or_else(|| QiCutCoreError::NotFound(lut_id.clone()))?;
            project.luts.remove(index);
            Ok(vec![lut_id])
        }
        QiCutEditCommand::RelinkAsset {
            asset_id,
            relative_path,
            kind,
            duration_us,
            media_dimensions,
            media_probe,
        } => {
            let asset = project
                .assets
                .iter_mut()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            if asset.kind != kind {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "replacement media kind must remain {:?} for asset {asset_id}",
                    asset.kind
                )));
            }
            asset.relative_path = relative_path;
            asset.duration_us = duration_us;
            asset.linked_source_path = None;
            asset.media_dimensions = media_dimensions;
            asset.media_probe = media_probe;
            Ok(vec![asset_id])
        }
        QiCutEditCommand::RelinkLinkedAsset {
            asset_id,
            relative_path,
            source_path,
            kind,
            duration_us,
            media_dimensions,
            media_probe,
        } => {
            let asset = project
                .assets
                .iter_mut()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            if asset.kind != kind {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "replacement media kind must remain {:?} for asset {asset_id}",
                    asset.kind
                )));
            }
            asset.relative_path = relative_path;
            asset.linked_source_path = Some(source_path);
            asset.duration_us = duration_us;
            asset.media_dimensions = media_dimensions;
            asset.media_probe = media_probe;
            Ok(vec![asset_id])
        }
        QiCutEditCommand::RelinkLinkedAssets { relinks } => {
            if relinks.is_empty() || relinks.len() > QICUT_EDIT_ASSET_RELINK_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked asset relink batch must contain 1-{QICUT_EDIT_ASSET_RELINK_BATCH_LIMIT} entries"
                )));
            }
            let mut asset_ids = HashSet::with_capacity(relinks.len());
            let mut changed_ids = Vec::with_capacity(relinks.len());
            for relink in &relinks {
                qicut_validate_project_asset_id(&relink.asset_id)?;
                if !asset_ids.insert(relink.asset_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "linked asset relink batch repeats asset ID '{}'",
                        relink.asset_id
                    )));
                }
                changed_ids.push(relink.asset_id.clone());
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == relink.asset_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(relink.asset_id.clone()))?;
                if asset.kind != relink.kind {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "replacement media kind must remain {:?} for asset {}",
                        asset.kind, relink.asset_id
                    )));
                }
                if relink
                    .media_dimensions
                    .is_some_and(|dimensions| !dimensions.is_valid())
                {
                    return Err(QiCutCoreError::InvalidOperation(
                        "media dimensions must both be nonzero".to_owned(),
                    ));
                }
            }
            for relink in relinks {
                let asset = project
                    .assets
                    .iter_mut()
                    .find(|asset| asset.id == relink.asset_id)
                    .expect("every relink target was validated before mutation");
                let source = Path::new(&relink.source_path);
                asset.relative_path = qicut_linked_media_relative_path(&relink.asset_id, source);
                asset.linked_source_path = Some(relink.source_path);
                asset.duration_us = relink.duration_us;
                asset.media_dimensions = relink.media_dimensions;
                asset.media_probe = relink.media_probe.clone();
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddClips {
            sequence_id,
            track_id,
            clips,
        } => {
            if clips.is_empty() || clips.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
                )));
            }
            let mut incoming_ids = HashSet::with_capacity(clips.len());
            for clip in &clips {
                if !incoming_ids.insert(clip.id.as_str())
                    || qicut_project_contains_id(project, &clip.id)
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists in project or batch: {}",
                        clip.id
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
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
            if track.kind == QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(
                    "media clips cannot be added to a captions track".to_owned(),
                ));
            }
            let mut changed_ids = Vec::with_capacity(clips.len() + 2);
            changed_ids.push(sequence_id);
            changed_ids.push(track_id);
            for clip in clips {
                changed_ids.push(clip.id.clone());
                track.clips.push(clip);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddClipsToTracks {
            sequence_id,
            batches,
        } => {
            if batches.is_empty() || batches.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "multi-track import must contain 1-{} track batches",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let clip_count = batches
                .iter()
                .try_fold(0_usize, |count, batch| count.checked_add(batch.clips.len()));
            let Some(clip_count) = clip_count else {
                return Err(QiCutCoreError::InvalidOperation(
                    "multi-track import clip count overflows".to_owned(),
                ));
            };
            if clip_count == 0 || clip_count > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "multi-track import must contain 1-{} clips",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let mut incoming_ids = HashSet::with_capacity(clip_count);
            let mut target_track_ids = HashSet::with_capacity(batches.len());
            for batch in &batches {
                if batch.clips.is_empty() || !target_track_ids.insert(batch.track_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "multi-track import contains an empty or duplicate track batch".to_owned(),
                    ));
                }
                for clip in &batch.clips {
                    if !incoming_ids.insert(clip.id.as_str())
                        || qicut_project_contains_id(project, &clip.id)
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "object ID already exists in project or batch: {}",
                            clip.id
                        )));
                    }
                }
            }
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            for batch in &batches {
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == batch.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
                if track.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        track.id
                    )));
                }
                if track.kind == QiCutTrackKind::Captions {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media clips cannot be added to a captions track: {}",
                        track.id
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == *sequence_id)
                .expect("sequence was validated before mutation");
            let mut changed_ids = Vec::with_capacity(1 + batches.len() + clip_count);
            changed_ids.push(sequence_id.clone());
            for batch in &batches {
                let track = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == batch.track_id)
                    .expect("track was validated before mutation");
                changed_ids.push(batch.track_id.clone());
                for clip in &batch.clips {
                    changed_ids.push(clip.id.clone());
                }
                track.clips.extend(batch.clips.iter().cloned());
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddTimelineContentWithTrackStates {
            sequence_id,
            clip_batches,
            caption_batches,
            transition_batches,
            track_states,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let targets = clip_batches
                .iter()
                .map(|batch| batch.track_id.as_str())
                .chain(caption_batches.iter().map(|batch| batch.track_id.as_str()))
                .collect::<HashSet<_>>();
            let mut seen = HashSet::new();
            for state in &track_states {
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == state.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(state.track_id.clone()))?;
                if !targets.contains(state.track_id.as_str())
                    || !seen.insert(state.track_id.as_str())
                    || !track.clips.is_empty()
                    || !track.captions.is_empty()
                    || track.locked
                    || !track.enabled
                    || (track.kind == QiCutTrackKind::Captions
                        && state.audio_role_override.is_some())
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "Track state restore requires a unique empty enabled unlocked target: {}",
                        state.track_id
                    )));
                }
            }
            let mut changed = apply_command(
                project,
                QiCutEditCommand::AddTimelineContentToTracks {
                    sequence_id: sequence_id.clone(),
                    clip_batches,
                    caption_batches,
                    transition_batches,
                },
            )?;
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("validated sequence");
            for state in track_states {
                let track = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == state.track_id)
                    .expect("validated track");
                track.enabled = state.enabled;
                track.muted = state.muted;
                track.locked = state.locked;
                track.audio_role_override = state.audio_role_override;
                changed.push(track.id.clone());
            }
            Ok(changed)
        }
        QiCutEditCommand::AddTimelineContentToTracks {
            sequence_id,
            clip_batches,
            caption_batches,
            transition_batches,
        } => {
            let batch_count = clip_batches.len().saturating_add(caption_batches.len());
            if batch_count == 0 || batch_count > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "timeline content import must contain 1-{} track batches",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let clip_count = clip_batches
                .iter()
                .try_fold(0_usize, |count, batch| count.checked_add(batch.clips.len()))
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "timeline content clip count overflows".to_owned(),
                    )
                })?;
            let caption_count = caption_batches
                .iter()
                .try_fold(0_usize, |count, batch| {
                    count.checked_add(batch.captions.len())
                })
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "timeline content caption count overflows".to_owned(),
                    )
                })?;
            let content_count = clip_count.checked_add(caption_count).ok_or_else(|| {
                QiCutCoreError::InvalidOperation("timeline content item count overflows".to_owned())
            })?;
            if content_count == 0 || content_count > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "timeline content import must contain 1-{} items",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            if transition_batches.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "timeline content import may include at most {} transitions",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }

            let mut incoming_ids = HashSet::with_capacity(content_count);
            let mut target_track_ids = HashSet::with_capacity(batch_count);
            for batch in &clip_batches {
                if batch.clips.is_empty() || !target_track_ids.insert(batch.track_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "timeline content import contains an empty or duplicate track batch"
                            .to_owned(),
                    ));
                }
                for clip in &batch.clips {
                    if !incoming_ids.insert(clip.id.as_str())
                        || qicut_project_contains_id(project, &clip.id)
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "object ID already exists in project or batch: {}",
                            clip.id
                        )));
                    }
                }
            }
            for batch in &caption_batches {
                if batch.captions.is_empty() || !target_track_ids.insert(batch.track_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "timeline content import contains an empty or duplicate track batch"
                            .to_owned(),
                    ));
                }
                for caption in &batch.captions {
                    if !incoming_ids.insert(caption.id.as_str())
                        || qicut_project_contains_id(project, &caption.id)
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "object ID already exists in project or batch: {}",
                            caption.id
                        )));
                    }
                }
            }

            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            for batch in &clip_batches {
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == batch.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
                if track.locked || !track.enabled || track.kind == QiCutTrackKind::Captions {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "media import track '{}' must be enabled, unlocked, and not a captions track",
                        track.id
                    )));
                }
            }
            for batch in &caption_batches {
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == batch.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
                if track.locked || !track.enabled || track.kind != QiCutTrackKind::Captions {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "caption import track '{}' must be an enabled, unlocked captions track",
                        track.id
                    )));
                }
            }

            let mut changed_ids =
                Vec::with_capacity(1 + batch_count + content_count + transition_batches.len() * 4);
            changed_ids.push(sequence_id.clone());
            {
                let sequence = project
                    .sequences
                    .iter_mut()
                    .find(|sequence| sequence.id == sequence_id)
                    .expect("sequence was validated before mutation");
                for batch in clip_batches {
                    let track = sequence
                        .tracks
                        .iter_mut()
                        .find(|track| track.id == batch.track_id)
                        .expect("track was validated before mutation");
                    changed_ids.push(batch.track_id);
                    changed_ids.extend(batch.clips.iter().map(|clip| clip.id.clone()));
                    track.clips.extend(batch.clips);
                }
                for batch in caption_batches {
                    let track = sequence
                        .tracks
                        .iter_mut()
                        .find(|track| track.id == batch.track_id)
                        .expect("track was validated before mutation");
                    changed_ids.push(batch.track_id);
                    changed_ids.extend(batch.captions.iter().map(|caption| caption.id.clone()));
                    track.captions.extend(batch.captions);
                    if batch.document_header.is_some() {
                        track.caption_header = batch.document_header;
                    }
                    for note in batch.notes {
                        if !track.caption_notes.contains(&note) {
                            track.caption_notes.push(note);
                        }
                    }
                    for region in batch.regions {
                        if !track.caption_regions.contains(&region) {
                            track.caption_regions.push(region);
                        }
                    }
                    for style in batch.styles {
                        if !track.caption_styles.contains(&style) {
                            track.caption_styles.push(style);
                        }
                    }
                    if batch.language.is_some() {
                        track.caption_language = batch.language;
                    }
                    if batch.label.is_some() {
                        track.caption_label = batch.label;
                    }
                }
            }
            for transition in transition_batches {
                changed_ids.extend(qicut_timeline_transitions::qicut_apply_transition(
                    project,
                    qicut_timeline_transitions::QiCutTimelineTransitionRequest {
                        transition_id: transition.transition_id,
                        sequence_id: sequence_id.clone(),
                        kind: transition.kind,
                        move_preset: None,
                        edge: None,
                        first_clip_id: transition.first_clip_id,
                        second_clip_id: Some(transition.second_clip_id),
                        duration_us: transition.duration_us,
                        ripple: false,
                    },
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddClip {
            sequence_id,
            track_id,
            mut clip,
            magnet,
            linkage,
        } => {
            let (main_track_id, insertion_us, staging_us) = {
                let sequence = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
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
                if track.kind == QiCutTrackKind::Captions {
                    return Err(QiCutCoreError::InvalidOperation(
                        "media clips cannot be added to a captions track".to_owned(),
                    ));
                }
                let main_track_id = sequence
                    .tracks
                    .iter()
                    .find(|candidate| candidate.kind == QiCutTrackKind::Video)
                    .map(|candidate| candidate.id.clone());
                let is_main_track = main_track_id.as_deref() == Some(track_id.as_str());
                let (insertion_us, staging_us) = if magnet && is_main_track {
                    (
                        qicut_timeline_magnet_move::qicut_resolve_magnet_insert_us(
                            &track.clips,
                            clip.start_us,
                        )?,
                        qicut_timeline_magnet_move::qicut_resolve_magnet_insert_us(
                            &track.clips,
                            u64::MAX,
                        )?,
                    )
                } else {
                    (clip.start_us, clip.start_us)
                };
                (main_track_id, insertion_us, staging_us)
            };
            let caption_rides =
                if magnet && linkage && main_track_id.as_deref() == Some(track_id.as_str()) {
                    qicut_capture_main_track_caption_rides(project, &sequence_id)?
                } else {
                    Vec::new()
                };
            clip.start_us = staging_us;
            let changed_id = clip.id.clone();
            {
                let sequence = project
                    .sequences
                    .iter_mut()
                    .find(|sequence| sequence.id == sequence_id)
                    .expect("sequence was validated before adding a clip");
                let track = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .expect("track was validated before adding a clip");
                track.clips.push(clip);
            }
            let mut changed_ids = vec![sequence_id.clone(), track_id.clone(), changed_id.clone()];
            if magnet && main_track_id.as_deref() == Some(track_id.as_str()) {
                changed_ids.extend(qicut_timeline_magnet_move::qicut_apply_clip_magnet_moves(
                    project,
                    sequence_id.clone(),
                    Some(track_id),
                    vec![QiCutClipMoveTarget {
                        clip_id: changed_id,
                        start_us: insertion_us,
                    }],
                    insertion_us,
                    linkage,
                )?);
                if linkage {
                    changed_ids.extend(qicut_carry_caption_rides_after_source_edit(
                        project,
                        &sequence_id,
                        &caption_rides,
                    )?);
                }
            }
            changed_ids.sort();
            changed_ids.dedup();
            Ok(changed_ids)
        }
        QiCutEditCommand::LinkClips {
            sequence_id,
            clip_ids,
            link_group_id,
        } => {
            if clip_ids.len() < 2 || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "link operation must select 2-{} clips",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            if link_group_id.trim().is_empty()
                || link_group_id.chars().count() > 128
                || link_group_id.chars().any(char::is_control)
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "link_group_id must contain 1-128 printable characters".to_owned(),
                ));
            }
            let selected_clip_ids = clip_ids.iter().map(String::as_str).collect::<HashSet<_>>();
            if selected_clip_ids.len() != clip_ids.len() {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip_ids must be unique".to_owned(),
                ));
            }
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let selected_clips = clip_ids
                .iter()
                .map(|clip_id| {
                    sequence
                        .tracks
                        .iter()
                        .find_map(|track| track.clips.iter().find(|clip| clip.id == *clip_id))
                        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut merged_groups = selected_clips
                .iter()
                .filter_map(|clip| clip.link_group_id.as_deref())
                .collect::<HashSet<_>>();
            merged_groups.insert(&link_group_id);
            let affected_clip_ids = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| {
                    selected_clip_ids.contains(clip.id.as_str())
                        || clip
                            .link_group_id
                            .as_deref()
                            .is_some_and(|group_id| merged_groups.contains(group_id))
                })
                .map(|clip| clip.id.clone())
                .collect::<HashSet<_>>();
            let locked_track_id = sequence
                .tracks
                .iter()
                .find(|track| {
                    track
                        .clips
                        .iter()
                        .any(|clip| affected_clip_ids.contains(&clip.id))
                })
                .filter(|track| track.locked)
                .map(|track| track.id.clone());
            if let Some(track_id) = locked_track_id {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before linking");
            let mut changed_ids = Vec::with_capacity(1 + affected_clip_ids.len());
            changed_ids.push(sequence_id);
            for track in &mut sequence.tracks {
                let mut changed_track = false;
                for clip in &mut track.clips {
                    if affected_clip_ids.contains(&clip.id)
                        && clip.link_group_id.as_deref() != Some(link_group_id.as_str())
                    {
                        clip.link_group_id = Some(link_group_id.clone());
                        changed_ids.push(clip.id.clone());
                        changed_track = true;
                    }
                }
                if changed_track {
                    changed_ids.push(track.id.clone());
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::UnlinkClips {
            sequence_id,
            clip_ids,
        } => {
            if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "unlink operation must select 1-{} clips",
                    QICUT_EDIT_CLIP_BATCH_LIMIT
                )));
            }
            let selected_clip_ids = clip_ids.iter().map(String::as_str).collect::<HashSet<_>>();
            if selected_clip_ids.len() != clip_ids.len() {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip_ids must be unique".to_owned(),
                ));
            }
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let all_sequence_clips = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .collect::<Vec<_>>();
            let existing_selected_count = all_sequence_clips
                .iter()
                .filter(|clip| selected_clip_ids.contains(clip.id.as_str()))
                .count();
            if existing_selected_count != clip_ids.len() {
                let missing = clip_ids
                    .iter()
                    .find(|clip_id| {
                        !all_sequence_clips
                            .iter()
                            .any(|clip| clip.id.as_str() == clip_id.as_str())
                    })
                    .expect("selected count proves at least one clip is missing");
                return Err(QiCutCoreError::NotFound(missing.clone()));
            }
            let selected_groups = all_sequence_clips
                .iter()
                .filter(|clip| selected_clip_ids.contains(clip.id.as_str()))
                .filter_map(|clip| clip.link_group_id.clone())
                .collect::<HashSet<_>>();
            let affected_clip_ids = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| {
                    selected_clip_ids.contains(clip.id.as_str())
                        || clip
                            .link_group_id
                            .as_deref()
                            .is_some_and(|group_id| selected_groups.contains(group_id))
                })
                .map(|clip| clip.id.clone())
                .collect::<HashSet<_>>();
            if let Some(track) = sequence.tracks.iter().find(|track| {
                track.locked
                    && track
                        .clips
                        .iter()
                        .any(|clip| affected_clip_ids.contains(&clip.id))
            }) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before unlinking");
            let mut changed_ids = vec![sequence_id];
            for track in &mut sequence.tracks {
                let mut changed_track = false;
                for clip in &mut track.clips {
                    if selected_clip_ids.contains(clip.id.as_str())
                        && clip.link_group_id.take().is_some()
                    {
                        changed_ids.push(clip.id.clone());
                        changed_track = true;
                    }
                }
                if changed_track {
                    changed_ids.push(track.id.clone());
                }
            }
            for group_id in selected_groups {
                let mut remaining = sequence
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .filter(|clip| clip.link_group_id.as_deref() == Some(group_id.as_str()));
                if let Some(only_clip) = remaining.next()
                    && remaining.next().is_none()
                {
                    let only_clip_id = only_clip.id.clone();
                    for track in &mut sequence.tracks {
                        if let Some(clip) = track.clips.iter_mut().find(|clip| {
                            clip.id == only_clip_id
                                && clip.link_group_id.as_deref() == Some(group_id.as_str())
                        }) {
                            clip.link_group_id = None;
                            changed_ids.push(clip.id.clone());
                            changed_ids.push(track.id.clone());
                        }
                    }
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::DuplicateClip {
            clip_id,
            duplicate_clip_id,
            start_us,
        } => {
            if qicut_project_contains_id(project, &duplicate_clip_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {duplicate_clip_id}"
                )));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id)
                    else {
                        continue;
                    };
                    if track.locked {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "track is locked: {}",
                            track.id
                        )));
                    }
                    let mut duplicate = track.clips[clip_index].clone();
                    duplicate.id = duplicate_clip_id.clone();
                    duplicate.start_us = start_us;
                    track.clips.push(duplicate);
                    return Ok(vec![
                        sequence.id.clone(),
                        track.id.clone(),
                        clip_id,
                        duplicate_clip_id,
                    ]);
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::DuplicateClips {
            sequence_id,
            targets,
        } => qicut_apply_clip_duplicates(project, sequence_id, targets),
        QiCutEditCommand::PasteTimelineClips {
            sequence_id,
            clipboard,
            at_us,
            target_track_id,
            mode,
        } => qicut_timeline_clipboard::qicut_apply_timeline_clipboard_paste(
            project,
            sequence_id,
            clipboard,
            at_us,
            target_track_id,
            mode,
        ),
        QiCutEditCommand::TrimClip {
            clip_id,
            source_in_us,
            source_out_us,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_apply_linked_clip_trim(project, clip_id, source_in_us, source_out_us)
                },
            )
        }
        QiCutEditCommand::TrimClipStart {
            clip_id,
            source_in_us,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| qicut_apply_linked_clip_trim_start(project, clip_id, source_in_us),
            )
        }
        QiCutEditCommand::TrimClips {
            sequence_id,
            edge,
            targets,
            linkage,
        } => {
            let edited_ids = targets
                .iter()
                .map(|target| target.clip_id.clone())
                .collect::<Vec<_>>();
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| qicut_apply_clip_trims(project, &sequence_id, edge, targets),
            )
        }
        QiCutEditCommand::RollTimelineCut {
            sequence_id,
            left_clip_id,
            right_clip_id,
            timeline_delta_us,
            linkage,
        } => {
            let edited_clip_ids = vec![left_clip_id.clone(), right_clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_clip_ids,
                linkage,
                |project| {
                    qicut_timeline_roll::qicut_apply_roll_timeline_cut(
                        project,
                        &sequence_id,
                        &left_clip_id,
                        &right_clip_id,
                        timeline_delta_us,
                    )
                },
            )
        }
        QiCutEditCommand::RippleTrimClipEnd {
            clip_id,
            timeline_delta_us,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_apply_clip_ripple_trim(
                        project,
                        clip_id,
                        QiCutRippleTrimEdge::End,
                        timeline_delta_us,
                    )
                },
            )
        }
        QiCutEditCommand::RippleTrimClipStart {
            clip_id,
            timeline_delta_us,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_apply_clip_ripple_trim(
                        project,
                        clip_id,
                        QiCutRippleTrimEdge::Start,
                        timeline_delta_us,
                    )
                },
            )
        }
        QiCutEditCommand::RippleTrimToPlayhead {
            clip_id,
            edge,
            playhead_us,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_apply_clip_ripple_trim_to_playhead(project, clip_id, edge, playhead_us)
                },
            )
        }
        QiCutEditCommand::SlipClips {
            sequence_id,
            clip_ids,
            timeline_delta_us,
            linkage,
        } => qicut_apply_clip_edit_with_linkage(
            project,
            &sequence_id,
            &clip_ids,
            linkage,
            |project| {
                qicut_apply_linked_clip_slip(project, &sequence_id, &clip_ids, timeline_delta_us)
            },
        ),
        QiCutEditCommand::SetClipPlaybackRate {
            clip_id,
            playback_rate,
            magnet,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_timeline_magnet_rate::qicut_apply_clip_playback_rate(
                        project,
                        clip_id,
                        playback_rate,
                        magnet,
                        QiCutClipTrimEdge::End,
                    )
                },
            )
        }
        QiCutEditCommand::SetClipPlaybackRateAtEdge {
            clip_id,
            playback_rate,
            edge,
            magnet,
            linkage,
        } => {
            let sequence_id = qicut_sequence_id_for_clip(project, &clip_id)?;
            let edited_ids = vec![clip_id.clone()];
            qicut_apply_clip_edit_with_linkage(
                project,
                &sequence_id,
                &edited_ids,
                linkage,
                |project| {
                    qicut_timeline_magnet_rate::qicut_apply_clip_playback_rate(
                        project,
                        clip_id,
                        playback_rate,
                        magnet,
                        edge,
                    )
                },
            )
        }
        QiCutEditCommand::ReplaceClipAsset { clip_id, asset_id } => {
            qicut_timeline_replace::qicut_apply_clip_asset_replacement(project, &clip_id, &asset_id)
        }
        QiCutEditCommand::MoveClip {
            clip_id,
            start_us,
            linkage,
        } => {
            let sequence_id = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
                .map(|sequence| sequence.id.clone())
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            qicut_apply_clip_moves_with_linkage(
                project,
                sequence_id,
                vec![QiCutClipMoveTarget { clip_id, start_us }],
                linkage,
            )
        }
        QiCutEditCommand::MoveClipToTrack {
            clip_id,
            destination_track_id,
            start_us,
            snap_tolerance_us,
            linkage,
        } => qicut_apply_clip_move_to_track(
            project,
            clip_id,
            destination_track_id,
            start_us,
            snap_tolerance_us,
            linkage,
        ),
        QiCutEditCommand::MoveClips {
            sequence_id,
            targets,
            linkage,
        } => qicut_apply_clip_moves_with_linkage(project, sequence_id, targets, linkage),
        QiCutEditCommand::MoveClipsToTrack {
            sequence_id,
            destination_track_id,
            targets,
            linkage,
        } => qicut_apply_clip_moves_to_track(
            project,
            sequence_id,
            destination_track_id,
            targets,
            linkage,
        ),
        QiCutEditCommand::MagnetMoveClip {
            clip_id,
            destination_track_id,
            start_us,
            pointer_us,
            snap_tolerance_us,
            linkage,
        } => {
            let sequence_id = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
                .map(|sequence| sequence.id.clone())
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let start_us = snap_tolerance_us
                .and_then(|tolerance_us| {
                    project
                        .sequences
                        .iter()
                        .find(|sequence| sequence.id == sequence_id)
                        .and_then(|sequence| {
                            qicut_snap_clip_start(sequence, &clip_id, start_us, tolerance_us)
                        })
                })
                .unwrap_or(start_us);
            let caption_rides = if linkage {
                qicut_capture_main_track_caption_rides(project, &sequence_id)?
            } else {
                Vec::new()
            };
            let mut changed_ids = qicut_timeline_magnet_move::qicut_apply_clip_magnet_moves(
                project,
                sequence_id.clone(),
                destination_track_id,
                vec![QiCutClipMoveTarget { clip_id, start_us }],
                pointer_us,
                linkage,
            )?;
            if linkage {
                changed_ids.extend(qicut_carry_caption_rides_after_source_edit(
                    project,
                    &sequence_id,
                    &caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::MagnetMoveClips {
            sequence_id,
            destination_track_id,
            targets,
            pointer_us,
            linkage,
        } => {
            let caption_rides = if linkage {
                qicut_capture_main_track_caption_rides(project, &sequence_id)?
            } else {
                Vec::new()
            };
            let mut changed_ids = qicut_timeline_magnet_move::qicut_apply_clip_magnet_moves(
                project,
                sequence_id.clone(),
                destination_track_id,
                targets,
                pointer_us,
                linkage,
            )?;
            if linkage {
                changed_ids.extend(qicut_carry_caption_rides_after_source_edit(
                    project,
                    &sequence_id,
                    &caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::CloseGap {
            sequence_id,
            track_id,
            gap_start_us,
            gap_end_us,
            linkage,
        } => qicut_apply_clip_edit_with_linkage(project, &sequence_id, &[], linkage, |project| {
            qicut_apply_timeline_gap_close(
                project,
                &sequence_id,
                &track_id,
                gap_start_us,
                gap_end_us,
            )
        }),
        QiCutEditCommand::CloseTrackGaps {
            sequence_id,
            track_id,
            linkage,
        } => qicut_apply_clip_edit_with_linkage(project, &sequence_id, &[], linkage, |project| {
            qicut_apply_timeline_track_gap_closes(project, sequence_id.clone(), &track_id)
        }),
        QiCutEditCommand::CloseMainTrackGaps {
            sequence_id,
            linkage,
        } => qicut_apply_clip_edit_with_linkage(project, &sequence_id, &[], linkage, |project| {
            qicut_apply_timeline_main_track_gap_closes(project, &sequence_id)
        }),
        QiCutEditCommand::FillClipGaps {
            sequence_id,
            clip_ids,
        } => qicut_apply_timeline_gap_fills(project, sequence_id, clip_ids),
        QiCutEditCommand::DetachAudio {
            sequence_id,
            clip_ids,
        } => qicut_apply_audio_detach(project, &sequence_id, clip_ids),
        QiCutEditCommand::CutTimelineRange {
            sequence_id,
            start_us,
            end_us,
        } => qicut_timeline_range_edit::qicut_apply_cut_range(
            project,
            &sequence_id,
            start_us,
            end_us,
        ),
        QiCutEditCommand::CutTimelineRanges {
            sequence_id,
            ranges,
        } => qicut_timeline_range_edit::qicut_apply_cut_ranges(project, &sequence_id, ranges),
        QiCutEditCommand::MoveClipSnapped {
            clip_id,
            start_us,
            tolerance_us,
            linkage,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let snapped_start_us =
                qicut_snap_clip_start(sequence, &clip_id, start_us, tolerance_us)
                    .unwrap_or(start_us);
            qicut_apply_clip_moves_with_linkage(
                project,
                sequence.id.clone(),
                vec![QiCutClipMoveTarget {
                    clip_id,
                    start_us: snapped_start_us,
                }],
                linkage,
            )
        }
        QiCutEditCommand::SplitClip {
            clip_id,
            split_at_us,
            right_clip_id,
        } => qicut_apply_clip_split(project, clip_id, split_at_us, right_clip_id),
        QiCutEditCommand::DeleteClip { clip_id, linkage } => {
            let sequence_id = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                })
                .map(|sequence| sequence.id.clone())
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let (clip_ids, rides) = qicut_plan_linked_clip_deletes(
                project,
                &sequence_id,
                std::slice::from_ref(&clip_id),
                linkage,
            )?;
            let mut changed_ids =
                qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(
                    project, &clip_ids,
                )?;
            changed_ids.extend(qicut_apply_clip_deletes(
                project,
                sequence_id.clone(),
                clip_ids.clone(),
            )?);
            if linkage {
                changed_ids.extend(qicut_carry_caption_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::DeleteClips {
            sequence_id,
            clip_ids,
            linkage,
        } => {
            let (clip_ids, rides) =
                qicut_plan_linked_clip_deletes(project, &sequence_id, &clip_ids, linkage)?;
            let mut changed_ids =
                qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(
                    project, &clip_ids,
                )?;
            changed_ids.extend(qicut_apply_clip_deletes(
                project,
                sequence_id.clone(),
                clip_ids.clone(),
            )?);
            if linkage {
                changed_ids.extend(qicut_carry_caption_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::DeleteTimelineSelection {
            sequence_id,
            clip_ids,
            caption_batches,
            mode,
            linkage,
        } => qicut_delete_timeline_selection(
            project,
            &sequence_id,
            &clip_ids,
            &caption_batches,
            mode,
            linkage,
        ),
        QiCutEditCommand::MagnetDeleteClips {
            sequence_id,
            clip_ids,
            linkage,
        } => {
            let (clip_ids, rides) =
                qicut_plan_linked_clip_deletes(project, &sequence_id, &clip_ids, linkage)?;
            let mut changed_ids =
                qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(
                    project, &clip_ids,
                )?;
            changed_ids.extend(qicut_timeline_magnet::qicut_apply_clip_magnet_deletes(
                project,
                sequence_id.clone(),
                clip_ids.clone(),
            )?);
            if linkage {
                changed_ids.extend(qicut_carry_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.clip_rides,
                )?);
                changed_ids.extend(qicut_carry_caption_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::RippleDeleteClips {
            sequence_id,
            clip_ids,
            linkage,
        } => {
            let (clip_ids, rides) =
                qicut_plan_linked_clip_deletes(project, &sequence_id, &clip_ids, linkage)?;
            let mut changed_ids =
                qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(
                    project, &clip_ids,
                )?;
            changed_ids.extend(qicut_apply_clip_ripple_deletes(
                project,
                sequence_id.clone(),
                clip_ids.clone(),
            )?);
            if linkage {
                changed_ids.extend(qicut_carry_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.clip_rides,
                )?);
                changed_ids.extend(qicut_carry_caption_rides_after_delete(
                    project,
                    &sequence_id,
                    &clip_ids,
                    &rides.caption_rides,
                )?);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::SetClipVisual { clip_id, visual } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let mut visual = visual;
                        visual.color_grade_layer_ids = clip.visual.color_grade_layer_ids.clone();
                        clip.visual = visual;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipCrop { clip_id, crop } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.crop = crop;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMask { clip_id, mask } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.mask = mask;
                        if mask.is_none() {
                            clip.visual.mask_stroke = None;
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMaskFade { clip_id, fade } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.mask_fade = fade;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipMaskStroke { clip_id, stroke } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if stroke.is_some() && clip.visual.mask.is_none() {
                            return Err(QiCutCoreError::InvalidOperation(
                                "a mask stroke requires a geometric mask".to_owned(),
                            ));
                        }
                        clip.visual.mask_stroke = stroke;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipAnchor { clip_id, anchor } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        clip.visual.anchor = anchor;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::ApplyClipWorkbench {
            clip_id,
            effects,
            animations,
            visual,
            visual_fade_in_us,
            visual_fade_out_us,
            audio_fade_in_us,
            audio_fade_out_us,
        } => {
            if effects.is_empty()
                && animations.is_empty()
                && visual.is_none()
                && visual_fade_in_us.is_none()
                && visual_fade_out_us.is_none()
                && audio_fade_in_us.is_none()
                && audio_fade_out_us.is_none()
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "workbench action is empty".to_owned(),
                ));
            }
            let mut changed = Vec::new();
            if let Some(visual) = visual {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::SetClipVisual {
                        clip_id: clip_id.clone(),
                        visual,
                    },
                )?);
            }
            if !effects.is_empty() {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::AppendClipEffects {
                        clip_id: clip_id.clone(),
                        effects,
                    },
                )?);
            }
            if !animations.is_empty() {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::SetClipKeyframesBatch {
                        clip_id: clip_id.clone(),
                        animations,
                    },
                )?);
            }
            if visual_fade_in_us.is_some() || visual_fade_out_us.is_some() {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::SetClipVisualFades {
                        clip_id: clip_id.clone(),
                        fade_in_us: visual_fade_in_us,
                        fade_out_us: visual_fade_out_us,
                    },
                )?);
            }
            if audio_fade_in_us.is_some() || audio_fade_out_us.is_some() {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::SetClipAudioFades {
                        clip_id,
                        fade_in_us: audio_fade_in_us,
                        fade_out_us: audio_fade_out_us,
                    },
                )?);
            }
            changed.sort();
            changed.dedup();
            Ok(changed)
        }
        QiCutEditCommand::ApplyClipWorkbenchBatch {
            targets,
            effects,
            animations,
            visual_fade_in_us,
            visual_fade_out_us,
            audio_fade_in_us,
            audio_fade_out_us,
        } => {
            if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "workbench batch must target 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
                )));
            }
            if effects.is_empty()
                && animations.is_empty()
                && visual_fade_in_us.is_none()
                && visual_fade_out_us.is_none()
                && audio_fade_in_us.is_none()
                && audio_fade_out_us.is_none()
                && targets.iter().all(|target| target.visual.is_none())
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "workbench action is empty".to_owned(),
                ));
            }
            let mut clip_ids = HashSet::with_capacity(targets.len());
            if targets
                .iter()
                .any(|target| !clip_ids.insert(target.clip_id.as_str()))
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "workbench batch contains duplicate clip IDs".to_owned(),
                ));
            }

            let mut changed = Vec::new();
            for target in targets {
                changed.extend(apply_command(
                    project,
                    QiCutEditCommand::ApplyClipWorkbench {
                        clip_id: target.clip_id,
                        effects: effects.clone(),
                        animations: animations.clone(),
                        visual: target.visual,
                        visual_fade_in_us,
                        visual_fade_out_us,
                        audio_fade_in_us,
                        audio_fade_out_us,
                    },
                )?);
            }
            changed.sort();
            changed.dedup();
            Ok(changed)
        }
        QiCutEditCommand::AppendClipEffects { clip_id, effects } => {
            if effects.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "effect list is empty".to_owned(),
                ));
            }
            let clip = project
                .sequences
                .iter()
                .flat_map(|s| &s.tracks)
                .filter(|t| matches!(t.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
                .flat_map(|t| &t.clips)
                .find(|c| c.id == clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let mut combined = clip.visual.effects.clone();
            if combined.len() + effects.len() > 64 {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip effect stack exceeds 64 effects".to_owned(),
                ));
            }
            combined.extend(effects);
            apply_command(
                project,
                QiCutEditCommand::SetClipEffects {
                    clip_id,
                    effects: combined,
                },
            )
        }
        QiCutEditCommand::SetClipEffects { clip_id, effects } => {
            let input_transform_positions = effects
                .iter()
                .enumerate()
                .filter_map(|(index, effect)| {
                    matches!(effect, QiCutEffect::ColorInputTransform { .. }).then_some(index)
                })
                .collect::<Vec<_>>();
            if input_transform_positions.len() > 1
                || input_transform_positions
                    .first()
                    .is_some_and(|index| *index != 0)
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "a clip may have one input color transform, which must be the first effect"
                        .to_owned(),
                ));
            }
            let output_transform_count = effects
                .iter()
                .filter(|effect| matches!(effect, QiCutEffect::ColorOutputTransform { .. }))
                .count();
            if output_transform_count > 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a clip may have at most one output color transform".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !input_transform_positions.is_empty()
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                    if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)))
                        {
                            return Err(QiCutCoreError::InvalidOperation(
                                "input color transforms require a registered video asset on a video or overlay track".to_owned(),
                            ));
                        }
                        if output_transform_count > 0
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                    if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)))
                        {
                            return Err(QiCutCoreError::InvalidOperation(
                                "output color transforms require a registered video asset on a video or overlay track".to_owned(),
                            ));
                        }
                        clip.visual.effects = effects;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipInputColorTransform { clip_id, lut_id } => {
            if let Some(lut_id) = lut_id.as_ref()
                && !project.luts.iter().any(|lut| lut.id == *lut_id)
            {
                return Err(QiCutCoreError::NotFound(lut_id.clone()));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(
                                "input color transforms require a video or overlay track"
                                    .to_owned(),
                            ));
                        }
                        if lut_id.is_some()
                            && !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video))
                        {
                            return Err(QiCutCoreError::InvalidOperation(
                                "input color transforms require a registered video asset"
                                    .to_owned(),
                            ));
                        }
                        let mut effects = clip
                            .visual
                            .effects
                            .iter()
                            .filter(|effect| {
                                !matches!(effect, QiCutEffect::ColorInputTransform { .. })
                            })
                            .cloned()
                            .collect::<Vec<_>>();
                        if let Some(lut_id) = lut_id {
                            if effects.len() >= 64 {
                                return Err(QiCutCoreError::InvalidOperation(
                                    "a clip may contain at most 64 effects".to_owned(),
                                ));
                            }
                            effects.insert(0, QiCutEffect::ColorInputTransform { lut_id });
                        }
                        clip.visual.effects = effects;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipOutputColorTransform { clip_id, lut_id } => {
            if let Some(lut_id) = lut_id.as_ref()
                && !project.luts.iter().any(|lut| lut.id == *lut_id)
            {
                return Err(QiCutCoreError::NotFound(lut_id.clone()));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if lut_id.is_some()
                            && (!matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) || !matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                                if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)))
                        {
                            return Err(QiCutCoreError::InvalidOperation(
                                "output color transforms require a registered video asset on a video or overlay track".to_owned(),
                            ));
                        }
                        let mut effects = clip.visual.effects.clone();
                        if let Some(index) = effects.iter().position(|effect| {
                            matches!(effect, QiCutEffect::ColorOutputTransform { .. })
                        }) {
                            if let Some(lut_id) = lut_id {
                                effects[index] = QiCutEffect::ColorOutputTransform { lut_id };
                            } else {
                                effects.remove(index);
                            }
                        } else if let Some(lut_id) = lut_id {
                            if effects.len() >= 64 {
                                return Err(QiCutCoreError::InvalidOperation(
                                    "a clip may contain at most 64 effects".to_owned(),
                                ));
                            }
                            let insertion_index = effects
                                .iter()
                                .rposition(|effect| {
                                    matches!(
                                        effect,
                                        QiCutEffect::Lut3d { .. }
                                            | QiCutEffect::ColorInputTransform { .. }
                                            | QiCutEffect::ColorOutputTransform { .. }
                                    )
                                })
                                .map_or(0, |index| index + 1);
                            effects.insert(
                                insertion_index,
                                QiCutEffect::ColorOutputTransform { lut_id },
                            );
                        }
                        clip.visual.effects = effects;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipColorAdjust {
            clip_id,
            color_adjust,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "color adjustments require a video or overlay track: {}",
                                track.id
                            )));
                        }
                        clip.visual.color_adjust = color_adjust;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipColorWheels {
            clip_id,
            color_wheels,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "color wheels require a video or overlay track: {}",
                                track.id
                            )));
                        }
                        *clip.visual.color_wheels = color_wheels;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipsColorAdjust {
            clip_ids,
            color_adjust,
        } => qicut_set_clip_color_batch(project, clip_ids, "color adjustment", |clip| {
            clip.visual.color_adjust = color_adjust.clone();
        }),
        QiCutEditCommand::PatchClipsColorAdjustField {
            clip_ids,
            field,
            value,
        } => qicut_patch_clip_color_adjust_batch(project, clip_ids, field, value),
        QiCutEditCommand::SetClipsColorWheels {
            clip_ids,
            color_wheels,
        } => qicut_set_clip_color_batch(project, clip_ids, "color wheels", |clip| {
            *clip.visual.color_wheels = color_wheels;
        }),
        QiCutEditCommand::PatchClipsColorWheels { clip_ids, patch } => {
            qicut_patch_clip_color_wheels_batch(project, clip_ids, patch)
        }
        QiCutEditCommand::AddClipsColorCurve {
            clip_ids,
            curve_kind,
        } => qicut_add_clip_color_curve_batch(project, clip_ids, curve_kind),
        QiCutEditCommand::PatchClipsColorCurve {
            clip_ids,
            curve_ordinal_from_end,
            channel,
            points,
        } => qicut_patch_clip_color_curve_batch(
            project,
            clip_ids,
            curve_ordinal_from_end,
            channel,
            points,
        ),
        QiCutEditCommand::ApplyOpenFilmFilterBatch {
            clip_ids,
            filter_effect,
        } => qicut_apply_openfilm_filter_batch(project, clip_ids, filter_effect),
        QiCutEditCommand::CopyClipColorAdjust {
            source_clip_id,
            target_clip_ids,
        } => {
            if target_clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a color-adjustment copy may target at most 1024 clips".to_owned(),
                ));
            }
            let source = project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == source_clip_id)
                        .map(|clip| (track.kind, clip.visual.color_adjust.clone()))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(source_clip_id.clone()))?;
            if !matches!(source.0, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err(QiCutCoreError::InvalidOperation(
                    "color adjustments can only be copied from a video or overlay clip".to_owned(),
                ));
            }
            let mut seen = HashSet::with_capacity(target_clip_ids.len());
            for target_id in &target_clip_ids {
                if !seen.insert(target_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate color-adjustment target: {target_id}"
                    )));
                }
            }
            let targets = target_clip_ids
                .into_iter()
                .filter(|target_id| target_id != &source_clip_id)
                .collect::<Vec<_>>();
            if targets.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "choose at least one target clip other than the source".to_owned(),
                ));
            }
            let mut changed_ids = Vec::with_capacity(targets.len() * 3);
            for target_id in targets {
                let mut found = false;
                for sequence in &mut project.sequences {
                    for track in &mut sequence.tracks {
                        if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == target_id)
                        {
                            if track.locked {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "track is locked: {}",
                                    track.id
                                )));
                            }
                            if !matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "color-adjustment targets must use video or overlay tracks: {}",
                                    track.id
                                )));
                            }
                            clip.visual.color_adjust = source.1.clone();
                            changed_ids.extend([
                                sequence.id.clone(),
                                track.id.clone(),
                                clip.id.clone(),
                            ]);
                            found = true;
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
                if !found {
                    return Err(QiCutCoreError::NotFound(target_id));
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::PasteClipAttributes {
            attributes,
            target_clip_ids,
            groups,
        } => qicut_copy_clip_attributes_batch(project, attributes, target_clip_ids, groups),
        QiCutEditCommand::ResetClipColorGrade { clip_ids } => {
            if clip_ids.is_empty() || clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a color-grade reset must target between 1 and 1024 clips".to_owned(),
                ));
            }
            let mut seen = HashSet::with_capacity(clip_ids.len());
            for clip_id in &clip_ids {
                if !seen.insert(clip_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate color-grade reset target: {clip_id}"
                    )));
                }
                let target = project
                    .sequences
                    .iter()
                    .find_map(|sequence| {
                        sequence.tracks.iter().find_map(|track| {
                            track
                                .clips
                                .iter()
                                .find(|clip| clip.id == *clip_id)
                                .map(|clip| (track, clip))
                        })
                    })
                    .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                if target.0.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        target.0.id
                    )));
                }
                if !matches!(
                    target.0.kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "color-grade reset requires a video or overlay track: {}",
                        target.0.id
                    )));
                }
            }
            let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3);
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                        continue;
                    }
                    for clip in &mut track.clips {
                        if seen.contains(&clip.id) {
                            clip.visual.color_adjust = QiCutColorAdjust::default();
                            *clip.visual.color_wheels = Default::default();
                            clip.visual
                                .effects
                                .retain(|effect| !qicut_effect_is_color_grade(effect));
                            changed_ids.extend([
                                sequence.id.clone(),
                                track.id.clone(),
                                clip.id.clone(),
                            ]);
                        }
                    }
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::CopyClipColorGrade {
            source_clip_id,
            target_clip_ids,
        } => {
            if target_clip_ids.len() > 1_024 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a color-grade copy may target at most 1024 clips".to_owned(),
                ));
            }
            let source = project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == source_clip_id)
                        .map(|clip| {
                            (
                                track.kind,
                                clip.visual.color_adjust.clone(),
                                *clip.visual.color_wheels,
                                clip.visual
                                    .effects
                                    .iter()
                                    .filter(|effect| qicut_effect_is_color_grade(effect))
                                    .cloned()
                                    .collect::<Vec<_>>(),
                                clip.visual.color_grade_layer_ids.clone(),
                            )
                        })
                })
                .ok_or_else(|| QiCutCoreError::NotFound(source_clip_id.clone()))?;
            if !matches!(source.0, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err(QiCutCoreError::InvalidOperation(
                    "color grades can only be copied from a video or overlay clip".to_owned(),
                ));
            }
            let mut seen = HashSet::with_capacity(target_clip_ids.len());
            for target_id in &target_clip_ids {
                if !seen.insert(target_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "duplicate color-grade target: {target_id}"
                    )));
                }
            }
            let targets = target_clip_ids
                .into_iter()
                .filter(|target_id| target_id != &source_clip_id)
                .collect::<Vec<_>>();
            if targets.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "choose at least one target clip other than the source".to_owned(),
                ));
            }
            let mut changed_ids = Vec::with_capacity(targets.len() * 3);
            for target_id in targets {
                let mut found = false;
                for sequence in &mut project.sequences {
                    for track in &mut sequence.tracks {
                        if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == target_id)
                        {
                            if track.locked {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "track is locked: {}",
                                    track.id
                                )));
                            }
                            if !matches!(
                                track.kind,
                                QiCutTrackKind::Video | QiCutTrackKind::Overlay
                            ) {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "color-grade targets must use video or overlay tracks: {}",
                                    track.id
                                )));
                            }
                            let mut effects =
                                Vec::with_capacity(clip.visual.effects.len() + source.3.len());
                            let mut inserted_grade = false;
                            for effect in &clip.visual.effects {
                                if qicut_effect_is_color_grade(effect) {
                                    if !inserted_grade {
                                        effects.extend(source.3.iter().cloned());
                                        inserted_grade = true;
                                    }
                                } else {
                                    effects.push(effect.clone());
                                }
                            }
                            if !inserted_grade {
                                effects.extend(source.3.iter().cloned());
                            }
                            if effects.len() > 64 {
                                return Err(QiCutCoreError::InvalidOperation(format!(
                                    "color-grade copy would exceed the 64-effect limit on clip {target_id}"
                                )));
                            }
                            clip.visual.color_adjust = source.1.clone();
                            *clip.visual.color_wheels = source.2;
                            clip.visual.effects = effects;
                            clip.visual.color_grade_layer_ids = source.4.clone();
                            changed_ids.extend([
                                sequence.id.clone(),
                                track.id.clone(),
                                clip.id.clone(),
                            ]);
                            found = true;
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
                if !found {
                    return Err(QiCutCoreError::NotFound(target_id));
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::SetClipKeyframes {
            clip_id,
            property,
            keyframes,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        qicut_forget_clip_motion_properties(clip, std::slice::from_ref(&property));
                        if let Some(animation) = clip
                            .animations
                            .iter_mut()
                            .find(|animation| animation.property == property)
                        {
                            animation.keyframes = keyframes;
                        } else {
                            clip.animations.push(QiCutAnimationTrack {
                                property,
                                keyframes,
                            });
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipKeyframe {
            clip_id,
            property,
            keyframe,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        qicut_forget_clip_motion_properties(clip, std::slice::from_ref(&property));
                        if let Some(animation) = clip
                            .animations
                            .iter_mut()
                            .find(|animation| animation.property == property)
                        {
                            qicut_upsert_keyframe_at(&mut animation.keyframes, keyframe);
                        } else {
                            clip.animations.push(QiCutAnimationTrack {
                                property,
                                keyframes: vec![keyframe],
                            });
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::RemoveClipKeyframe {
            clip_id,
            property,
            at_us,
        } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let Some(animation_index) = clip
                            .animations
                            .iter()
                            .position(|animation| animation.property == property)
                        else {
                            return Err(QiCutCoreError::NotFound(format!(
                                "keyframe track {property:?} on clip {clip_id}"
                            )));
                        };
                        qicut_forget_clip_motion_properties(clip, std::slice::from_ref(&property));
                        if !qicut_remove_keyframe_at(
                            &mut clip.animations[animation_index].keyframes,
                            at_us,
                        ) {
                            return Err(QiCutCoreError::NotFound(format!(
                                "keyframe at {at_us} on clip {clip_id}"
                            )));
                        }
                        if clip.animations[animation_index].keyframes.is_empty() {
                            clip.animations.remove(animation_index);
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipKeyframesBatch {
            clip_id,
            animations,
        } => {
            if animations.is_empty() || animations.len() > 32 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a keyframe batch must update between 1 and 32 properties".to_owned(),
                ));
            }
            for (index, animation) in animations.iter().enumerate() {
                if animations[..index]
                    .iter()
                    .any(|previous| previous.property == animation.property)
                {
                    return Err(QiCutCoreError::InvalidOperation(
                        "a keyframe batch cannot update a property more than once".to_owned(),
                    ));
                }
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let edited_properties = animations
                            .iter()
                            .map(|animation| animation.property)
                            .collect::<Vec<_>>();
                        qicut_forget_clip_motion_properties(clip, &edited_properties);
                        for animation in animations {
                            if let Some(existing) = clip
                                .animations
                                .iter_mut()
                                .find(|existing| existing.property == animation.property)
                            {
                                existing.keyframes = animation.keyframes;
                            } else {
                                clip.animations.push(animation);
                            }
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetTimelineKeyframesBatch {
            sequence_id,
            targets,
        } => {
            if targets.is_empty() || targets.len() > 999 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a timeline keyframe batch must target between 1 and 999 clips".to_owned(),
                ));
            }

            let mut seen_clips = HashSet::with_capacity(targets.len());
            for target in &targets {
                if !seen_clips.insert(target.clip_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "a timeline keyframe batch cannot target clip more than once: {}",
                        target.clip_id
                    )));
                }
                if target.animations.is_empty() || target.animations.len() > 32 {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "keyframe target {} must update between 1 and 32 properties",
                        target.clip_id
                    )));
                }
                for (index, animation) in target.animations.iter().enumerate() {
                    if target.animations[..index]
                        .iter()
                        .any(|previous| previous.property == animation.property)
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "keyframe target {} cannot update a property more than once",
                            target.clip_id
                        )));
                    }
                }
            }

            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let mut changed_ids = Vec::with_capacity(targets.len().saturating_mul(3));
            let mut seen_changed_ids = HashSet::with_capacity(targets.len().saturating_mul(3));
            for target in targets {
                let mut found = false;
                for track in &mut sequence.tracks {
                    if let Some(clip) = track
                        .clips
                        .iter_mut()
                        .find(|clip| clip.id == target.clip_id)
                    {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let edited_properties = target
                            .animations
                            .iter()
                            .map(|animation| animation.property)
                            .collect::<Vec<_>>();
                        qicut_forget_clip_motion_properties(clip, &edited_properties);
                        for animation in target.animations {
                            if let Some(existing) = clip
                                .animations
                                .iter_mut()
                                .find(|existing| existing.property == animation.property)
                            {
                                existing.keyframes = animation.keyframes;
                            } else {
                                clip.animations.push(animation);
                            }
                        }
                        for id in [sequence.id.clone(), track.id.clone(), clip.id.clone()] {
                            if seen_changed_ids.insert(id.clone()) {
                                changed_ids.push(id);
                            }
                        }
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Err(QiCutCoreError::NotFound(target.clip_id));
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::PatchTimelineKeyframes { sequence_id, edits } => {
            if edits.is_empty() || edits.len() > 2048 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a timeline keyframe patch must include between 1 and 2048 mutations"
                        .to_owned(),
                ));
            }

            let mut unique_targets = Vec::with_capacity(edits.len());
            for edit in &edits {
                let (clip_id, property, at_us) = match edit {
                    QiCutTimelineKeyframeMutation::Upsert {
                        clip_id,
                        property,
                        keyframe,
                    } => (clip_id.as_str(), *property, keyframe.at_us),
                    QiCutTimelineKeyframeMutation::Remove {
                        clip_id,
                        property,
                        at_us,
                    } => (clip_id.as_str(), *property, *at_us),
                };
                let identity = (clip_id, property, at_us);
                if unique_targets.contains(&identity) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "a timeline keyframe patch cannot edit the same key more than once: {clip_id} at {at_us}"
                    )));
                }
                unique_targets.push(identity);
            }

            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let mut changed_ids = Vec::with_capacity(edits.len().saturating_mul(3));
            let mut seen_changed_ids = HashSet::with_capacity(edits.len().saturating_mul(3));
            for edit in edits {
                let (clip_id, property) = match &edit {
                    QiCutTimelineKeyframeMutation::Upsert {
                        clip_id, property, ..
                    }
                    | QiCutTimelineKeyframeMutation::Remove {
                        clip_id, property, ..
                    } => (clip_id.clone(), *property),
                };
                let mut location = None;
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        qicut_forget_clip_motion_properties(clip, std::slice::from_ref(&property));
                        match edit {
                            QiCutTimelineKeyframeMutation::Upsert { keyframe, .. } => {
                                if let Some(animation) = clip
                                    .animations
                                    .iter_mut()
                                    .find(|animation| animation.property == property)
                                {
                                    qicut_upsert_keyframe_at(&mut animation.keyframes, *keyframe);
                                } else {
                                    clip.animations.push(QiCutAnimationTrack {
                                        property,
                                        keyframes: vec![*keyframe],
                                    });
                                }
                            }
                            QiCutTimelineKeyframeMutation::Remove { at_us, .. } => {
                                let animation_index = clip
                                    .animations
                                    .iter()
                                    .position(|animation| animation.property == property)
                                    .ok_or_else(|| {
                                        QiCutCoreError::NotFound(format!(
                                            "keyframe track {property:?} on clip {clip_id}"
                                        ))
                                    })?;
                                if !qicut_remove_keyframe_at(
                                    &mut clip.animations[animation_index].keyframes,
                                    at_us,
                                ) {
                                    return Err(QiCutCoreError::NotFound(format!(
                                        "keyframe at {at_us} on clip {clip_id}"
                                    )));
                                }
                                if clip.animations[animation_index].keyframes.is_empty() {
                                    clip.animations.remove(animation_index);
                                }
                            }
                        }
                        location = Some((track.id.clone(), clip.id.clone()));
                        break;
                    }
                }
                let (track_id, clip_id) =
                    location.ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                for id in [sequence.id.clone(), track_id, clip_id] {
                    if seen_changed_ids.insert(id.clone()) {
                        changed_ids.push(id);
                    }
                }
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::ApplyClipMotionPreset {
            clip_id,
            preset_id,
            duration_us,
        } => {
            for sequence in &mut project.sequences {
                let stage_width = sequence.width;
                let stage_height = sequence.height;
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(
                                "clip motion presets require a video or overlay track".to_owned(),
                            ));
                        }
                        qicut_apply_clip_motion_preset(
                            clip,
                            &preset_id,
                            duration_us,
                            stage_width,
                            stage_height,
                        )
                        .map_err(QiCutCoreError::InvalidOperation)?;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::ClearClipMotionPreset { clip_id, slot } => {
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                            return Err(QiCutCoreError::InvalidOperation(
                                "clip motion presets require a video or overlay track".to_owned(),
                            ));
                        }
                        qicut_clear_clip_motion_preset(clip, slot)
                            .map_err(QiCutCoreError::InvalidOperation)?;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::MoveTimelineKeyframes {
            sequence_id,
            keyframes,
            delta_us,
        } => {
            if keyframes.is_empty() || keyframes.len() > 2048 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a timeline keyframe move must include between 1 and 2048 keyframes".to_owned(),
                ));
            }
            if delta_us == 0 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a timeline keyframe move must use a nonzero time delta".to_owned(),
                ));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let mut unique_keys = Vec::with_capacity(keyframes.len());
            let mut moved = Vec::with_capacity(keyframes.len());
            for keyframe in &keyframes {
                let identity = (
                    keyframe.track_id.as_str(),
                    keyframe.clip_id.as_str(),
                    keyframe.property,
                    keyframe.at_us,
                );
                if unique_keys.contains(&identity) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "a timeline keyframe move cannot list one keyframe more than once"
                            .to_owned(),
                    ));
                }
                unique_keys.push(identity);
                let track = sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == keyframe.track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(keyframe.track_id.clone()))?;
                if track.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {}",
                        track.id
                    )));
                }
                let clip = track
                    .clips
                    .iter()
                    .find(|clip| clip.id == keyframe.clip_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(keyframe.clip_id.clone()))?;
                let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "a keyframe's clip has an invalid timeline duration".to_owned(),
                    )
                })?;
                let minimum_at_us = clip.animation_offset_us;
                let maximum_at_us = minimum_at_us.saturating_add(duration_us);
                let visible_animation_range = i128::from(minimum_at_us)..=i128::from(maximum_at_us);
                let target_at_us = i128::from(keyframe.at_us).saturating_add(i128::from(delta_us));
                if !visible_animation_range.contains(&i128::from(keyframe.at_us))
                    || !visible_animation_range.contains(&target_at_us)
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "keyframe on clip {} would move outside its visible animation range",
                        clip.id
                    )));
                }
                let has_keyframe = clip.animations.iter().any(|animation| {
                    animation.property == keyframe.property
                        && animation
                            .keyframes
                            .iter()
                            .any(|candidate| candidate.at_us == keyframe.at_us)
                });
                if !has_keyframe {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "keyframe {:?} at {} was not found on clip {}",
                        keyframe.property, keyframe.at_us, clip.id
                    )));
                }
                moved.push((
                    keyframe.track_id.clone(),
                    keyframe.clip_id.clone(),
                    keyframe.property,
                    keyframe.at_us,
                    target_at_us as u64,
                ));
            }

            let mut processed_animations = Vec::new();
            let mut affected_ids = vec![sequence.id.clone()];
            for (track_id, clip_id, property, _, _) in &moved {
                for id in [track_id, clip_id] {
                    if !affected_ids.contains(id) {
                        affected_ids.push(id.clone());
                    }
                }
                if processed_animations.iter().any(
                    |(processed_track, processed_clip, processed_property)| {
                        processed_track == track_id
                            && processed_clip == clip_id
                            && processed_property == property
                    },
                ) {
                    continue;
                }
                processed_animations.push((track_id.clone(), clip_id.clone(), *property));
                let track = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == *track_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
                let clip = track
                    .clips
                    .iter_mut()
                    .find(|clip| clip.id == *clip_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
                qicut_forget_clip_motion_properties(clip, std::slice::from_ref(property));
                let animation = clip
                    .animations
                    .iter_mut()
                    .find(|animation| animation.property == *property)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "a selected keyframe track no longer exists".to_owned(),
                        )
                    })?;
                let moved_times = moved
                    .iter()
                    .filter(
                        |(candidate_track, candidate_clip, candidate_property, _, _)| {
                            candidate_track == track_id
                                && candidate_clip == clip_id
                                && candidate_property == property
                        },
                    )
                    .map(|(_, _, _, from_us, to_us)| (*from_us, *to_us))
                    .collect::<Vec<_>>();
                let landed_times = moved_times
                    .iter()
                    .map(|(_, to_us)| *to_us)
                    .collect::<HashSet<_>>();
                animation.keyframes = std::mem::take(&mut animation.keyframes)
                    .into_iter()
                    .filter_map(|mut keyframe| {
                        if let Some((_, target_at_us)) = moved_times
                            .iter()
                            .find(|(source_at_us, _)| *source_at_us == keyframe.at_us)
                        {
                            keyframe.at_us = *target_at_us;
                            Some(keyframe)
                        } else if landed_times.contains(&keyframe.at_us) {
                            None
                        } else {
                            Some(keyframe)
                        }
                    })
                    .collect();
                animation.keyframes.sort_by_key(|keyframe| keyframe.at_us);
            }
            Ok(affected_ids)
        }
        QiCutEditCommand::SetTrackState {
            track_id,
            enabled,
            muted,
            locked,
            collapsed,
        } => {
            if enabled.is_none() && muted.is_none() && locked.is_none() && collapsed.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "track state update must set at least one property".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                if let Some(track) = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    if let Some(enabled) = enabled {
                        track.enabled = enabled;
                    }
                    if let Some(muted) = muted {
                        track.muted = muted;
                    }
                    if let Some(locked) = locked {
                        track.locked = locked;
                    }
                    if let Some(collapsed) = collapsed {
                        track.collapsed = collapsed;
                    }
                    return Ok(vec![sequence.id.clone(), track_id]);
                }
            }
            Err(QiCutCoreError::NotFound(track_id))
        }
        QiCutEditCommand::SetTrackAudioMix {
            track_id,
            gain,
            pan,
        } => {
            if gain.is_none() && pan.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "track audio mix update must set gain or pan".to_owned(),
                ));
            }
            if gain.is_some_and(|value| !value.is_finite() || !(0.0..=100.0).contains(&value)) {
                return Err(QiCutCoreError::InvalidOperation(
                    "track audio gain must be finite and between 0 and 100×".to_owned(),
                ));
            }
            if pan.is_some_and(|value| !value.is_finite() || !(-1.0..=1.0).contains(&value)) {
                return Err(QiCutCoreError::InvalidOperation(
                    "track audio pan must be finite and between -1 and 1".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                if let Some(track) = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    if track.kind == QiCutTrackKind::Captions {
                        return Err(QiCutCoreError::InvalidOperation(
                            "caption tracks do not support audio mixing".to_owned(),
                        ));
                    }
                    if let Some(gain) = gain {
                        track.audio_gain = gain;
                    }
                    if let Some(pan) = pan {
                        track.audio_pan = pan;
                    }
                    return Ok(vec![sequence.id.clone(), track_id]);
                }
            }
            Err(QiCutCoreError::NotFound(track_id))
        }
        QiCutEditCommand::SetTrackAudioRole { track_id, role } => {
            for sequence in &mut project.sequences {
                if let Some(track) = sequence
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                {
                    if role.is_some() && track.kind == QiCutTrackKind::Captions {
                        return Err(QiCutCoreError::InvalidOperation(
                            "caption tracks cannot have an audio stem role".to_owned(),
                        ));
                    }
                    track.audio_role_override = role;
                    return Ok(vec![sequence.id.clone(), track_id]);
                }
            }
            Err(QiCutCoreError::NotFound(track_id))
        }
        QiCutEditCommand::SetTrackHeight {
            sequence_id,
            track_id,
            height_px,
        } => {
            if let Some(height_px) = height_px
                && (!(QICUT_TRACK_HEIGHT_MIN_PX..=QICUT_TRACK_HEIGHT_MAX_PX).contains(&height_px))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track height must be between {QICUT_TRACK_HEIGHT_MIN_PX} and {QICUT_TRACK_HEIGHT_MAX_PX} pixels"
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track_index = sequence
                .tracks
                .iter()
                .position(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            let track = &mut sequence.tracks[track_index];
            if height_px.is_some()
                && track.kind == QiCutTrackKind::Video
                && track_index == 0
                && height_px.is_some_and(|height| height < QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "the primary video track must be at least {QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX} pixels high"
                )));
            }
            track.timeline_height_px = height_px;
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::SetTimelineMarker {
            sequence_id,
            mut marker,
        } => {
            let sequence_index = project
                .sequences
                .iter()
                .position(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let existing_index = project.sequences[sequence_index]
                .markers
                .iter()
                .position(|existing| existing.id == marker.id);
            if existing_index.is_none() && qicut_project_contains_id(project, &marker.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    marker.id
                )));
            }
            marker.name = marker
                .name
                .take()
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty());
            let sequence = &mut project.sequences[sequence_index];
            if let Some(index) = existing_index {
                sequence.markers[index] = marker.clone();
            } else {
                if sequence.markers.len() >= qicut_project::QICUT_TIMELINE_MARKER_LIMIT {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "a sequence may contain at most {} timeline markers",
                        qicut_project::QICUT_TIMELINE_MARKER_LIMIT
                    )));
                }
                sequence.markers.push(marker.clone());
            }
            Ok(vec![sequence_id, marker.id])
        }
        QiCutEditCommand::RemoveTimelineMarker {
            sequence_id,
            marker_id,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let original_len = sequence.markers.len();
            sequence.markers.retain(|marker| marker.id != marker_id);
            if sequence.markers.len() == original_len {
                return Err(QiCutCoreError::NotFound(marker_id));
            }
            Ok(vec![sequence_id, marker_id])
        }
        QiCutEditCommand::CreateTrack {
            sequence_id,
            track_id,
            name,
            kind,
            index,
        } => {
            if qicut_project_contains_id(project, &track_id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {track_id}"
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let insertion_index = index.unwrap_or(sequence.tracks.len());
            if insertion_index > sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track insertion index {insertion_index} exceeds the track count {}",
                    sequence.tracks.len()
                )));
            }
            sequence.tracks.insert(
                insertion_index,
                QiCutTrack {
                    id: track_id.clone(),
                    name,
                    kind,
                    enabled: true,
                    muted: false,
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    locked: false,
                    timeline_height_px: None,
                    collapsed: false,
                    audio_role_override: None,
                    clips: Vec::new(),
                    captions: Vec::new(),
                    caption_header: None,
                    caption_language: None,
                    caption_label: None,
                    caption_notes: Vec::new(),
                    caption_regions: Vec::new(),
                    caption_styles: Vec::new(),
                },
            );
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::CreateCaptionTrack {
            sequence_id,
            track,
            index,
        } => {
            if track.kind != QiCutTrackKind::Captions || !track.clips.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(
                    "a new translated track must be a captions track without clips".to_owned(),
                ));
            }
            if qicut_project_contains_id(project, &track.id) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists: {}",
                    track.id
                )));
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let insertion_index = index.unwrap_or(sequence.tracks.len());
            if insertion_index > sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track insertion index {insertion_index} exceeds the track count {}",
                    sequence.tracks.len()
                )));
            }
            let track_id = track.id.clone();
            sequence.tracks.insert(insertion_index, track);
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::DeleteTrack {
            sequence_id,
            track_id,
        } => qicut_timeline_tracks::qicut_delete_track(project, sequence_id, track_id),
        QiCutEditCommand::SetCaptionCue {
            sequence_id,
            track_id,
            cue,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let cue_id = cue.id.clone();
            if let Some(existing) = track
                .captions
                .iter_mut()
                .find(|existing| existing.id == cue_id)
            {
                *existing = cue;
            } else {
                track.captions.push(cue);
            }
            Ok(vec![sequence_id, track_id, cue_id])
        }
        QiCutEditCommand::SetCaptionCueAndStyles {
            sequence_id,
            track_id,
            cue,
            styles,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let cue_id = cue.id.clone();
            let existing = track
                .captions
                .iter_mut()
                .find(|existing| existing.id == cue_id)
                .ok_or_else(|| QiCutCoreError::NotFound(cue_id.clone()))?;
            *existing = cue;
            track.caption_styles = styles;
            Ok(vec![sequence_id, track_id, cue_id])
        }
        QiCutEditCommand::SetCaptionCuesAndStyles {
            sequence_id,
            track_id,
            cues,
            styles,
        } => {
            if cues.is_empty() || cues.len() > 256 {
                return Err(QiCutCoreError::InvalidOperation(
                    "cues must contain 1–256 caption cues".to_owned(),
                ));
            }
            let mut unique_cue_ids = BTreeSet::new();
            for cue in &cues {
                if !unique_cue_ids.insert(cue.id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "cues contains a duplicate cue ID: {}",
                        cue.id
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            for cue in &cues {
                if !track.captions.iter().any(|existing| existing.id == cue.id) {
                    return Err(QiCutCoreError::NotFound(cue.id.clone()));
                }
            }
            let cue_ids = cues.iter().map(|cue| cue.id.clone()).collect::<Vec<_>>();
            for cue in cues {
                let existing = track
                    .captions
                    .iter_mut()
                    .find(|existing| existing.id == cue.id)
                    .ok_or_else(|| QiCutCoreError::NotFound(cue.id.clone()))?;
                *existing = cue;
            }
            track.caption_styles = styles;
            let mut changed_ids = vec![sequence_id, track_id];
            changed_ids.extend(cue_ids);
            Ok(changed_ids)
        }
        QiCutEditCommand::DeleteCaptionCue {
            sequence_id,
            track_id,
            caption_id,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            let cue_index = track
                .captions
                .iter()
                .position(|cue| cue.id == caption_id)
                .ok_or_else(|| QiCutCoreError::NotFound(caption_id.clone()))?;
            track.captions.remove(cue_index);
            Ok(vec![sequence_id, track_id, caption_id])
        }
        QiCutEditCommand::DeleteCaptionCues {
            sequence_id,
            track_id,
            caption_ids,
        } => {
            if caption_ids.is_empty() || caption_ids.len() > 4_096 {
                return Err(QiCutCoreError::InvalidOperation(
                    "caption_ids must contain 1–4096 cue IDs".to_owned(),
                ));
            }
            let mut unique_caption_ids = BTreeSet::new();
            for caption_id in &caption_ids {
                if !unique_caption_ids.insert(caption_id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "caption_ids contains a duplicate cue ID: {caption_id}"
                    )));
                }
            }
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            for caption_id in &caption_ids {
                if !track.captions.iter().any(|cue| cue.id == *caption_id) {
                    return Err(QiCutCoreError::NotFound(caption_id.clone()));
                }
            }
            track
                .captions
                .retain(|cue| !unique_caption_ids.contains(cue.id.as_str()));
            let mut changed_ids = vec![sequence_id, track_id];
            changed_ids.extend(caption_ids);
            Ok(changed_ids)
        }
        QiCutEditCommand::SetReviewAnnotation { annotation } => {
            let annotation_id = annotation.id.clone();
            let sequence_id = annotation.sequence_id.clone();
            if let Some(existing) = project
                .review_annotations
                .iter_mut()
                .find(|existing| existing.id == annotation_id)
            {
                let mut annotation = annotation;
                annotation.replies = existing.replies.clone();
                *existing = annotation;
            } else {
                if qicut_project_contains_id(project, &annotation_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists: {annotation_id}"
                    )));
                }
                project.review_annotations.push(annotation);
            }
            Ok(vec![sequence_id, annotation_id])
        }
        QiCutEditCommand::DeleteReviewAnnotation { annotation_id } => {
            let index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[index].sequence_id.clone();
            let reply_ids = project.review_annotations[index]
                .replies
                .iter()
                .map(|reply| reply.id.clone())
                .collect::<Vec<_>>();
            project.review_annotations.remove(index);
            Ok(std::iter::once(sequence_id)
                .chain(std::iter::once(annotation_id))
                .chain(reply_ids)
                .collect())
        }
        QiCutEditCommand::SetReviewReply {
            annotation_id,
            reply,
        } => {
            let annotation_index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[annotation_index]
                .sequence_id
                .clone();
            if let Some(reply_index) = project.review_annotations[annotation_index]
                .replies
                .iter()
                .position(|existing| existing.id == reply.id)
            {
                project.review_annotations[annotation_index].replies[reply_index] = reply.clone();
            } else {
                if project.review_annotations[annotation_index].replies.len()
                    >= QICUT_REVIEW_REPLY_LIMIT
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "a review annotation may contain at most {QICUT_REVIEW_REPLY_LIMIT} replies"
                    )));
                }
                if qicut_project_contains_id(project, &reply.id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "object ID already exists: {}",
                        reply.id
                    )));
                }
                project.review_annotations[annotation_index]
                    .replies
                    .push(reply.clone());
            }
            Ok(vec![sequence_id, annotation_id, reply.id])
        }
        QiCutEditCommand::DeleteReviewReply {
            annotation_id,
            reply_id,
        } => {
            let annotation_index = project
                .review_annotations
                .iter()
                .position(|annotation| annotation.id == annotation_id)
                .ok_or_else(|| QiCutCoreError::NotFound(annotation_id.clone()))?;
            let sequence_id = project.review_annotations[annotation_index]
                .sequence_id
                .clone();
            let reply_index = project.review_annotations[annotation_index]
                .replies
                .iter()
                .position(|reply| reply.id == reply_id)
                .ok_or_else(|| QiCutCoreError::NotFound(reply_id.clone()))?;
            project.review_annotations[annotation_index]
                .replies
                .remove(reply_index);
            Ok(vec![sequence_id, annotation_id, reply_id])
        }
        QiCutEditCommand::ReplaceTrackCaptions {
            sequence_id,
            track_id,
            captions,
            caption_header,
            caption_language,
            caption_label,
            caption_notes,
            caption_regions,
            caption_styles,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            track.captions = captions;
            track.caption_header = caption_header;
            track.caption_language = caption_language;
            track.caption_label = caption_label;
            track.caption_notes = caption_notes;
            track.caption_regions = caption_regions;
            track.caption_styles = caption_styles;
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            if track.kind != QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track {track_id} is not a captions track"
                )));
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {track_id}"
                )));
            }
            track.caption_styles = styles;
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::CreateCanvasBoard { board } => {
            if project.canvases.len() >= QICUT_CANVAS_BOARD_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "project already has {QICUT_CANVAS_BOARD_LIMIT} Canvas boards"
                )));
            }
            if !qicut_canvas_id_is_valid(&board.id) || qicut_project_contains_id(project, &board.id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas board ID is invalid or already exists: {}",
                    board.id
                )));
            }
            let board_id = board.id.clone();
            project.canvases.push(board);
            Ok(vec![board_id])
        }
        QiCutEditCommand::DeleteCanvasBoard { board_id } => {
            if project.canvases.len() <= 1 {
                return Err(QiCutCoreError::InvalidOperation(
                    "a project must retain at least one Canvas board".to_owned(),
                ));
            }
            let index = project
                .canvases
                .iter()
                .position(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            project.canvases.remove(index);
            Ok(vec![board_id])
        }
        QiCutEditCommand::EditCanvasBoard { board_id, edits } => {
            let board = project
                .canvases
                .iter_mut()
                .find(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            let mut changed_ids =
                qicut_apply_canvas_edits(board, edits).map_err(QiCutCoreError::InvalidOperation)?;
            changed_ids.push(board_id);
            Ok(changed_ids)
        }
        QiCutEditCommand::AddCanvasCutToTimeline {
            board_id,
            cut_node_id,
            sequence_id,
            track_id,
            start_us,
            still_duration_us,
        } => {
            if !(1_000..=600_000_000).contains(&still_duration_us) {
                return Err(QiCutCoreError::InvalidOperation(
                    "still_duration_us must be between 1000 and 600000000 microseconds".to_owned(),
                ));
            }

            let board = project
                .canvases
                .iter()
                .find(|board| board.id == board_id)
                .ok_or_else(|| QiCutCoreError::NotFound(board_id.clone()))?;
            let cut_node = board
                .nodes
                .iter()
                .find(|node| node.id == cut_node_id)
                .ok_or_else(|| QiCutCoreError::NotFound(cut_node_id.clone()))?;
            if !matches!(cut_node.kind, QiCutCanvasNodeKind::Cut) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas node is not a cut-order node: {cut_node_id}"
                )));
            }

            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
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
            if track.kind == QiCutTrackKind::Captions {
                return Err(QiCutCoreError::InvalidOperation(
                    "Canvas cuts cannot be placed on a captions track".to_owned(),
                ));
            }

            let mut incoming = board
                .edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.to == cut_node_id)
                .collect::<Vec<_>>();
            incoming.sort_by_key(|(index, edge)| (edge.order.unwrap_or(usize::MAX), *index));
            if incoming.is_empty() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "Canvas cut has no incoming media nodes: {cut_node_id}"
                )));
            }

            let mut clip_plan = Vec::with_capacity(incoming.len());
            for (ordinal, (_, edge)) in incoming.into_iter().enumerate() {
                let source_node = board
                    .nodes
                    .iter()
                    .find(|node| node.id == edge.from)
                    .ok_or_else(|| QiCutCoreError::NotFound(edge.from.clone()))?;
                let asset_id = match &source_node.kind {
                    QiCutCanvasNodeKind::Asset { asset_id, .. } => asset_id,
                    QiCutCanvasNodeKind::Generation { task } => {
                        task.active_asset_id.as_ref().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "generation node has no active output asset: {}",
                                source_node.id
                            ))
                        })?
                    }
                    _ => {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "Canvas cut input is not a media or completed generation node: {}",
                            source_node.id
                        )));
                    }
                };
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                let is_audio = asset.kind == QiCutAssetKind::Audio;
                if (is_audio && track.kind != QiCutTrackKind::Audio)
                    || (!is_audio
                        && !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset {} is incompatible with {:?} track {}",
                        asset.id, track.kind, track_id
                    )));
                }
                let source_duration_us = match asset.kind {
                    QiCutAssetKind::Image => still_duration_us,
                    QiCutAssetKind::Video | QiCutAssetKind::Audio => asset
                        .duration_us
                        .filter(|duration| *duration > 0)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "asset has no usable probed duration: {}",
                                asset.id
                            ))
                        })?,
                };
                if source_duration_us == 0 {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "asset duration must be positive: {}",
                        asset.id
                    )));
                }
                let clip_id = qicut_canvas_cut_clip_id(&board_id, &cut_node_id, ordinal);
                if qicut_project_contains_id(project, &clip_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "Canvas cut clip ID already exists: {clip_id}"
                    )));
                }
                clip_plan.push((clip_id, asset.id.clone(), source_duration_us));
            }

            let mut next_start_us = start_us;
            let mut clips = Vec::with_capacity(clip_plan.len());
            for (clip_id, asset_id, source_duration_us) in clip_plan {
                let next_end_us =
                    next_start_us
                        .checked_add(source_duration_us)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "Canvas cut timeline placement exceeds the supported time range"
                                    .to_owned(),
                            )
                        })?;
                clips.push(QiCutClip {
                    id: clip_id,
                    link_group_id: None,
                    source: QiCutClipSource::Asset { asset_id },
                    start_us: next_start_us,
                    source_in_us: 0,
                    source_out_us: source_duration_us,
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
                    visual: QiCutClipVisual::default(),
                    animations: Vec::new(),
                    motion_presets: Vec::new(),
                    animation_offset_us: 0,
                });
                next_start_us = next_end_us;
            }

            let changed_clip_ids = clips.iter().map(|clip| clip.id.clone()).collect::<Vec<_>>();
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            track.clips.extend(clips);
            let mut changed_ids = vec![sequence_id, track_id, board_id, cut_node_id];
            changed_ids.extend(changed_clip_ids);
            Ok(changed_ids)
        }
        QiCutEditCommand::MoveTrack {
            sequence_id,
            track_id,
            destination_index,
        } => {
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            if destination_index >= sequence.tracks.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track destination index {destination_index} is outside the track count {}",
                    sequence.tracks.len()
                )));
            }
            let source_index = sequence
                .tracks
                .iter()
                .position(|track| track.id == track_id)
                .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
            let track = sequence.tracks.remove(source_index);
            sequence.tracks.insert(destination_index, track);
            Ok(vec![sequence_id, track_id])
        }
        QiCutEditCommand::OrganizeTracks {
            sequence_id,
            protected_track_ids,
        } => qicut_timeline_organization::qicut_organize_tracks(
            project,
            &sequence_id,
            &protected_track_ids,
        ),
        QiCutEditCommand::SetClipState {
            clip_id,
            enabled,
            audio_gain,
            audio_pan,
        } => {
            if enabled.is_none() && audio_gain.is_none() && audio_pan.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "clip state update must set at least one property".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(enabled) = enabled {
                            clip.enabled = enabled;
                        }
                        if let Some(audio_gain) = audio_gain {
                            clip.audio_gain = audio_gain;
                        }
                        if let Some(audio_pan) = audio_pan {
                            clip.audio_pan = audio_pan;
                        }
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipsEnabled { clip_ids, enabled } => {
            qicut_set_clips_enabled(project, clip_ids, enabled)
        }
        QiCutEditCommand::SetClipAudioFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "audio fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(fade_in_us) = fade_in_us {
                            clip.audio_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.audio_fade_out_us = fade_out_us;
                        }
                        clip.audio_fade_origin_duration_us =
                            clip.timeline_duration_us().ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "clip has an invalid source range".to_owned(),
                                )
                            })?;
                        clip.audio_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipVisualFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "visual fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        if let Some(fade_in_us) = fade_in_us {
                            clip.visual_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.visual_fade_out_us = fade_out_us;
                        }
                        clip.visual_fade_origin_duration_us =
                            clip.timeline_duration_us().ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(
                                    "clip has an invalid source range".to_owned(),
                                )
                            })?;
                        clip.visual_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::SetClipFades {
            clip_id,
            fade_in_us,
            fade_out_us,
        } => {
            if fade_in_us.is_none() && fade_out_us.is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "fade update must set fade_in_us or fade_out_us".to_owned(),
                ));
            }
            for sequence in &mut project.sequences {
                for track in &mut sequence.tracks {
                    if let Some(clip) = track.clips.iter_mut().find(|clip| clip.id == clip_id) {
                        if track.locked {
                            return Err(QiCutCoreError::InvalidOperation(format!(
                                "track is locked: {}",
                                track.id
                            )));
                        }
                        let origin_duration_us = clip.timeline_duration_us().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip has an invalid source range".to_owned(),
                            )
                        })?;
                        if let Some(fade_in_us) = fade_in_us {
                            clip.audio_fade_in_us = fade_in_us;
                            clip.visual_fade_in_us = fade_in_us;
                        }
                        if let Some(fade_out_us) = fade_out_us {
                            clip.audio_fade_out_us = fade_out_us;
                            clip.visual_fade_out_us = fade_out_us;
                        }
                        clip.audio_fade_origin_duration_us = origin_duration_us;
                        clip.audio_fade_offset_us = 0;
                        clip.visual_fade_origin_duration_us = origin_duration_us;
                        clip.visual_fade_offset_us = 0;
                        return Ok(vec![sequence.id.clone(), track.id.clone(), clip_id]);
                    }
                }
            }
            Err(QiCutCoreError::NotFound(clip_id))
        }
        QiCutEditCommand::ApplyTimelineTransition {
            transition_id,
            sequence_id,
            kind,
            move_preset,
            edge,
            first_clip_id,
            second_clip_id,
            duration_us,
            ripple,
        } => qicut_timeline_transitions::qicut_apply_transition(
            project,
            qicut_timeline_transitions::QiCutTimelineTransitionRequest {
                transition_id,
                sequence_id,
                kind,
                move_preset,
                edge,
                first_clip_id,
                second_clip_id,
                duration_us,
                ripple,
            },
        ),
        QiCutEditCommand::ResizeTimelineTransition {
            transition_id,
            duration_us,
            ripple,
        } => qicut_timeline_transitions::qicut_resize_transition(
            project,
            transition_id,
            duration_us,
            ripple,
        ),
        QiCutEditCommand::RemoveTimelineTransition {
            transition_id,
            ripple,
        } => qicut_timeline_transitions::qicut_remove_transition(project, transition_id, ripple),
        QiCutEditCommand::CompoundTimelineClips {
            sequence_id,
            clip_ids,
            composition_id,
            nested_sequence_id,
            compound_clip_id,
            name,
        } => qicut_compound::qicut_compound_timeline_clips(
            project,
            &sequence_id,
            &clip_ids,
            &composition_id,
            &nested_sequence_id,
            &compound_clip_id,
            name,
        ),
        QiCutEditCommand::DissolveCompoundClip {
            sequence_id,
            clip_id,
        } => qicut_compound::qicut_dissolve_compound_clip(project, &sequence_id, &clip_id),
        QiCutEditCommand::CreateComposition { composition } => {
            let changed_id = composition.id.clone();
            project.compositions.push(composition);
            Ok(vec![changed_id])
        }
        QiCutEditCommand::CreateCompositionClip {
            sequence_id,
            track_id,
            composition_id,
            clip_id,
            name,
            start_us,
            duration_us,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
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
            if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err(QiCutCoreError::InvalidOperation(
                    "composition clips require a video or overlay track".to_owned(),
                ));
            }
            if duration_us == 0 || start_us.checked_add(duration_us).is_none() {
                return Err(QiCutCoreError::InvalidOperation(
                    "composition clip duration must be positive and its end time must not overflow"
                        .to_owned(),
                ));
            }
            if project
                .compositions
                .iter()
                .any(|composition| composition.id == composition_id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "composition ID already exists: {composition_id}"
                )));
            }
            let composition = QiCutComposition {
                id: composition_id.clone(),
                name,
                width: sequence.width,
                height: sequence.height,
                duration_us,
                layers: Vec::new(),
                source_document_path: None,
                timeline_sequence_id: None,
                provenance: None,
                timeline_track_origins: Vec::new(),
            };
            let clip = QiCutClip {
                id: clip_id.clone(),
                link_group_id: None,
                source: QiCutClipSource::Composition {
                    composition_id: composition_id.clone(),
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
                visual: QiCutClipVisual::default(),
                animations: Vec::new(),
                motion_presets: Vec::new(),
                animation_offset_us: 0,
            };
            project.compositions.push(composition);
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before mutation");
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .expect("track was validated before mutation");
            track.clips.push(clip);
            Ok(vec![sequence_id, track_id, composition_id, clip_id])
        }
        QiCutEditCommand::ImportCommunityPageClip {
            sequence_id,
            track_id,
            mut composition,
            clip_id,
            start_us,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .cloned()
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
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
            if track.kind != QiCutTrackKind::Overlay {
                return Err(QiCutCoreError::InvalidOperation(
                    "community effect and transition pages require an overlay track".to_owned(),
                ));
            }
            let has_community_provenance =
                composition.provenance.as_ref().is_some_and(|provenance| {
                    provenance
                        .source
                        .starts_with("qicut://library/openfilm/community/")
                });
            if composition.timeline_sequence_id.is_some()
                || !composition.timeline_track_origins.is_empty()
                || !has_community_provenance
                || composition.duration_us == 0
                || start_us.checked_add(composition.duration_us).is_none()
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "community page composition must be a bounded, provenance-bearing native page"
                        .to_owned(),
                ));
            }
            if composition.id == clip_id
                || qicut_project_contains_id(project, &composition.id)
                || qicut_project_contains_id(project, &clip_id)
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "community page composition or clip ID is already in use".to_owned(),
                ));
            }
            let mut reserved_ids = HashSet::with_capacity(composition.layers.len() + 2);
            reserved_ids.insert(composition.id.clone());
            reserved_ids.insert(clip_id.clone());
            for (layer_index, layer) in composition.layers.iter_mut().enumerate() {
                let layer_id = (1..=1_000_000_u32)
                    .map(|suffix| format!("qicut_community_layer_{layer_index}_{suffix}"))
                    .find(|candidate| {
                        !reserved_ids.contains(candidate)
                            && !qicut_project_contains_id(project, candidate)
                    })
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "could not assign a unique community composition layer ID".to_owned(),
                        )
                    })?;
                reserved_ids.insert(layer_id.clone());
                layer.id = layer_id;
            }
            composition.source_document_path = None;
            let composition_id = composition.id.clone();
            let duration_us = composition.duration_us;
            let clip = QiCutClip {
                id: clip_id.clone(),
                link_group_id: None,
                source: QiCutClipSource::Composition {
                    composition_id: composition_id.clone(),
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
                visual: QiCutClipVisual::default(),
                animations: Vec::new(),
                motion_presets: Vec::new(),
                animation_offset_us: 0,
            };
            project.compositions.push(composition);
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before mutation");
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .expect("track was validated before mutation");
            let insertion_index = track
                .clips
                .partition_point(|existing| existing.start_us <= start_us);
            track.clips.insert(insertion_index, clip);
            Ok(vec![sequence_id, track_id, composition_id, clip_id])
        }
        QiCutEditCommand::ImportOpenFilmTemplateClip {
            sequence_id,
            track_id,
            create_overlay_track,
            mut composition,
            fonts,
            clip_id,
            start_us,
        } => {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .cloned()
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence.tracks.iter().find(|track| track.id == track_id);
            if create_overlay_track {
                if track.is_some() || qicut_project_contains_id(project, &track_id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "new OpenFilm template overlay track ID is already in use: {track_id}"
                    )));
                }
            } else {
                let track = track.ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
                if track.locked {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "track is locked: {track_id}"
                    )));
                }
                if track.kind != QiCutTrackKind::Overlay {
                    return Err(QiCutCoreError::InvalidOperation(
                        "OpenFilm page templates require an overlay track".to_owned(),
                    ));
                }
            }
            let has_openfilm_template_provenance =
                composition.provenance.as_ref().is_some_and(|provenance| {
                    [
                        "qicut://library/openfilm/title/",
                        "qicut://library/openfilm/effect/",
                    ]
                    .iter()
                    .any(|prefix| provenance.source.starts_with(prefix))
                        && provenance.license.as_deref() == Some("CC0 1.0")
                });
            if composition.timeline_sequence_id.is_some()
                || !composition.timeline_track_origins.is_empty()
                || !has_openfilm_template_provenance
                || composition.duration_us == 0
                || start_us.checked_add(composition.duration_us).is_none()
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "OpenFilm template composition must be a bounded, CC0 native page".to_owned(),
                ));
            }
            if composition.id == clip_id
                || qicut_project_contains_id(project, &composition.id)
                || qicut_project_contains_id(project, &clip_id)
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "OpenFilm template composition or clip ID is already in use".to_owned(),
                ));
            }
            let mut incoming_font_ids = HashSet::with_capacity(fonts.len());
            for font in &fonts {
                qicut_validate_project_asset_id(&font.id)?;
                if !incoming_font_ids.insert(font.id.as_str()) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "OpenFilm template font ID repeats in the import: {}",
                        font.id
                    )));
                }
                if let Some(existing) = project.fonts.iter().find(|existing| existing.id == font.id)
                {
                    if existing.relative_path != font.relative_path
                        || existing.family != font.family
                        || existing.weight != font.weight
                        || existing.style != font.style
                    {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "OpenFilm template font ID conflicts with a different project font: {}",
                            font.id
                        )));
                    }
                } else if qicut_project_contains_id(project, &font.id) {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "OpenFilm template font ID conflicts with another project object: {}",
                        font.id
                    )));
                }
            }
            for font in fonts {
                if let Some(existing) = project
                    .fonts
                    .iter_mut()
                    .find(|existing| existing.id == font.id)
                {
                    for source in font.openfilm_sources {
                        if !existing.openfilm_sources.contains(&source) {
                            existing.openfilm_sources.push(source);
                        }
                    }
                } else {
                    project.fonts.push(font);
                }
            }
            if create_overlay_track {
                let sequence = project
                    .sequences
                    .iter_mut()
                    .find(|sequence| sequence.id == sequence_id)
                    .expect("sequence was validated before mutation");
                let insertion_index = sequence
                    .tracks
                    .iter()
                    .position(|track| {
                        matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Captions)
                    })
                    .unwrap_or(sequence.tracks.len());
                sequence.tracks.insert(
                    insertion_index,
                    QiCutTrack {
                        id: track_id.clone(),
                        name: "Overlay".to_owned(),
                        kind: QiCutTrackKind::Overlay,
                        enabled: true,
                        muted: false,
                        audio_gain: 1.0,
                        audio_pan: 0.0,
                        locked: false,
                        timeline_height_px: None,
                        collapsed: false,
                        audio_role_override: None,
                        clips: Vec::new(),
                        captions: Vec::new(),
                        caption_header: None,
                        caption_language: None,
                        caption_label: None,
                        caption_notes: Vec::new(),
                        caption_regions: Vec::new(),
                        caption_styles: Vec::new(),
                    },
                );
            }
            let mut reserved_ids = HashSet::with_capacity(composition.layers.len() + 2);
            reserved_ids.insert(composition.id.clone());
            reserved_ids.insert(clip_id.clone());
            for (layer_index, layer) in composition.layers.iter_mut().enumerate() {
                let layer_id = (1..=1_000_000_u32)
                    .map(|suffix| format!("qicut_openfilm_template_layer_{layer_index}_{suffix}"))
                    .find(|candidate| {
                        !reserved_ids.contains(candidate)
                            && !qicut_project_contains_id(project, candidate)
                    })
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "could not assign a unique OpenFilm template layer ID".to_owned(),
                        )
                    })?;
                reserved_ids.insert(layer_id.clone());
                layer.id = layer_id;
            }
            composition.source_document_path = None;
            let composition_id = composition.id.clone();
            let duration_us = composition.duration_us;
            let clip = QiCutClip {
                id: clip_id.clone(),
                link_group_id: None,
                source: QiCutClipSource::Composition {
                    composition_id: composition_id.clone(),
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
                visual: QiCutClipVisual::default(),
                animations: Vec::new(),
                motion_presets: Vec::new(),
                animation_offset_us: 0,
            };
            project.compositions.push(composition);
            let sequence = project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .expect("sequence was validated before mutation");
            let track = sequence
                .tracks
                .iter_mut()
                .find(|track| track.id == track_id)
                .expect("track was validated before mutation");
            let insertion_index = track
                .clips
                .partition_point(|existing| existing.start_us <= start_us);
            track.clips.insert(insertion_index, clip);
            Ok(vec![sequence_id, track_id, composition_id, clip_id])
        }
        QiCutEditCommand::DeleteComposition { composition_id } => {
            let referenced_by_clip = project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .any(|clip| {
                    matches!(
                        &clip.source,
                        qicut_project::QiCutClipSource::Composition { composition_id: referenced }
                            if referenced == &composition_id
                    )
                });
            let referenced_by_layer = project.compositions.iter().any(|composition| {
                composition.layers.iter().any(|layer| {
                    matches!(
                        &layer.content,
                        QiCutLayerContent::Composition { composition_id: referenced }
                            if referenced == &composition_id
                    )
                })
            });
            if referenced_by_clip || referenced_by_layer {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "composition is still referenced: {composition_id}"
                )));
            }
            let index = project
                .compositions
                .iter()
                .position(|composition| composition.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let nested_sequence_id = (!project.compositions[index]
                .timeline_track_origins
                .is_empty())
            .then(|| project.compositions[index].timeline_sequence_id.clone())
            .flatten();
            project.compositions.remove(index);
            let mut changed_ids = vec![composition_id];
            if let Some(sequence_id) = nested_sequence_id
                && !project.compositions.iter().any(|composition| {
                    composition.timeline_sequence_id.as_deref() == Some(sequence_id.as_str())
                })
            {
                project
                    .sequences
                    .retain(|sequence| sequence.id != sequence_id);
                project.transitions.retain(|transition| {
                    if transition.sequence_id == sequence_id {
                        changed_ids.push(transition.id.clone());
                        false
                    } else {
                        true
                    }
                });
                project.review_annotations.retain(|annotation| {
                    if annotation.sequence_id == sequence_id {
                        changed_ids.push(annotation.id.clone());
                        false
                    } else {
                        true
                    }
                });
                changed_ids.push(sequence_id);
            }
            Ok(changed_ids)
        }
        QiCutEditCommand::AddLayer {
            composition_id,
            layer,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let changed_id = layer.id.clone();
            composition.layers.push(layer);
            Ok(vec![composition_id, changed_id])
        }
        QiCutEditCommand::DeleteLayer {
            composition_id,
            layer_id,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let index = composition
                .layers
                .iter()
                .position(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            composition.layers.remove(index);
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::MoveLayer {
            composition_id,
            layer_id,
            destination_index,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            if destination_index >= composition.layers.len() {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "layer destination index {destination_index} is outside the layer count {}",
                    composition.layers.len()
                )));
            }
            let source_index = composition
                .layers
                .iter()
                .position(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            let layer = composition.layers.remove(source_index);
            composition.layers.insert(destination_index, layer);
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::SetLayerVisual { layer_id, visual } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.visual = visual;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerCrop { layer_id, crop } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.crop = crop;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMask { layer_id, mask } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.mask = mask;
                    if mask.is_none() {
                        layer.visual.mask_stroke = None;
                    }
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMaskFade { layer_id, fade } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.mask_fade = fade;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerMaskStroke { layer_id, stroke } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    if stroke.is_some() && layer.visual.mask.is_none() {
                        return Err(QiCutCoreError::InvalidOperation(
                            "a mask stroke requires a geometric mask".to_owned(),
                        ));
                    }
                    layer.visual.mask_stroke = stroke;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerAnchor { layer_id, anchor } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                {
                    layer.visual.anchor = anchor;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerContent { layer_id, content } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.content = content;
                    if !matches!(&layer.content, QiCutLayerContent::Text { .. }) {
                        layer.text_animation = None;
                        layer
                            .animations
                            .retain(|animation| animation.property != QiCutAnimatedProperty::Text);
                    }
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetLayerTextStyle {
            layer_id,
            content,
            visual,
        } => {
            if !matches!(content, QiCutLayerContent::Text { .. }) {
                return Err(QiCutCoreError::InvalidOperation(
                    "text-style updates require native text content".to_owned(),
                ));
            }
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.content = content;
                    layer.visual = visual;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetTextAnimation {
            layer_id,
            animation,
        } => {
            for composition in &mut project.compositions {
                if let Some(layer) = composition
                    .layers
                    .iter_mut()
                    .find(|item| item.id == layer_id)
                {
                    layer.text_animation = animation;
                    return Ok(vec![composition.id.clone(), layer_id]);
                }
            }
            Err(QiCutCoreError::NotFound(layer_id))
        }
        QiCutEditCommand::SetKeyframes {
            composition_id,
            layer_id,
            property,
            keyframes,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let layer = composition
                .layers
                .iter_mut()
                .find(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            if let Some(track) = layer
                .animations
                .iter_mut()
                .find(|track| track.property == property)
            {
                track.keyframes = keyframes;
            } else {
                layer.animations.push(QiCutAnimationTrack {
                    property,
                    keyframes,
                });
            }
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::SetCompositionKeyframesBatch {
            composition_id,
            targets,
        } => qicut_composition_keyframes::qicut_apply_composition_keyframes_batch(
            project,
            composition_id,
            targets,
        ),
        QiCutEditCommand::PatchCompositionKeyframes {
            composition_id,
            edits,
        } => qicut_composition_keyframes::qicut_patch_composition_keyframes(
            project,
            composition_id,
            edits,
        ),
        QiCutEditCommand::MoveCompositionKeyframes {
            composition_id,
            keyframes,
            delta_us,
        } => qicut_composition_keyframes::qicut_move_composition_keyframes(
            project,
            composition_id,
            keyframes,
            delta_us,
        ),
        QiCutEditCommand::SetLayerKeyframe {
            composition_id,
            layer_id,
            property,
            keyframe,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let layer = composition
                .layers
                .iter_mut()
                .find(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            if let Some(animation) = layer
                .animations
                .iter_mut()
                .find(|animation| animation.property == property)
            {
                qicut_upsert_keyframe_at(&mut animation.keyframes, keyframe);
            } else {
                layer.animations.push(QiCutAnimationTrack {
                    property,
                    keyframes: vec![keyframe],
                });
            }
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::RemoveLayerKeyframe {
            composition_id,
            layer_id,
            property,
            at_us,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let layer = composition
                .layers
                .iter_mut()
                .find(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            let Some(animation_index) = layer
                .animations
                .iter()
                .position(|animation| animation.property == property)
            else {
                return Err(QiCutCoreError::NotFound(format!(
                    "keyframe track {property:?} on layer {layer_id}"
                )));
            };
            if !qicut_remove_keyframe_at(&mut layer.animations[animation_index].keyframes, at_us) {
                return Err(QiCutCoreError::NotFound(format!(
                    "keyframe at {at_us} on layer {layer_id}"
                )));
            }
            if layer.animations[animation_index].keyframes.is_empty() {
                layer.animations.remove(animation_index);
            }
            Ok(vec![composition_id, layer_id])
        }
        QiCutEditCommand::ApplyLayerAnimationPreset {
            composition_id,
            layer_id,
            preset,
            start_us,
            end_us,
        } => {
            let composition = project
                .compositions
                .iter_mut()
                .find(|item| item.id == composition_id)
                .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?;
            let layer = composition
                .layers
                .iter_mut()
                .find(|item| item.id == layer_id)
                .ok_or_else(|| QiCutCoreError::NotFound(layer_id.clone()))?;
            qicut_project::qicut_apply_layer_animation_preset(
                layer,
                preset,
                start_us,
                end_us,
                composition.duration_us,
                composition.width,
                composition.height,
            )
            .map_err(QiCutCoreError::InvalidOperation)?;
            Ok(vec![composition_id, layer_id])
        }
    }
}

fn qicut_exact_source_duration_for_timeline_duration(
    clip: &QiCutClip,
    timeline_duration_us: u64,
) -> Result<u64, QiCutCoreError> {
    let numerator = u128::from(clip.playback_rate.numerator);
    let scaled = u128::from(timeline_duration_us)
        .checked_mul(numerator)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "linked trim source range exceeds the supported range".to_owned(),
            )
        })?;
    let denominator = u128::from(clip.playback_rate.denominator);
    if scaled % denominator != 0 {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "linked trim duration does not map to an exact source range at clip playback rate: {}",
            clip.id
        )));
    }
    let source_duration_us = u64::try_from(scaled / denominator).map_err(|_| {
        QiCutCoreError::InvalidOperation(
            "linked trim source range exceeds the supported range".to_owned(),
        )
    })?;
    if source_duration_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "linked trim would remove all source media from clip {}",
            clip.id
        )));
    }
    Ok(source_duration_us)
}

fn qicut_apply_linked_clip_trim(
    project: &mut QiCutProject,
    clip_id: String,
    source_in_us: u64,
    source_out_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    if source_out_us <= source_in_us {
        return Err(QiCutCoreError::InvalidOperation(
            "source out must be after source in".to_owned(),
        ));
    }
    let sequence_id = project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was found by clip ID");
    let selected_clip = sequence
        .tracks
        .iter()
        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        .expect("clip was found in sequence");
    let original_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let mut selected_replacement = selected_clip.clone();
    selected_replacement.source_in_us = source_in_us;
    selected_replacement.source_out_us = source_out_us;
    let selected_duration_us = selected_replacement.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let duration_delta_us = i128::from(selected_duration_us) - i128::from(original_duration_us);
    let affected_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
    let mut replacements = Vec::with_capacity(affected_clip_ids.len());
    let mut changed_track_ids = Vec::with_capacity(affected_clip_ids.len());
    for affected_clip_id in &affected_clip_ids {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == *affected_clip_id))
            .expect("linked clip ID was expanded from this sequence");
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let original_clip = track
            .clips
            .iter()
            .find(|clip| clip.id == *affected_clip_id)
            .expect("linked clip ID was expanded from this track");
        let companion_duration_unchanged = original_clip.id != clip_id && duration_delta_us == 0;
        let mut replacement = if original_clip.id == clip_id {
            selected_replacement.clone()
        } else if companion_duration_unchanged {
            original_clip.clone()
        } else {
            let target_duration_us =
                i128::from(original_clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip has an invalid source range: {}",
                        original_clip.id
                    ))
                })?)
                .checked_add(duration_delta_us)
                .and_then(|duration| u64::try_from(duration).ok())
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked trim would remove all media from clip {}",
                        original_clip.id
                    ))
                })?;
            let linked_source_duration_us = qicut_exact_source_duration_for_timeline_duration(
                original_clip,
                target_duration_us,
            )?;
            let linked_source_out_us = original_clip
                .source_in_us
                .checked_add(linked_source_duration_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked trim source range overflows for clip {}",
                        original_clip.id
                    ))
                })?;
            let mut linked_clip = original_clip.clone();
            linked_clip.source_out_us = linked_source_out_us;
            linked_clip
        };
        if !companion_duration_unchanged {
            let duration_us = replacement.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "linked trim produced an invalid source range for clip {}",
                    replacement.id
                ))
            })?;
            replacement.audio_fade_origin_duration_us = duration_us;
            replacement.audio_fade_offset_us = 0;
            replacement.audio_fade_in_us = replacement.audio_fade_in_us.min(duration_us);
            replacement.audio_fade_out_us = replacement.audio_fade_out_us.min(duration_us);
            replacement.visual_fade_origin_duration_us = duration_us;
            replacement.visual_fade_offset_us = 0;
            replacement.visual_fade_in_us = replacement.visual_fade_in_us.min(duration_us);
            replacement.visual_fade_out_us = replacement.visual_fade_out_us.min(duration_us);
        }
        if !changed_track_ids.contains(&track.id) {
            changed_track_ids.push(track.id.clone());
        }
        replacements.push((track.id.clone(), replacement));
    }

    let mut changed_ids = vec![sequence_id.clone()];
    changed_ids.extend(changed_track_ids);
    changed_ids.extend(affected_clip_ids.iter().cloned());
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked trim");
    for (track_id, replacement) in replacements {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .expect("linked clip track was validated before trim");
        let clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == replacement.id)
            .expect("linked clip was validated before trim");
        *clip = replacement;
    }
    Ok(changed_ids)
}

fn qicut_clip_source_tail_timeline_us(project: &QiCutProject, clip: &QiCutClip) -> Option<u64> {
    let source_duration_us = match &clip.source {
        QiCutClipSource::Asset { asset_id } => {
            let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
            if asset.kind == QiCutAssetKind::Image {
                return None;
            }
            asset.duration_us
        }
        QiCutClipSource::Composition { composition_id } => project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)
            .map(|composition| composition.duration_us),
    }?;
    let source_tail_us = source_duration_us.saturating_sub(clip.source_out_us);
    let timeline_tail = u128::from(source_tail_us)
        .checked_mul(u128::from(clip.playback_rate.denominator))?
        / u128::from(clip.playback_rate.numerator);
    u64::try_from(timeline_tail).ok()
}

fn qicut_clip_is_still_image(project: &QiCutProject, clip: &QiCutClip) -> bool {
    matches!(
        &clip.source,
        QiCutClipSource::Asset { asset_id }
            if project.assets.iter().any(|asset| {
                asset.id == *asset_id && asset.kind == QiCutAssetKind::Image
            })
    )
}

fn qicut_clip_source_head_timeline_us(project: &QiCutProject, clip: &QiCutClip) -> Option<u64> {
    if qicut_clip_is_still_image(project, clip) {
        return None;
    }
    let timeline_head = u128::from(clip.source_in_us)
        .checked_mul(u128::from(clip.playback_rate.denominator))?
        / u128::from(clip.playback_rate.numerator);
    u64::try_from(timeline_head).ok()
}

fn qicut_apply_clip_playback_rate_single(
    project: &mut QiCutProject,
    clip_id: &str,
    playback_rate: QiCutRational,
) -> Result<Vec<String>, QiCutCoreError> {
    if !playback_rate.is_valid_playback_rate() {
        return Err(QiCutCoreError::InvalidOperation(
            "playback rate must be between 0.1× and 100×".to_owned(),
        ));
    }
    for sequence in &mut project.sequences {
        for track in &mut sequence.tracks {
            let Some(clip_index) = track.clips.iter().position(|clip| clip.id == clip_id) else {
                continue;
            };
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            let clip = &mut track.clips[clip_index];
            let old_duration = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "clip has an invalid source range or playback rate".to_owned(),
                )
            })?;
            if u64::from(clip.playback_rate.numerator) * u64::from(playback_rate.denominator)
                == u64::from(playback_rate.numerator) * u64::from(clip.playback_rate.denominator)
            {
                return Ok(vec![
                    sequence.id.clone(),
                    track.id.clone(),
                    clip_id.to_owned(),
                ]);
            }

            let animation_offset_us = clip.animation_offset_us;
            clip.motion_presets.clear();
            clip.playback_rate = playback_rate;
            let new_duration = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "new playback rate produces an invalid clip duration".to_owned(),
                )
            })?;
            let new_animation_end =
                animation_offset_us
                    .checked_add(new_duration)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "clip animation time overflows after changing playback rate".to_owned(),
                        )
                    })?;
            qicut_retime_clip_animations(
                &mut clip.animations,
                animation_offset_us,
                old_duration,
                new_duration,
                new_animation_end,
            )?;
            clip.audio_fade_origin_duration_us = clip
                .audio_fade_offset_us
                .checked_add(new_duration)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "audio fade time overflows after changing playback rate".to_owned(),
                    )
                })?
                .max(clip.audio_fade_in_us)
                .max(clip.audio_fade_out_us);
            clip.visual_fade_origin_duration_us = clip
                .visual_fade_offset_us
                .checked_add(new_duration)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(
                        "picture fade time overflows after changing playback rate".to_owned(),
                    )
                })?
                .max(clip.visual_fade_in_us)
                .max(clip.visual_fade_out_us);
            return Ok(vec![
                sequence.id.clone(),
                track.id.clone(),
                clip_id.to_owned(),
            ]);
        }
    }
    Err(QiCutCoreError::NotFound(clip_id.to_owned()))
}

fn qicut_apply_linked_ripple_trim(
    project: &mut QiCutProject,
    clip_id: &str,
    timeline_duration_delta_us: i64,
    edge: QiCutRippleTrimEdge,
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence_id = project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was found by clip ID");
    let linked_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, &[clip_id.to_owned()])?;
    let mut replacements = Vec::with_capacity(linked_clip_ids.len());
    let mut changed_track_ids = Vec::with_capacity(linked_clip_ids.len());

    for linked_clip_id in &linked_clip_ids {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == *linked_clip_id))
            .expect("linked clip was expanded from this sequence");
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let original_clip = track
            .clips
            .iter()
            .find(|clip| clip.id == *linked_clip_id)
            .expect("linked clip was expanded from this track");
        let original_duration_us = original_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid source range: {}",
                original_clip.id
            ))
        })?;
        let target_duration_us = i128::from(original_duration_us)
            .checked_add(i128::from(timeline_duration_delta_us))
            .and_then(|duration| u64::try_from(duration).ok())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "ripple trim would remove all media from clip {}",
                    original_clip.id
                ))
            })?;
        let target_source_duration_us =
            qicut_exact_source_duration_for_timeline_duration(original_clip, target_duration_us)?;
        let mut replacement = original_clip.clone();
        let trim_source_out =
            edge == QiCutRippleTrimEdge::End || qicut_clip_is_still_image(project, original_clip);
        if trim_source_out {
            replacement.source_out_us = replacement
                .source_in_us
                .checked_add(target_source_duration_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "ripple trim source range overflows for clip {}",
                        original_clip.id
                    ))
                })?;
        } else {
            replacement.source_in_us = replacement
                .source_out_us
                .checked_sub(target_source_duration_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "ripple trim exceeds the available source head for clip {}",
                        original_clip.id
                    ))
                })?;
        }
        replacement.audio_fade_origin_duration_us = target_duration_us;
        replacement.audio_fade_offset_us = 0;
        replacement.audio_fade_in_us = replacement.audio_fade_in_us.min(target_duration_us);
        replacement.audio_fade_out_us = replacement.audio_fade_out_us.min(target_duration_us);
        replacement.visual_fade_origin_duration_us = target_duration_us;
        replacement.visual_fade_offset_us = 0;
        replacement.visual_fade_in_us = replacement.visual_fade_in_us.min(target_duration_us);
        replacement.visual_fade_out_us = replacement.visual_fade_out_us.min(target_duration_us);
        if !changed_track_ids.contains(&track.id) {
            changed_track_ids.push(track.id.clone());
        }
        replacements.push((track.id.clone(), replacement));
    }

    let mut changed_ids = vec![sequence_id.clone()];
    changed_ids.extend(changed_track_ids);
    changed_ids.extend(linked_clip_ids);
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before ripple trim");
    for (track_id, replacement) in replacements {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .expect("linked clip track was validated before ripple trim");
        let clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == replacement.id)
            .expect("linked clip was validated before ripple trim");
        *clip = replacement;
    }
    Ok(changed_ids)
}

fn qicut_transition_references_clip_id(
    transition: &qicut_project::QiCutTimelineTransition,
    clip_id: &str,
) -> bool {
    if transition.first_clip_id == clip_id
        || transition.second_clip_id.as_deref() == Some(clip_id)
        || transition.white_overlay_clip_id.as_deref() == Some(clip_id)
        || transition
            .fade_targets
            .iter()
            .any(|target| target.clip_id == clip_id)
    {
        return true;
    }
    let Some(split) = transition.split.as_ref() else {
        return false;
    };
    split.original_clip.id == clip_id
        || split.expected_head_clip.id == clip_id
        || split.expected_rest_clip.id == clip_id
        || split
            .original_first_clip
            .as_ref()
            .is_some_and(|clip| clip.id == clip_id)
        || split
            .expected_first_clip
            .as_ref()
            .is_some_and(|clip| clip.id == clip_id)
        || split
            .ripple_clips
            .iter()
            .any(|ripple| ripple.original_clip.id == clip_id || ripple.expected_clip.id == clip_id)
        || split.linked_splits.iter().any(|linked| {
            linked.original_clip.id == clip_id
                || linked.expected_head_clip.id == clip_id
                || linked.expected_rest_clip.id == clip_id
        })
        || split
            .linked_outgoing_moves
            .iter()
            .any(|linked| linked.original_clip.id == clip_id || linked.expected_clip.id == clip_id)
}

fn qicut_apply_clip_ripple_trim(
    project: &mut QiCutProject,
    clip_id: String,
    edge: QiCutRippleTrimEdge,
    requested_delta_us: i64,
) -> Result<Vec<String>, QiCutCoreError> {
    if requested_delta_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "ripple trim delta must not be zero".to_owned(),
        ));
    }

    let (sequence_id, changed_clip_ids, move_targets, delta_i64) = {
        let sequence_id = project
            .sequences
            .iter()
            .find(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .map(|sequence| sequence.id.clone())
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .expect("sequence was found by clip ID");
        let selected_clip = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
            .expect("clip was found in sequence");
        let selected_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
        })?;
        let ripple_point_us = selected_clip
            .start_us
            .checked_add(selected_duration_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip timeline range overflows".to_owned())
            })?;
        let linked_clip_ids =
            qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
        let linked_clip_id_set = linked_clip_ids
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        let mut participant_track_ids = HashSet::new();
        let mut delta_us = match edge {
            QiCutRippleTrimEdge::End => i128::from(requested_delta_us),
            QiCutRippleTrimEdge::Start => -i128::from(requested_delta_us),
        };

        for track in &sequence.tracks {
            let Some(linked_clip) = track
                .clips
                .iter()
                .find(|clip| linked_clip_id_set.contains(clip.id.as_str()))
            else {
                continue;
            };
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            participant_track_ids.insert(track.id.as_str());
            let duration_us = linked_clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip has an invalid source range: {}",
                    linked_clip.id
                ))
            })?;
            if delta_us < 0 {
                let maximum_shrink_us = duration_us.saturating_sub(100_000);
                delta_us = delta_us.max(-i128::from(maximum_shrink_us));
            } else {
                let source_room_us = match edge {
                    QiCutRippleTrimEdge::Start => {
                        qicut_clip_source_head_timeline_us(project, linked_clip)
                    }
                    QiCutRippleTrimEdge::End => {
                        qicut_clip_source_tail_timeline_us(project, linked_clip)
                    }
                };
                if let Some(source_room_us) = source_room_us {
                    delta_us = delta_us.min(i128::from(source_room_us));
                }
            }
        }

        let ripple_threshold_us = ripple_point_us.saturating_sub(1_000);
        let mut downstream_clip_ids = Vec::new();
        let mut available_left_room_us = u64::MAX;
        for track in &sequence.tracks {
            if !participant_track_ids.contains(track.id.as_str()) {
                continue;
            }
            let mut floor_us = 0_u64;
            let mut first_start_us = None;
            for clip in &track.clips {
                if linked_clip_id_set.contains(clip.id.as_str()) {
                    continue;
                }
                if clip.start_us >= ripple_threshold_us {
                    first_start_us = Some(
                        first_start_us.map_or(clip.start_us, |first: u64| first.min(clip.start_us)),
                    );
                    downstream_clip_ids.push(clip.id.clone());
                } else {
                    let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip has an invalid source range: {}",
                            clip.id
                        ))
                    })?;
                    let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip timeline range overflows: {}",
                            clip.id
                        ))
                    })?;
                    floor_us = floor_us.max(end_us);
                }
            }
            if let Some(first_start_us) = first_start_us {
                available_left_room_us =
                    available_left_room_us.min(first_start_us.saturating_sub(floor_us));
            }
        }
        if delta_us < 0 && available_left_room_us != u64::MAX {
            delta_us = delta_us.max(-i128::from(available_left_room_us));
        }
        if delta_us == 0 {
            return Err(QiCutCoreError::InvalidOperation(
                "no ripple trim is available within the source and timeline boundaries".to_owned(),
            ));
        }
        let delta_i64 = i64::try_from(delta_us).map_err(|_| {
            QiCutCoreError::InvalidOperation(
                "ripple trim exceeds the supported timeline range".to_owned(),
            )
        })?;
        i128::from(selected_duration_us)
            .checked_add(delta_us)
            .and_then(|duration| u64::try_from(duration).ok())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "ripple trim would remove all clip media".to_owned(),
                )
            })?;

        let mut changed_clip_ids = linked_clip_ids.clone();
        let downstream_clip_ids =
            qicut_expand_linked_clip_ids(project, &sequence_id, &downstream_clip_ids)?;
        if downstream_clip_ids
            .iter()
            .any(|downstream_id| linked_clip_id_set.contains(downstream_id.as_str()))
        {
            return Err(QiCutCoreError::InvalidOperation(
                "ripple trim would move a linked clip that is also being trimmed".to_owned(),
            ));
        }
        changed_clip_ids.extend(downstream_clip_ids.iter().cloned());
        for transition in project
            .transitions
            .iter()
            .filter(|transition| transition.sequence_id == sequence_id)
        {
            if changed_clip_ids
                .iter()
                .any(|changed_id| qicut_transition_references_clip_id(transition, changed_id))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "ripple trim intersects transition-owned clips: {}",
                    transition.id
                )));
            }
        }

        let move_targets = downstream_clip_ids
            .iter()
            .map(|downstream_id| {
                let clip = sequence
                    .tracks
                    .iter()
                    .find_map(|track| track.clips.iter().find(|clip| clip.id == *downstream_id))
                    .expect("downstream clip was expanded from the sequence");
                let start_us = i128::from(clip.start_us)
                    .checked_add(i128::from(delta_i64))
                    .and_then(|start| u64::try_from(start).ok())
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "ripple move exceeds the timeline boundary: {}",
                            clip.id
                        ))
                    })?;
                Ok(QiCutClipMoveTarget {
                    clip_id: downstream_id.clone(),
                    start_us,
                })
            })
            .collect::<Result<Vec<_>, QiCutCoreError>>()?;
        (sequence_id, changed_clip_ids, move_targets, delta_i64)
    };

    let mut changed_ids = qicut_apply_linked_ripple_trim(project, &clip_id, delta_i64, edge)?;
    if !move_targets.is_empty() {
        changed_ids.extend(qicut_apply_clip_moves(project, sequence_id, move_targets)?);
    }
    changed_ids.extend(changed_clip_ids);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_clip_ripple_trim_to_playhead(
    project: &mut QiCutProject,
    clip_id: String,
    edge: QiCutRippleTrimEdge,
    playhead_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let selected_clip = project
        .sequences
        .iter()
        .find_map(|sequence| {
            sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let end_us = selected_clip
        .start_us
        .checked_add(duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("clip timeline range overflows".to_owned())
        })?;
    if playhead_us <= selected_clip.start_us.saturating_add(1_000)
        || playhead_us >= end_us.saturating_sub(1_000)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "playhead must be inside the selected clip, away from its edges".to_owned(),
        ));
    }
    let requested_delta_us = match edge {
        QiCutRippleTrimEdge::Start => i128::from(playhead_us) - i128::from(selected_clip.start_us),
        QiCutRippleTrimEdge::End => i128::from(playhead_us) - i128::from(end_us),
    };
    let requested_delta_us = i64::try_from(requested_delta_us).map_err(|_| {
        QiCutCoreError::InvalidOperation(
            "playhead trim exceeds the supported timeline range".to_owned(),
        )
    })?;
    qicut_apply_clip_ripple_trim(project, clip_id, edge, requested_delta_us)
}

fn qicut_trim_clip_start(clip: &QiCutClip, source_in_us: u64) -> Result<QiCutClip, QiCutCoreError> {
    if source_in_us >= clip.source_out_us {
        return Err(QiCutCoreError::InvalidOperation(
            "source in must be before source out".to_owned(),
        ));
    }
    let old_duration = clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let mut trimmed_clip = clip.clone();
    trimmed_clip.motion_presets.clear();
    trimmed_clip.source_in_us = source_in_us;
    let new_duration = trimmed_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let old_end = clip.start_us.checked_add(old_duration).ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip timeline range overflows".to_owned())
    })?;
    trimmed_clip.start_us = old_end.checked_sub(new_duration).ok_or_else(|| {
        QiCutCoreError::InvalidOperation(
            "trim would move the clip before the start of the sequence".to_owned(),
        )
    })?;
    let base_fade_duration = if clip.audio_fade_origin_duration_us == 0 {
        old_duration
    } else {
        clip.audio_fade_origin_duration_us
    };
    if new_duration >= old_duration {
        let extension_us = new_duration - old_duration;
        let animation_keyframe_shift = extension_us.saturating_sub(clip.animation_offset_us);
        trimmed_clip.animation_offset_us = clip.animation_offset_us.saturating_sub(extension_us);
        if animation_keyframe_shift > 0 {
            for animation in &mut trimmed_clip.animations {
                for keyframe in &mut animation.keyframes {
                    keyframe.at_us = keyframe
                        .at_us
                        .checked_add(animation_keyframe_shift)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(
                                "clip animation time overflows".to_owned(),
                            )
                        })?;
                }
            }
        }
        trimmed_clip.audio_fade_offset_us = clip.audio_fade_offset_us.saturating_sub(extension_us);
        let unrepresented_extension = extension_us.saturating_sub(clip.audio_fade_offset_us);
        trimmed_clip.audio_fade_origin_duration_us = base_fade_duration
            .checked_add(unrepresented_extension)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip audio fade time overflows".to_owned())
            })?;
        let base_visual_fade_duration = if clip.visual_fade_origin_duration_us == 0 {
            old_duration
        } else {
            clip.visual_fade_origin_duration_us
        };
        trimmed_clip.visual_fade_offset_us =
            clip.visual_fade_offset_us.saturating_sub(extension_us);
        let unrepresented_extension = extension_us.saturating_sub(clip.visual_fade_offset_us);
        trimmed_clip.visual_fade_origin_duration_us = base_visual_fade_duration
            .checked_add(unrepresented_extension)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip visual fade time overflows".to_owned())
            })?;
    } else {
        let trim_us = old_duration - new_duration;
        trimmed_clip.animation_offset_us = clip
            .animation_offset_us
            .checked_add(trim_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip animation time overflows".to_owned())
            })?;
        trimmed_clip.audio_fade_origin_duration_us = base_fade_duration;
        trimmed_clip.audio_fade_offset_us = clip
            .audio_fade_offset_us
            .checked_add(trim_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip audio fade time overflows".to_owned())
            })?;
        trimmed_clip.visual_fade_origin_duration_us = if clip.visual_fade_origin_duration_us == 0 {
            old_duration
        } else {
            clip.visual_fade_origin_duration_us
        };
        trimmed_clip.visual_fade_offset_us = clip
            .visual_fade_offset_us
            .checked_add(trim_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip visual fade time overflows".to_owned())
            })?;
    }
    Ok(trimmed_clip)
}

fn qicut_apply_linked_clip_trim_start(
    project: &mut QiCutProject,
    clip_id: String,
    source_in_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence_id = project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was found by clip ID");
    let selected_clip = sequence
        .tracks
        .iter()
        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        .expect("clip was found in sequence");
    let old_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let selected_replacement = qicut_trim_clip_start(selected_clip, source_in_us)?;
    let new_duration_us = selected_replacement
        .timeline_duration_us()
        .expect("trim helper validates the new source range");
    let duration_delta_us = i128::from(new_duration_us) - i128::from(old_duration_us);
    let affected_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
    let mut replacements = Vec::with_capacity(affected_clip_ids.len());
    let mut changed_track_ids = Vec::with_capacity(affected_clip_ids.len());
    for affected_clip_id in &affected_clip_ids {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == *affected_clip_id))
            .expect("linked clip ID was expanded from this sequence");
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let original_clip = track
            .clips
            .iter()
            .find(|clip| clip.id == *affected_clip_id)
            .expect("linked clip ID was expanded from this track");
        let replacement = if original_clip.id == clip_id {
            selected_replacement.clone()
        } else if duration_delta_us == 0 {
            original_clip.clone()
        } else {
            let target_duration_us =
                i128::from(original_clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip has an invalid source range: {}",
                        original_clip.id
                    ))
                })?)
                .checked_add(duration_delta_us)
                .and_then(|duration| u64::try_from(duration).ok())
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked trim would remove all media from clip {}",
                        original_clip.id
                    ))
                })?;
            let source_duration_us = qicut_exact_source_duration_for_timeline_duration(
                original_clip,
                target_duration_us,
            )?;
            let source_in_us = original_clip
                .source_out_us
                .checked_sub(source_duration_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked trim would move clip {} before its source start",
                        original_clip.id
                    ))
                })?;
            let linked_replacement = qicut_trim_clip_start(original_clip, source_in_us)?;
            if linked_replacement.timeline_duration_us() != Some(target_duration_us) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked trim cannot preserve the shared edge time for clip {}",
                    original_clip.id
                )));
            }
            linked_replacement
        };
        if !changed_track_ids.contains(&track.id) {
            changed_track_ids.push(track.id.clone());
        }
        replacements.push((track.id.clone(), replacement));
    }

    let mut changed_ids = vec![sequence_id.clone()];
    changed_ids.extend(changed_track_ids);
    changed_ids.extend(affected_clip_ids.iter().cloned());
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked start trim");
    for (track_id, replacement) in replacements {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .expect("linked clip track was validated before start trim");
        let clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == replacement.id)
            .expect("linked clip was validated before start trim");
        *clip = replacement;
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_trims(
    project: &mut QiCutProject,
    sequence_id: &str,
    edge: QiCutClipTrimEdge,
    targets: Vec<QiCutClipTrimTarget>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip trim batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    let mut seen = HashSet::with_capacity(targets.len());
    let mut linked_duration_deltas = HashMap::<String, i128>::new();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    for target in &targets {
        if !seen.insert(target.clip_id.as_str()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip appears more than once in trim batch: {}",
                target.clip_id
            )));
        }
        let clip = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == target.clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        let original_duration_us = clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid source range: {}",
                clip.id
            ))
        })?;
        let mut replacement = clip.clone();
        match edge {
            QiCutClipTrimEdge::Start => replacement.source_in_us = target.source_edge_us,
            QiCutClipTrimEdge::End => replacement.source_out_us = target.source_edge_us,
        }
        let trimmed_duration_us = replacement.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "trim would produce an invalid source range for clip {}",
                clip.id
            ))
        })?;
        let duration_delta_us = i128::from(trimmed_duration_us) - i128::from(original_duration_us);
        if let Some(link_group_id) = clip.link_group_id.as_ref()
            && linked_duration_deltas
                .insert(link_group_id.clone(), duration_delta_us)
                .is_some_and(|previous| previous != duration_delta_us)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "linked clips in group {link_group_id} must receive the same timeline edge change"
            )));
        }
    }

    let mut changed_ids = Vec::new();
    let mut processed_link_groups = HashSet::new();
    for target in targets {
        let clip = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == target.clip_id)
            })
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        let current_edge_us = match edge {
            QiCutClipTrimEdge::Start => clip.source_in_us,
            QiCutClipTrimEdge::End => clip.source_out_us,
        };
        if let Some(link_group_id) = clip.link_group_id.as_ref()
            && processed_link_groups.contains(link_group_id)
        {
            if current_edge_us != target.source_edge_us {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked clip {} does not match the requested trim edge after its group was updated",
                    target.clip_id
                )));
            }
            continue;
        }
        let link_group_id = clip.link_group_id.clone();
        let result = match edge {
            QiCutClipTrimEdge::Start => {
                qicut_apply_linked_clip_trim_start(project, target.clip_id, target.source_edge_us)?
            }
            QiCutClipTrimEdge::End => {
                let source_in_us = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
                    .and_then(|sequence| {
                        sequence
                            .tracks
                            .iter()
                            .flat_map(|track| &track.clips)
                            .find(|clip| clip.id == target.clip_id)
                    })
                    .map(|clip| clip.source_in_us)
                    .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
                qicut_apply_linked_clip_trim(
                    project,
                    target.clip_id,
                    source_in_us,
                    target.source_edge_us,
                )?
            }
        };
        changed_ids.extend(result);
        if let Some(link_group_id) = link_group_id {
            processed_link_groups.insert(link_group_id);
        }
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_clip_split(
    project: &mut QiCutProject,
    clip_id: String,
    split_at_us: u64,
    right_clip_id: String,
) -> Result<Vec<String>, QiCutCoreError> {
    if right_clip_id.is_empty()
        || right_clip_id.len() > 128
        || !right_clip_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "right clip ID must contain 1-128 ASCII letters, digits, periods, underscores, or hyphens"
                .to_owned(),
        ));
    }
    if qicut_project_contains_id(project, &right_clip_id) {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip ID already exists: {right_clip_id}"
        )));
    }

    struct PreparedSplit {
        track_id: String,
        original_clip_id: String,
        left_clip: QiCutClip,
        right_clip: QiCutClip,
    }

    let sequence_id = project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was found by clip ID");
    let selected_clip = sequence
        .tracks
        .iter()
        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        .expect("clip was found in sequence");
    let selected_duration_us = selected_clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation("clip has an invalid source range".to_owned())
    })?;
    let selected_offset_us = split_at_us
        .checked_sub(selected_clip.start_us)
        .filter(|offset| *offset > 0)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("split point must be after the clip start".to_owned())
        })?;
    if selected_offset_us >= selected_duration_us {
        return Err(QiCutCoreError::InvalidOperation(
            "split point must be before the clip end".to_owned(),
        ));
    }

    let related_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
    let related_clip_id_set = related_clip_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut candidates = Vec::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            if !related_clip_id_set.contains(clip.id.as_str()) {
                continue;
            }
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "linked clip has an invalid source range: {}",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "linked clip timeline range overflows: {}",
                    clip.id
                ))
            })?;
            if split_at_us <= clip.start_us || split_at_us >= end_us {
                continue;
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }

            let timeline_offset_us = split_at_us - clip.start_us;
            let scaled_source_offset =
                u128::from(timeline_offset_us) * u128::from(clip.playback_rate.numerator);
            let denominator = u128::from(clip.playback_rate.denominator);
            if scaled_source_offset % denominator != 0 {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "split point does not map to an integral source microsecond at clip playback rate: {}",
                    clip.id
                )));
            }
            let source_offset =
                u64::try_from(scaled_source_offset / denominator).map_err(|_| {
                    QiCutCoreError::InvalidOperation(format!(
                        "split point exceeds source range: {}",
                        clip.id
                    ))
                })?;
            let source_cut_us = clip
                .source_in_us
                .checked_add(source_offset)
                .filter(|source_cut| {
                    *source_cut > clip.source_in_us && *source_cut < clip.source_out_us
                })
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "split point must leave source media on both sides: {}",
                        clip.id
                    ))
                })?;

            let audio_fade_origin_duration_us = if clip.audio_fade_origin_duration_us == 0 {
                duration_us
            } else {
                clip.audio_fade_origin_duration_us
            };
            let visual_fade_origin_duration_us = if clip.visual_fade_origin_duration_us == 0 {
                duration_us
            } else {
                clip.visual_fade_origin_duration_us
            };
            let mut left_clip = clip.clone();
            left_clip.motion_presets.clear();
            left_clip.audio_fade_origin_duration_us = audio_fade_origin_duration_us;
            left_clip.visual_fade_origin_duration_us = visual_fade_origin_duration_us;
            left_clip.source_out_us = source_cut_us;
            let mut right_clip = clip.clone();
            right_clip.motion_presets.clear();
            right_clip.start_us = split_at_us;
            right_clip.source_in_us = source_cut_us;
            right_clip.audio_fade_origin_duration_us = audio_fade_origin_duration_us;
            right_clip.audio_fade_offset_us = clip
                .audio_fade_offset_us
                .checked_add(timeline_offset_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "split point exceeds the audio fade time range: {}",
                        clip.id
                    ))
                })?;
            right_clip.visual_fade_origin_duration_us = visual_fade_origin_duration_us;
            right_clip.visual_fade_offset_us = clip
                .visual_fade_offset_us
                .checked_add(timeline_offset_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "split point exceeds the visual fade time range: {}",
                        clip.id
                    ))
                })?;
            right_clip.animation_offset_us = right_clip
                .animation_offset_us
                .checked_add(timeline_offset_us)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "split point exceeds the clip animation time range: {}",
                        clip.id
                    ))
                })?;
            qicut_clip_animation_prefix(&mut left_clip.animations, right_clip.animation_offset_us);
            candidates.push((
                track.id.clone(),
                clip.id.clone(),
                left_clip,
                right_clip,
                clip.link_group_id.clone(),
            ));
        }
    }
    if !candidates
        .iter()
        .any(|(_, candidate_id, _, _, _)| candidate_id == &clip_id)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "split point must be inside the selected clip".to_owned(),
        ));
    }

    let mut reserved_clip_ids = HashSet::from([right_clip_id.clone()]);
    let mut group_member_counts = HashMap::<String, usize>::new();
    for (_, _, _, _, link_group_id) in &candidates {
        if let Some(link_group_id) = link_group_id {
            *group_member_counts
                .entry(link_group_id.clone())
                .or_default() += 1;
        }
    }
    let mut reserved_link_group_ids = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.link_group_id.clone())
        .collect::<HashSet<_>>();
    let mut right_link_group_ids = HashMap::<String, String>::new();
    for (_, _, _, _, link_group_id) in &candidates {
        let Some(original_group_id) = link_group_id.as_ref() else {
            continue;
        };
        if group_member_counts
            .get(original_group_id)
            .copied()
            .unwrap_or_default()
            < 2
            || right_link_group_ids.contains_key(original_group_id)
        {
            continue;
        }
        let right_group_id = qicut_fresh_clip_link_group_id(&mut reserved_link_group_ids)?;
        right_link_group_ids.insert(original_group_id.clone(), right_group_id);
    }

    let mut prepared = Vec::with_capacity(candidates.len());
    for (track_id, original_clip_id, left_clip, mut right_clip, original_link_group_id) in
        candidates
    {
        right_clip.id = if original_clip_id == clip_id {
            right_clip_id.clone()
        } else {
            qicut_fresh_clip_id(project, &mut reserved_clip_ids)?
        };
        right_clip.link_group_id = original_link_group_id
            .as_ref()
            .and_then(|group_id| right_link_group_ids.get(group_id))
            .cloned();
        prepared.push(PreparedSplit {
            track_id,
            original_clip_id,
            left_clip,
            right_clip,
        });
    }

    let mut changed_ids = vec![sequence_id.clone()];
    let mut changed_track_ids = Vec::with_capacity(prepared.len());
    for split in &prepared {
        if !changed_track_ids.contains(&split.track_id) {
            changed_track_ids.push(split.track_id.clone());
        }
        changed_ids.push(split.original_clip_id.clone());
        changed_ids.push(split.right_clip.id.clone());
    }
    changed_ids.splice(1..1, changed_track_ids);

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked split");
    for split in prepared {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == split.track_id)
            .expect("linked split track was validated");
        let left_clip = track
            .clips
            .iter_mut()
            .find(|clip| clip.id == split.original_clip_id)
            .expect("linked split source clip was validated");
        *left_clip = split.left_clip;
        track.clips.push(split.right_clip);
    }
    Ok(changed_ids)
}

fn qicut_apply_freeze_frame_insert(
    project: &mut QiCutProject,
    still_asset_id: &str,
    freeze: QiCutFreezeFrameRequest,
) -> Result<Vec<String>, QiCutCoreError> {
    const MIN_FREEZE_DURATION_US: u64 = 100_000;
    const MAX_FREEZE_DURATION_US: u64 = 30_000_000;
    if freeze.duration_us < MIN_FREEZE_DURATION_US || freeze.duration_us > MAX_FREEZE_DURATION_US {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "freeze duration must be between {MIN_FREEZE_DURATION_US} and {MAX_FREEZE_DURATION_US} microseconds"
        )));
    }
    if freeze.freeze_clip_id.is_empty()
        || freeze.freeze_clip_id.len() > 128
        || !freeze
            .freeze_clip_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        || qicut_project_contains_id(project, &freeze.freeze_clip_id)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze_clip_id must be a new, valid project object ID".to_owned(),
        ));
    }
    if !project
        .assets
        .iter()
        .any(|asset| asset.id == still_asset_id && asset.kind == QiCutAssetKind::Image)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame requires a registered still-image asset".to_owned(),
        ));
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == freeze.sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(freeze.sequence_id.clone()))?;
    let (source_track_id, source_clip, source_visual) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == freeze.source_clip_id)
                .map(|clip| (track.id.clone(), clip, clip.visual.clone()))
        })
        .ok_or_else(|| QiCutCoreError::NotFound(freeze.source_clip_id.clone()))?;
    let mut freeze_visual = if freeze.baked_visual {
        QiCutClipVisual::default()
    } else {
        source_visual.clone()
    };
    if freeze.baked_visual {
        freeze_visual.blend_mode = source_visual.blend_mode;
    }
    if source_track_id != freeze.track_id {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame must be inserted on the source clip's track".to_owned(),
        ));
    }
    let source_track = sequence
        .tracks
        .iter()
        .find(|track| track.id == source_track_id)
        .expect("source clip track was found above");
    if source_track.locked || !source_track.enabled {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame source track must be enabled and unlocked".to_owned(),
        ));
    }
    if !matches!(
        source_track.kind,
        QiCutTrackKind::Video | QiCutTrackKind::Overlay
    ) {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame source must be on a video or overlay track".to_owned(),
        ));
    }
    let QiCutClipSource::Asset { asset_id } = &source_clip.source else {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame source must be a registered video asset".to_owned(),
        ));
    };
    if !project
        .assets
        .iter()
        .any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame source must be a registered video asset".to_owned(),
        ));
    }
    let source_end_us = source_clip
        .start_us
        .checked_add(source_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation("freeze source clip has an invalid range".to_owned())
        })?)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "freeze source clip timeline range overflows".to_owned(),
            )
        })?;
    if freeze.playhead_us < source_clip.start_us || freeze.playhead_us >= source_end_us {
        return Err(QiCutCoreError::InvalidOperation(
            "playhead must be inside the selected video clip".to_owned(),
        ));
    }
    let replace_end_us = freeze
        .playhead_us
        .checked_add(freeze.duration_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("freeze frame timeline range overflows".to_owned())
        })?;

    let source_link_group_id = source_clip.link_group_id.clone();
    let mut destination_track_ids = HashSet::from([freeze.track_id.clone()]);
    if let Some(link_group_id) = source_link_group_id.as_deref() {
        for track in &sequence.tracks {
            if track
                .clips
                .iter()
                .any(|clip| clip.link_group_id.as_deref() == Some(link_group_id))
            {
                destination_track_ids.insert(track.id.clone());
            }
        }
    }
    loop {
        let linked_groups = sequence
            .tracks
            .iter()
            .filter(|track| destination_track_ids.contains(&track.id))
            .flat_map(|track| &track.clips)
            .filter_map(|clip| {
                let clip_end_us = clip
                    .timeline_duration_us()
                    .and_then(|duration| clip.start_us.checked_add(duration))?;
                let affected = match freeze.mode {
                    QiCutFreezeFrameMode::Insert => clip_end_us > freeze.playhead_us,
                    QiCutFreezeFrameMode::Overwrite => {
                        clip.start_us < replace_end_us && clip_end_us > freeze.playhead_us
                    }
                };
                affected.then(|| clip.link_group_id.clone()).flatten()
            })
            .collect::<HashSet<_>>();
        let previous_track_count = destination_track_ids.len();
        for link_group_id in linked_groups {
            for track in &sequence.tracks {
                if track
                    .clips
                    .iter()
                    .any(|clip| clip.link_group_id.as_ref() == Some(&link_group_id))
                {
                    destination_track_ids.insert(track.id.clone());
                }
            }
        }
        if destination_track_ids.len() == previous_track_count {
            break;
        }
    }
    for track in &sequence.tracks {
        if destination_track_ids.contains(&track.id) && track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "freeze frame cannot ripple locked linked track '{}'",
                track.id
            )));
        }
    }

    let mut affected_clip_ids = HashSet::new();
    for track in &sequence.tracks {
        if !destination_track_ids.contains(&track.id) {
            continue;
        }
        for clip in &track.clips {
            let clip_end_us = clip
                .start_us
                .checked_add(clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip '{}' has an invalid timeline range",
                        clip.id
                    ))
                })?)
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "clip '{}' timeline range overflows",
                        clip.id
                    ))
                })?;
            let affected = match freeze.mode {
                QiCutFreezeFrameMode::Insert => clip_end_us > freeze.playhead_us,
                QiCutFreezeFrameMode::Overwrite => {
                    clip.start_us < replace_end_us && clip_end_us > freeze.playhead_us
                }
            };
            if affected {
                affected_clip_ids.insert(clip.id.as_str());
            }
        }
    }
    if project.transitions.iter().any(|transition| {
        transition.sequence_id == freeze.sequence_id
            && affected_clip_ids
                .iter()
                .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
    }) {
        return Err(QiCutCoreError::InvalidOperation(
            "freeze frame cannot modify clips owned by a saved transition".to_owned(),
        ));
    }

    let boundaries = match freeze.mode {
        QiCutFreezeFrameMode::Insert => vec![freeze.playhead_us],
        QiCutFreezeFrameMode::Overwrite => vec![freeze.playhead_us, replace_end_us],
    };
    let mut changed_ids = vec![freeze.sequence_id.clone()];
    let mut reserved_clip_ids = HashSet::new();
    for boundary_us in boundaries {
        let candidates = {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == freeze.sequence_id)
                .expect("freeze sequence was validated before splitting");
            let mut candidates = Vec::new();
            for track in &sequence.tracks {
                if !destination_track_ids.contains(&track.id) {
                    continue;
                }
                for clip in &track.clips {
                    let clip_end_us = clip
                        .start_us
                        .checked_add(clip.timeline_duration_us().ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "clip '{}' has an invalid timeline range",
                                clip.id
                            ))
                        })?)
                        .ok_or_else(|| {
                            QiCutCoreError::InvalidOperation(format!(
                                "clip '{}' timeline range overflows",
                                clip.id
                            ))
                        })?;
                    if clip.start_us < boundary_us && clip_end_us > boundary_us {
                        candidates.push(clip.id.clone());
                    }
                }
            }
            candidates
        };
        for clip_id in candidates {
            let right_clip_id = qicut_fresh_clip_id(project, &mut reserved_clip_ids)?;
            changed_ids.extend(qicut_apply_clip_split(
                project,
                clip_id,
                boundary_us,
                right_clip_id,
            )?);
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == freeze.sequence_id)
        .expect("freeze sequence was validated before editing");
    for track in &mut sequence.tracks {
        if !destination_track_ids.contains(&track.id) {
            continue;
        }
        let mut track_changed = false;
        if freeze.mode == QiCutFreezeFrameMode::Insert {
            for clip in &mut track.clips {
                if clip.start_us >= freeze.playhead_us {
                    clip.start_us =
                        clip.start_us
                            .checked_add(freeze.duration_us)
                            .ok_or_else(|| {
                                QiCutCoreError::InvalidOperation(format!(
                                    "inserting a freeze frame overflows clip '{}'",
                                    clip.id
                                ))
                            })?;
                    changed_ids.push(clip.id.clone());
                    track_changed = true;
                }
            }
        } else {
            let mut retained = Vec::with_capacity(track.clips.len());
            for clip in track.clips.drain(..) {
                let clip_end_us = clip
                    .start_us
                    .checked_add(clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip '{}' has an invalid timeline range",
                            clip.id
                        ))
                    })?)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip '{}' timeline range overflows",
                            clip.id
                        ))
                    })?;
                if clip.start_us >= freeze.playhead_us && clip_end_us <= replace_end_us {
                    changed_ids.push(clip.id);
                    track_changed = true;
                } else {
                    retained.push(clip);
                }
            }
            track.clips = retained;
        }
        if track_changed {
            changed_ids.push(track.id.clone());
        }
    }

    let freeze_clip = QiCutClip {
        id: freeze.freeze_clip_id.clone(),
        link_group_id: None,
        source: QiCutClipSource::Asset {
            asset_id: still_asset_id.to_owned(),
        },
        start_us: freeze.playhead_us,
        source_in_us: 0,
        source_out_us: freeze.duration_us,
        playback_rate: QiCutRational::ONE,
        enabled: true,
        audio_gain: 0.0,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: 0,
        visual_fade_out_us: 0,
        visual_fade_origin_duration_us: 0,
        visual_fade_offset_us: 0,
        visual: freeze_visual,
        animations: Vec::new(),
        motion_presets: Vec::new(),
        animation_offset_us: 0,
    };
    let track = sequence
        .tracks
        .iter_mut()
        .find(|track| track.id == freeze.track_id)
        .expect("freeze destination track was validated");
    track.clips.push(freeze_clip);
    changed_ids.push(track.id.clone());
    changed_ids.push(freeze.freeze_clip_id);
    Ok(changed_ids)
}

fn qicut_apply_clip_move(
    project: &mut QiCutProject,
    clip_id: String,
    start_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence_id = project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was found by clip ID");
    let original_start_us = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .map(|clip| clip.start_us)
        })
        .expect("clip was found in sequence");
    let delta_us = i128::from(start_us) - i128::from(original_start_us);
    let affected_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
    let mut target_starts = HashMap::with_capacity(affected_clip_ids.len());
    let mut changed_track_ids = Vec::with_capacity(affected_clip_ids.len());
    for affected_clip_id in &affected_clip_ids {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == *affected_clip_id))
            .expect("linked clip ID was expanded from this sequence");
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let clip = track
            .clips
            .iter()
            .find(|clip| clip.id == *affected_clip_id)
            .expect("linked clip ID was expanded from this track");
        let shifted_start = i128::from(clip.start_us)
            .checked_add(delta_us)
            .and_then(|value| u64::try_from(value).ok())
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(
                    "linked clip move exceeds the supported timeline range".to_owned(),
                )
            })?;
        target_starts.insert(affected_clip_id.clone(), shifted_start);
        if !changed_track_ids.contains(&track.id) {
            changed_track_ids.push(track.id.clone());
        }
    }
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked move");
    for track in &mut sequence.tracks {
        for clip in &mut track.clips {
            if let Some(target_start) = target_starts.get(&clip.id) {
                clip.start_us = *target_start;
            }
        }
    }
    let mut changed_ids = vec![sequence_id];
    changed_ids.extend(changed_track_ids);
    changed_ids.extend(affected_clip_ids);
    Ok(changed_ids)
}

fn qicut_apply_clip_move_to_track(
    project: &mut QiCutProject,
    clip_id: String,
    destination_track_id: String,
    requested_start_us: u64,
    snap_tolerance_us: Option<u64>,
    linkage: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let (
        sequence_id,
        source_track_id,
        destination_track_kind,
        destination_track_enabled,
        destination_track_locked,
    ) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let source_track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            .expect("clip was found in the sequence");
        let destination_track = sequence
            .tracks
            .iter()
            .find(|track| track.id == destination_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(destination_track_id.clone()))?;
        (
            sequence.id.clone(),
            source_track.id.clone(),
            destination_track.kind,
            destination_track.enabled,
            destination_track.locked,
        )
    };
    if source_track_id == destination_track_id {
        let start_us = snap_tolerance_us
            .and_then(|tolerance_us| {
                let sequence = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)?;
                qicut_snap_clip_start(sequence, &clip_id, requested_start_us, tolerance_us)
            })
            .unwrap_or(requested_start_us);
        return qicut_apply_clip_moves_with_linkage(
            project,
            sequence_id,
            vec![QiCutClipMoveTarget { clip_id, start_us }],
            linkage,
        );
    }
    if !destination_track_enabled || destination_track_locked {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "destination track is disabled or locked: {destination_track_id}"
        )));
    }
    let clip_source = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .map(|clip| clip.source.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
    let compatible_track = match clip_source {
        QiCutClipSource::Asset { asset_id } => {
            let asset = project
                .assets
                .iter()
                .find(|asset| asset.id == asset_id)
                .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
            match asset.kind {
                QiCutAssetKind::Audio => destination_track_kind == QiCutTrackKind::Audio,
                QiCutAssetKind::Video | QiCutAssetKind::Image => matches!(
                    destination_track_kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ),
            }
        }
        QiCutClipSource::Composition { .. } => matches!(
            destination_track_kind,
            QiCutTrackKind::Video | QiCutTrackKind::Overlay
        ),
    };
    if !compatible_track {
        return Err(QiCutCoreError::InvalidOperation(
            "destination track kind is incompatible with the clip source".to_owned(),
        ));
    }
    let linked_clip_ids =
        qicut_expand_linked_clip_ids(project, &sequence_id, std::slice::from_ref(&clip_id))?;
    let transition_owns_clip = project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
        .any(|transition| {
            linked_clip_ids
                .iter()
                .any(|linked_id| qicut_transition_references_clip_id(transition, linked_id))
        });
    let transition_owns_destination_track = project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
        .any(|transition| {
            transition.white_overlay_track_id.as_deref() == Some(destination_track_id.as_str())
                || transition.split.as_ref().is_some_and(|split| {
                    split.head_track_id == destination_track_id
                        || split
                            .linked_splits
                            .iter()
                            .any(|linked| linked.head_track_id == destination_track_id)
                })
        });
    if transition_owns_clip || transition_owns_destination_track {
        return Err(QiCutCoreError::InvalidOperation(
            "clip moves cannot change lanes for clips or tracks owned by a saved transition"
                .to_owned(),
        ));
    }
    let start_us = snap_tolerance_us
        .and_then(|tolerance_us| {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)?;
            qicut_snap_clip_start(sequence, &clip_id, requested_start_us, tolerance_us)
        })
        .unwrap_or(requested_start_us);
    let (mut changed_ids, carried_rider_ids) = qicut_apply_clip_moves_with_linkage_deferred(
        project,
        sequence_id.clone(),
        vec![QiCutClipMoveTarget {
            clip_id: clip_id.clone(),
            start_us,
        }],
        linkage,
    )?;
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence remains present after linked clip move");
    let source_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == source_track_id)
        .expect("source track remains present after linked clip move");
    let source_clip_index = sequence.tracks[source_track_index]
        .clips
        .iter()
        .position(|clip| clip.id == clip_id)
        .expect("selected clip remains on its original track until lane transfer");
    let clip = sequence.tracks[source_track_index]
        .clips
        .remove(source_clip_index);
    let destination_track_index = sequence
        .tracks
        .iter()
        .position(|track| track.id == destination_track_id)
        .expect("destination track remains present after clip removal");
    sequence.tracks[destination_track_index].clips.push(clip);
    if !changed_ids.contains(&source_track_id) {
        changed_ids.push(source_track_id);
    }
    if !changed_ids.contains(&destination_track_id) {
        changed_ids.push(destination_track_id);
    }
    changed_ids.extend(qicut_timeline_settle::qicut_settle_rider_conflicts(
        project,
        &sequence_id,
        &carried_rider_ids,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_linked_clip_slip(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    timeline_delta_us: i64,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip slip batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    if timeline_delta_us == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline_delta_us must be non-zero".to_owned(),
        ));
    }
    let unique_ids = clip_ids.iter().map(String::as_str).collect::<HashSet<_>>();
    if unique_ids.len() != clip_ids.len() {
        return Err(QiCutCoreError::InvalidOperation(
            "clip appears more than once in slip batch".to_owned(),
        ));
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let affected_clip_ids = qicut_expand_linked_clip_ids(project, sequence_id, clip_ids)?;
    let mut replacements = Vec::with_capacity(affected_clip_ids.len());
    for affected_clip_id in &affected_clip_ids {
        let (track, clip) = sequence
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == *affected_clip_id)
                    .map(|clip| (track, clip))
            })
            .expect("linked clip ID was expanded from this sequence");
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let source_duration_us = match &clip.source {
            QiCutClipSource::Asset { asset_id } => {
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                if asset.kind == QiCutAssetKind::Image {
                    continue;
                }
                asset.duration_us
            }
            QiCutClipSource::Composition { composition_id } => Some(
                project
                    .compositions
                    .iter()
                    .find(|composition| composition.id == *composition_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(composition_id.clone()))?
                    .duration_us,
            ),
        };
        if clip.source_out_us <= clip.source_in_us || !clip.playback_rate.is_valid_playback_rate() {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip '{}' has an invalid source range or playback rate",
                clip.id
            )));
        }
        let rate_numerator = u128::from(clip.playback_rate.numerator);
        let rate_denominator = u128::from(clip.playback_rate.denominator);
        let scaled_delta = u128::from(timeline_delta_us.unsigned_abs())
            .checked_mul(rate_numerator)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip slip exceeds the supported range".to_owned())
            })?;
        let source_magnitude = scaled_delta
            .checked_add(rate_denominator / 2)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation("clip slip exceeds the supported range".to_owned())
            })?
            / rate_denominator;
        let source_delta = i128::try_from(source_magnitude).map_err(|_| {
            QiCutCoreError::InvalidOperation("clip slip exceeds the supported range".to_owned())
        })?;
        let source_delta = if timeline_delta_us > 0 {
            -source_delta
        } else {
            source_delta
        };
        if source_delta == 0 {
            continue;
        }
        let source_in_us =
            u64::try_from(i128::from(clip.source_in_us) + source_delta).map_err(|_| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' cannot slip before its source start",
                    clip.id
                ))
            })?;
        let source_out_us =
            u64::try_from(i128::from(clip.source_out_us) + source_delta).map_err(|_| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' source range exceeds the supported range",
                    clip.id
                ))
            })?;
        if source_duration_us.is_some_and(|duration_us| source_out_us > duration_us)
            || (source_duration_us.is_none() && source_delta > 0)
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip '{}' cannot slip beyond its known source duration",
                clip.id
            )));
        }
        replacements.push((
            clip.id.clone(),
            track.id.clone(),
            source_in_us,
            source_out_us,
        ));
    }
    if replacements.is_empty() {
        return Err(QiCutCoreError::InvalidOperation(
            "selected clips have no movable source media".to_owned(),
        ));
    }
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before replacements were prepared");
    let mut changed_ids = vec![sequence_id.to_owned()];
    for (clip_id, track_id, source_in_us, source_out_us) in replacements {
        let clip = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
            .expect("slipped clip remains in its sequence");
        clip.source_in_us = source_in_us;
        clip.source_out_us = source_out_us;
        changed_ids.push(track_id);
        changed_ids.push(clip_id);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_expand_linked_clip_ids(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut expanded_ids = Vec::with_capacity(clip_ids.len());
    let mut seen_ids = HashSet::with_capacity(clip_ids.len());
    for clip_id in clip_ids {
        if !seen_ids.insert(clip_id.as_str()) {
            continue;
        }
        let clip = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == *clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        expanded_ids.push(clip.id.clone());
        if let Some(link_group_id) = clip.link_group_id.as_deref() {
            for linked_clip in sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|candidate| candidate.link_group_id.as_deref() == Some(link_group_id))
            {
                if seen_ids.insert(linked_clip.id.as_str()) {
                    expanded_ids.push(linked_clip.id.clone());
                    if expanded_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
                        return Err(QiCutCoreError::InvalidOperation(format!(
                            "linked edit exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip batch limit"
                        )));
                    }
                }
            }
        }
    }
    Ok(expanded_ids)
}

fn qicut_resolve_linked_clip_delete_ids(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    let unique_requested = clip_ids.iter().map(String::as_str).collect::<HashSet<_>>();
    if unique_requested.len() != clip_ids.len() {
        return Err(QiCutCoreError::InvalidOperation(
            "clip appears more than once in delete batch".to_owned(),
        ));
    }

    let mut resolved_ids = clip_ids.to_vec();
    let max_passes = project.transitions.len().saturating_add(1);
    for _ in 0..=max_passes {
        let expanded_ids = qicut_expand_linked_clip_ids(project, sequence_id, &resolved_ids)?;
        let transition_resolved =
            qicut_timeline_transitions::qicut_resolve_transition_clip_delete_ids(
                project,
                &expanded_ids,
            );
        let mut next_ids = Vec::with_capacity(transition_resolved.len());
        let mut seen_ids = HashSet::with_capacity(transition_resolved.len());
        for id in transition_resolved {
            if seen_ids.insert(id.clone()) {
                next_ids.push(id);
            }
        }
        if next_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "linked delete exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip batch limit"
            )));
        }
        let expanded_set = expanded_ids
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        let next_set = next_ids.iter().map(String::as_str).collect::<HashSet<_>>();
        if expanded_set == next_set {
            return Ok(next_ids);
        }
        resolved_ids = next_ids;
    }
    Err(QiCutCoreError::InvalidOperation(
        "linked transition deletion dependencies did not converge".to_owned(),
    ))
}

#[derive(Clone, Debug)]
struct QiCutMainTrackRideSnapshot {
    rider_clip_id: String,
    rider_start_us: u64,
    rider_track_kind: QiCutTrackKind,
    host_clip_id: String,
    host_start_us: u64,
    host_source_moment_numerator: i128,
    host_source_moment_denominator: u32,
}

#[derive(Clone, Debug)]
struct QiCutMainTrackCaptionRideSnapshot {
    caption_cue_id: String,
    caption_track_id: String,
    host_clip_id: String,
    host_source_moment_numerator: i128,
    host_source_moment_denominator: u32,
}

#[derive(Default)]
struct QiCutMainTrackDeleteRideSnapshots {
    clip_rides: Vec<QiCutMainTrackRideSnapshot>,
    caption_rides: Vec<QiCutMainTrackCaptionRideSnapshot>,
}

fn qicut_capture_main_track_rides(
    project: &QiCutProject,
    sequence_id: &str,
    skipped_clip_ids: &[String],
) -> Result<Vec<QiCutMainTrackRideSnapshot>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let Some(main_track) = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
    else {
        return Ok(Vec::new());
    };
    let skipped_clip_ids = skipped_clip_ids.iter().cloned().collect::<HashSet<_>>();
    let rides = qicut_timeline_linkage::qicut_collect_main_track_rides(
        sequence,
        &main_track.id,
        &skipped_clip_ids,
    )?;
    rides
        .into_iter()
        .map(|(rider_clip_id, host_clip_id)| {
            let (rider_track, rider) = sequence
                .tracks
                .iter()
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == rider_clip_id)
                        .map(|clip| (track, clip))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(rider_clip_id.clone()))?;
            let host = main_track
                .clips
                .iter()
                .find(|clip| clip.id == host_clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(host_clip_id.clone()))?;
            let (host_source_moment_numerator, host_source_moment_denominator) =
                qicut_source_moment_at_timeline_time(host, rider.start_us)?;
            Ok(QiCutMainTrackRideSnapshot {
                rider_clip_id,
                rider_start_us: rider.start_us,
                rider_track_kind: rider_track.kind,
                host_clip_id,
                host_start_us: host.start_us,
                host_source_moment_numerator,
                host_source_moment_denominator,
            })
        })
        .collect()
}

fn qicut_capture_main_track_caption_rides(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<QiCutMainTrackCaptionRideSnapshot>, QiCutCoreError> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let Some(main_track) = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
    else {
        return Ok(Vec::new());
    };
    if main_track.locked {
        return Ok(Vec::new());
    }

    let mut intervals = Vec::new();
    let mut captions_by_id = HashMap::new();
    for track in sequence
        .tracks
        .iter()
        .filter(|track| !track.locked && track.kind == QiCutTrackKind::Captions)
    {
        for cue in &track.captions {
            intervals.push((cue.id.clone(), cue.start_us, cue.end_us));
            captions_by_id.insert(cue.id.clone(), (track.id.as_str(), cue));
        }
    }
    if intervals.is_empty() {
        return Ok(Vec::new());
    }
    let rides = qicut_timeline_linkage::qicut_collect_main_track_rides_for_intervals(
        sequence,
        &main_track.id,
        &intervals,
    )?;
    let hosts_by_id = main_track
        .clips
        .iter()
        .map(|clip| (clip.id.as_str(), clip))
        .collect::<HashMap<_, _>>();
    rides
        .into_iter()
        .map(|(caption_cue_id, host_clip_id)| {
            let (caption_track_id, caption) = captions_by_id
                .get(&caption_cue_id)
                .copied()
                .ok_or_else(|| QiCutCoreError::NotFound(caption_cue_id.clone()))?;
            let host = hosts_by_id
                .get(host_clip_id.as_str())
                .copied()
                .ok_or_else(|| QiCutCoreError::NotFound(host_clip_id.clone()))?;
            let (host_source_moment_numerator, host_source_moment_denominator) =
                qicut_source_moment_at_timeline_time(host, caption.start_us)?;
            Ok(QiCutMainTrackCaptionRideSnapshot {
                caption_cue_id,
                caption_track_id: caption_track_id.to_owned(),
                host_clip_id,
                host_source_moment_numerator,
                host_source_moment_denominator,
            })
        })
        .collect()
}

fn qicut_plan_linked_clip_deletes(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    linkage: bool,
) -> Result<(Vec<String>, QiCutMainTrackDeleteRideSnapshots), QiCutCoreError> {
    let rides = if linkage {
        QiCutMainTrackDeleteRideSnapshots {
            clip_rides: qicut_capture_main_track_rides(project, sequence_id, clip_ids)?,
            caption_rides: qicut_capture_main_track_caption_rides(project, sequence_id)?,
        }
    } else {
        QiCutMainTrackDeleteRideSnapshots::default()
    };
    let mut resolved_ids = qicut_resolve_linked_clip_delete_ids(project, sequence_id, clip_ids)?;
    if !linkage {
        return Ok((resolved_ids, rides));
    }

    loop {
        let mut deleted_ids = resolved_ids.iter().cloned().collect::<HashSet<_>>();
        let previous_count = resolved_ids.len();
        for ride in &rides.clip_rides {
            if ride.rider_track_kind != QiCutTrackKind::Audio
                && deleted_ids.contains(&ride.host_clip_id)
                && deleted_ids.insert(ride.rider_clip_id.clone())
            {
                resolved_ids.push(ride.rider_clip_id.clone());
            }
        }
        if resolved_ids.len() == previous_count {
            break;
        }
        if resolved_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage delete exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip batch limit"
            )));
        }
        resolved_ids = qicut_resolve_linked_clip_delete_ids(project, sequence_id, &resolved_ids)?;
    }
    Ok((resolved_ids, rides))
}

fn qicut_carry_rides_after_delete(
    project: &mut QiCutProject,
    sequence_id: &str,
    deleted_clip_ids: &[String],
    rides: &[QiCutMainTrackRideSnapshot],
) -> Result<Vec<String>, QiCutCoreError> {
    if rides.is_empty() {
        return Ok(Vec::new());
    }
    let deleted_ids = deleted_clip_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut targets = Vec::new();
    for ride in rides {
        if deleted_ids.contains(ride.rider_clip_id.as_str())
            || deleted_ids.contains(ride.host_clip_id.as_str())
        {
            continue;
        }
        let Some(host) = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == ride.host_clip_id))
        else {
            continue;
        };
        let Some(rider) = sequence.tracks.iter().find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == ride.rider_clip_id)
        }) else {
            continue;
        };
        let delta_us = i128::from(host.start_us) - i128::from(ride.host_start_us);
        let start_us = u64::try_from(i128::from(ride.rider_start_us) + delta_us).map_err(|_| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage delete carry exceeds the supported timeline range: {}",
                rider.id
            ))
        })?;
        if start_us != rider.start_us {
            targets.push(QiCutClipMoveTarget {
                clip_id: rider.id.clone(),
                start_us,
            });
        }
    }
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let moved_rider_ids = targets
        .iter()
        .map(|target| target.clip_id.clone())
        .collect::<Vec<_>>();
    let mut changed_ids = qicut_apply_clip_moves(project, sequence_id.to_owned(), targets)?;
    changed_ids.extend(qicut_timeline_settle::qicut_settle_rider_conflicts(
        project,
        sequence_id,
        &moved_rider_ids,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_sequence_id_for_clip(
    project: &QiCutProject,
    clip_id: &str,
) -> Result<String, QiCutCoreError> {
    project
        .sequences
        .iter()
        .find(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| QiCutCoreError::NotFound(clip_id.to_owned()))
}

fn qicut_expand_clip_ids_for_linkage(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    let mut expanded = Vec::new();
    let mut seen = HashSet::new();
    for clip_id in clip_ids {
        for expanded_id in
            qicut_expand_linked_clip_ids(project, sequence_id, std::slice::from_ref(clip_id))?
        {
            if seen.insert(expanded_id.clone()) {
                expanded.push(expanded_id);
            }
        }
    }
    Ok(expanded)
}

fn qicut_apply_clip_edit_with_linkage<F>(
    project: &mut QiCutProject,
    sequence_id: &str,
    edited_clip_ids: &[String],
    linkage: bool,
    edit: F,
) -> Result<Vec<String>, QiCutCoreError>
where
    F: FnOnce(&mut QiCutProject) -> Result<Vec<String>, QiCutCoreError>,
{
    let rides = if linkage {
        let skipped_clip_ids =
            qicut_expand_clip_ids_for_linkage(project, sequence_id, edited_clip_ids)?;
        qicut_capture_main_track_rides(project, sequence_id, &skipped_clip_ids)?
    } else {
        Vec::new()
    };
    let caption_rides = if linkage {
        qicut_capture_main_track_caption_rides(project, sequence_id)?
    } else {
        Vec::new()
    };
    let mut changed_ids = edit(project)?;
    if linkage {
        changed_ids.extend(qicut_carry_rides_after_source_edit(
            project,
            sequence_id,
            &rides,
        )?);
        changed_ids.extend(qicut_carry_caption_rides_after_source_edit(
            project,
            sequence_id,
            &caption_rides,
        )?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_source_moment_at_timeline_time(
    clip: &QiCutClip,
    timeline_us: u64,
) -> Result<(i128, u32), QiCutCoreError> {
    let offset_us = i128::from(timeline_us) - i128::from(clip.start_us);
    let source_offset_numerator = offset_us
        .checked_mul(i128::from(clip.playback_rate.numerator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage source time overflows for clip {}",
                clip.id
            ))
        })?;
    let source_base_numerator = i128::from(clip.source_in_us)
        .checked_mul(i128::from(clip.playback_rate.denominator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage source time overflows for clip {}",
                clip.id
            ))
        })?;
    let source_moment_numerator = source_base_numerator
        .checked_add(source_offset_numerator)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage source time overflows for clip {}",
                clip.id
            ))
        })?;
    Ok((source_moment_numerator, clip.playback_rate.denominator))
}

fn qicut_timeline_time_at_source_moment(
    clip: &QiCutClip,
    source_moment_numerator: i128,
    source_moment_denominator: u32,
) -> Result<Option<u64>, QiCutCoreError> {
    let duration_us = clip.timeline_duration_us().ok_or_else(|| {
        QiCutCoreError::InvalidOperation(format!(
            "rides-on-footage host has an invalid source range: {}",
            clip.id
        ))
    })?;
    let source_in_numerator = i128::from(clip.source_in_us)
        .checked_mul(i128::from(source_moment_denominator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage timeline time overflows for clip {}",
                clip.id
            ))
        })?;
    let source_offset_numerator = source_moment_numerator
        .checked_sub(source_in_numerator)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage timeline time overflows for clip {}",
                clip.id
            ))
        })?;
    let timeline_offset_numerator = source_offset_numerator
        .checked_mul(i128::from(clip.playback_rate.denominator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage timeline time overflows for clip {}",
                clip.id
            ))
        })?;
    let timeline_offset_denominator = i128::from(source_moment_denominator)
        .checked_mul(i128::from(clip.playback_rate.numerator))
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage timeline time overflows for clip {}",
                clip.id
            ))
        })?;
    let timeline_offset_us =
        qicut_round_div_signed(timeline_offset_numerator, timeline_offset_denominator).ok_or_else(
            || {
                QiCutCoreError::InvalidOperation(format!(
                    "rides-on-footage timeline time is invalid for clip {}",
                    clip.id
                ))
            },
        )?;
    let latest_offset_us = i128::from(duration_us.saturating_sub(1_000));
    if timeline_offset_us < -1_000 || timeline_offset_us >= latest_offset_us {
        return Ok(None);
    }
    let timeline_us = i128::from(clip.start_us)
        .checked_add(timeline_offset_us)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage timeline time overflows for clip {}",
                clip.id
            ))
        })?;
    if timeline_us <= 0 {
        return Ok(Some(0));
    }
    u64::try_from(timeline_us).map(Some).map_err(|_| {
        QiCutCoreError::InvalidOperation(format!(
            "rides-on-footage timeline time overflows for clip {}",
            clip.id
        ))
    })
}

fn qicut_round_div_signed(numerator: i128, denominator: i128) -> Option<i128> {
    if denominator <= 0 {
        return None;
    }
    let half_denominator = denominator / 2;
    if numerator < 0 {
        numerator
            .checked_neg()?
            .checked_add(half_denominator)?
            .checked_div(denominator)?
            .checked_neg()
    } else {
        numerator
            .checked_add(half_denominator)?
            .checked_div(denominator)
    }
}

fn qicut_carry_rides_after_source_edit(
    project: &mut QiCutProject,
    sequence_id: &str,
    rides: &[QiCutMainTrackRideSnapshot],
) -> Result<Vec<String>, QiCutCoreError> {
    if rides.is_empty() {
        return Ok(Vec::new());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut targets = Vec::new();
    for ride in rides {
        let Some(host) = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == ride.host_clip_id))
        else {
            continue;
        };
        let Some(rider) = sequence.tracks.iter().find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == ride.rider_clip_id)
        }) else {
            continue;
        };
        let Some(start_us) = qicut_timeline_time_at_source_moment(
            host,
            ride.host_source_moment_numerator,
            ride.host_source_moment_denominator,
        )?
        else {
            continue;
        };
        if start_us != rider.start_us {
            targets.push(QiCutClipMoveTarget {
                clip_id: rider.id.clone(),
                start_us,
            });
        }
    }
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let moved_rider_ids = targets
        .iter()
        .map(|target| target.clip_id.clone())
        .collect::<Vec<_>>();
    let mut changed_ids = qicut_apply_clip_moves(project, sequence_id.to_owned(), targets)?;
    changed_ids.extend(qicut_timeline_settle::qicut_settle_rider_conflicts(
        project,
        sequence_id,
        &moved_rider_ids,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

#[derive(Clone, Debug)]
enum QiCutCaptionRideAction {
    Delete {
        caption_track_id: String,
        caption_cue_id: String,
    },
    Move {
        caption_track_id: String,
        caption_cue_id: String,
        start_us: u64,
        end_us: u64,
    },
}

fn qicut_carry_caption_rides_after_source_edit(
    project: &mut QiCutProject,
    sequence_id: &str,
    rides: &[QiCutMainTrackCaptionRideSnapshot],
) -> Result<Vec<String>, QiCutCoreError> {
    qicut_carry_caption_rides(project, sequence_id, rides, &[])
}

fn qicut_carry_caption_rides_after_delete(
    project: &mut QiCutProject,
    sequence_id: &str,
    deleted_clip_ids: &[String],
    rides: &[QiCutMainTrackCaptionRideSnapshot],
) -> Result<Vec<String>, QiCutCoreError> {
    qicut_carry_caption_rides(project, sequence_id, rides, deleted_clip_ids)
}

fn qicut_carry_caption_rides(
    project: &mut QiCutProject,
    sequence_id: &str,
    rides: &[QiCutMainTrackCaptionRideSnapshot],
    deleted_clip_ids: &[String],
) -> Result<Vec<String>, QiCutCoreError> {
    if rides.is_empty() {
        return Ok(Vec::new());
    }
    let deleted_ids = deleted_clip_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let clips_by_id = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| (clip.id.as_str(), clip))
        .collect::<HashMap<_, _>>();
    let captions_by_id = sequence
        .tracks
        .iter()
        .flat_map(|track| {
            track
                .captions
                .iter()
                .map(move |cue| (cue.id.as_str(), (track, cue)))
        })
        .collect::<HashMap<_, _>>();
    let mut actions = Vec::new();
    for ride in rides {
        if deleted_ids.contains(ride.host_clip_id.as_str()) {
            actions.push(QiCutCaptionRideAction::Delete {
                caption_track_id: ride.caption_track_id.clone(),
                caption_cue_id: ride.caption_cue_id.clone(),
            });
            continue;
        }
        let Some(host) = clips_by_id.get(ride.host_clip_id.as_str()).copied() else {
            continue;
        };
        let Some((track, cue)) = captions_by_id.get(ride.caption_cue_id.as_str()).copied() else {
            continue;
        };
        if track.id != ride.caption_track_id || track.locked {
            continue;
        }
        let Some(start_us) = qicut_timeline_time_at_source_moment(
            host,
            ride.host_source_moment_numerator,
            ride.host_source_moment_denominator,
        )?
        else {
            continue;
        };
        if start_us == cue.start_us {
            continue;
        }
        let delta_us = i128::from(start_us) - i128::from(cue.start_us);
        let end_us = u64::try_from(i128::from(cue.end_us) + delta_us).map_err(|_| {
            QiCutCoreError::InvalidOperation(format!(
                "rides-on-footage caption carry exceeds the supported timeline range: {}",
                cue.id
            ))
        })?;
        actions.push(QiCutCaptionRideAction::Move {
            caption_track_id: ride.caption_track_id.clone(),
            caption_cue_id: ride.caption_cue_id.clone(),
            start_us,
            end_us,
        });
    }
    if actions.is_empty() {
        return Ok(Vec::new());
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence remains present after caption ride planning");
    let mut actions_by_cue_id = actions
        .into_iter()
        .map(|action| {
            let cue_id = match &action {
                QiCutCaptionRideAction::Delete { caption_cue_id, .. }
                | QiCutCaptionRideAction::Move { caption_cue_id, .. } => caption_cue_id.clone(),
            };
            (cue_id, action)
        })
        .collect::<HashMap<_, _>>();
    let mut changed_ids = Vec::new();
    for track in &mut sequence.tracks {
        if track.locked {
            continue;
        }
        let track_id = track.id.clone();
        let mut retained = Vec::with_capacity(track.captions.len());
        let mut track_changed = false;
        for mut cue in track.captions.drain(..) {
            let Some(action) = actions_by_cue_id.remove(&cue.id) else {
                retained.push(cue);
                continue;
            };
            match action {
                QiCutCaptionRideAction::Delete {
                    caption_track_id,
                    caption_cue_id,
                } if caption_track_id == track_id => {
                    changed_ids.push(caption_cue_id);
                    track_changed = true;
                }
                QiCutCaptionRideAction::Move {
                    caption_track_id,
                    caption_cue_id,
                    start_us,
                    end_us,
                } if caption_track_id == track_id => {
                    if (cue.start_us, cue.end_us) != (start_us, end_us) {
                        cue.start_us = start_us;
                        cue.end_us = end_us;
                        changed_ids.push(caption_cue_id);
                        track_changed = true;
                    }
                    retained.push(cue);
                }
                _ => retained.push(cue),
            }
        }
        track.captions = retained;
        if track_changed {
            changed_ids.push(track_id);
        }
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_clip_moves_with_linkage(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipMoveTarget>,
    linkage: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let (mut changed_ids, carried_rider_ids) = qicut_apply_clip_moves_with_linkage_deferred(
        project,
        sequence_id.clone(),
        targets,
        linkage,
    )?;
    changed_ids.extend(qicut_timeline_settle::qicut_settle_rider_conflicts(
        project,
        &sequence_id,
        &carried_rider_ids,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_clip_moves_with_linkage_deferred(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipMoveTarget>,
    linkage: bool,
) -> Result<(Vec<String>, Vec<String>), QiCutCoreError> {
    if !linkage && targets.len() == 1 {
        let target = targets.into_iter().next().expect("one move target exists");
        return Ok((
            qicut_apply_clip_move(project, target.clip_id, target.start_us)?,
            Vec::new(),
        ));
    }
    let caption_rides = if linkage {
        qicut_capture_main_track_caption_rides(project, &sequence_id)?
    } else {
        Vec::new()
    };
    let selected_targets = targets;
    let targets = if linkage {
        qicut_timeline_linkage::qicut_plan_clip_riding_moves(
            project,
            &sequence_id,
            &selected_targets,
            true,
        )?
    } else {
        selected_targets.clone()
    };
    let carried_rider_ids = if linkage {
        qicut_timeline_linkage::qicut_planned_carried_rider_ids(
            project,
            &sequence_id,
            &selected_targets,
            &targets,
        )?
    } else {
        Vec::new()
    };
    let mut changed_ids = qicut_apply_clip_moves(project, sequence_id.clone(), targets)?;
    if linkage {
        changed_ids.extend(qicut_carry_caption_rides_after_source_edit(
            project,
            &sequence_id,
            &caption_rides,
        )?);
    }
    Ok((changed_ids, carried_rider_ids))
}

fn qicut_apply_clip_moves(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipMoveTarget>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip move batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut target_starts = HashMap::<String, u64>::with_capacity(targets.len());
    let mut link_deltas = HashMap::<String, i128>::new();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;

    for target in &targets {
        if target_starts.contains_key(&target.clip_id) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip appears more than once in move batch: {}",
                target.clip_id
            )));
        }
        let clip = sequence
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == target.clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
        target_starts.insert(target.clip_id.clone(), target.start_us);
        if let Some(link_group_id) = clip.link_group_id.as_ref() {
            let delta_us = i128::from(target.start_us) - i128::from(clip.start_us);
            if link_deltas
                .insert(link_group_id.clone(), delta_us)
                .is_some_and(|previous| previous != delta_us)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "linked clips in group {link_group_id} must move by the same timeline offset"
                )));
            }
        }
    }

    for (link_group_id, delta_us) in link_deltas {
        for clip in sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.link_group_id.as_ref() == Some(&link_group_id))
        {
            let shifted_start = i128::from(clip.start_us)
                .checked_add(delta_us)
                .and_then(|value| u64::try_from(value).ok())
                .ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked clip move exceeds the supported timeline range: {}",
                        clip.id
                    ))
                })?;
            if target_starts
                .insert(clip.id.clone(), shifted_start)
                .is_some_and(|existing| existing != shifted_start)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "move target for linked clip {} conflicts with its group offset",
                    clip.id
                )));
            }
        }
    }
    if target_starts.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "linked move exceeds the {QICUT_EDIT_CLIP_BATCH_LIMIT}-clip batch limit"
        )));
    }

    let mut changed_ids = Vec::with_capacity(target_starts.len() * 2 + 1);
    changed_ids.push(sequence_id.clone());
    for track in &sequence.tracks {
        if track
            .clips
            .iter()
            .any(|clip| target_starts.contains_key(&clip.id))
        {
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            changed_ids.push(track.id.clone());
            changed_ids.extend(
                track
                    .clips
                    .iter()
                    .filter(|clip| target_starts.contains_key(&clip.id))
                    .map(|clip| clip.id.clone()),
            );
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .expect("sequence was validated before linked move");
    for track in &mut sequence.tracks {
        for clip in &mut track.clips {
            if let Some(start_us) = target_starts.get(&clip.id) {
                clip.start_us = *start_us;
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_moves_to_track(
    project: &mut QiCutProject,
    sequence_id: String,
    destination_track_id: String,
    targets: Vec<QiCutClipMoveTarget>,
    linkage: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip move batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    let (destination_kind, destination_enabled, destination_locked, changes_lane) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        let destination_track = sequence
            .tracks
            .iter()
            .find(|track| track.id == destination_track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(destination_track_id.clone()))?;
        let changes_lane = targets.iter().any(|target| {
            sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == target.clip_id))
                .is_some_and(|track| track.id != destination_track_id)
        });
        (
            destination_track.kind,
            destination_track.enabled,
            destination_track.locked,
            changes_lane,
        )
    };
    if changes_lane {
        if !destination_enabled || destination_locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "destination track is disabled or locked: {destination_track_id}"
            )));
        }
        for target in &targets {
            let clip_source = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .flat_map(|track| &track.clips)
                        .find(|clip| clip.id == target.clip_id)
                })
                .map(|clip| clip.source.clone())
                .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
            let compatible = match clip_source {
                QiCutClipSource::Asset { asset_id } => {
                    let asset = project
                        .assets
                        .iter()
                        .find(|asset| asset.id == asset_id)
                        .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                    match asset.kind {
                        QiCutAssetKind::Audio => destination_kind == QiCutTrackKind::Audio,
                        QiCutAssetKind::Video | QiCutAssetKind::Image => matches!(
                            destination_kind,
                            QiCutTrackKind::Video | QiCutTrackKind::Overlay
                        ),
                    }
                }
                QiCutClipSource::Composition { .. } => matches!(
                    destination_kind,
                    QiCutTrackKind::Video | QiCutTrackKind::Overlay
                ),
            };
            if !compatible {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "destination track kind is incompatible with clip source: {}",
                    target.clip_id
                )));
            }
        }
        let selected_clip_ids = targets
            .iter()
            .map(|target| target.clip_id.clone())
            .collect::<Vec<_>>();
        let linked_clip_ids =
            qicut_expand_linked_clip_ids(project, &sequence_id, &selected_clip_ids)?;
        let transition_owns_clip = project
            .transitions
            .iter()
            .filter(|transition| transition.sequence_id == sequence_id)
            .any(|transition| {
                linked_clip_ids
                    .iter()
                    .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
            });
        let transition_owns_destination_track = project
            .transitions
            .iter()
            .filter(|transition| transition.sequence_id == sequence_id)
            .any(|transition| {
                transition.white_overlay_track_id.as_deref() == Some(destination_track_id.as_str())
                    || transition.split.as_ref().is_some_and(|split| {
                        split.head_track_id == destination_track_id
                            || split
                                .linked_splits
                                .iter()
                                .any(|linked| linked.head_track_id == destination_track_id)
                    })
            });
        if transition_owns_clip || transition_owns_destination_track {
            return Err(QiCutCoreError::InvalidOperation(
                "clip moves cannot change lanes for clips or tracks owned by a saved transition"
                    .to_owned(),
            ));
        }
    }

    let (mut changed_ids, carried_rider_ids) = qicut_apply_clip_moves_with_linkage_deferred(
        project,
        sequence_id.clone(),
        targets.clone(),
        linkage,
    )?;
    for target in targets {
        changed_ids.extend(qicut_apply_clip_move_to_track(
            project,
            target.clip_id,
            destination_track_id.clone(),
            target.start_us,
            None,
            false,
        )?);
    }
    changed_ids.extend(qicut_timeline_settle::qicut_settle_rider_conflicts(
        project,
        &sequence_id,
        &carried_rider_ids,
    )?);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_audio_detach(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "audio detach batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    let mut selected_ids = HashSet::with_capacity(clip_ids.len());
    for clip_id in &clip_ids {
        if !selected_ids.insert(clip_id.as_str()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "audio detach batch repeats clip ID: {clip_id}"
            )));
        }
    }

    let sequence_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut sequence = project.sequences[sequence_index].clone();
    let mut reserved_object_ids = HashSet::new();
    let mut reserved_link_ids = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.link_group_id.clone())
        .collect::<HashSet<_>>();
    let mut changed_ids = vec![sequence_id.to_owned()];

    for clip_id in clip_ids {
        let source_track_index = sequence
            .tracks
            .iter()
            .position(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        let source_track = &sequence.tracks[source_track_index];
        if !matches!(
            source_track.kind,
            QiCutTrackKind::Video | QiCutTrackKind::Overlay
        ) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "audio can only be detached from a video or overlay clip: {clip_id}"
            )));
        }
        if source_track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "source track is locked: {}",
                source_track.id
            )));
        }
        let mut source_clip = source_track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .cloned()
            .expect("source track was located by clip ID");
        match &source_clip.source {
            QiCutClipSource::Asset { asset_id } => {
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)
                    .ok_or_else(|| QiCutCoreError::NotFound(asset_id.clone()))?;
                if asset.kind != QiCutAssetKind::Video {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "audio can only be detached from video media: {}",
                        asset.id
                    )));
                }
                if asset
                    .media_probe
                    .as_ref()
                    .is_some_and(|probe| probe.audio_streams.is_empty())
                {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "the latest media probe reports no audio stream for asset {}; use asset.refresh_probe after changing the source",
                        asset.id
                    )));
                }
            }
            QiCutClipSource::Composition { .. } => {}
        }
        let transition_clip_ids =
            qicut_expand_linked_clip_ids(project, sequence_id, std::slice::from_ref(&clip_id))?;
        if project.transitions.iter().any(|transition| {
            transition.sequence_id == sequence_id
                && transition_clip_ids
                    .iter()
                    .any(|member_id| qicut_transition_references_clip_id(transition, member_id))
        }) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "audio detach cannot change a transition-owned clip group: {clip_id}"
            )));
        }

        let duration_us = source_clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!("clip has an invalid source range: {clip_id}"))
        })?;
        let end_us = source_clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip timeline range overflows: {clip_id}"
                ))
            })?;
        if let Some(link_group_id) = source_clip.link_group_id.as_deref()
            && sequence.tracks.iter().any(|track| {
                track.kind == QiCutTrackKind::Audio
                    && track.clips.iter().any(|candidate| {
                        candidate.link_group_id.as_deref() == Some(link_group_id)
                            && candidate.source == source_clip.source
                            && candidate.start_us == source_clip.start_us
                            && candidate.source_in_us == source_clip.source_in_us
                            && candidate.source_out_us == source_clip.source_out_us
                            && candidate.playback_rate == source_clip.playback_rate
                    })
            })
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip already has a linked detached audio segment: {clip_id}"
            )));
        }

        let mut audio_track_indices = sequence
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| track.kind == QiCutTrackKind::Audio && !track.locked)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        audio_track_indices.sort_by_key(|index| (*index <= source_track_index, *index));
        let mut destination_track_id = audio_track_indices
            .into_iter()
            .find(|index| {
                sequence.tracks[*index].clips.iter().all(|candidate| {
                    let Some(candidate_duration_us) = candidate.timeline_duration_us() else {
                        return false;
                    };
                    let Some(candidate_end_us) =
                        candidate.start_us.checked_add(candidate_duration_us)
                    else {
                        return false;
                    };
                    candidate.start_us >= end_us || candidate_end_us <= source_clip.start_us
                })
            })
            .map(|index| sequence.tracks[index].id.clone());

        if destination_track_id.is_none() {
            let track_id = qicut_fresh_detached_audio_id(
                project,
                &mut reserved_object_ids,
                "qicut-detached-audio-track",
            )?;
            let insertion_index = sequence
                .tracks
                .iter()
                .rposition(|track| track.kind == QiCutTrackKind::Audio)
                .map_or(sequence.tracks.len(), |index| index + 1);
            let detached_track_ordinal = sequence
                .tracks
                .iter()
                .filter(|track| track.name.starts_with("Detached Audio"))
                .count()
                + 1;
            sequence.tracks.insert(
                insertion_index,
                QiCutTrack {
                    id: track_id.clone(),
                    name: format!("Detached Audio {detached_track_ordinal}"),
                    kind: QiCutTrackKind::Audio,
                    enabled: true,
                    muted: false,
                    audio_gain: 1.0,
                    audio_pan: 0.0,
                    locked: false,
                    timeline_height_px: None,
                    collapsed: false,
                    audio_role_override: None,
                    clips: Vec::new(),
                    captions: Vec::new(),
                    caption_header: None,
                    caption_language: None,
                    caption_label: None,
                    caption_notes: Vec::new(),
                    caption_regions: Vec::new(),
                    caption_styles: Vec::new(),
                },
            );
            changed_ids.push(track_id.clone());
            destination_track_id = Some(track_id);
        }
        let destination_track_id = destination_track_id.expect("destination track was created");

        let link_group_id = match source_clip.link_group_id.clone() {
            Some(link_group_id) => link_group_id,
            None => {
                let link_group_id = qicut_fresh_detached_audio_id(
                    project,
                    &mut reserved_link_ids,
                    "qicut-detached-audio-link",
                )?;
                source_clip.link_group_id = Some(link_group_id.clone());
                link_group_id
            }
        };
        let audio_gain = source_clip.audio_gain;
        let audio_clip_id = qicut_fresh_detached_audio_id(
            project,
            &mut reserved_object_ids,
            "qicut-detached-audio-clip",
        )?;
        source_clip.audio_gain = 0.0;
        source_clip.link_group_id = Some(link_group_id.clone());
        let source_track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            .expect("source clip remains in the cloned sequence");
        if let Some(video_clip) = source_track
            .clips
            .iter_mut()
            .find(|clip| clip.id == clip_id)
        {
            video_clip.audio_gain = 0.0;
            video_clip.link_group_id = Some(link_group_id.clone());
        }

        let mut audio_clip = source_clip;
        audio_clip.id = audio_clip_id.clone();
        audio_clip.link_group_id = Some(link_group_id);
        audio_clip.audio_gain = audio_gain;
        audio_clip.visual = QiCutClipVisual::default();
        audio_clip.visual_fade_in_us = 0;
        audio_clip.visual_fade_out_us = 0;
        audio_clip.visual_fade_origin_duration_us = 0;
        audio_clip.visual_fade_offset_us = 0;
        audio_clip.animations.clear();
        audio_clip.animation_offset_us = 0;
        let destination_track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == destination_track_id)
            .expect("destination audio track was located by ID");
        if destination_track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "destination audio track is locked: {}",
                destination_track.id
            )));
        }
        destination_track.clips.push(audio_clip);
        changed_ids.extend([clip_id, destination_track_id, audio_clip_id]);
    }

    project.sequences[sequence_index] = sequence;
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_fresh_detached_audio_id(
    project: &QiCutProject,
    reserved_ids: &mut HashSet<String>,
    prefix: &str,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("{prefix}-{ordinal}");
        if !qicut_project_contains_id(project, &candidate) && !reserved_ids.contains(&candidate) {
            reserved_ids.insert(candidate.clone());
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not generate a unique ID for detached audio".to_owned(),
            )
        })?;
    }
}

fn qicut_apply_timeline_gap_close(
    project: &mut QiCutProject,
    sequence_id: &str,
    track_id: &str,
    gap_start_us: u64,
    gap_end_us: u64,
) -> Result<Vec<String>, QiCutCoreError> {
    let gap_duration_us = gap_end_us
        .checked_sub(gap_start_us)
        .filter(|duration| *duration > 1_000)
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("timeline gap must be wider than 1 ms".to_owned())
        })?;
    let (downstream_clip_ids, linked_clip_ids) = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.to_owned()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let mut previous_end_us = 0_u64;
        let mut next_start_us = None;
        let mut downstream_clip_ids = Vec::new();
        for clip in &track.clips {
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip has an invalid source range: {}",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip timeline range overflows: {}",
                    clip.id
                ))
            })?;
            if clip.start_us < gap_end_us && end_us > gap_start_us {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "requested gap intersects clip {}",
                    clip.id
                )));
            }
            if end_us <= gap_start_us {
                previous_end_us = previous_end_us.max(end_us);
            }
            if clip.start_us >= gap_end_us {
                next_start_us =
                    Some(next_start_us.map_or(clip.start_us, |next: u64| next.min(clip.start_us)));
                downstream_clip_ids.push(clip.id.clone());
            }
        }
        if previous_end_us != gap_start_us || next_start_us != Some(gap_end_us) {
            return Err(QiCutCoreError::InvalidOperation(
                "requested range is not an exact gap between clips on the selected track"
                    .to_owned(),
            ));
        }
        if downstream_clip_ids.is_empty() {
            return Err(QiCutCoreError::InvalidOperation(
                "there are no clips after the requested gap".to_owned(),
            ));
        }
        let linked_clip_ids =
            qicut_expand_linked_clip_ids(project, sequence_id, &downstream_clip_ids)?;
        (downstream_clip_ids, linked_clip_ids)
    };

    for transition in project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence_id)
    {
        if linked_clip_ids
            .iter()
            .any(|clip_id| qicut_transition_references_clip_id(transition, clip_id))
        {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "gap close would move transition-owned clips: {}",
                transition.id
            )));
        }
    }
    let move_targets = linked_clip_ids
        .iter()
        .map(|clip_id| {
            let clip = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .find_map(|track| track.clips.iter().find(|clip| clip.id == *clip_id))
                })
                .expect("linked clip was expanded from this sequence");
            let start_us = clip.start_us.checked_sub(gap_duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "closing the gap would move clip {} before the sequence start",
                    clip.id
                ))
            })?;
            Ok(QiCutClipMoveTarget {
                clip_id: clip_id.clone(),
                start_us,
            })
        })
        .collect::<Result<Vec<_>, QiCutCoreError>>()?;
    let mut changed_ids = qicut_apply_clip_moves(project, sequence_id.to_owned(), move_targets)?;
    changed_ids.extend(downstream_clip_ids);
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_timeline_track_gap_closes(
    project: &mut QiCutProject,
    sequence_id: String,
    track_id: &str,
) -> Result<Vec<String>, QiCutCoreError> {
    let gaps = {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.to_owned()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let mut clips = track.clips.iter().collect::<Vec<_>>();
        clips.sort_by_key(|clip| clip.start_us);
        let mut previous_end_us = 0_u64;
        let mut gaps = Vec::new();
        for clip in clips {
            if clip.start_us > previous_end_us.saturating_add(1_000) {
                gaps.push((previous_end_us, clip.start_us));
            }
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip has an invalid source range: {}",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip timeline range overflows: {}",
                    clip.id
                ))
            })?;
            previous_end_us = previous_end_us.max(end_us);
        }
        if gaps.is_empty() {
            return Err(QiCutCoreError::InvalidOperation(
                "the selected track has no gaps to close".to_owned(),
            ));
        }
        gaps
    };

    let mut changed_ids = vec![sequence_id.clone()];
    for (gap_start_us, gap_end_us) in gaps.into_iter().rev() {
        changed_ids.extend(qicut_apply_timeline_gap_close(
            project,
            &sequence_id,
            track_id,
            gap_start_us,
            gap_end_us,
        )?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    Ok(changed_ids)
}

fn qicut_apply_timeline_main_track_gap_closes(
    project: &mut QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, QiCutCoreError> {
    let track_id = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
        .map(|track| track.id.clone())
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "the sequence has no primary video track to close gaps on".to_owned(),
            )
        })?;
    qicut_apply_timeline_track_gap_closes(project, sequence_id.to_owned(), &track_id)
}

fn qicut_apply_timeline_gap_fills(
    project: &mut QiCutProject,
    sequence_id: String,
    mut clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "gap fill batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    for clip_id in &clip_ids {
        if !requested_ids.insert(clip_id.as_str()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "clip appears more than once in gap fill batch: {clip_id}"
            )));
        }
    }
    let fillable_by_id = clip_ids
        .iter()
        .map(|clip_id| {
            let has_fillable_gap = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence.tracks.iter().find_map(|track| {
                        let clip = track.clips.iter().find(|clip| clip.id == *clip_id)?;
                        let duration_us = clip.timeline_duration_us()?;
                        let end_us = clip.start_us.checked_add(duration_us)?;
                        let next_start_us = track
                            .clips
                            .iter()
                            .filter(|candidate| candidate.start_us > clip.start_us)
                            .map(|candidate| candidate.start_us)
                            .min()?;
                        Some(next_start_us.saturating_sub(end_us) > 1_000)
                    })
                })
                .unwrap_or(false);
            (clip_id.clone(), has_fillable_gap)
        })
        .collect::<HashMap<_, _>>();
    clip_ids.sort_by_key(|clip_id| {
        (
            !fillable_by_id.get(clip_id).copied().unwrap_or(false),
            clip_id.clone(),
        )
    });

    let mut changed_ids = vec![sequence_id.clone()];
    let mut processed_linked_ids = HashSet::new();
    for clip_id in clip_ids {
        if processed_linked_ids.contains(&clip_id) {
            continue;
        }
        let (track_locked, clip, gap_us, linked_clip_ids, extension_limit_us) = {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let Some(clip) = track.clips.iter().find(|clip| clip.id == clip_id) else {
                return Err(QiCutCoreError::NotFound(clip_id));
            };
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip has an invalid source range: {}",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip timeline range overflows: {}",
                    clip.id
                ))
            })?;
            let next_start_us = track
                .clips
                .iter()
                .filter(|candidate| candidate.start_us > clip.start_us)
                .map(|candidate| candidate.start_us)
                .min();
            let gap_us = next_start_us
                .map(|next_start_us| next_start_us.saturating_sub(end_us))
                .unwrap_or(0);
            let linked_clip_ids = qicut_expand_linked_clip_ids(
                project,
                &sequence_id,
                std::slice::from_ref(&clip_id),
            )?;
            let mut extension_limit_us = None;
            for linked_id in &linked_clip_ids {
                let Some((linked_track, linked_clip)) = sequence.tracks.iter().find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|item| item.id == *linked_id)
                        .map(|clip| (track, clip))
                }) else {
                    continue;
                };
                if let Some(source_tail_us) =
                    qicut_clip_source_tail_timeline_us(project, linked_clip)
                {
                    extension_limit_us = Some(
                        extension_limit_us
                            .map_or(source_tail_us, |limit: u64| limit.min(source_tail_us)),
                    );
                }
                let linked_duration_us = linked_clip.timeline_duration_us().ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "linked clip has an invalid source range: {}",
                        linked_clip.id
                    ))
                })?;
                let linked_end_us = linked_clip
                    .start_us
                    .checked_add(linked_duration_us)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "linked clip timeline range overflows: {}",
                            linked_clip.id
                        ))
                    })?;
                if let Some(next_start_us) = linked_track
                    .clips
                    .iter()
                    .filter(|candidate| candidate.start_us > linked_clip.start_us)
                    .map(|candidate| candidate.start_us)
                    .min()
                {
                    let room_us = next_start_us.saturating_sub(linked_end_us);
                    extension_limit_us =
                        Some(extension_limit_us.map_or(room_us, |limit: u64| limit.min(room_us)));
                }
            }
            (
                track.locked,
                clip.clone(),
                gap_us,
                linked_clip_ids,
                extension_limit_us,
            )
        };
        if track_locked {
            continue;
        }
        processed_linked_ids.extend(linked_clip_ids.iter().cloned());
        if gap_us <= 1_000 {
            continue;
        }
        for transition in project
            .transitions
            .iter()
            .filter(|transition| transition.sequence_id == sequence_id)
        {
            if linked_clip_ids
                .iter()
                .any(|linked_id| qicut_transition_references_clip_id(transition, linked_id))
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "gap fill intersects transition-owned clips: {}",
                    transition.id
                )));
            }
        }
        let extension_us = extension_limit_us.map_or(gap_us, |available| gap_us.min(available));
        if extension_us <= 1_000 {
            continue;
        }
        let duration_us = clip.timeline_duration_us().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "clip has an invalid source range: {}",
                clip.id
            ))
        })?;
        let target_duration_us = duration_us.checked_add(extension_us).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!(
                "gap fill exceeds the timeline range: {}",
                clip.id
            ))
        })?;
        let source_duration_us =
            qicut_exact_source_duration_for_timeline_duration(&clip, target_duration_us)?;
        let source_out_us = clip
            .source_in_us
            .checked_add(source_duration_us)
            .ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "gap fill source range overflows: {}",
                    clip.id
                ))
            })?;
        changed_ids.extend(qicut_apply_linked_clip_trim(
            project,
            clip.id,
            clip.source_in_us,
            source_out_us,
        )?);
    }
    changed_ids.sort();
    changed_ids.dedup();
    if changed_ids.len() == 1 {
        return Err(QiCutCoreError::InvalidOperation(
            "the selected clips have no fillable gaps".to_owned(),
        ));
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_deletes(
    project: &mut QiCutProject,
    sequence_id: String,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut changed_track_ids = HashSet::with_capacity(clip_ids.len());
    let mut changed_ids = Vec::with_capacity(clip_ids.len() * 2 + 1);
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for clip_id in &clip_ids {
            if !requested_ids.insert(clip_id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in delete batch: {clip_id}"
                )));
            }
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(clip_id.clone());
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for track in &mut sequence.tracks {
        track
            .clips
            .retain(|clip| !requested_ids.contains(clip.id.as_str()));
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_ripple_deletes(
    project: &mut QiCutProject,
    sequence_id: String,
    clip_ids: Vec<String>,
) -> Result<Vec<String>, QiCutCoreError> {
    if clip_ids.is_empty() || clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "ripple delete batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut requested_ids = HashSet::with_capacity(clip_ids.len());
    let mut spans_by_track = HashMap::<String, Vec<(u64, u64)>>::new();
    let mut changed_ids = Vec::with_capacity(clip_ids.len() * 3 + 1);
    let mut changed_track_ids = HashSet::with_capacity(clip_ids.len());
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for clip_id in &clip_ids {
            if !requested_ids.insert(clip_id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "clip appears more than once in ripple delete batch: {clip_id}"
                )));
            }
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            let clip = track
                .clips
                .iter()
                .find(|clip| clip.id == *clip_id)
                .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
            let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' has an invalid timeline duration",
                    clip.id
                ))
            })?;
            let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                QiCutCoreError::InvalidOperation(format!(
                    "clip '{}' timeline end overflows",
                    clip.id
                ))
            })?;
            spans_by_track
                .entry(track.id.clone())
                .or_default()
                .push((clip.start_us, end_us));
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(clip_id.clone());
        }
    }

    for spans in spans_by_track.values_mut() {
        spans.sort_unstable();
        let mut merged = Vec::<(u64, u64)>::with_capacity(spans.len());
        for (start_us, end_us) in spans.drain(..) {
            if let Some(last) = merged.last_mut()
                && start_us <= last.1.saturating_add(QICUT_TIMELINE_RIPPLE_TOUCH_US)
            {
                last.1 = last.1.max(end_us);
            } else {
                merged.push((start_us, end_us));
            }
        }
        *spans = merged;
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for track in &mut sequence.tracks {
        let Some(spans) = spans_by_track.get(&track.id) else {
            continue;
        };
        track
            .clips
            .retain(|clip| !requested_ids.contains(clip.id.as_str()));
        for (span_start_us, span_end_us) in spans.iter().rev() {
            let requested_shift_us = span_end_us - span_start_us;
            let ripple_point_us = span_end_us.saturating_sub(QICUT_TIMELINE_RIPPLE_TOUCH_US);
            let mut floor_us = 0_u64;
            let mut first_after_us = None::<u64>;
            for clip in &track.clips {
                if clip.start_us >= ripple_point_us {
                    first_after_us = Some(
                        first_after_us.map_or(clip.start_us, |first| first.min(clip.start_us)),
                    );
                } else {
                    let duration_us = clip.timeline_duration_us().ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip '{}' has an invalid timeline duration",
                            clip.id
                        ))
                    })?;
                    let end_us = clip.start_us.checked_add(duration_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "clip '{}' timeline end overflows",
                            clip.id
                        ))
                    })?;
                    floor_us = floor_us.max(end_us);
                }
            }
            let available_room_us = first_after_us
                .map(|first| first.saturating_sub(floor_us))
                .unwrap_or(requested_shift_us);
            let shift_us = requested_shift_us.min(available_room_us);
            if shift_us == 0 {
                continue;
            }
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "ripple delete would move clips on locked track: {}",
                    track.id
                )));
            }
            for clip in &mut track.clips {
                if clip.start_us < ripple_point_us {
                    continue;
                }
                clip.start_us = clip.start_us.checked_sub(shift_us).ok_or_else(|| {
                    QiCutCoreError::InvalidOperation(format!(
                        "ripple delete would move clip '{}' before the sequence start",
                        clip.id
                    ))
                })?;
                changed_ids.push(clip.id.clone());
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_delete_timeline_selection(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    caption_batches: &[QiCutTrackCaptionDeleteBatch],
    mode: QiCutTimelineDeleteMode,
    linkage: bool,
) -> Result<Vec<String>, QiCutCoreError> {
    let caption_count = caption_batches
        .iter()
        .try_fold(0_usize, |count, batch| {
            count.checked_add(batch.caption_ids.len())
        })
        .ok_or_else(|| {
            QiCutCoreError::InvalidOperation("caption selection is too large".to_owned())
        })?;
    if clip_ids.is_empty() && caption_count == 0 {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline selection must contain at least one clip or caption cue".to_owned(),
        ));
    }
    if clip_ids.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "timeline clip selection must contain at most {QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }
    if caption_batches.len() > QICUT_EDIT_CLIP_BATCH_LIMIT || caption_count > 4_096 {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline caption selection must contain at most 4096 cues across at most 999 tracks"
                .to_owned(),
        ));
    }

    let mut unique_clip_ids = HashSet::with_capacity(clip_ids.len());
    if clip_ids
        .iter()
        .any(|clip_id| !unique_clip_ids.insert(clip_id.as_str()))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "timeline selection contains a duplicate clip ID".to_owned(),
        ));
    }
    let mut unique_track_ids = HashSet::with_capacity(caption_batches.len());
    let mut caption_spans = HashMap::<String, Vec<(u64, u64)>>::new();
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    for clip_id in clip_ids {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
            .ok_or_else(|| QiCutCoreError::NotFound(clip_id.clone()))?;
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
    }
    for batch in caption_batches {
        if batch.caption_ids.is_empty() {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "caption delete batch is empty for track {}",
                batch.track_id
            )));
        }
        if !unique_track_ids.insert(batch.track_id.as_str()) {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "caption delete selection contains track more than once: {}",
                batch.track_id
            )));
        }
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == batch.track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
        if track.kind != QiCutTrackKind::Captions {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track {} is not a captions track",
                track.id
            )));
        }
        if track.locked {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "track is locked: {}",
                track.id
            )));
        }
        let mut unique_caption_ids = HashSet::with_capacity(batch.caption_ids.len());
        let mut spans = Vec::with_capacity(batch.caption_ids.len());
        for caption_id in &batch.caption_ids {
            if !unique_caption_ids.insert(caption_id.as_str()) {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "caption delete selection repeats cue ID {caption_id} on track {}",
                    batch.track_id
                )));
            }
            let cue = track
                .captions
                .iter()
                .find(|cue| cue.id == *caption_id)
                .ok_or_else(|| QiCutCoreError::NotFound(caption_id.clone()))?;
            if mode == QiCutTimelineDeleteMode::Ripple {
                if cue.end_us <= cue.start_us {
                    return Err(QiCutCoreError::InvalidOperation(format!(
                        "caption cue '{}' has an invalid timeline duration",
                        cue.id
                    )));
                }
                spans.push((cue.start_us, cue.end_us));
            }
        }
        if mode == QiCutTimelineDeleteMode::Ripple {
            spans.sort_unstable();
            let mut merged = Vec::<(u64, u64)>::with_capacity(spans.len());
            for (start_us, end_us) in spans {
                if let Some(last) = merged.last_mut()
                    && start_us <= last.1.saturating_add(QICUT_TIMELINE_RIPPLE_TOUCH_US)
                {
                    last.1 = last.1.max(end_us);
                } else {
                    merged.push((start_us, end_us));
                }
            }
            caption_spans.insert(batch.track_id.clone(), merged);
        }
    }

    let mut changed_ids = qicut_apply_timeline_caption_deletes(
        project,
        sequence_id,
        caption_batches,
        &caption_spans,
    )?;
    if !clip_ids.is_empty() {
        let (expanded_clip_ids, rides) =
            qicut_plan_linked_clip_deletes(project, sequence_id, clip_ids, linkage)?;
        changed_ids.extend(
            qicut_timeline_transitions::qicut_remove_transitions_referencing_clips(
                project,
                &expanded_clip_ids,
            )?,
        );
        match mode {
            QiCutTimelineDeleteMode::Gap => changed_ids.extend(qicut_apply_clip_deletes(
                project,
                sequence_id.to_owned(),
                expanded_clip_ids.clone(),
            )?),
            QiCutTimelineDeleteMode::Magnet => {
                changed_ids.extend(qicut_timeline_magnet::qicut_apply_clip_magnet_deletes(
                    project,
                    sequence_id.to_owned(),
                    expanded_clip_ids.clone(),
                )?);
            }
            QiCutTimelineDeleteMode::Ripple => changed_ids.extend(qicut_apply_clip_ripple_deletes(
                project,
                sequence_id.to_owned(),
                expanded_clip_ids.clone(),
            )?),
        }
        if linkage {
            if mode != QiCutTimelineDeleteMode::Gap {
                changed_ids.extend(qicut_carry_rides_after_delete(
                    project,
                    sequence_id,
                    &expanded_clip_ids,
                    &rides.clip_rides,
                )?);
            }
            changed_ids.extend(qicut_carry_caption_rides_after_delete(
                project,
                sequence_id,
                &expanded_clip_ids,
                &rides.caption_rides,
            )?);
        }
    }
    let mut seen_ids = HashSet::with_capacity(changed_ids.len());
    changed_ids.retain(|id| seen_ids.insert(id.clone()));
    Ok(changed_ids)
}

fn qicut_apply_timeline_caption_deletes(
    project: &mut QiCutProject,
    sequence_id: &str,
    caption_batches: &[QiCutTrackCaptionDeleteBatch],
    spans_by_track: &HashMap<String, Vec<(u64, u64)>>,
) -> Result<Vec<String>, QiCutCoreError> {
    if caption_batches.is_empty() {
        return Ok(Vec::new());
    }
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.to_owned()))?;
    let mut changed_ids = Vec::new();
    for batch in caption_batches {
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == batch.track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(batch.track_id.clone()))?;
        let deleted_ids = batch
            .caption_ids
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        changed_ids.push(track.id.clone());
        changed_ids.extend(batch.caption_ids.iter().cloned());
        track
            .captions
            .retain(|cue| !deleted_ids.contains(cue.id.as_str()));
        if let Some(spans) = spans_by_track.get(&track.id) {
            for (span_start_us, span_end_us) in spans.iter().rev() {
                let requested_shift_us = span_end_us - span_start_us;
                let ripple_point_us = span_end_us.saturating_sub(QICUT_TIMELINE_RIPPLE_TOUCH_US);
                let mut floor_us = 0_u64;
                let mut first_after_us = None::<u64>;
                for cue in &mut track.captions {
                    if cue.start_us >= ripple_point_us {
                        first_after_us = Some(
                            first_after_us.map_or(cue.start_us, |first| first.min(cue.start_us)),
                        );
                    } else {
                        floor_us = floor_us.max(cue.end_us);
                    }
                }
                let available_room_us = first_after_us
                    .map(|first| first.saturating_sub(floor_us))
                    .unwrap_or(requested_shift_us);
                let shift_us = requested_shift_us.min(available_room_us);
                if shift_us == 0 {
                    continue;
                }
                for cue in &mut track.captions {
                    if cue.start_us < ripple_point_us {
                        continue;
                    }
                    cue.start_us = cue.start_us.checked_sub(shift_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "ripple delete would move caption cue '{}' before the sequence start",
                            cue.id
                        ))
                    })?;
                    cue.end_us = cue.end_us.checked_sub(shift_us).ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(format!(
                            "ripple delete would move caption cue '{}' before the sequence start",
                            cue.id
                        ))
                    })?;
                    changed_ids.push(cue.id.clone());
                }
            }
        }
    }
    Ok(changed_ids)
}

fn qicut_apply_clip_duplicates(
    project: &mut QiCutProject,
    sequence_id: String,
    targets: Vec<QiCutClipDuplicateTarget>,
) -> Result<Vec<String>, QiCutCoreError> {
    if targets.is_empty() || targets.len() > QICUT_EDIT_CLIP_BATCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "clip duplicate batch must contain 1-{QICUT_EDIT_CLIP_BATCH_LIMIT} clips"
        )));
    }

    let mut incoming_ids = HashSet::with_capacity(targets.len());
    let mut changed_track_ids = HashSet::with_capacity(targets.len());
    let mut prepared = Vec::with_capacity(targets.len());
    let mut changed_ids = Vec::with_capacity(targets.len() * 3 + 1);
    changed_ids.push(sequence_id.clone());
    {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
        for target in &targets {
            if !incoming_ids.insert(target.duplicate_clip_id.as_str())
                || qicut_project_contains_id(project, &target.duplicate_clip_id)
            {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "object ID already exists in project or batch: {}",
                    target.duplicate_clip_id
                )));
            }
            let (track, source_clip) = sequence
                .tracks
                .iter()
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == target.clip_id)
                        .map(|clip| (track, clip))
                })
                .ok_or_else(|| QiCutCoreError::NotFound(target.clip_id.clone()))?;
            if track.locked {
                return Err(QiCutCoreError::InvalidOperation(format!(
                    "track is locked: {}",
                    track.id
                )));
            }
            if changed_track_ids.insert(track.id.as_str()) {
                changed_ids.push(track.id.clone());
            }
            changed_ids.push(target.clip_id.clone());
            changed_ids.push(target.duplicate_clip_id.clone());
            prepared.push((target.clone(), track.id.clone(), source_clip.clone()));
        }
    }

    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
    for (target, track_id, mut duplicate) in prepared {
        duplicate.id = target.duplicate_clip_id;
        duplicate.start_us = target.start_us;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .ok_or_else(|| QiCutCoreError::NotFound(track_id.clone()))?;
        track.clips.push(duplicate);
    }
    Ok(changed_ids)
}

fn qicut_retime_clip_animations(
    animations: &mut [QiCutAnimationTrack],
    animation_offset_us: u64,
    old_duration_us: u64,
    new_duration_us: u64,
    new_animation_end_us: u64,
) -> Result<(), QiCutCoreError> {
    if old_duration_us == 0 || old_duration_us == new_duration_us {
        return Ok(());
    }
    let mut replacements = Vec::with_capacity(animations.len());
    for animation in animations.iter() {
        let mut keyframes = animation.keyframes.clone();
        let mut previous_time = None;
        for keyframe in &mut keyframes {
            if keyframe.at_us > animation_offset_us {
                let clip_local_time = keyframe.at_us - animation_offset_us;
                let scaled_time = u128::from(clip_local_time) * u128::from(new_duration_us)
                    / u128::from(old_duration_us);
                keyframe.at_us = animation_offset_us
                    .checked_add(u64::try_from(scaled_time).map_err(|_| {
                        QiCutCoreError::InvalidOperation(
                            "clip animation time exceeds the supported range".to_owned(),
                        )
                    })?)
                    .ok_or_else(|| {
                        QiCutCoreError::InvalidOperation(
                            "clip animation time exceeds the supported range".to_owned(),
                        )
                    })?;
            }
            if let Some(previous_time) = previous_time
                && keyframe.at_us <= previous_time
            {
                return Err(QiCutCoreError::InvalidOperation(
                    "playback-rate change would collapse animation keyframes onto the same timestamp"
                        .to_owned(),
                ));
            }
            if keyframe.at_us > new_animation_end_us {
                return Err(QiCutCoreError::InvalidOperation(
                    "playback-rate change would move an animation keyframe beyond the clip end"
                        .to_owned(),
                ));
            }
            previous_time = Some(keyframe.at_us);
        }
        replacements.push(keyframes);
    }
    for (animation, keyframes) in animations.iter_mut().zip(replacements) {
        animation.keyframes = keyframes;
    }
    Ok(())
}

fn qicut_fresh_clip_id(
    project: &QiCutProject,
    reserved_ids: &mut HashSet<String>,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("qicut-split-right-{ordinal}");
        if !qicut_project_contains_id(project, &candidate) && !reserved_ids.contains(&candidate) {
            reserved_ids.insert(candidate.clone());
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not generate a unique clip ID for linked split".to_owned(),
            )
        })?;
    }
}

fn qicut_fresh_clip_link_group_id(
    reserved_ids: &mut HashSet<String>,
) -> Result<String, QiCutCoreError> {
    let mut ordinal = 1_u64;
    loop {
        let candidate = format!("qicut-split-link-{ordinal}");
        if !reserved_ids.contains(&candidate) {
            reserved_ids.insert(candidate.clone());
            return Ok(candidate);
        }
        ordinal = ordinal.checked_add(1).ok_or_else(|| {
            QiCutCoreError::InvalidOperation(
                "could not generate a unique link ID for linked split".to_owned(),
            )
        })?;
    }
}

fn qicut_clip_animation_prefix(animations: &mut [QiCutAnimationTrack], split_time_us: u64) {
    for animation in animations {
        let sampled = animation.sample(split_time_us);
        animation
            .keyframes
            .retain(|keyframe| keyframe.at_us <= split_time_us);
        if let Some(value) = sampled
            && animation
                .keyframes
                .last()
                .is_none_or(|keyframe| keyframe.at_us < split_time_us)
        {
            animation.keyframes.push(QiCutKeyframe {
                at_us: split_time_us,
                value,
                easing: QiCutEasing::Hold,
                bezier: None,
            });
        }
    }
}

#[allow(dead_code)]
fn _qicut_format_guard() -> &'static str {
    QICUT_PRODUCT_MARKER
}

//! Capture and remap editable Saved timelines and their static composition dependencies.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::{
    QiCutClip, QiCutClipSource, QiCutComposition, QiCutEffect, QiCutLayerContent, QiCutProject,
    QiCutSequence, QiCutTimelineMarkerAnchor, QiCutTimelineTransition,
};
use serde::{Deserialize, Serialize};

use super::{QiCutCoreError, QiCutTimelineClipboard, qicut_timeline_clipboard_with_captions};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QiCutSavedTimelinePayload {
    pub clipboard: QiCutTimelineClipboard,
    #[serde(default)]
    pub compositions: Vec<QiCutComposition>,
    #[serde(default)]
    pub sequences: Vec<qicut_project::QiCutSequence>,
    #[serde(default)]
    pub transitions: Vec<QiCutTimelineTransition>,
}

impl QiCutSavedTimelinePayload {
    pub fn from_value(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        if value.get("clipboard").is_some() {
            serde_json::from_value(value)
        } else {
            Ok(Self {
                clipboard: serde_json::from_value(value)?,
                compositions: Vec::new(),
                sequences: Vec::new(),
                transitions: Vec::new(),
            })
        }
    }
}

pub struct QiCutSavedTimelineDependencies {
    pub payload: QiCutSavedTimelinePayload,
    pub asset_ids: BTreeSet<String>,
    pub lut_ids: BTreeSet<String>,
    pub font_ids: BTreeSet<String>,
}

pub struct QiCutRemappedSavedTimeline {
    pub clipboard: QiCutTimelineClipboard,
    pub compositions: Vec<QiCutComposition>,
    pub sequences: Vec<QiCutSequence>,
    pub transitions: Vec<QiCutTimelineTransition>,
}

pub fn qicut_capture_saved_timeline(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
) -> Result<QiCutSavedTimelineDependencies, QiCutCoreError> {
    qicut_capture_saved_timeline_with_captions(project, sequence_id, clip_ids, &[])
}

pub fn qicut_capture_saved_timeline_with_captions(
    project: &QiCutProject,
    sequence_id: &str,
    clip_ids: &[String],
    caption_ids: &[String],
) -> Result<QiCutSavedTimelineDependencies, QiCutCoreError> {
    let clipboard =
        qicut_timeline_clipboard_with_captions(project, sequence_id, clip_ids, caption_ids)?;
    qicut_capture_saved_clipboard(project, clipboard)
}

/// Save a composition as a reusable page, represented by a single editable clip.
pub fn qicut_capture_saved_page(
    project: &QiCutProject,
    composition_id: &str,
) -> Result<QiCutSavedTimelineDependencies, QiCutCoreError> {
    let composition = project
        .compositions
        .iter()
        .find(|item| item.id == composition_id)
        .ok_or_else(|| QiCutCoreError::NotFound(composition_id.to_owned()))?;
    let clip = QiCutClip {
        id: format!("page_{composition_id}"),
        link_group_id: None,
        source: QiCutClipSource::Composition {
            composition_id: composition_id.to_owned(),
        },
        start_us: 0,
        source_in_us: 0,
        source_out_us: composition.duration_us,
        playback_rate: qicut_project::QiCutRational::ONE,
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
    let clipboard = QiCutTimelineClipboard {
        project_id: project.project_id.clone(),
        sequence_id: String::new(),
        captions: Vec::new(),
        items: vec![super::QiCutTimelineClipboardItem {
            clip_id: clip.id.clone(),
            track_id: String::new(),
            track_kind: Some(qicut_project::QiCutTrackKind::Video),
            track_name: None,
            track_ordinal: None,
            start_us: 0,
            snapshot: clip,
        }],
    };
    qicut_capture_saved_clipboard(project, clipboard)
}

fn qicut_capture_saved_clipboard(
    project: &QiCutProject,
    clipboard: QiCutTimelineClipboard,
) -> Result<QiCutSavedTimelineDependencies, QiCutCoreError> {
    let mut assets = BTreeSet::new();
    let mut luts = BTreeSet::new();
    let mut fonts = BTreeSet::new();
    let mut pending = Vec::new();
    for item in &clipboard.items {
        qicut_collect_source(&item.snapshot.source, &mut assets, &mut pending);
        qicut_collect_luts(&item.snapshot.visual.effects, &mut luts);
    }
    let mut seen = BTreeSet::new();
    let mut compositions = Vec::new();
    let mut sequences = Vec::new();
    let mut transitions = Vec::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if seen.len() > 256 {
            return Err(QiCutCoreError::InvalidOperation(
                "Saved bundle exceeds 256 compositions".to_owned(),
            ));
        }
        let composition = project
            .compositions
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| QiCutCoreError::NotFound(id.clone()))?;
        if let Some(sequence_id) = &composition.timeline_sequence_id {
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *sequence_id)
                .ok_or_else(|| QiCutCoreError::NotFound(sequence_id.clone()))?;
            if !sequences
                .iter()
                .any(|item: &qicut_project::QiCutSequence| item.id == *sequence_id)
            {
                if project.transitions.iter().any(|transition| {
                    transition.sequence_id == *sequence_id
                        && !qicut_project::qicut_timeline_transition_is_current(project, transition)
                }) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "Refresh or remove stale nested transitions before saving".to_owned(),
                    ));
                }
                for track in &sequence.tracks {
                    for clip in &track.clips {
                        qicut_collect_source(&clip.source, &mut assets, &mut pending);
                        qicut_collect_luts(&clip.visual.effects, &mut luts);
                    }
                }
                sequences.push(sequence.clone());
                for transition in project
                    .transitions
                    .iter()
                    .filter(|transition| transition.sequence_id == *sequence_id)
                {
                    for clip in qicut_transition_snapshots(transition) {
                        qicut_collect_source(&clip.source, &mut assets, &mut pending);
                        qicut_collect_luts(&clip.visual.effects, &mut luts);
                    }
                    transitions.push(transition.clone());
                }
            }
        }
        for layer in &composition.layers {
            if let QiCutLayerContent::Text { font_family, .. } = &layer.content {
                fonts.extend(
                    project
                        .fonts
                        .iter()
                        .filter(|font| font.family.eq_ignore_ascii_case(font_family))
                        .map(|font| font.id.clone()),
                );
            }
            match &layer.content {
                QiCutLayerContent::Asset { asset_id } => {
                    assets.insert(asset_id.clone());
                }
                QiCutLayerContent::Composition { composition_id } => {
                    pending.push(composition_id.clone())
                }
                _ => {}
            }
            qicut_collect_luts(&layer.visual.effects, &mut luts);
        }
        let mut copy = composition.clone();
        copy.source_document_path = None;
        compositions.push(copy);
    }
    if assets.len() > 32 || luts.len() > 32 || fonts.len() > 64 {
        return Err(QiCutCoreError::InvalidOperation(
            "Saved bundles support at most 32 media assets and 32 LUTs".to_owned(),
        ));
    }
    Ok(QiCutSavedTimelineDependencies {
        payload: QiCutSavedTimelinePayload {
            clipboard,
            compositions,
            sequences,
            transitions,
        },
        asset_ids: assets,
        lut_ids: luts,
        font_ids: fonts,
    })
}

fn qicut_transition_snapshots(transition: &QiCutTimelineTransition) -> Vec<&QiCutClip> {
    let mut clips = Vec::new();
    if let Some(split) = &transition.split {
        clips.extend([
            &split.original_clip,
            &split.expected_head_clip,
            &split.expected_rest_clip,
        ]);
        clips.extend(split.original_first_clip.iter());
        clips.extend(split.expected_first_clip.iter());
        for ripple in &split.ripple_clips {
            clips.extend([&ripple.original_clip, &ripple.expected_clip]);
        }
        for linked in &split.linked_splits {
            clips.extend([
                &linked.original_clip,
                &linked.expected_head_clip,
                &linked.expected_rest_clip,
            ]);
        }
        for linked in &split.linked_outgoing_moves {
            clips.extend([&linked.original_clip, &linked.expected_clip]);
        }
    }
    clips
}

fn qicut_collect_source(
    source: &QiCutClipSource,
    assets: &mut BTreeSet<String>,
    compositions: &mut Vec<String>,
) {
    match source {
        QiCutClipSource::Asset { asset_id } => {
            assets.insert(asset_id.clone());
        }
        QiCutClipSource::Composition { composition_id } => {
            compositions.push(composition_id.clone())
        }
    }
}

fn qicut_collect_luts(effects: &[QiCutEffect], luts: &mut BTreeSet<String>) {
    for effect in effects {
        if let QiCutEffect::Lut3d { lut_id }
        | QiCutEffect::ColorInputTransform { lut_id }
        | QiCutEffect::ColorOutputTransform { lut_id } = effect
        {
            luts.insert(lut_id.clone());
        }
    }
}

/// Remap all references and assign fresh composition/layer IDs for a destination project.
pub fn qicut_remap_saved_timeline(
    mut payload: QiCutSavedTimelinePayload,
    assets: &BTreeMap<String, String>,
    luts: &BTreeMap<String, String>,
    prefix: &str,
) -> Result<QiCutRemappedSavedTimeline, QiCutCoreError> {
    if (payload.clipboard.items.is_empty() && payload.clipboard.captions.is_empty())
        || payload.compositions.len() > 256
    {
        return Err(QiCutCoreError::InvalidOperation(
            "Invalid Saved timeline payload".to_owned(),
        ));
    }
    let mut compositions = BTreeMap::new();
    let mut sequences = BTreeMap::new();
    let mut layer_ids = BTreeMap::new();
    let mut track_ids = BTreeMap::new();
    let mut clip_ids = BTreeMap::new();
    for (index, sequence) in payload.sequences.iter().enumerate() {
        if sequences
            .insert(sequence.id.clone(), format!("{prefix}_seq_{index:x}"))
            .is_some()
        {
            return Err(QiCutCoreError::InvalidOperation(
                "Duplicate Saved sequence".to_owned(),
            ));
        }
    }
    for (index, composition) in payload.compositions.iter().enumerate() {
        if compositions
            .insert(composition.id.clone(), format!("{prefix}_comp_{index:x}"))
            .is_some()
        {
            return Err(QiCutCoreError::InvalidOperation(
                "Invalid Saved composition".to_owned(),
            ));
        }
    }
    let lookup = |map: &BTreeMap<String, String>, id: &str| {
        map.get(id).cloned().ok_or_else(|| {
            QiCutCoreError::InvalidOperation(format!("Missing Saved dependency: {id}"))
        })
    };
    let remap_effects = |effects: &mut [QiCutEffect]| -> Result<(), QiCutCoreError> {
        for effect in effects {
            if let QiCutEffect::Lut3d { lut_id }
            | QiCutEffect::ColorInputTransform { lut_id }
            | QiCutEffect::ColorOutputTransform { lut_id } = effect
            {
                *lut_id = lookup(luts, lut_id)?;
            }
        }
        Ok(())
    };
    let remap_source = |source: &mut QiCutClipSource| -> Result<(), QiCutCoreError> {
        match source {
            QiCutClipSource::Asset { asset_id } => *asset_id = lookup(assets, asset_id)?,
            QiCutClipSource::Composition { composition_id } => {
                *composition_id = lookup(&compositions, composition_id)?
            }
        }
        Ok(())
    };
    for item in &mut payload.clipboard.items {
        match &mut item.snapshot.source {
            QiCutClipSource::Asset { asset_id } => *asset_id = lookup(assets, asset_id)?,
            QiCutClipSource::Composition { composition_id } => {
                *composition_id = lookup(&compositions, composition_id)?
            }
        }
        remap_effects(&mut item.snapshot.visual.effects)?;
    }
    for (index, composition) in payload.compositions.iter_mut().enumerate() {
        composition.id = lookup(&compositions, &composition.id)?;
        composition.source_document_path = None;
        if let Some(sequence_id) = &mut composition.timeline_sequence_id {
            *sequence_id = lookup(&sequences, sequence_id)?;
        }
        // Original outer tracks are not part of the saved selection.
        composition.timeline_track_origins.clear();
        for (layer_index, layer) in composition.layers.iter_mut().enumerate() {
            let id = format!("{prefix}_layer_{index:x}_{layer_index:x}");
            layer_ids.insert(layer.id.clone(), id.clone());
            layer.id = id;
            match &mut layer.content {
                QiCutLayerContent::Asset { asset_id } => *asset_id = lookup(assets, asset_id)?,
                QiCutLayerContent::Composition { composition_id } => {
                    *composition_id = lookup(&compositions, composition_id)?
                }
                _ => {}
            }
            remap_effects(&mut layer.visual.effects)?;
        }
    }
    for (sequence_index, sequence) in payload.sequences.iter_mut().enumerate() {
        sequence.id = lookup(&sequences, &sequence.id)?;
        let mut clips = BTreeMap::new();
        for (track_index, track) in sequence.tracks.iter_mut().enumerate() {
            let id = format!("{prefix}_s{sequence_index:x}_t{track_index:x}");
            track_ids.insert(track.id.clone(), id.clone());
            track.id = id;
            for (clip_index, clip) in track.clips.iter_mut().enumerate() {
                let id = format!("{prefix}_s{sequence_index:x}_t{track_index:x}_c{clip_index:x}");
                if clips.insert(clip.id.clone(), id.clone()).is_some() {
                    return Err(QiCutCoreError::InvalidOperation(
                        "Duplicate Saved clip".to_owned(),
                    ));
                }
                clip_ids.insert(clip.id.clone(), id.clone());
                clip.id = id;
                remap_source(&mut clip.source)?;
                remap_effects(&mut clip.visual.effects)?;
                if let Some(link) = &mut clip.link_group_id {
                    *link = format!("{prefix}_link_{}", qicut_saved_id_hash(link));
                }
            }
            for (cue_index, cue) in track.captions.iter_mut().enumerate() {
                cue.id = format!("{prefix}_s{sequence_index:x}_t{track_index:x}_cue{cue_index:x}");
            }
        }
        for (index, marker) in sequence.markers.iter_mut().enumerate() {
            marker.id = format!("{prefix}_s{sequence_index:x}_marker_{index:x}");
            if let QiCutTimelineMarkerAnchor::Clip { clip_id, .. } = &mut marker.anchor {
                *clip_id = lookup(&clips, clip_id)?;
            }
        }
    }
    for (index, transition) in payload.transitions.iter_mut().enumerate() {
        transition.id = format!("{prefix}_transition_{index:x}");
        transition.sequence_id = lookup(&sequences, &transition.sequence_id)?;
        transition.first_clip_id = lookup(&clip_ids, &transition.first_clip_id)?;
        if let Some(id) = &mut transition.second_clip_id {
            *id = lookup(&clip_ids, id)?;
        }
        for target in &mut transition.fade_targets {
            target.clip_id = lookup(&clip_ids, &target.clip_id)?;
        }
        if let Some(id) = &mut transition.white_overlay_track_id {
            *id = lookup(&track_ids, id)?;
        }
        if let Some(id) = &mut transition.white_overlay_clip_id {
            *id = lookup(&clip_ids, id)?;
        }
        if let Some(id) = &mut transition.white_overlay_composition_id {
            *id = lookup(&compositions, id)?;
        }
        if let Some(id) = &mut transition.white_overlay_layer_id {
            *id = lookup(&layer_ids, id)?;
        }
        let remap_snapshot = |clip: &mut QiCutClip| -> Result<(), QiCutCoreError> {
            clip.id = lookup(&clip_ids, &clip.id)?;
            remap_source(&mut clip.source)?;
            remap_effects(&mut clip.visual.effects)?;
            if let Some(link) = &mut clip.link_group_id {
                *link = format!("{prefix}_link_{}", qicut_saved_id_hash(link));
            }
            Ok(())
        };
        if let Some(split) = &mut transition.split {
            split.source_track_id = lookup(&track_ids, &split.source_track_id)?;
            split.anchor_track_id = lookup(&track_ids, &split.anchor_track_id)?;
            split.head_track_id = lookup(&track_ids, &split.head_track_id)?;
            remap_snapshot(&mut split.original_clip)?;
            remap_snapshot(&mut split.expected_head_clip)?;
            remap_snapshot(&mut split.expected_rest_clip)?;
            if let Some(clip) = &mut split.original_first_clip {
                remap_snapshot(clip)?;
            }
            if let Some(clip) = &mut split.expected_first_clip {
                remap_snapshot(clip)?;
            }
            for ripple in &mut split.ripple_clips {
                ripple.track_id = lookup(&track_ids, &ripple.track_id)?;
                remap_snapshot(&mut ripple.original_clip)?;
                remap_snapshot(&mut ripple.expected_clip)?;
            }
            for linked in &mut split.linked_splits {
                linked.source_track_id = lookup(&track_ids, &linked.source_track_id)?;
                linked.anchor_track_id = lookup(&track_ids, &linked.anchor_track_id)?;
                linked.head_track_id = lookup(&track_ids, &linked.head_track_id)?;
                remap_snapshot(&mut linked.original_clip)?;
                remap_snapshot(&mut linked.expected_head_clip)?;
                remap_snapshot(&mut linked.expected_rest_clip)?;
            }
            for linked in &mut split.linked_outgoing_moves {
                linked.track_id = lookup(&track_ids, &linked.track_id)?;
                remap_snapshot(&mut linked.original_clip)?;
                remap_snapshot(&mut linked.expected_clip)?;
            }
        }
    }
    payload.clipboard.project_id.clear();
    Ok(QiCutRemappedSavedTimeline {
        clipboard: payload.clipboard,
        compositions: payload.compositions,
        sequences: payload.sequences,
        transitions: payload.transitions,
    })
}

fn qicut_saved_id_hash(id: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(id.as_bytes());
    digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

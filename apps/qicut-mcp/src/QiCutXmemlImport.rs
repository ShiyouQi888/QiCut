//! Bounded, path-agnostic import of xmeml v4 timelines into registered QiCut media.

use std::collections::{BTreeMap, BTreeSet};

use qicut_core::QiCutTrackClipBatch;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAsset, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutClipVisual,
    QiCutEasing, QiCutKeyframe, QiCutProject, QiCutRational, QiCutTrack, QiCutTrackKind,
    QiCutValue,
};
use roxmltree::{Node, ParsingOptions};

const QICUT_XMEML_IMPORT_MAX_BYTES: usize = 4 << 20;
const QICUT_XMEML_IMPORT_MAX_ITEMS: usize = 999;
const QICUT_XMEML_IMPORT_MAX_NODES: u32 = 40_000;
const QICUT_XMEML_IMPORT_MAX_DEPTH: usize = 128;
const QICUT_XMEML_IMPORT_MAX_TRACKS: usize = 256;
const QICUT_XMEML_MICROSECONDS_PER_SECOND: u128 = 1_000_000;

#[derive(Debug)]
pub(super) struct QiCutXmemlImport {
    pub batches: Vec<QiCutTrackClipBatch>,
    pub source_track_keys: Vec<String>,
    pub imported_clip_count: usize,
    pub frame_rate: QiCutRational,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct QiCutXmemlFileInfo {
    frame_rate: Option<QiCutRational>,
    duration_frames: Option<u64>,
    dimensions: Option<(u32, u32)>,
    declares_audio: bool,
}

struct QiCutXmemlPendingClip {
    external_id: String,
    destination_track_id: String,
    clip: QiCutClip,
    links: Vec<String>,
}

struct QiCutXmemlImportContext<'a> {
    project: &'a QiCutProject,
    sequence: &'a qicut_project::QiCutSequence,
    clip_id_prefix: &'a str,
    sequence_rate: QiCutRational,
    asset_map: &'a BTreeMap<String, String>,
    file_info: &'a BTreeMap<String, QiCutXmemlFileInfo>,
}

struct QiCutXmemlTrackContext<'a> {
    media_name: &'a str,
    track_key: &'a str,
    destination_track_id: &'a str,
    source_track_enabled: bool,
}

/// Import one xmeml v4 sequence. File URLs are parsed only as inert XML text; all media
/// references must map to assets already registered in the selected QiCut project.
pub(super) fn qicut_import_xmeml(
    project: &QiCutProject,
    sequence_id: &str,
    clip_id_prefix: &str,
    xml: &str,
    asset_map: &BTreeMap<String, String>,
    track_map: &BTreeMap<String, String>,
) -> Result<QiCutXmemlImport, String> {
    if xml.is_empty() || xml.len() > QICUT_XMEML_IMPORT_MAX_BYTES {
        return Err(format!(
            "xmeml must contain 1-{QICUT_XMEML_IMPORT_MAX_BYTES} bytes"
        ));
    }
    if !qicut_xmeml_id_prefix_is_valid(clip_id_prefix) {
        return Err("clip_id_prefix must start with an ASCII letter or digit and contain only ASCII letters, digits, '.', '_' or '-' (maximum 120 characters)".to_owned());
    }
    if asset_map.len() > 2_000 || track_map.len() > QICUT_XMEML_IMPORT_MAX_TRACKS {
        return Err("xmeml asset_map or track_map exceeds its entry limit".to_owned());
    }
    qicut_xmeml_validate_mappings(asset_map, track_map)?;

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let prepared_xml = qicut_xmeml_remove_simple_doctype(xml)?;
    let options = ParsingOptions {
        nodes_limit: QICUT_XMEML_IMPORT_MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(&prepared_xml, options)
        .map_err(|error| format!("xmeml XML is invalid: {error}"))?;
    qicut_xmeml_validate_tree_limits(document.root())?;
    let root = document.root_element();
    if root.tag_name().name() != "xmeml" || root.attribute("version") != Some("4") {
        return Err("xmeml root must be <xmeml version=\"4\">".to_owned());
    }
    let sequences = root
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "sequence")
        .collect::<Vec<_>>();
    if sequences.len() != 1 {
        return Err("xmeml import requires exactly one sequence".to_owned());
    }
    let xml_sequence = sequences[0];
    let sequence_rate = qicut_xmeml_read_rate(xml_sequence)?
        .ok_or_else(|| "xmeml sequence has no frame rate".to_owned())?;
    if !qicut_xmeml_rational_equal(sequence_rate, sequence.frame_rate) {
        return Err(format!(
            "xmeml frame rate {}/{} does not match QiCut sequence frame rate {}/{}",
            sequence_rate.numerator,
            sequence_rate.denominator,
            sequence.frame_rate.numerator,
            sequence.frame_rate.denominator
        ));
    }

    let mut diagnostics = BTreeSet::new();
    qicut_xmeml_validate_sequence_dimensions(xml_sequence, sequence, &mut diagnostics)?;
    let file_info = qicut_xmeml_collect_files(root)?;
    for (file_id, asset_id) in asset_map {
        if !file_info.contains_key(file_id) {
            return Err(format!(
                "asset_map references unknown xmeml file '{file_id}'"
            ));
        }
        if !project.assets.iter().any(|asset| asset.id == *asset_id) {
            return Err(format!(
                "asset_map references unknown QiCut asset '{asset_id}'"
            ));
        }
    }
    let media = qicut_xmeml_child(xml_sequence, "media")
        .ok_or_else(|| "xmeml sequence has no <media> element".to_owned())?;
    let context = QiCutXmemlImportContext {
        project,
        sequence,
        clip_id_prefix,
        sequence_rate,
        asset_map,
        file_info: &file_info,
    };

    let mut next_clip_number = 1_usize;
    let mut source_item_count = 0_usize;
    let mut pending_clips = Vec::new();
    let mut source_track_keys = Vec::new();
    let mut used_track_keys = BTreeSet::new();
    let mut seen_external_clip_ids = BTreeSet::new();
    for (media_name, prefix) in [("video", "video_track_"), ("audio", "audio_track_")] {
        let Some(media_node) = qicut_xmeml_child(media, media_name) else {
            continue;
        };
        let tracks = media_node
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "track")
            .collect::<Vec<_>>();
        if tracks.len() > QICUT_XMEML_IMPORT_MAX_TRACKS {
            return Err(format!(
                "xmeml {media_name} tracks exceed the {QICUT_XMEML_IMPORT_MAX_TRACKS}-track limit"
            ));
        }
        for (track_index, track_node) in tracks.iter().enumerate() {
            let track_key = format!("{prefix}{}", track_index + 1);
            let clip_items = track_node
                .children()
                .filter(|node| node.is_element() && node.tag_name().name() == "clipitem")
                .collect::<Vec<_>>();
            if track_node.children().any(|node| {
                node.is_element()
                    && matches!(node.tag_name().name(), "transition" | "entry" | "blank")
            }) {
                diagnostics.insert(format!(
                    "xmeml {track_key} contains transitions or non-clip timeline items; only clipitems were imported."
                ));
            }
            if clip_items.is_empty() {
                continue;
            }
            let destination_track_id = track_map.get(&track_key).ok_or_else(|| {
                format!("xmeml track '{track_key}' needs a destination in track_map")
            })?;
            let destination_track = sequence
                .tracks
                .iter()
                .find(|track| track.id == *destination_track_id)
                .ok_or_else(|| {
                    format!(
                        "xmeml track '{track_key}' maps to unknown QiCut track '{destination_track_id}'"
                    )
                })?;
            qicut_xmeml_validate_destination_track(destination_track, media_name)?;
            used_track_keys.insert(track_key.clone());
            source_track_keys.push(track_key.clone());
            let source_enabled = qicut_xmeml_read_bool(*track_node, "enabled", true)?;
            if qicut_xmeml_read_bool(*track_node, "locked", false)? {
                diagnostics.insert(format!(
                    "Source xmeml track '{track_key}' is locked; the QiCut destination remains editable."
                ));
            }
            for clip_item in clip_items {
                source_item_count += 1;
                if source_item_count > QICUT_XMEML_IMPORT_MAX_ITEMS {
                    return Err(format!(
                        "xmeml import exceeds the {QICUT_XMEML_IMPORT_MAX_ITEMS}-timeline-item limit"
                    ));
                }
                let external_id = qicut_xmeml_required_attribute(clip_item, "id")?;
                if external_id.is_empty()
                    || external_id.len() > 128
                    || external_id.chars().any(char::is_control)
                    || !seen_external_clip_ids.insert(external_id.to_owned())
                {
                    return Err("xmeml clipitem IDs must be unique printable strings of at most 128 characters".to_owned());
                }
                let imported = qicut_xmeml_import_clip(
                    &context,
                    clip_item,
                    QiCutXmemlTrackContext {
                        media_name,
                        track_key: &track_key,
                        destination_track_id,
                        source_track_enabled: source_enabled,
                    },
                    &mut next_clip_number,
                    &mut diagnostics,
                )?;
                if let Some(imported) = imported {
                    pending_clips.push(imported);
                }
            }
        }
    }
    if pending_clips.is_empty() {
        return Err("xmeml sequence contains no supported clipitems".to_owned());
    }

    let unused_track_keys = track_map
        .keys()
        .filter(|key| !used_track_keys.contains(*key))
        .cloned()
        .collect::<Vec<_>>();
    for key in unused_track_keys {
        diagnostics.insert(format!("track_map contains unused xmeml track '{key}'."));
    }
    qicut_xmeml_apply_links(&mut pending_clips, clip_id_prefix, &mut diagnostics);
    let imported_clip_count = pending_clips.len();
    let mut clips_by_track = BTreeMap::<String, Vec<QiCutClip>>::new();
    for pending in pending_clips {
        clips_by_track
            .entry(pending.destination_track_id)
            .or_default()
            .push(pending.clip);
    }
    let batches = clips_by_track
        .into_iter()
        .map(|(track_id, clips)| QiCutTrackClipBatch { track_id, clips })
        .collect();
    Ok(QiCutXmemlImport {
        batches,
        source_track_keys,
        imported_clip_count,
        frame_rate: sequence_rate,
        diagnostics: diagnostics.into_iter().collect(),
    })
}

fn qicut_xmeml_import_clip(
    context: &QiCutXmemlImportContext<'_>,
    clip_item: Node<'_, '_>,
    track: QiCutXmemlTrackContext<'_>,
    next_clip_number: &mut usize,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Option<QiCutXmemlPendingClip>, String> {
    let QiCutXmemlTrackContext {
        media_name,
        track_key,
        destination_track_id,
        source_track_enabled,
    } = track;
    let file_node = qicut_xmeml_child(clip_item, "file")
        .ok_or_else(|| format!("xmeml clip on '{track_key}' has no file reference"))?;
    let file_id = qicut_xmeml_required_attribute(file_node, "id")?;
    let asset_id = context
        .asset_map
        .get(file_id)
        .ok_or_else(|| format!("xmeml file '{file_id}' needs an explicit asset_map entry"))?;
    let asset = context
        .project
        .assets
        .iter()
        .find(|asset| asset.id == *asset_id)
        .ok_or_else(|| format!("xmeml file '{file_id}' maps to unregistered asset '{asset_id}'"))?;
    let file = context.file_info.get(file_id).cloned().unwrap_or_default();
    let source_rate = qicut_xmeml_read_rate(clip_item)?
        .or(file.frame_rate)
        .unwrap_or(context.sequence_rate);
    if !qicut_xmeml_is_supported_rate(source_rate) {
        return Err(format!(
            "xmeml file '{file_id}' uses an unsupported media frame rate {}/{}",
            source_rate.numerator, source_rate.denominator
        ));
    }
    qicut_xmeml_validate_asset_track(asset, media_name, &file)?;

    let start_frame = qicut_xmeml_frame(clip_item, "start")?;
    let end_frame = qicut_xmeml_frame(clip_item, "end")?;
    let source_in_frame = qicut_xmeml_frame(clip_item, "in")?;
    let source_out_frame = qicut_xmeml_frame(clip_item, "out")?;
    if end_frame <= start_frame || source_out_frame <= source_in_frame {
        return Err(format!(
            "xmeml clip on '{track_key}' has an empty or reversed time range"
        ));
    }
    let timeline_frames = end_frame - start_frame;
    let source_frames = source_out_frame - source_in_frame;
    let playback_rate = qicut_xmeml_playback_rate(
        source_frames,
        source_rate,
        timeline_frames,
        context.sequence_rate,
        diagnostics,
    )?;
    if !playback_rate.is_valid_playback_rate() {
        return Err(format!(
            "xmeml clip on '{track_key}' has a playback rate outside 0.1×–100×"
        ));
    }
    let timeline_start_us = qicut_xmeml_frames_to_us(start_frame, context.sequence_rate)?;
    let timeline_end_us = qicut_xmeml_frames_to_us(end_frame, context.sequence_rate)?;
    let timeline_duration_us = timeline_end_us
        .checked_sub(timeline_start_us)
        .filter(|duration| *duration > 0)
        .ok_or_else(|| format!("xmeml clip on '{track_key}' has an invalid record duration"))?;
    let source_in_us = qicut_xmeml_frames_to_us(source_in_frame, source_rate)?;
    let source_out_us = qicut_xmeml_frames_to_us(source_out_frame, source_rate)?;
    if asset
        .duration_us
        .is_some_and(|duration| source_out_us > duration)
    {
        return Err(format!(
            "xmeml file '{file_id}' requests media beyond registered asset '{asset_id}'"
        ));
    }
    if let Some(file_duration_frames) = file.duration_frames {
        let file_duration_us = qicut_xmeml_frames_to_us(file_duration_frames, source_rate)?;
        if source_out_us > file_duration_us {
            return Err(format!(
                "xmeml clip on '{track_key}' exceeds its declared file duration"
            ));
        }
    }
    if let Some(source_speed) = qicut_xmeml_read_speed(clip_item)?
        && (source_speed
            - f64::from(playback_rate.numerator) / f64::from(playback_rate.denominator))
        .abs()
            > 0.02
    {
        diagnostics.insert(format!(
            "xmeml clip on '{track_key}' has frame-quantized timing that differs from its Time Remap speed; source/record frame counts determine QiCut playback rate."
        ));
    }
    if qicut_xmeml_is_reverse_or_variable(clip_item)? {
        diagnostics.insert(format!(
            "xmeml clip on '{track_key}' uses reverse or variable-speed playback and was omitted."
        ));
        return Ok(None);
    }

    let enabled = source_track_enabled && qicut_xmeml_read_bool(clip_item, "enabled", true)?;
    let id = format!("{}-{next_clip_number:04}", context.clip_id_prefix);
    *next_clip_number += 1;
    let mut visual = QiCutClipVisual::default();
    let mut animations = Vec::new();
    let mut audio_gain = 1.0;
    let mut audio_pan = 0.0;
    let mut audio_fade_in_us = 0;
    let mut audio_fade_out_us = 0;
    if media_name == "video" {
        qicut_xmeml_read_motion(
            clip_item,
            asset,
            &file,
            context.sequence,
            source_rate,
            source_in_us,
            source_out_us,
            playback_rate,
            timeline_duration_us,
            &mut visual,
            &mut animations,
            diagnostics,
        )?;
        qicut_xmeml_read_opacity(
            clip_item,
            source_rate,
            source_in_us,
            source_out_us,
            playback_rate,
            timeline_duration_us,
            &mut visual,
            &mut animations,
            track_key,
            diagnostics,
        )?;
    } else {
        (audio_gain, audio_fade_in_us, audio_fade_out_us) = qicut_xmeml_read_audio_levels(
            clip_item,
            source_rate,
            source_in_us,
            source_out_us,
            playback_rate,
            timeline_duration_us,
            track_key,
            diagnostics,
        )?;
        audio_pan = qicut_xmeml_read_audio_pan(
            clip_item,
            source_rate,
            source_in_us,
            source_out_us,
            playback_rate,
            timeline_duration_us,
            &mut animations,
            track_key,
            diagnostics,
        )?;
    }
    qicut_xmeml_note_unsupported_effects(clip_item, media_name, track_key, diagnostics);
    let links = clip_item
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "link")
        .filter_map(|node| qicut_xmeml_text_child(node, "linkclipref"))
        .collect();
    Ok(Some(QiCutXmemlPendingClip {
        external_id: qicut_xmeml_required_attribute(clip_item, "id")?.to_owned(),
        destination_track_id: destination_track_id.to_owned(),
        clip: QiCutClip {
            id,
            link_group_id: None,
            source: QiCutClipSource::Asset {
                asset_id: asset_id.clone(),
            },
            start_us: timeline_start_us,
            source_in_us,
            source_out_us,
            playback_rate,
            enabled,
            audio_gain,
            audio_pan,
            audio_fade_in_us,
            audio_fade_out_us,
            audio_fade_origin_duration_us: 0,
            audio_fade_offset_us: 0,
            visual_fade_in_us: 0,
            visual_fade_out_us: 0,
            visual_fade_origin_duration_us: 0,
            visual_fade_offset_us: 0,
            visual,
            animations,
            motion_presets: Vec::new(),
            animation_offset_us: 0,
        },
        links,
    }))
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_read_audio_pan(
    clip_item: Node<'_, '_>,
    source_rate: QiCutRational,
    source_in_us: u64,
    source_out_us: u64,
    playback_rate: QiCutRational,
    duration_us: u64,
    animations: &mut Vec<qicut_project::QiCutAnimationTrack>,
    track_key: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<f64, String> {
    let effects = qicut_xmeml_effects(clip_item);
    let pan_effects = effects
        .into_iter()
        .filter(|effect| qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("audiopan"))
        .collect::<Vec<_>>();
    if pan_effects.len() > 1 {
        diagnostics.insert(format!(
            "xmeml audio clip on '{track_key}' has multiple Audio Pan effects; only the first was imported."
        ));
    }
    let Some(effect) = pan_effects.first().copied() else {
        return Ok(0.0);
    };
    let parameters = qicut_xmeml_parameters(effect);
    let Some(parameter) = qicut_xmeml_parameter(&parameters, "pan") else {
        diagnostics.insert(format!(
            "xmeml Audio Pan effect on '{track_key}' has no pan parameter; center pan was used."
        ));
        return Ok(0.0);
    };
    let pan = qicut_xmeml_parameter_value(parameter, "value")
        .map(|value| qicut_xmeml_number(&value, "Audio Pan value"))
        .transpose()?
        .unwrap_or(0.0);
    if !(-1.0..=1.0).contains(&pan) {
        return Err("xmeml audio pan must be between -1 and 1".to_owned());
    }
    let mut keyframes = BTreeMap::new();
    for keyframe in parameter
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "keyframe")
    {
        let at_frame = qicut_xmeml_required_u64(keyframe, "when")?;
        let value = qicut_xmeml_required_number(keyframe, "value", "Audio Pan keyframe")?;
        if !(-1.0..=1.0).contains(&value) {
            return Err("xmeml Audio Pan keyframe must be between -1 and 1".to_owned());
        }
        let source_time = qicut_xmeml_frames_to_us(at_frame, source_rate)?;
        if source_time < source_in_us || source_time > source_out_us {
            diagnostics.insert(format!(
                "An xmeml Audio Pan keyframe on '{track_key}' lies outside its source range and was omitted."
            ));
            continue;
        }
        let local_time = qicut_xmeml_divide_by_rate(source_time - source_in_us, playback_rate)?;
        if local_time <= duration_us {
            keyframes.insert(local_time, value);
        }
        if qicut_xmeml_child(keyframe, "interpolation").is_some()
            || qicut_xmeml_child(keyframe, "bezierinhandle").is_some()
            || qicut_xmeml_child(keyframe, "bezierouthandle").is_some()
        {
            diagnostics
                .insert("xmeml audio pan keyframe interpolation was mapped to linear.".to_owned());
        }
        if keyframes.len() > 2_048 {
            return Err(
                "xmeml Audio Pan automation exceeds QiCut's 2048-keyframe limit".to_owned(),
            );
        }
    }
    if !keyframes.is_empty() {
        animations.push(qicut_project::QiCutAnimationTrack {
            property: QiCutAnimatedProperty::AudioPan,
            keyframes: keyframes
                .into_iter()
                .map(|(at_us, value)| QiCutKeyframe {
                    at_us,
                    value: QiCutValue::Scalar { value },
                    easing: QiCutEasing::Linear,
                    bezier: None,
                })
                .collect(),
        });
    }
    Ok(pan)
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_read_motion(
    clip_item: Node<'_, '_>,
    asset: &QiCutAsset,
    file: &QiCutXmemlFileInfo,
    sequence: &qicut_project::QiCutSequence,
    source_rate: QiCutRational,
    source_in_us: u64,
    source_out_us: u64,
    playback_rate: QiCutRational,
    duration_us: u64,
    visual: &mut QiCutClipVisual,
    animations: &mut Vec<qicut_project::QiCutAnimationTrack>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let Some(effect) = qicut_xmeml_effects(clip_item)
        .into_iter()
        .find(|effect| qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("basic"))
    else {
        return Ok(());
    };
    let parameters = qicut_xmeml_parameters(effect);
    let scale = qicut_xmeml_parameter_value_by_id(&parameters, "scale")
        .map(|value| qicut_xmeml_number(&value, "Basic Motion scale"))
        .transpose()?
        .map(|scale| scale / 100.0)
        .unwrap_or(1.0);
    if !(0.01..=10.0).contains(&scale) {
        return Err("xmeml Basic Motion scale must be between 1% and 1000%".to_owned());
    }
    let center = qicut_xmeml_parameter(&parameters, "center").and_then(|parameter| {
        qicut_xmeml_parameter_value(parameter, "horiz")
            .zip(qicut_xmeml_parameter_value(parameter, "vert"))
    });
    let center = match center {
        Some((x, y)) => (
            qicut_xmeml_number(&x, "Basic Motion center horizontal")?,
            qicut_xmeml_number(&y, "Basic Motion center vertical")?,
        ),
        None => (
            f64::from(sequence.width) / 2.0,
            f64::from(sequence.height) / 2.0,
        ),
    };
    let rotation = qicut_xmeml_parameter_value_by_id(&parameters, "rotation")
        .map(|value| qicut_xmeml_number(&value, "Basic Motion rotation"))
        .transpose()?
        .unwrap_or(0.0);
    let dimensions = file.dimensions.or_else(|| {
        asset
            .media_dimensions
            .map(|dimensions| (dimensions.width, dimensions.height))
    });
    let Some((source_width, source_height)) = dimensions else {
        diagnostics.insert(
            "xmeml Basic Motion was omitted because registered media dimensions are unavailable."
                .to_owned(),
        );
        return Ok(());
    };
    let width = f64::from(source_width) * scale;
    let height = f64::from(source_height) * scale;
    if !width.is_finite()
        || !height.is_finite()
        || !(1.0..=16_384.0).contains(&width)
        || !(1.0..=16_384.0).contains(&height)
    {
        return Err(
            "xmeml Basic Motion dimensions are outside QiCut's 1..=16384 pixel range".to_owned(),
        );
    }
    let width_px = width.round() as u32;
    let height_px = height.round() as u32;
    if (width - f64::from(width_px)).abs() > 1e-6 || (height - f64::from(height_px)).abs() > 1e-6 {
        diagnostics.insert(
            "xmeml Basic Motion dimensions were rounded to QiCut's integer pixel box.".to_owned(),
        );
    }
    visual.width_px = Some(width_px);
    visual.height_px = Some(height_px);
    visual.fit = qicut_project::QiCutObjectFit::Fill;
    visual.x_px = center.0 - f64::from(width_px) / 2.0;
    visual.y_px = center.1 - f64::from(height_px) / 2.0;
    visual.rotation_deg = rotation;
    if parameters.iter().any(|parameter| {
        !matches!(
            qicut_xmeml_text_child(*parameter, "parameterid").as_deref(),
            Some("scale" | "center" | "rotation")
        )
    }) {
        diagnostics.insert(
            "xmeml Basic Motion contains parameters outside QiCut's position/scale/rotation subset."
                .to_owned(),
        );
    }
    for (id, property) in [
        ("scale", QiCutAnimatedProperty::Scale),
        ("center", QiCutAnimatedProperty::Position),
        ("rotation", QiCutAnimatedProperty::RotationDeg),
    ] {
        let Some(parameter) = qicut_xmeml_parameter(&parameters, id) else {
            continue;
        };
        let mut keys = BTreeMap::new();
        for key in parameter
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "keyframe")
        {
            let frame = qicut_xmeml_required_u64(key, "when")?;
            let source_time = qicut_xmeml_frames_to_us(frame, source_rate)?;
            if source_time < source_in_us || source_time > source_out_us {
                continue;
            }
            let at_us = qicut_xmeml_divide_by_rate(source_time - source_in_us, playback_rate)?;
            if at_us > duration_us {
                continue;
            }
            let value = match id {
                "scale" => {
                    let value =
                        qicut_xmeml_required_number(key, "value", "scale keyframe")? / 100.0;
                    if !(0.01..=10.0).contains(&value) {
                        return Err("xmeml scale keyframe must be between 1% and 1000%".to_owned());
                    }
                    QiCutValue::Vector2 {
                        x: value / scale,
                        y: value / scale,
                    }
                }
                "center" => {
                    let x = qicut_xmeml_parameter_value(key, "horiz")
                        .ok_or_else(|| "xmeml center keyframe requires horiz".to_owned())?;
                    let y = qicut_xmeml_parameter_value(key, "vert")
                        .ok_or_else(|| "xmeml center keyframe requires vert".to_owned())?;
                    QiCutValue::Vector2 {
                        x: qicut_xmeml_number(&x, "center horizontal")? - f64::from(width_px) / 2.0,
                        y: qicut_xmeml_number(&y, "center vertical")? - f64::from(height_px) / 2.0,
                    }
                }
                _ => QiCutValue::Scalar {
                    value: qicut_xmeml_required_number(key, "value", "rotation keyframe")?,
                },
            };
            keys.insert(at_us, value);
            if keys.len() > 2048 {
                return Err("xmeml motion exceeds 2048 keyframes per property".to_owned());
            }
            if qicut_xmeml_child(key, "interpolation").is_some()
                || qicut_xmeml_child(key, "bezierinhandle").is_some()
                || qicut_xmeml_child(key, "bezierouthandle").is_some()
            {
                diagnostics
                    .insert("xmeml motion keyframe interpolation is mapped to linear.".to_owned());
            }
        }
        if !keys.is_empty() {
            animations.push(qicut_project::QiCutAnimationTrack {
                property,
                keyframes: keys
                    .into_iter()
                    .map(|(at_us, value)| QiCutKeyframe {
                        at_us,
                        value,
                        easing: QiCutEasing::Linear,
                        bezier: None,
                    })
                    .collect(),
            });
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_read_opacity(
    clip_item: Node<'_, '_>,
    source_rate: QiCutRational,
    source_in_us: u64,
    source_out_us: u64,
    playback_rate: QiCutRational,
    duration_us: u64,
    visual: &mut QiCutClipVisual,
    animations: &mut Vec<qicut_project::QiCutAnimationTrack>,
    track_key: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let effects = qicut_xmeml_effects(clip_item);
    let opacity_effects = effects
        .into_iter()
        .filter(|effect| qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("opacity"))
        .collect::<Vec<_>>();
    if opacity_effects.len() > 1 {
        diagnostics.insert(format!(
            "xmeml video clip on '{track_key}' has multiple opacity effects; only the first was imported."
        ));
    }
    let Some(effect) = opacity_effects.first().copied() else {
        return Ok(());
    };
    let parameters = qicut_xmeml_parameters(effect);
    let Some(parameter) = qicut_xmeml_parameter(&parameters, "opacity") else {
        diagnostics.insert(format!(
            "xmeml opacity effect on '{track_key}' has no opacity parameter and was omitted."
        ));
        return Ok(());
    };
    if let Some(value) = qicut_xmeml_parameter_value(parameter, "value") {
        let opacity = qicut_xmeml_number(&value, "opacity")?;
        if !(0.0..=100.0).contains(&opacity) {
            return Err("xmeml opacity must be between 0 and 100".to_owned());
        }
        visual.opacity = opacity / 100.0;
    }
    let mut keyframes = BTreeMap::new();
    for keyframe in parameter
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "keyframe")
    {
        let at_frame = qicut_xmeml_required_u64(keyframe, "when")?;
        let value = qicut_xmeml_required_number(keyframe, "value", "opacity keyframe")?;
        if !(0.0..=100.0).contains(&value) {
            return Err("xmeml opacity keyframe value must be between 0 and 100".to_owned());
        }
        let source_time = qicut_xmeml_frames_to_us(at_frame, source_rate)?;
        if source_time < source_in_us || source_time > source_out_us {
            diagnostics.insert(format!(
                "An xmeml opacity keyframe on '{track_key}' lies outside its source range and was omitted."
            ));
            continue;
        }
        let local_time = qicut_xmeml_divide_by_rate(source_time - source_in_us, playback_rate)?;
        if local_time > duration_us {
            diagnostics.insert(format!(
                "An xmeml opacity keyframe on '{track_key}' lies beyond its record duration and was omitted."
            ));
            continue;
        }
        keyframes.insert(local_time, value / 100.0);
        if keyframes.len() > 2_048 {
            return Err("xmeml opacity automation exceeds QiCut's 2048-keyframe limit".to_owned());
        }
    }
    if !keyframes.is_empty() {
        animations.push(qicut_project::QiCutAnimationTrack {
            property: QiCutAnimatedProperty::Opacity,
            keyframes: keyframes
                .into_iter()
                .map(|(at_us, value)| QiCutKeyframe {
                    at_us,
                    value: QiCutValue::Scalar { value },
                    easing: QiCutEasing::Linear,
                    bezier: None,
                })
                .collect(),
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_read_audio_levels(
    clip_item: Node<'_, '_>,
    source_rate: QiCutRational,
    source_in_us: u64,
    source_out_us: u64,
    playback_rate: QiCutRational,
    duration_us: u64,
    track_key: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(f64, u64, u64), String> {
    let effects = qicut_xmeml_effects(clip_item);
    let level_effects = effects
        .into_iter()
        .filter(|effect| {
            qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("audiolevels")
        })
        .collect::<Vec<_>>();
    if level_effects.len() > 1 {
        diagnostics.insert(format!(
            "xmeml audio clip on '{track_key}' has multiple Audio Levels effects; only the first was imported."
        ));
    }
    let Some(effect) = level_effects.first().copied() else {
        return Ok((1.0, 0, 0));
    };
    let parameters = qicut_xmeml_parameters(effect);
    let Some(parameter) = qicut_xmeml_parameter(&parameters, "level") else {
        diagnostics.insert(format!(
            "xmeml Audio Levels effect on '{track_key}' has no level parameter; unity gain was used."
        ));
        return Ok((1.0, 0, 0));
    };
    let gain = qicut_xmeml_parameter_value(parameter, "value")
        .map(|value| qicut_xmeml_number(&value, "Audio Levels gain"))
        .transpose()?
        .unwrap_or(1.0);
    if !(0.0..=4.0).contains(&gain) {
        return Err("xmeml audio gain must be between 0 and 4".to_owned());
    }
    let mut keyframes = BTreeMap::new();
    for keyframe in parameter
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "keyframe")
    {
        let at_frame = qicut_xmeml_required_u64(keyframe, "when")?;
        let value = qicut_xmeml_required_number(keyframe, "value", "audio level keyframe")?;
        if !(0.0..=4.0).contains(&value) {
            return Err("xmeml audio level keyframe value must be between 0 and 4".to_owned());
        }
        let source_time = qicut_xmeml_frames_to_us(at_frame, source_rate)?;
        if source_time < source_in_us || source_time > source_out_us {
            diagnostics.insert(format!(
                "An xmeml audio level keyframe on '{track_key}' lies outside its source range and was omitted."
            ));
            continue;
        }
        let local_time = qicut_xmeml_divide_by_rate(source_time - source_in_us, playback_rate)?;
        if local_time <= duration_us {
            keyframes.insert(local_time, value);
        }
        if keyframes.len() > 2_048 {
            return Err("xmeml audio automation exceeds QiCut's 2048-keyframe limit".to_owned());
        }
    }
    let (fade_in, fade_out, representable) =
        qicut_xmeml_infer_audio_fades(&keyframes, gain, duration_us);
    if !keyframes.is_empty() && !representable {
        diagnostics.insert(format!(
            "xmeml audio automation on '{track_key}' is not a linear fade envelope; only its static gain was imported."
        ));
    }
    Ok((gain, fade_in, fade_out))
}

pub(super) fn qicut_xmeml_infer_audio_fades(
    keyframes: &BTreeMap<u64, f64>,
    gain: f64,
    duration_us: u64,
) -> (u64, u64, bool) {
    if keyframes.is_empty() {
        return (0, 0, true);
    }
    if gain <= f64::EPSILON {
        return (0, 0, keyframes.values().all(|value| value.abs() <= 0.01));
    }
    let points = keyframes
        .iter()
        .map(|(time, value)| (*time, (value / gain).clamp(0.0, 1.0)))
        .collect::<Vec<_>>();
    let fade_in = if points
        .first()
        .is_some_and(|(time, value)| *time == 0 && *value <= 0.01)
    {
        points
            .iter()
            .find(|(time, value)| *time > 0 && (*value - 1.0).abs() <= 0.01)
            .map_or(0, |(time, _)| *time)
    } else {
        0
    };
    let fade_out = if points
        .last()
        .is_some_and(|(time, value)| *time >= duration_us.saturating_sub(1) && *value <= 0.01)
    {
        points
            .iter()
            .rev()
            .find(|(time, value)| *time < duration_us && (*value - 1.0).abs() <= 0.01)
            .map_or(0, |(time, _)| duration_us.saturating_sub(*time))
    } else {
        0
    };
    if fade_in == 0 && fade_out == 0 {
        return (
            0,
            0,
            points.iter().all(|(_, value)| (*value - 1.0).abs() <= 0.01),
        );
    }
    if fade_in.saturating_add(fade_out) > duration_us {
        return (0, 0, false);
    }
    let representable = points.iter().all(|(time, value)| {
        let in_gain = if fade_in > 0 {
            (*time as f64 / fade_in as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let out_gain = if fade_out > 0 {
            (duration_us.saturating_sub(*time) as f64 / fade_out as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (*value - in_gain * out_gain).abs() <= 0.02
    });
    if representable {
        (fade_in, fade_out, true)
    } else {
        (0, 0, false)
    }
}

fn qicut_xmeml_read_speed(clip_item: Node<'_, '_>) -> Result<Option<f64>, String> {
    let Some(effect) = qicut_xmeml_effects(clip_item)
        .into_iter()
        .find(|effect| qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("timeremap"))
    else {
        return Ok(None);
    };
    let parameters = qicut_xmeml_parameters(effect);
    let Some(value) = qicut_xmeml_parameter_value_by_id(&parameters, "speed") else {
        return Ok(None);
    };
    Ok(Some(
        qicut_xmeml_number(&value, "Time Remap speed")? / 100.0,
    ))
}

fn qicut_xmeml_is_reverse_or_variable(clip_item: Node<'_, '_>) -> Result<bool, String> {
    let Some(effect) = qicut_xmeml_effects(clip_item)
        .into_iter()
        .find(|effect| qicut_xmeml_text_child(*effect, "effectid").as_deref() == Some("timeremap"))
    else {
        return Ok(false);
    };
    let parameters = qicut_xmeml_parameters(effect);
    for (name, expected) in [("reverse", false), ("variablespeed", false)] {
        if let Some(value) = qicut_xmeml_parameter_value_by_id(&parameters, name) {
            let actual = qicut_xmeml_parse_bool(&value)?;
            if actual != expected {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn qicut_xmeml_note_unsupported_effects(
    clip_item: Node<'_, '_>,
    media_name: &str,
    track_key: &str,
    diagnostics: &mut BTreeSet<String>,
) {
    let supported = if media_name == "video" {
        ["basic", "opacity", "timeremap"].as_slice()
    } else {
        ["audiolevels", "audiopan", "timeremap"].as_slice()
    };
    let effects = qicut_xmeml_effects(clip_item);
    if effects.iter().any(|effect| {
        qicut_xmeml_text_child(*effect, "effectid")
            .is_none_or(|effect_id| !supported.contains(&effect_id.as_str()))
    }) {
        diagnostics.insert(format!(
            "xmeml {media_name} clip on '{track_key}' contains effects outside QiCut's imported subset; unsupported effects were omitted."
        ));
    }
    for effect_id in ["basic", "timeremap"] {
        if effects
            .iter()
            .filter(|effect| {
                qicut_xmeml_text_child(**effect, "effectid").as_deref() == Some(effect_id)
            })
            .count()
            > 1
        {
            diagnostics.insert(format!(
                "xmeml {media_name} clip on '{track_key}' has multiple '{effect_id}' effects; only the first was imported."
            ));
        }
    }
}

fn qicut_xmeml_collect_files(
    root: Node<'_, '_>,
) -> Result<BTreeMap<String, QiCutXmemlFileInfo>, String> {
    let mut result = BTreeMap::new();
    let mut full_definitions = BTreeSet::new();
    for node in root
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "file")
    {
        let id = qicut_xmeml_required_attribute(node, "id")?;
        if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
            return Err("xmeml file IDs must contain 1-128 printable characters".to_owned());
        }
        let full = node.children().any(|child| child.is_element());
        if !full {
            result.entry(id.to_owned()).or_default();
            continue;
        }
        if !full_definitions.insert(id.to_owned()) {
            return Err(format!("xmeml repeats full file definition '{id}'"));
        }
        let frame_rate = qicut_xmeml_read_rate(node)?;
        let duration_frames = qicut_xmeml_text_child(node, "duration")
            .map(|value| qicut_xmeml_parse_u64(&value, "file duration"))
            .transpose()?;
        let dimensions = node
            .descendants()
            .find(|child| child.is_element() && child.tag_name().name() == "samplecharacteristics")
            .and_then(|sample| {
                qicut_xmeml_text_child(sample, "width")
                    .zip(qicut_xmeml_text_child(sample, "height"))
            })
            .map(|(width, height)| {
                Ok::<_, String>((
                    qicut_xmeml_parse_positive_u32(&width, "file width")?,
                    qicut_xmeml_parse_positive_u32(&height, "file height")?,
                ))
            })
            .transpose()?;
        let declares_audio = node
            .descendants()
            .any(|child| child.is_element() && child.tag_name().name() == "audio");
        result.insert(
            id.to_owned(),
            QiCutXmemlFileInfo {
                frame_rate,
                duration_frames,
                dimensions,
                declares_audio,
            },
        );
    }
    Ok(result)
}

fn qicut_xmeml_validate_sequence_dimensions(
    sequence_node: Node<'_, '_>,
    sequence: &qicut_project::QiCutSequence,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let dimensions = qicut_xmeml_child(sequence_node, "media")
        .and_then(|media| qicut_xmeml_child(media, "video"))
        .and_then(|video| qicut_xmeml_child(video, "format"))
        .and_then(|format| qicut_xmeml_child(format, "samplecharacteristics"))
        .and_then(|sample| {
            qicut_xmeml_text_child(sample, "width").zip(qicut_xmeml_text_child(sample, "height"))
        })
        .map(|(width, height)| {
            Ok::<_, String>((
                qicut_xmeml_parse_positive_u32(&width, "sequence width")?,
                qicut_xmeml_parse_positive_u32(&height, "sequence height")?,
            ))
        })
        .transpose()?;
    match dimensions {
        Some((width, height)) if width == sequence.width && height == sequence.height => Ok(()),
        Some((width, height)) => Err(format!(
            "xmeml sequence dimensions {width}x{height} do not match QiCut sequence dimensions {}x{}",
            sequence.width, sequence.height
        )),
        None => {
            diagnostics.insert(
                "xmeml sequence dimensions are missing; the existing QiCut sequence dimensions were retained."
                    .to_owned(),
            );
            Ok(())
        }
    }
}

fn qicut_xmeml_apply_links(
    clips: &mut [QiCutXmemlPendingClip],
    prefix: &str,
    diagnostics: &mut BTreeSet<String>,
) {
    let id_index = clips
        .iter()
        .enumerate()
        .map(|(index, clip)| (clip.external_id.as_str(), index))
        .collect::<BTreeMap<_, _>>();
    let mut adjacency = vec![BTreeSet::<usize>::new(); clips.len()];
    for (index, clip) in clips.iter().enumerate() {
        for link in &clip.links {
            let Some(other) = id_index.get(link.as_str()).copied() else {
                diagnostics.insert(
                    "xmeml link references a clipitem that was omitted or is outside the imported sequence."
                        .to_owned(),
                );
                continue;
            };
            if other != index {
                adjacency[index].insert(other);
                adjacency[other].insert(index);
            }
        }
    }
    let mut visited = BTreeSet::new();
    let mut group_index = 1_usize;
    for start in 0..clips.len() {
        if visited.contains(&start) || adjacency[start].is_empty() {
            continue;
        }
        let mut component = Vec::new();
        let mut pending = vec![start];
        while let Some(index) = pending.pop() {
            if !visited.insert(index) {
                continue;
            }
            component.push(index);
            pending.extend(adjacency[index].iter().copied());
        }
        if component.len() < 2 {
            continue;
        }
        let group_id = format!("{prefix}.l{group_index:04}");
        group_index += 1;
        for index in component {
            clips[index].clip.link_group_id = Some(group_id.clone());
        }
    }
}

fn qicut_xmeml_validate_mappings(
    asset_map: &BTreeMap<String, String>,
    track_map: &BTreeMap<String, String>,
) -> Result<(), String> {
    for (file_id, asset_id) in asset_map {
        if file_id.is_empty()
            || file_id.len() > 128
            || file_id.chars().any(char::is_control)
            || asset_id.is_empty()
            || asset_id.len() > 128
            || asset_id.chars().any(char::is_control)
        {
            return Err(
                "asset_map file and QiCut IDs must contain 1-128 printable characters".to_owned(),
            );
        }
    }
    for key in track_map.keys() {
        let valid = ["video_track_", "audio_track_"].iter().any(|prefix| {
            key.strip_prefix(prefix)
                .and_then(|index| index.parse::<usize>().ok())
                .is_some_and(|index| (1..=QICUT_XMEML_IMPORT_MAX_TRACKS).contains(&index))
        });
        if !valid {
            return Err(format!(
                "track_map contains invalid xmeml track key '{key}'"
            ));
        }
    }
    Ok(())
}

fn qicut_xmeml_validate_destination_track(
    track: &QiCutTrack,
    media_name: &str,
) -> Result<(), String> {
    if !track.enabled || track.locked {
        return Err(format!(
            "QiCut destination track '{}' must be enabled and unlocked",
            track.name
        ));
    }
    let compatible = if media_name == "audio" {
        track.kind == QiCutTrackKind::Audio
    } else {
        matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
    };
    if !compatible {
        return Err(format!(
            "xmeml {media_name} track is incompatible with QiCut destination track '{}'",
            track.name
        ));
    }
    Ok(())
}

fn qicut_xmeml_validate_asset_track(
    asset: &QiCutAsset,
    media_name: &str,
    file: &QiCutXmemlFileInfo,
) -> Result<(), String> {
    match (media_name, asset.kind) {
        ("video", QiCutAssetKind::Video | QiCutAssetKind::Image) => Ok(()),
        ("audio", QiCutAssetKind::Audio) => Ok(()),
        ("audio", QiCutAssetKind::Video) => {
            let has_audio = asset
                .media_probe
                .as_ref()
                .map(|probe| !probe.audio_streams.is_empty())
                .unwrap_or(file.declares_audio);
            if has_audio {
                Ok(())
            } else {
                Err(format!(
                    "registered video asset '{}' has no known audio stream for an xmeml audio track",
                    asset.id
                ))
            }
        }
        ("video", QiCutAssetKind::Audio) => Err(format!(
            "registered audio asset '{}' cannot be placed on an xmeml video track",
            asset.id
        )),
        _ => Err("xmeml track has an unsupported media kind".to_owned()),
    }
}

fn qicut_xmeml_effects<'a, 'input>(clip_item: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    clip_item
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "effect")
        .collect()
}

fn qicut_xmeml_parameters<'a, 'input>(effect: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    effect
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "parameter")
        .collect()
}

fn qicut_xmeml_parameter<'a, 'input>(
    parameters: &[Node<'a, 'input>],
    id: &str,
) -> Option<Node<'a, 'input>> {
    parameters
        .iter()
        .copied()
        .find(|parameter| qicut_xmeml_text_child(*parameter, "parameterid").as_deref() == Some(id))
}

fn qicut_xmeml_parameter_value(parameter: Node<'_, '_>, child_name: &str) -> Option<String> {
    qicut_xmeml_text_child(parameter, child_name).or_else(|| {
        qicut_xmeml_child(parameter, "value")
            .and_then(|value| qicut_xmeml_text_child(value, child_name))
    })
}

fn qicut_xmeml_parameter_value_by_id(parameters: &[Node<'_, '_>], id: &str) -> Option<String> {
    qicut_xmeml_parameter(parameters, id)
        .and_then(|parameter| qicut_xmeml_parameter_value(parameter, "value"))
}

fn qicut_xmeml_child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn qicut_xmeml_text_child(node: Node<'_, '_>, name: &str) -> Option<String> {
    qicut_xmeml_child(node, name)
        .and_then(|child| child.text())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn qicut_xmeml_required_attribute<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str, String> {
    node.attribute(name)
        .ok_or_else(|| format!("xmeml <{}> is missing '{name}'", node.tag_name().name()))
}

fn qicut_xmeml_frame(node: Node<'_, '_>, name: &str) -> Result<u64, String> {
    let value = qicut_xmeml_text_child(node, name)
        .ok_or_else(|| format!("xmeml <{}> is missing '{name}'", node.tag_name().name()))?;
    qicut_xmeml_parse_u64(&value, name)
}

fn qicut_xmeml_required_u64(node: Node<'_, '_>, name: &str) -> Result<u64, String> {
    let value = qicut_xmeml_text_child(node, name)
        .ok_or_else(|| format!("xmeml element is missing '{name}'"))?;
    qicut_xmeml_parse_u64(&value, name)
}

fn qicut_xmeml_parse_u64(value: &str, field: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("xmeml {field} must be a non-negative integer frame count"))
}

fn qicut_xmeml_parse_positive_u32(value: &str, field: &str) -> Result<u32, String> {
    let parsed = value
        .parse::<u32>()
        .map_err(|_| format!("xmeml {field} must be a positive integer"))?;
    if parsed == 0 || parsed > 131_072 {
        return Err(format!("xmeml {field} must be between 1 and 131072"));
    }
    Ok(parsed)
}

fn qicut_xmeml_number(value: &str, field: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("xmeml {field} is invalid"))?;
    if !parsed.is_finite() {
        return Err(format!("xmeml {field} must be finite"));
    }
    Ok(parsed)
}

fn qicut_xmeml_required_number(node: Node<'_, '_>, name: &str, field: &str) -> Result<f64, String> {
    let value = qicut_xmeml_text_child(node, name)
        .ok_or_else(|| format!("xmeml {field} is missing '{name}'"))?;
    qicut_xmeml_number(&value, field)
}

fn qicut_xmeml_read_bool(node: Node<'_, '_>, name: &str, default: bool) -> Result<bool, String> {
    qicut_xmeml_text_child(node, name)
        .map(|value| qicut_xmeml_parse_bool(&value))
        .transpose()
        .map(|value| value.unwrap_or(default))
}

fn qicut_xmeml_parse_bool(value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err("xmeml boolean values must be TRUE/FALSE or 1/0".to_owned()),
    }
}

fn qicut_xmeml_read_rate(node: Node<'_, '_>) -> Result<Option<QiCutRational>, String> {
    let Some(rate) = qicut_xmeml_child(node, "rate") else {
        return Ok(None);
    };
    let timebase = qicut_xmeml_text_child(rate, "timebase")
        .ok_or_else(|| "xmeml <rate> is missing timebase".to_owned())?
        .parse::<u32>()
        .map_err(|_| "xmeml timebase must be a positive integer".to_owned())?;
    let ntsc = qicut_xmeml_read_bool(rate, "ntsc", false)?;
    let result = match (timebase, ntsc) {
        (24, true) => QiCutRational {
            numerator: 24_000,
            denominator: 1_001,
        },
        (30, true) => QiCutRational {
            numerator: 30_000,
            denominator: 1_001,
        },
        (60, true) => QiCutRational {
            numerator: 60_000,
            denominator: 1_001,
        },
        (24 | 25 | 30 | 50 | 60, false) => QiCutRational {
            numerator: timebase,
            denominator: 1,
        },
        _ => {
            return Err(format!(
                "xmeml timebase {timebase} with ntsc={ntsc} is unsupported"
            ));
        }
    };
    Ok(Some(result))
}

fn qicut_xmeml_frames_to_us(frames: u64, rate: QiCutRational) -> Result<u64, String> {
    if !rate.is_valid() {
        return Err("xmeml frame rate is invalid".to_owned());
    }
    let numerator = u128::from(frames)
        .checked_mul(u128::from(rate.denominator))
        .and_then(|value| value.checked_mul(QICUT_XMEML_MICROSECONDS_PER_SECOND))
        .ok_or_else(|| "xmeml frame time overflows".to_owned())?;
    let denominator = u128::from(rate.numerator);
    let rounded = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "xmeml frame time overflows".to_owned())?
        / denominator;
    u64::try_from(rounded).map_err(|_| "xmeml frame time overflows".to_owned())
}

fn qicut_xmeml_divide_by_rate(value_us: u64, rate: QiCutRational) -> Result<u64, String> {
    let numerator = u128::from(value_us)
        .checked_mul(u128::from(rate.denominator))
        .ok_or_else(|| "xmeml retimed time overflows".to_owned())?;
    let denominator = u128::from(rate.numerator);
    let rounded = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "xmeml retimed time overflows".to_owned())?
        / denominator;
    u64::try_from(rounded).map_err(|_| "xmeml retimed time overflows".to_owned())
}

fn qicut_xmeml_playback_rate(
    source_frames: u64,
    source_rate: QiCutRational,
    timeline_frames: u64,
    sequence_rate: QiCutRational,
    diagnostics: &mut BTreeSet<String>,
) -> Result<QiCutRational, String> {
    let mut numerator = u128::from(source_frames)
        .checked_mul(u128::from(source_rate.denominator))
        .and_then(|value| value.checked_mul(u128::from(sequence_rate.numerator)))
        .ok_or_else(|| "xmeml playback rate overflows".to_owned())?;
    let mut denominator = u128::from(timeline_frames)
        .checked_mul(u128::from(source_rate.numerator))
        .and_then(|value| value.checked_mul(u128::from(sequence_rate.denominator)))
        .ok_or_else(|| "xmeml playback rate overflows".to_owned())?;
    if numerator == 0 || denominator == 0 {
        return Err("xmeml playback rate must be positive".to_owned());
    }
    let divisor = qicut_xmeml_gcd(numerator, denominator);
    numerator /= divisor;
    denominator /= divisor;
    if numerator <= u128::from(u32::MAX) && denominator <= u128::from(u32::MAX) {
        return Ok(QiCutRational {
            numerator: numerator as u32,
            denominator: denominator as u32,
        });
    }
    let rate = numerator as f64 / denominator as f64;
    if !(0.1..=100.0).contains(&rate) {
        return Err("xmeml playback rate is outside QiCut's 0.1×–100× range".to_owned());
    }
    let approximate_numerator = (rate * 1_000_000.0).round() as u32;
    if approximate_numerator == 0 {
        return Err("xmeml playback rate is too small to represent safely".to_owned());
    }
    let divisor = qicut_xmeml_gcd(u128::from(approximate_numerator), 1_000_000) as u32;
    diagnostics.insert(
        "xmeml source/record frame-rate ratio was reduced to a millionth-rate rational.".to_owned(),
    );
    Ok(QiCutRational {
        numerator: approximate_numerator / divisor,
        denominator: 1_000_000 / divisor,
    })
}

fn qicut_xmeml_gcd(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}

fn qicut_xmeml_rational_equal(left: QiCutRational, right: QiCutRational) -> bool {
    u64::from(left.numerator) * u64::from(right.denominator)
        == u64::from(right.numerator) * u64::from(left.denominator)
}

fn qicut_xmeml_is_supported_rate(rate: QiCutRational) -> bool {
    matches!(
        (rate.numerator, rate.denominator),
        (24, 1)
            | (25, 1)
            | (30, 1)
            | (50, 1)
            | (60, 1)
            | (24_000, 1_001)
            | (30_000, 1_001)
            | (60_000, 1_001)
    )
}

fn qicut_xmeml_remove_simple_doctype(xml: &str) -> Result<String, String> {
    let bytes = xml.as_bytes();
    let mut position = usize::from(bytes.starts_with(&[0xEF, 0xBB, 0xBF])) * 3;
    while position < bytes.len() && bytes[position].is_ascii_whitespace() {
        position += 1;
    }
    if bytes[position..].starts_with(b"<?xml") {
        let end = bytes[position..]
            .windows(2)
            .position(|window| window == b"?>")
            .map(|offset| position + offset + 2)
            .ok_or_else(|| "xmeml XML declaration is not terminated".to_owned())?;
        position = end;
    }
    loop {
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        if bytes[position..].starts_with(b"<!--") {
            let end = bytes[position..]
                .windows(3)
                .position(|window| window == b"-->")
                .map(|offset| position + offset + 3)
                .ok_or_else(|| "xmeml prolog comment is not terminated".to_owned())?;
            position = end;
            continue;
        }
        break;
    }
    if !bytes[position..].starts_with(b"<!DOCTYPE") {
        return Ok(xml.to_owned());
    }
    let end = qicut_xmeml_find_tag_end(bytes, position + 2)?;
    let declaration = &xml[position..=end];
    if !declaration.starts_with("<!DOCTYPE xmeml")
        || declaration.contains(['[', ']', '<'])
        || declaration
            .chars()
            .nth("<!DOCTYPE xmeml".len())
            .is_some_and(|character| !character.is_ascii_whitespace() && character != '>')
    {
        return Err(
            "xmeml supports only a simple xmeml DOCTYPE without an internal subset".to_owned(),
        );
    }
    let mut cleaned = String::with_capacity(xml.len() - declaration.len());
    cleaned.push_str(&xml[..position]);
    cleaned.push_str(&xml[end + 1..]);
    Ok(cleaned)
}

fn qicut_xmeml_find_tag_end(bytes: &[u8], from: usize) -> Result<usize, String> {
    let mut quote = None;
    for (offset, byte) in bytes.iter().copied().enumerate().skip(from) {
        match (quote, byte) {
            (None, b'\'' | b'"') => quote = Some(byte),
            (Some(current), value) if current == value => quote = None,
            (None, b'>') => return Ok(offset),
            _ => {}
        }
    }
    Err("xmeml DOCTYPE is not terminated".to_owned())
}

fn qicut_xmeml_validate_tree_limits(root: Node<'_, '_>) -> Result<(), String> {
    let mut pending = vec![(root, 0_usize)];
    let mut count = 0_u32;
    while let Some((node, depth)) = pending.pop() {
        count = count.saturating_add(1);
        if count > QICUT_XMEML_IMPORT_MAX_NODES {
            return Err(format!(
                "xmeml exceeds the {QICUT_XMEML_IMPORT_MAX_NODES}-node limit"
            ));
        }
        if depth > QICUT_XMEML_IMPORT_MAX_DEPTH {
            return Err(format!(
                "xmeml exceeds the {QICUT_XMEML_IMPORT_MAX_DEPTH}-element nesting limit"
            ));
        }
        pending.extend(node.children().map(|child| (child, depth + 1)));
    }
    Ok(())
}

fn qicut_xmeml_id_prefix_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 120
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

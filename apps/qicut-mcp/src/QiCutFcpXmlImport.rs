//! Bounded, browser-free import of linked Final Cut Pro XML timelines.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutProject,
    QiCutRational, QiCutTrack, QiCutTrackKind,
};
#[derive(Debug)]
struct QiCutXmlNode {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Self>,
}

impl QiCutXmlNode {
    fn is_element(&self) -> bool {
        true
    }

    fn tag_name(&self) -> QiCutXmlTagName<'_> {
        QiCutXmlTagName(&self.name)
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    fn children(&self) -> std::slice::Iter<'_, Self> {
        self.children.iter()
    }

    fn descendants(&self) -> std::vec::IntoIter<&Self> {
        fn collect<'a>(node: &'a QiCutXmlNode, output: &mut Vec<&'a QiCutXmlNode>) {
            output.push(node);
            for child in &node.children {
                collect(child, output);
            }
        }
        let mut nodes = Vec::new();
        collect(self, &mut nodes);
        nodes.into_iter()
    }
}

struct QiCutXmlTagName<'a>(&'a str);

impl QiCutXmlTagName<'_> {
    fn name(&self) -> &str {
        self.0
    }
}

const QICUT_FCPXML_IMPORT_MAX_BYTES: usize = 4 << 20;
const QICUT_FCPXML_IMPORT_MAX_CLIPS: usize = 999;
const QICUT_FCPXML_IMPORT_MAX_NODES: usize = 40_000;
const QICUT_FCPXML_IMPORT_MAX_DEPTH: usize = 128;
const QICUT_FCPXML_MICROSECONDS_PER_SECOND: u128 = 1_000_000;

#[derive(Debug)]
pub struct QiCutFcpxmlTrackBatch {
    pub track_id: String,
    pub clips: Vec<QiCutClip>,
}

#[derive(Debug)]
pub struct QiCutFcpxmlImport {
    pub batches: Vec<QiCutFcpxmlTrackBatch>,
    pub diagnostics: Vec<String>,
    pub frame_rate: QiCutRational,
    pub imported_clip_count: usize,
}

#[derive(Clone, Copy)]
struct QiCutFcpxmlTiming {
    timeline_start_us: u64,
    source_in_us: u64,
    duration_us: u64,
    playback_rate: QiCutRational,
    enabled: bool,
}

struct QiCutFcpxmlResolvedAsset<'a> {
    asset: &'a QiCutAsset,
    source_dimensions: Option<(u32, u32)>,
}

/// Import one FCPXML sequence into explicitly selected tracks and already registered assets.
/// The importer never reads media paths from XML and never executes scripts or effects.
pub fn qicut_import_fcpxml(
    project: &QiCutProject,
    sequence_id: &str,
    clip_id_prefix: &str,
    xml: &str,
    asset_map: &BTreeMap<String, String>,
    track_map: &BTreeMap<String, String>,
) -> Result<QiCutFcpxmlImport, String> {
    if xml.is_empty() || xml.len() > QICUT_FCPXML_IMPORT_MAX_BYTES {
        return Err(format!(
            "FCPXML must contain 1-{QICUT_FCPXML_IMPORT_MAX_BYTES} bytes"
        ));
    }
    if !qicut_fcpxml_id_prefix_is_valid(clip_id_prefix) {
        return Err("clip_id_prefix must start with an ASCII letter or digit and contain only ASCII letters, digits, '.', '_' or '-' (maximum 120 characters)".to_owned());
    }
    if asset_map.len() > 2_000 || track_map.len() > 256 {
        return Err("FCPXML asset_map and track_map exceed their entry limits".to_owned());
    }
    for (resource_id, asset_id) in asset_map {
        if resource_id.is_empty()
            || resource_id.len() > 128
            || resource_id.chars().any(char::is_control)
            || asset_id.is_empty()
            || asset_id.len() > 128
            || asset_id.chars().any(char::is_control)
        {
            return Err(
                "asset_map resource and QiCut IDs must contain 1-128 non-control characters"
                    .to_owned(),
            );
        }
    }
    for lane_key in track_map.keys() {
        if !qicut_fcpxml_lane_key_is_valid(lane_key) {
            return Err(format!(
                "track_map contains an invalid FCPXML lane key '{lane_key}'"
            ));
        }
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let root = qicut_xml_parse(xml)?;
    if root.tag_name().name() != "fcpxml" {
        return Err("FCPXML root element must be <fcpxml>".to_owned());
    }
    if root.attribute("version") != Some("1.10") {
        return Err("FCPXML version must be 1.10".to_owned());
    }
    let sequences = root
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "sequence")
        .collect::<Vec<_>>();
    if sequences.len() != 1 {
        return Err("FCPXML import requires exactly one sequence".to_owned());
    }
    let xml_sequence = sequences[0];
    let frame_rate =
        qicut_fcpxml_sequence_rate(&root, xml_sequence, sequence.width, sequence.height)?;
    if !qicut_rational_equal(frame_rate, sequence.frame_rate) {
        return Err(format!(
            "FCPXML frame rate {}/{} does not match QiCut sequence frame rate {}/{}",
            frame_rate.numerator,
            frame_rate.denominator,
            sequence.frame_rate.numerator,
            sequence.frame_rate.denominator
        ));
    }

    let mut resolved_assets = BTreeMap::<String, QiCutFcpxmlResolvedAsset<'_>>::new();
    let xml_assets = root
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "asset")
        .collect::<Vec<_>>();
    let xml_asset_ids = xml_assets
        .iter()
        .filter_map(|node| node.attribute("id"))
        .collect::<BTreeSet<_>>();
    let sequence_resource_refs = xml_sequence
        .descendants()
        .filter_map(|node| node.attribute("ref"))
        .collect::<BTreeSet<_>>();
    for xml_asset_id in asset_map.keys() {
        if !xml_asset_ids.contains(xml_asset_id.as_str()) {
            return Err(format!(
                "asset_map references unknown FCPXML asset '{xml_asset_id}'"
            ));
        }
    }
    for xml_asset in xml_assets {
        let resource_id = qicut_xml_required_attribute(xml_asset, "id")?;
        if !sequence_resource_refs.contains(resource_id) {
            continue;
        }
        let embedded_id = xml_asset
            .descendants()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "md"
                    && node.attribute("key") == Some("com.qicut.asset-id")
            })
            .and_then(|node| node.attribute("value"));
        let asset_id = asset_map
            .get(resource_id)
            .map(String::as_str)
            .or(embedded_id)
            .ok_or_else(|| {
                format!(
                    "FCPXML asset '{resource_id}' needs an asset_map entry or com.qicut.asset-id metadata"
                )
            })?;
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| {
                format!(
                    "FCPXML asset '{resource_id}' maps to unregistered QiCut asset '{asset_id}'"
                )
            })?;
        let source_dimensions = qicut_fcpxml_resource_dimensions(&root, xml_asset)?;
        if resolved_assets
            .insert(
                resource_id.to_owned(),
                QiCutFcpxmlResolvedAsset {
                    asset,
                    source_dimensions,
                },
            )
            .is_some()
        {
            return Err(format!("FCPXML repeats asset resource ID '{resource_id}'"));
        }
    }

    let mut destination_tracks = BTreeMap::<String, &QiCutTrack>::new();
    for (lane_key, track_id) in track_map {
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == *track_id)
            .ok_or_else(|| {
                format!("track_map lane '{lane_key}' references unknown track '{track_id}'")
            })?;
        if track.locked || !track.enabled {
            return Err(format!(
                "FCPXML destination track '{}' must be enabled and unlocked",
                track.name
            ));
        }
        if track.kind == QiCutTrackKind::Captions {
            return Err(format!(
                "FCPXML media lane '{lane_key}' cannot map to captions track '{}'",
                track.name
            ));
        }
        destination_tracks.insert(lane_key.clone(), track);
    }

    let spine = xml_sequence
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "spine")
        .ok_or_else(|| "FCPXML sequence has no <spine>".to_owned())?;
    let mut clips_by_track = BTreeMap::<String, Vec<QiCutClip>>::new();
    let mut used_lane_keys = BTreeSet::<String>::new();
    let mut diagnostics = BTreeSet::<String>::new();
    let mut next_clip_number = 1_usize;

    for item in spine.children().filter(|node| node.is_element()) {
        match item.tag_name().name() {
            "clip" | "asset-clip" | "ref-clip" | "audio" | "video" => {
                let timing = qicut_fcpxml_read_timing(item, None)?;
                let clip = qicut_fcpxml_import_media_item(
                    item,
                    timing,
                    "primary",
                    clip_id_prefix,
                    &mut next_clip_number,
                    (sequence.width, sequence.height),
                    &resolved_assets,
                    &destination_tracks,
                    &mut used_lane_keys,
                    &mut diagnostics,
                )?;
                if let Some((track_id, clip)) = clip {
                    clips_by_track.entry(track_id).or_default().push(clip);
                }
                qicut_fcpxml_import_connections(
                    item,
                    timing,
                    clip_id_prefix,
                    &mut next_clip_number,
                    (sequence.width, sequence.height),
                    &resolved_assets,
                    &destination_tracks,
                    &mut used_lane_keys,
                    &mut clips_by_track,
                    &mut diagnostics,
                )?;
            }
            "gap" => {
                let timing = qicut_fcpxml_read_timing(item, None)?;
                qicut_fcpxml_import_connections(
                    item,
                    timing,
                    clip_id_prefix,
                    &mut next_clip_number,
                    (sequence.width, sequence.height),
                    &resolved_assets,
                    &destination_tracks,
                    &mut used_lane_keys,
                    &mut clips_by_track,
                    &mut diagnostics,
                )?;
            }
            "title" => {
                diagnostics.insert("FCPXML title clips are not imported; use QiCut caption or text tools after import.".to_owned());
            }
            name => {
                diagnostics.insert(format!("FCPXML spine element <{name}> is not imported."));
            }
        }
        if next_clip_number > QICUT_FCPXML_IMPORT_MAX_CLIPS + 1 {
            return Err(format!(
                "FCPXML import exceeds the {QICUT_FCPXML_IMPORT_MAX_CLIPS}-clip limit"
            ));
        }
    }

    for lane_key in &used_lane_keys {
        if !track_map.contains_key(lane_key) {
            return Err(format!(
                "FCPXML lane '{lane_key}' needs a destination track in track_map"
            ));
        }
    }
    for lane_key in track_map.keys() {
        if !used_lane_keys.contains(lane_key) {
            diagnostics.insert(format!(
                "track_map contains unused FCPXML lane '{lane_key}'."
            ));
        }
    }
    for resource_id in asset_map.keys() {
        if !sequence_resource_refs.contains(resource_id.as_str()) {
            diagnostics.insert(format!(
                "asset_map contains unused FCPXML asset '{resource_id}'."
            ));
        }
    }
    if clips_by_track.is_empty() {
        return Err("FCPXML sequence contains no importable media clips".to_owned());
    }
    let mut batches = Vec::with_capacity(clips_by_track.len());
    let mut imported_clip_count = 0_usize;
    for (track_id, clips) in clips_by_track {
        imported_clip_count += clips.len();
        batches.push(QiCutFcpxmlTrackBatch { track_id, clips });
    }
    if imported_clip_count > QICUT_FCPXML_IMPORT_MAX_CLIPS {
        return Err(format!(
            "FCPXML import exceeds the {QICUT_FCPXML_IMPORT_MAX_CLIPS}-clip limit"
        ));
    }
    diagnostics.extend(qicut_fcpxml_global_diagnostics(&root));
    Ok(QiCutFcpxmlImport {
        batches,
        diagnostics: diagnostics.into_iter().collect(),
        frame_rate,
        imported_clip_count,
    })
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_import_connections(
    parent: &QiCutXmlNode,
    parent_timing: QiCutFcpxmlTiming,
    clip_id_prefix: &str,
    next_clip_number: &mut usize,
    sequence_dimensions: (u32, u32),
    resolved_assets: &BTreeMap<String, QiCutFcpxmlResolvedAsset<'_>>,
    destination_tracks: &BTreeMap<String, &QiCutTrack>,
    used_lane_keys: &mut BTreeSet<String>,
    clips_by_track: &mut BTreeMap<String, Vec<QiCutClip>>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let parent_source_start = if parent.tag_name().name() == "gap" {
        parent_timing.timeline_start_us
    } else {
        parent_timing.source_in_us
    };
    for connection in parent.children().filter(|node| node.is_element()) {
        let Some(lane) = connection.attribute("lane") else {
            continue;
        };
        let lane_number = lane
            .parse::<i32>()
            .map_err(|_| format!("FCPXML connected clip has an invalid lane value '{lane}'"))?;
        let name = connection.name.as_str();
        if !matches!(name, "clip" | "asset-clip" | "ref-clip" | "audio" | "video") {
            diagnostics.insert(format!(
                "FCPXML connected element <{name}> on lane {lane_number} is not imported."
            ));
            continue;
        }
        let offset = qicut_fcpxml_time_attribute(connection, "offset")?;
        let source_delta = offset
            .checked_sub(parent_source_start)
            .ok_or_else(|| "FCPXML connected clip offset precedes its parent segment".to_owned())?;
        let timeline_delta =
            qicut_fcpxml_divide_by_rate(source_delta, parent_timing.playback_rate)?;
        let timeline_start_us = parent_timing
            .timeline_start_us
            .checked_add(timeline_delta)
            .ok_or_else(|| "FCPXML connected clip timeline start overflows".to_owned())?;
        let timing =
            qicut_fcpxml_read_timing(connection, Some((timeline_start_us, parent_timing.enabled)))?;
        let clip = qicut_fcpxml_import_media_item(
            connection,
            timing,
            &format!("lane_{lane_number}"),
            clip_id_prefix,
            next_clip_number,
            sequence_dimensions,
            resolved_assets,
            destination_tracks,
            used_lane_keys,
            diagnostics,
        )?;
        if let Some((track_id, clip)) = clip {
            clips_by_track.entry(track_id).or_default().push(clip);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_import_media_item(
    item: &QiCutXmlNode,
    timing: QiCutFcpxmlTiming,
    lane_suffix: &str,
    clip_id_prefix: &str,
    next_clip_number: &mut usize,
    sequence_dimensions: (u32, u32),
    resolved_assets: &BTreeMap<String, QiCutFcpxmlResolvedAsset<'_>>,
    destination_tracks: &BTreeMap<String, &QiCutTrack>,
    used_lane_keys: &mut BTreeSet<String>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Option<(String, QiCutClip)>, String> {
    let Some(media_node) = qicut_fcpxml_primary_media_node(item) else {
        diagnostics.insert(format!(
            "FCPXML <{}> at {}us does not reference a supported asset.",
            item.tag_name().name(),
            timing.timeline_start_us
        ));
        return Ok(None);
    };
    let resource_id = qicut_xml_required_attribute(media_node, "ref")?;
    let resolved = resolved_assets
        .get(resource_id)
        .ok_or_else(|| format!("FCPXML media node references unknown asset '{resource_id}'"))?;
    let asset = resolved.asset;
    let (lane_key, expected_track_kind) = match (asset.kind, lane_suffix) {
        (QiCutAssetKind::Audio, "primary") => ("primary_audio".to_owned(), QiCutTrackKind::Audio),
        (QiCutAssetKind::Audio, suffix) => (format!("audio_{suffix}"), QiCutTrackKind::Audio),
        (QiCutAssetKind::Video | QiCutAssetKind::Image, "primary") => {
            ("primary_video".to_owned(), QiCutTrackKind::Video)
        }
        (QiCutAssetKind::Video | QiCutAssetKind::Image, suffix) => {
            (format!("video_{suffix}"), QiCutTrackKind::Overlay)
        }
    };
    used_lane_keys.insert(lane_key.clone());
    let track = destination_tracks.get(&lane_key).ok_or_else(|| {
        format!("FCPXML lane '{lane_key}' needs a destination track in track_map")
    })?;
    if !qicut_track_accepts_asset(track.kind, asset.kind, expected_track_kind) {
        return Err(format!(
            "FCPXML lane '{lane_key}' media kind {:?} is incompatible with QiCut track '{}' ({:?})",
            asset.kind, track.name, track.kind
        ));
    }
    let source_out_us = timing
        .source_in_us
        .checked_add(qicut_fcpxml_multiply_by_rate(
            timing.duration_us,
            timing.playback_rate,
        )?)
        .ok_or_else(|| "FCPXML source range overflows".to_owned())?;
    if asset
        .duration_us
        .is_some_and(|duration| source_out_us > duration)
    {
        return Err(format!(
            "FCPXML clip exceeds registered source duration for asset '{}'",
            asset.id
        ));
    }
    let id = format!("{clip_id_prefix}-{:04}", *next_clip_number);
    *next_clip_number += 1;
    let mut visual = QiCutClipVisual::default();
    if asset.kind != QiCutAssetKind::Audio {
        qicut_fcpxml_apply_transform(
            item,
            &mut visual,
            resolved.source_dimensions,
            sequence_dimensions,
            diagnostics,
        )?;
    }
    if asset.kind != QiCutAssetKind::Audio
        && let Some(amount) = item
            .descendants()
            .find(|node| node.is_element() && node.tag_name().name() == "adjust-blend")
            .and_then(|node| node.attribute("amount"))
    {
        visual.opacity = qicut_fcpxml_finite_value(amount, "adjust-blend amount")?.clamp(0.0, 1.0);
    }
    let audio_gain = match asset.kind {
        QiCutAssetKind::Audio => qicut_fcpxml_read_audio_gain(item, diagnostics)?,
        QiCutAssetKind::Video => item
            .descendants()
            .find(|child| {
                child.is_element()
                    && child.tag_name().name() == "audio"
                    && child.attribute("ref") == Some(resource_id)
            })
            .map(|audio| qicut_fcpxml_read_audio_gain(audio, diagnostics))
            .transpose()?
            .unwrap_or(1.0),
        QiCutAssetKind::Image => 1.0,
    };
    let clip = QiCutClip {
        id,
        source: QiCutClipSource::Asset {
            asset_id: asset.id.clone(),
        },
        start_us: timing.timeline_start_us,
        source_in_us: timing.source_in_us,
        source_out_us,
        playback_rate: timing.playback_rate,
        enabled: timing.enabled,
        audio_gain,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: 0,
        visual_fade_out_us: 0,
        visual_fade_origin_duration_us: 0,
        visual_fade_offset_us: 0,
        visual,
        animations: Vec::new(),
        animation_offset_us: 0,
    };
    Ok(Some((track.id.clone(), clip)))
}

fn qicut_fcpxml_read_timing(
    node: &QiCutXmlNode,
    timeline_override: Option<(u64, bool)>,
) -> Result<QiCutFcpxmlTiming, String> {
    let timeline_start_us = timeline_override
        .map(|(start, _)| start)
        .map_or_else(|| qicut_fcpxml_time_attribute(node, "offset"), Ok)?;
    let source_in_us = node
        .attribute("start")
        .map(qicut_fcpxml_parse_time)
        .transpose()?
        .unwrap_or(0);
    let duration_us = qicut_fcpxml_time_attribute(node, "duration")?;
    if duration_us == 0 {
        return Err("FCPXML media clip duration must be positive".to_owned());
    }
    let playback_rate = qicut_fcpxml_read_time_map(node)?;
    if !playback_rate.is_valid_playback_rate() {
        return Err("FCPXML retime is outside QiCut's supported 0.1×–100× range".to_owned());
    }
    let mut node_enabled = qicut_fcpxml_parse_enabled(node.attribute("enabled"))?;
    if let Some(media) = qicut_fcpxml_primary_media_node(node) {
        node_enabled &= qicut_fcpxml_parse_enabled(media.attribute("enabled"))?;
    }
    let enabled =
        timeline_override.map_or(node_enabled, |(_, inherited)| inherited && node_enabled);
    Ok(QiCutFcpxmlTiming {
        timeline_start_us,
        source_in_us,
        duration_us,
        playback_rate,
        enabled,
    })
}

fn qicut_fcpxml_read_time_map(node: &QiCutXmlNode) -> Result<QiCutRational, String> {
    let time_map = node
        .children()
        .find(|child| child.is_element() && child.tag_name().name() == "timeMap")
        .or_else(|| {
            qicut_fcpxml_primary_media_node(node).and_then(|media| {
                media
                    .children()
                    .find(|child| child.is_element() && child.tag_name().name() == "timeMap")
            })
        });
    let Some(time_map) = time_map else {
        return Ok(QiCutRational::ONE);
    };
    let points = time_map
        .children()
        .filter(|child| child.is_element() && child.tag_name().name() == "timept")
        .collect::<Vec<_>>();
    if points.len() != 2
        || points[0]
            .attribute("interp")
            .is_some_and(|value| value != "linear")
        || points[1]
            .attribute("interp")
            .is_some_and(|value| value != "linear")
    {
        return Err("FCPXML timeMap must contain exactly two linear time points".to_owned());
    }
    let first_time = qicut_fcpxml_time_attribute(points[0], "time")?;
    let first_value = qicut_fcpxml_time_attribute(points[0], "value")?;
    let last_time = qicut_fcpxml_time_attribute(points[1], "time")?;
    let last_value = qicut_fcpxml_time_attribute(points[1], "value")?;
    if last_time <= first_time || last_value <= first_value {
        return Err("FCPXML timeMap must advance time and source value".to_owned());
    }
    qicut_rational_from_u64(last_value - first_value, last_time - first_time)
}

fn qicut_fcpxml_apply_transform(
    item: &QiCutXmlNode,
    visual: &mut QiCutClipVisual,
    source_dimensions: Option<(u32, u32)>,
    sequence_dimensions: (u32, u32),
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let Some(media_node) = qicut_fcpxml_primary_media_node(item) else {
        return Ok(());
    };
    let transforms = media_node
        .children()
        .filter(|child| child.is_element() && child.tag_name().name() == "adjust-transform")
        .collect::<Vec<_>>();
    if transforms.is_empty() {
        return Ok(());
    }
    if transforms.len() != 1 {
        diagnostics.insert(
            "FCPXML clip has multiple transform adjustments; native geometry was left unchanged."
                .to_owned(),
        );
        return Ok(());
    }
    let transform = transforms[0];
    if transform.children().any(|child| child.is_element()) {
        diagnostics.insert(
            "FCPXML animated transform was omitted; native geometry was left unchanged.".to_owned(),
        );
        return Ok(());
    }
    if transform
        .attributes
        .keys()
        .any(|name| !matches!(name.as_str(), "position" | "scale" | "rotation"))
    {
        diagnostics.insert(
            "FCPXML transform contains unsupported parameters; supported position, scale, and rotation were imported.".to_owned(),
        );
    }
    let position = qicut_fcpxml_parse_pair_attribute(
        transform.attribute("position"),
        "transform position",
        (0.0, 0.0),
    )?;
    let scale = qicut_fcpxml_parse_pair_attribute(
        transform.attribute("scale"),
        "transform scale",
        (1.0, 1.0),
    )?;
    let rotation = transform
        .attribute("rotation")
        .map(|value| qicut_fcpxml_finite_value(value, "transform rotation"))
        .transpose()?
        .unwrap_or(0.0);
    if scale.0 <= 0.0
        || scale.1 <= 0.0
        || rotation.abs() > 36_000.0
        || position.0.abs() > 65_536.0
        || position.1.abs() > 65_536.0
    {
        diagnostics.insert(
            "FCPXML transform exceeds QiCut's native geometry range or uses a non-positive scale; it was omitted.".to_owned(),
        );
        return Ok(());
    }
    let Some((source_width, source_height)) = source_dimensions else {
        diagnostics.insert(
            "FCPXML transform needs source format dimensions; native geometry was left unchanged."
                .to_owned(),
        );
        return Ok(());
    };
    let width = f64::from(source_width) * scale.0;
    let height = f64::from(source_height) * scale.1;
    if !width.is_finite()
        || !height.is_finite()
        || width < 1.0
        || height < 1.0
        || width > 16_384.0
        || height > 16_384.0
    {
        diagnostics.insert(
            "FCPXML transform produces dimensions outside QiCut's 1..16384 pixel range; it was omitted.".to_owned(),
        );
        return Ok(());
    }
    let width_px = width.round() as u32;
    let height_px = height.round() as u32;
    if (f64::from(width_px) - width).abs() > 0.001 || (f64::from(height_px) - height).abs() > 0.001
    {
        diagnostics.insert(
            "FCPXML fractional transform dimensions were rounded to QiCut's integer pixel box."
                .to_owned(),
        );
    }
    visual.width_px = Some(width_px);
    visual.height_px = Some(height_px);
    visual.fit = qicut_project::QiCutObjectFit::Fill;
    visual.x_px = f64::from(sequence_dimensions.0) / 2.0 + position.0 - f64::from(width_px) / 2.0;
    visual.y_px = f64::from(sequence_dimensions.1) / 2.0 - position.1 - f64::from(height_px) / 2.0;
    visual.rotation_deg = rotation;
    Ok(())
}

fn qicut_fcpxml_parse_pair_attribute(
    value: Option<&str>,
    field: &str,
    default: (f64, f64),
) -> Result<(f64, f64), String> {
    let Some(value) = value else {
        return Ok(default);
    };
    let values = value.split_ascii_whitespace().collect::<Vec<_>>();
    if values.len() != 2 {
        return Err(format!("FCPXML {field} must contain two numbers"));
    }
    let first = qicut_fcpxml_finite_value(values[0], field)?;
    let second = qicut_fcpxml_finite_value(values[1], field)?;
    Ok((first, second))
}

fn qicut_fcpxml_parse_enabled(value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("1") | Some("true") => Ok(true),
        Some("0") | Some("false") => Ok(false),
        Some(value) => Err(format!("FCPXML enabled value '{value}' is invalid")),
    }
}

fn qicut_fcpxml_sequence_rate(
    root: &QiCutXmlNode,
    sequence: &QiCutXmlNode,
    target_width: u32,
    target_height: u32,
) -> Result<QiCutRational, String> {
    let format_ref = qicut_xml_required_attribute(sequence, "format")?;
    let format = root
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "format"
                && node.attribute("id") == Some(format_ref)
        })
        .ok_or_else(|| format!("FCPXML sequence references missing format '{format_ref}'"))?;
    let width = qicut_xml_required_attribute(format, "width")?
        .parse::<u32>()
        .map_err(|_| "FCPXML format width is invalid".to_owned())?;
    let height = qicut_xml_required_attribute(format, "height")?
        .parse::<u32>()
        .map_err(|_| "FCPXML format height is invalid".to_owned())?;
    if width != target_width || height != target_height {
        return Err(format!(
            "FCPXML dimensions {width}x{height} do not match QiCut sequence dimensions {target_width}x{target_height}"
        ));
    }
    let frame_duration = qicut_xml_required_attribute(format, "frameDuration")?;
    let (numerator, denominator) = qicut_fcpxml_parse_positive_fraction(frame_duration)?;
    qicut_rational_from_u64(u64::from(denominator), u64::from(numerator))
}

fn qicut_fcpxml_resource_dimensions(
    root: &QiCutXmlNode,
    asset: &QiCutXmlNode,
) -> Result<Option<(u32, u32)>, String> {
    if let Some(format_ref) = asset.attribute("format")
        && let Some(format) = root.descendants().find(|node| {
            node.is_element()
                && node.tag_name().name() == "format"
                && node.attribute("id") == Some(format_ref)
        })
    {
        let width = qicut_xml_required_attribute(format, "width")?
            .parse::<u32>()
            .map_err(|_| "FCPXML media format width is invalid".to_owned())?;
        let height = qicut_xml_required_attribute(format, "height")?
            .parse::<u32>()
            .map_err(|_| "FCPXML media format height is invalid".to_owned())?;
        if width > 0 && height > 0 {
            return Ok(Some((width, height)));
        }
        return Err("FCPXML media format dimensions must be positive".to_owned());
    }
    match (asset.attribute("width"), asset.attribute("height")) {
        (Some(width), Some(height)) => {
            let width = width
                .parse::<u32>()
                .map_err(|_| "FCPXML asset width is invalid".to_owned())?;
            let height = height
                .parse::<u32>()
                .map_err(|_| "FCPXML asset height is invalid".to_owned())?;
            if width == 0 || height == 0 {
                return Err("FCPXML asset dimensions must be positive".to_owned());
            }
            Ok(Some((width, height)))
        }
        (None, None) => Ok(None),
        _ => Err("FCPXML asset must provide both width and height".to_owned()),
    }
}

fn qicut_fcpxml_global_diagnostics(root: &QiCutXmlNode) -> BTreeSet<String> {
    let mut diagnostics = BTreeSet::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        match node.tag_name().name() {
            "title" => {
                diagnostics.insert("FCPXML title clips are not imported; use QiCut caption or text tools after import.".to_owned());
            }
            "transition" | "filter-video" | "filter-audio" | "adjust-transform"
            | "adjust-conform" | "adjust-crop" | "adjust-pan" | "adjust-balance"
            | "adjust-volume" | "adjust-blend" => {
                if node.tag_name().name() == "adjust-transform"
                    && node.children().all(|child| !child.is_element())
                {
                    continue;
                }
                if node.tag_name().name() == "adjust-blend"
                    && node.attribute("amount").is_some()
                    && node.children().next().is_none()
                {
                    continue;
                }
                if node.tag_name().name() == "adjust-volume"
                    && node.attribute("amount").is_some()
                    && node.children().next().is_none()
                {
                    continue;
                }
                diagnostics.insert(format!(
                    "FCPXML <{}> settings are not fully represented in QiCut and were omitted.",
                    node.tag_name().name()
                ));
            }
            _ => {}
        }
    }
    diagnostics
}

fn qicut_fcpxml_read_audio_gain(
    node: &QiCutXmlNode,
    diagnostics: &mut BTreeSet<String>,
) -> Result<f64, String> {
    let mut gain = 1.0;
    for adjustment in node
        .descendants()
        .filter(|child| child.is_element() && child.tag_name().name() == "adjust-volume")
    {
        if adjustment.children().any(|child| child.is_element()) {
            diagnostics.insert(
                "FCPXML animated audio gain was omitted; imported clips use a static gain."
                    .to_owned(),
            );
            continue;
        }
        if let Some(amount) = adjustment.attribute("amount") {
            let decibels = amount
                .strip_suffix("dB")
                .unwrap_or(amount)
                .parse::<f64>()
                .map_err(|_| "FCPXML audio gain amount is invalid".to_owned())?;
            if !decibels.is_finite() || !(-120.0..=24.0).contains(&decibels) {
                return Err("FCPXML audio gain must be between -120 dB and +24 dB".to_owned());
            }
            gain *= 10.0_f64.powf(decibels / 20.0);
        }
    }
    Ok(gain.clamp(0.0, 16.0))
}

fn qicut_fcpxml_primary_media_node(node: &QiCutXmlNode) -> Option<&QiCutXmlNode> {
    if matches!(
        node.tag_name().name(),
        "asset-clip" | "ref-clip" | "audio" | "video"
    ) && node.attribute("ref").is_some()
    {
        return Some(node);
    }
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == "video")
        .or_else(|| {
            node.children()
                .find(|child| child.is_element() && child.tag_name().name() == "asset-clip")
        })
        .or_else(|| {
            node.children()
                .find(|child| child.is_element() && child.tag_name().name() == "audio")
        })
}

fn qicut_track_accepts_asset(
    track_kind: QiCutTrackKind,
    asset_kind: QiCutAssetKind,
    expected: QiCutTrackKind,
) -> bool {
    match asset_kind {
        QiCutAssetKind::Audio => {
            track_kind == QiCutTrackKind::Audio && expected == QiCutTrackKind::Audio
        }
        QiCutAssetKind::Video | QiCutAssetKind::Image => {
            matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                && matches!(expected, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
        }
    }
}

fn qicut_xml_required_attribute<'a>(node: &'a QiCutXmlNode, name: &str) -> Result<&'a str, String> {
    node.attribute(name)
        .ok_or_else(|| format!("FCPXML <{}> is missing '{name}'", node.tag_name().name()))
}

fn qicut_fcpxml_time_attribute(node: &QiCutXmlNode, name: &str) -> Result<u64, String> {
    qicut_fcpxml_parse_time(qicut_xml_required_attribute(node, name)?)
}

fn qicut_fcpxml_parse_time(value: &str) -> Result<u64, String> {
    let value = value
        .strip_suffix('s')
        .ok_or_else(|| format!("invalid FCPXML time value '{value}'"))?;
    if value.contains('/') {
        let (numerator, denominator) = qicut_fcpxml_parse_fraction(value)?;
        let micros = u128::from(numerator)
            .checked_mul(QICUT_FCPXML_MICROSECONDS_PER_SECOND)
            .ok_or_else(|| "FCPXML time value overflows".to_owned())?
            .checked_add(u128::from(denominator) / 2)
            .ok_or_else(|| "FCPXML time value overflows".to_owned())?
            / u128::from(denominator);
        return u64::try_from(micros).map_err(|_| "FCPXML time value overflows".to_owned());
    }
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(format!("invalid FCPXML time value '{value}s'"));
    }
    let seconds = whole
        .parse::<u128>()
        .map_err(|_| "FCPXML time value overflows".to_owned())?;
    let scale = 10_u128.pow(fraction.len() as u32);
    let fractional = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<u128>()
            .map_err(|_| format!("invalid FCPXML time value '{value}s'"))?
            .checked_mul(QICUT_FCPXML_MICROSECONDS_PER_SECOND)
            .ok_or_else(|| "FCPXML time value overflows".to_owned())?
            / scale
    };
    let micros = seconds
        .checked_mul(QICUT_FCPXML_MICROSECONDS_PER_SECOND)
        .and_then(|seconds| seconds.checked_add(fractional))
        .ok_or_else(|| "FCPXML time value overflows".to_owned())?;
    u64::try_from(micros).map_err(|_| "FCPXML time value overflows".to_owned())
}

fn qicut_fcpxml_parse_positive_fraction(value: &str) -> Result<(u32, u32), String> {
    let (numerator, denominator) = qicut_fcpxml_parse_fraction(value)?;
    if numerator == 0 {
        return Err(format!("FCPXML fraction must be positive: '{value}'"));
    }
    Ok((numerator, denominator))
}

fn qicut_fcpxml_parse_fraction(value: &str) -> Result<(u32, u32), String> {
    let (numerator, denominator) = value
        .strip_suffix('s')
        .unwrap_or(value)
        .split_once('/')
        .ok_or_else(|| format!("invalid FCPXML fraction '{value}'"))?;
    let numerator = numerator
        .parse::<u32>()
        .map_err(|_| format!("invalid FCPXML fraction '{value}'"))?;
    let denominator = denominator
        .parse::<u32>()
        .map_err(|_| format!("invalid FCPXML fraction '{value}'"))?;
    if denominator == 0 {
        return Err(format!(
            "FCPXML fraction denominator must be positive: '{value}'"
        ));
    }
    Ok((numerator, denominator))
}

fn qicut_rational_from_u64(numerator: u64, denominator: u64) -> Result<QiCutRational, String> {
    if numerator == 0 || denominator == 0 {
        return Err("FCPXML rational value must be positive".to_owned());
    }
    let divisor = qicut_gcd_u64(numerator, denominator);
    let numerator = numerator / divisor;
    let denominator = denominator / divisor;
    Ok(QiCutRational {
        numerator: u32::try_from(numerator)
            .map_err(|_| "FCPXML rational numerator exceeds QiCut limits".to_owned())?,
        denominator: u32::try_from(denominator)
            .map_err(|_| "FCPXML rational denominator exceeds QiCut limits".to_owned())?,
    })
}

fn qicut_rational_equal(left: QiCutRational, right: QiCutRational) -> bool {
    u64::from(left.numerator) * u64::from(right.denominator)
        == u64::from(right.numerator) * u64::from(left.denominator)
}

fn qicut_gcd_u64(mut left: u64, mut right: u64) -> u64 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left
}

fn qicut_fcpxml_multiply_by_rate(value: u64, rate: QiCutRational) -> Result<u64, String> {
    let numerator = u128::from(value)
        .checked_mul(u128::from(rate.numerator))
        .ok_or_else(|| "FCPXML retimed duration overflows".to_owned())?;
    let denominator = u128::from(rate.denominator);
    let rounded = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "FCPXML retimed duration overflows".to_owned())?
        / denominator;
    u64::try_from(rounded).map_err(|_| "FCPXML retimed duration overflows".to_owned())
}

fn qicut_fcpxml_divide_by_rate(value: u64, rate: QiCutRational) -> Result<u64, String> {
    let numerator = u128::from(value)
        .checked_mul(u128::from(rate.denominator))
        .ok_or_else(|| "FCPXML timeline conversion overflows".to_owned())?;
    let denominator = u128::from(rate.numerator);
    let rounded = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "FCPXML timeline conversion overflows".to_owned())?
        / denominator;
    u64::try_from(rounded).map_err(|_| "FCPXML timeline conversion overflows".to_owned())
}

fn qicut_fcpxml_finite_value(value: &str, field: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("FCPXML {field} is invalid"))?;
    if !parsed.is_finite() {
        return Err(format!("FCPXML {field} must be finite"));
    }
    Ok(parsed)
}

fn qicut_fcpxml_id_prefix_is_valid(value: &str) -> bool {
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

fn qicut_fcpxml_lane_key_is_valid(value: &str) -> bool {
    match value {
        "primary_video" | "primary_audio" => true,
        _ => ["video_lane_", "audio_lane_"].iter().any(|prefix| {
            value
                .strip_prefix(prefix)
                .is_some_and(|lane| lane.parse::<i32>().is_ok_and(|number| number != 0))
        }),
    }
}

fn qicut_xml_parse(xml: &str) -> Result<QiCutXmlNode, String> {
    let bytes = xml.as_bytes();
    if xml
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\t' | '\n' | '\r'))
    {
        return Err("FCPXML contains an invalid control character".to_owned());
    }
    let mut position = usize::from(bytes.starts_with(&[0xEF, 0xBB, 0xBF])) * 3;
    let mut stack = Vec::<QiCutXmlNode>::new();
    let mut root = None;
    let mut node_count = 0_usize;
    while position < bytes.len() {
        if bytes[position] != b'<' {
            let end = bytes[position..]
                .iter()
                .position(|byte| *byte == b'<')
                .map_or(bytes.len(), |offset| position + offset);
            let text = &xml[position..end];
            if stack.is_empty() && !text.trim().is_empty() {
                return Err("text is not allowed outside the FCPXML root element".to_owned());
            }
            qicut_xml_decode_entities(text)?;
            position = end;
            continue;
        }
        if bytes[position..].starts_with(b"<!--") {
            position = qicut_xml_skip_delimited(bytes, position + 4, b"-->", "comment")?;
            continue;
        }
        if bytes[position..].starts_with(b"<?") {
            position =
                qicut_xml_skip_delimited(bytes, position + 2, b"?>", "processing instruction")?;
            continue;
        }
        if bytes[position..].starts_with(b"<![CDATA[") {
            if stack.is_empty() {
                return Err("CDATA is not allowed outside the FCPXML root element".to_owned());
            }
            position = qicut_xml_skip_delimited(bytes, position + 9, b"]]>", "CDATA section")?;
            continue;
        }
        if bytes[position..].starts_with(b"<!DOCTYPE") {
            let tag_end = qicut_xml_find_tag_end(bytes, position + 2)?;
            let declaration = &xml[position + 2..tag_end];
            if !declaration.trim_start().starts_with("DOCTYPE fcpxml")
                || declaration.contains(['[', ']', '<'])
            {
                return Err(
                    "FCPXML supports only a simple fcpxml DOCTYPE without an internal subset"
                        .to_owned(),
                );
            }
            // External identifiers are ignored. The importer never resolves a DTD or entity.
            position = tag_end + 1;
            continue;
        }
        if bytes[position..].starts_with(b"<!") {
            return Err("FCPXML custom declarations are not supported".to_owned());
        }
        let tag_end = qicut_xml_find_tag_end(bytes, position + 1)?;
        let token = &xml[position + 1..tag_end];
        if let Some(closing) = token.strip_prefix('/') {
            let name = closing.trim();
            if !qicut_xml_name_is_valid(name) {
                return Err("FCPXML contains an invalid closing tag".to_owned());
            }
            let node = stack
                .pop()
                .ok_or_else(|| format!("FCPXML closing tag </{name}> has no opening tag"))?;
            if node.name != name {
                return Err(format!(
                    "FCPXML closing tag </{name}> does not match <{}>",
                    node.name
                ));
            }
            qicut_xml_attach_node(node, &mut stack, &mut root)?;
        } else {
            let self_closing = token.trim_end().ends_with('/');
            let token = if self_closing {
                token.trim_end().strip_suffix('/').unwrap_or(token)
            } else {
                token
            };
            let (name, attributes) = qicut_xml_parse_start_tag(token)?;
            node_count = node_count.saturating_add(1);
            if node_count > QICUT_FCPXML_IMPORT_MAX_NODES {
                return Err(format!(
                    "FCPXML exceeds the {QICUT_FCPXML_IMPORT_MAX_NODES}-element limit"
                ));
            }
            let node = QiCutXmlNode {
                name,
                attributes,
                children: Vec::new(),
            };
            if self_closing {
                qicut_xml_attach_node(node, &mut stack, &mut root)?;
            } else {
                if stack.len() >= QICUT_FCPXML_IMPORT_MAX_DEPTH {
                    return Err(format!(
                        "FCPXML exceeds the {QICUT_FCPXML_IMPORT_MAX_DEPTH}-element nesting limit"
                    ));
                }
                stack.push(node);
            }
        }
        position = tag_end + 1;
    }
    if !stack.is_empty() {
        return Err(format!(
            "FCPXML element <{}> was not closed",
            stack.last().map_or("?", |node| node.name.as_str())
        ));
    }
    root.ok_or_else(|| "FCPXML document is empty".to_owned())
}

fn qicut_xml_attach_node(
    node: QiCutXmlNode,
    stack: &mut [QiCutXmlNode],
    root: &mut Option<QiCutXmlNode>,
) -> Result<(), String> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.replace(node).is_some() {
        return Err("FCPXML document contains more than one root element".to_owned());
    }
    Ok(())
}

fn qicut_xml_skip_delimited(
    bytes: &[u8],
    from: usize,
    terminator: &[u8],
    label: &str,
) -> Result<usize, String> {
    let offset = bytes[from..]
        .windows(terminator.len())
        .position(|window| window == terminator)
        .ok_or_else(|| format!("FCPXML {label} is not terminated"))?;
    Ok(from + offset + terminator.len())
}

fn qicut_xml_find_tag_end(bytes: &[u8], from: usize) -> Result<usize, String> {
    let mut quote = None;
    for (offset, byte) in bytes.iter().copied().enumerate().skip(from) {
        match (quote, byte) {
            (None, b'\'' | b'"') => quote = Some(byte),
            (Some(current), value) if current == value => quote = None,
            (None, b'>') => return Ok(offset),
            _ => {}
        }
    }
    Err("FCPXML tag is not terminated".to_owned())
}

fn qicut_xml_parse_start_tag(token: &str) -> Result<(String, BTreeMap<String, String>), String> {
    let mut position = 0_usize;
    let bytes = token.as_bytes();
    while position < bytes.len() && bytes[position].is_ascii_whitespace() {
        position += 1;
    }
    let name_start = position;
    while position < bytes.len() && !bytes[position].is_ascii_whitespace() {
        position += 1;
    }
    let name = &token[name_start..position];
    if !qicut_xml_name_is_valid(name) {
        return Err("FCPXML contains an invalid element name".to_owned());
    }
    let mut attributes = BTreeMap::new();
    while position < bytes.len() {
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        if position == bytes.len() {
            break;
        }
        let attribute_start = position;
        while position < bytes.len()
            && !bytes[position].is_ascii_whitespace()
            && bytes[position] != b'='
        {
            position += 1;
        }
        let attribute_name = &token[attribute_start..position];
        if !qicut_xml_name_is_valid(attribute_name) || attributes.len() >= 128 {
            return Err("FCPXML contains an invalid or excessive attribute list".to_owned());
        }
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        if bytes.get(position) != Some(&b'=') {
            return Err(format!("FCPXML attribute '{attribute_name}' has no value"));
        }
        position += 1;
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        let quote = *bytes
            .get(position)
            .ok_or_else(|| format!("FCPXML attribute '{attribute_name}' has no value"))?;
        if !matches!(quote, b'\'' | b'"') {
            return Err(format!(
                "FCPXML attribute '{attribute_name}' must use a quoted value"
            ));
        }
        position += 1;
        let value_start = position;
        while position < bytes.len() && bytes[position] != quote {
            position += 1;
        }
        if position == bytes.len() {
            return Err(format!(
                "FCPXML attribute '{attribute_name}' has an unterminated value"
            ));
        }
        let raw_value = &token[value_start..position];
        if raw_value.len() > 8_192 {
            return Err(format!(
                "FCPXML attribute '{attribute_name}' exceeds 8192 bytes"
            ));
        }
        position += 1;
        let value = qicut_xml_decode_entities(raw_value)?;
        if attributes
            .insert(attribute_name.to_owned(), value)
            .is_some()
        {
            return Err(format!(
                "FCPXML element <{name}> repeats attribute '{attribute_name}'"
            ));
        }
    }
    Ok((name.to_owned(), attributes))
}

fn qicut_xml_name_is_valid(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b':'))
        && bytes
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':' | b'-' | b'.'))
}

fn qicut_xml_decode_entities(value: &str) -> Result<String, String> {
    let mut output = String::with_capacity(value.len());
    let mut remaining = value;
    while let Some(index) = remaining.find('&') {
        output.push_str(&remaining[..index]);
        let entity_start = index + 1;
        let entity_end = remaining[entity_start..]
            .find(';')
            .map(|offset| entity_start + offset)
            .ok_or_else(|| "FCPXML contains an unterminated entity reference".to_owned())?;
        let entity = &remaining[entity_start..entity_end];
        let decoded = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ if entity.starts_with("#x") => {
                let codepoint = u32::from_str_radix(&entity[2..], 16)
                    .map_err(|_| "FCPXML has an invalid numeric entity".to_owned())?;
                char::from_u32(codepoint)
                    .ok_or_else(|| "FCPXML has an invalid numeric entity".to_owned())?
            }
            _ if entity.starts_with('#') => {
                let codepoint = entity[1..]
                    .parse::<u32>()
                    .map_err(|_| "FCPXML has an invalid numeric entity".to_owned())?;
                char::from_u32(codepoint)
                    .ok_or_else(|| "FCPXML has an invalid numeric entity".to_owned())?
            }
            _ => return Err("FCPXML custom entities are not supported".to_owned()),
        };
        if decoded.is_control() && !matches!(decoded, '\t' | '\n' | '\r') {
            return Err("FCPXML contains an invalid control character".to_owned());
        }
        output.push(decoded);
        remaining = &remaining[entity_end + 1..];
    }
    output.push_str(remaining);
    Ok(output)
}

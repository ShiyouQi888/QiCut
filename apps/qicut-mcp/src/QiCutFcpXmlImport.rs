//! Bounded, browser-free import of linked Final Cut Pro XML timelines.

use std::collections::{BTreeMap, BTreeSet};

use qicut_core::QiCutTrackTransitionBatch;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutAsset, QiCutAssetKind, QiCutCaptionCue,
    QiCutClip, QiCutClipSource, QiCutClipVisual, QiCutEasing, QiCutKeyframe, QiCutProject,
    QiCutRational, QiCutTimelineTransitionKind, QiCutTrack, QiCutTrackKind, QiCutValue,
};
#[derive(Debug)]
struct QiCutXmlNode {
    name: String,
    attributes: BTreeMap<String, String>,
    text: String,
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
const QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS: usize = 999;
const QICUT_FCPXML_IMPORT_MAX_NODES: usize = 40_000;
const QICUT_FCPXML_IMPORT_MAX_DEPTH: usize = 128;
const QICUT_FCPXML_MICROSECONDS_PER_SECOND: u128 = 1_000_000;

#[derive(Debug)]
pub struct QiCutFcpxmlTrackBatch {
    pub track_id: String,
    pub clips: Vec<QiCutClip>,
}

#[derive(Debug)]
pub struct QiCutFcpxmlCaptionBatch {
    pub track_id: String,
    pub captions: Vec<QiCutCaptionCue>,
    pub styles: Vec<String>,
}

#[derive(Debug)]
pub struct QiCutFcpxmlImport {
    pub batches: Vec<QiCutFcpxmlTrackBatch>,
    pub caption_batches: Vec<QiCutFcpxmlCaptionBatch>,
    pub transitions: Vec<QiCutTrackTransitionBatch>,
    pub diagnostics: Vec<String>,
    pub frame_rate: QiCutRational,
    pub imported_clip_count: usize,
    pub imported_caption_count: usize,
    pub imported_transition_count: usize,
}

struct QiCutFcpxmlPendingTransition {
    transition_id: String,
    kind: QiCutTimelineTransitionKind,
    outgoing_clip_id: String,
    cut_us: u64,
    duration_us: u64,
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
    let mut title_track_id = None::<String>;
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
        if lane_key == "titles" {
            if track.kind != QiCutTrackKind::Captions {
                return Err(format!(
                    "FCPXML titles must map to a captions track, not '{}'",
                    track.name
                ));
            }
            title_track_id = Some(track.id.clone());
        } else {
            if track.kind == QiCutTrackKind::Captions {
                return Err(format!(
                    "FCPXML media lane '{lane_key}' cannot map to captions track '{}'",
                    track.name
                ));
            }
            destination_tracks.insert(lane_key.clone(), track);
        }
    }

    let spine = xml_sequence
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "spine")
        .ok_or_else(|| "FCPXML sequence has no <spine>".to_owned())?;
    let mut clips_by_track = BTreeMap::<String, Vec<QiCutClip>>::new();
    let mut captions_by_track = BTreeMap::<String, QiCutFcpxmlCaptionBatch>::new();
    let mut used_lane_keys = BTreeSet::<String>::new();
    let mut diagnostics = BTreeSet::<String>::new();
    let mut next_clip_number = 1_usize;
    let mut used_title_track = false;
    let mut previous_primary_picture_clip_id = None::<String>;
    let mut previous_primary_audio_clip_id = None::<String>;
    let mut pending_transition = None::<QiCutFcpxmlPendingTransition>;
    let mut transitions = Vec::<QiCutTrackTransitionBatch>::new();
    let mut transition_clip_ids = BTreeSet::<String>::new();
    let mut next_transition_number = 1_usize;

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
                    if let Some(pending) = pending_transition.take() {
                        qicut_fcpxml_complete_pending_transition(
                            pending,
                            qicut_fcpxml_primary_asset_kind(item, &resolved_assets),
                            &clip,
                            &clips_by_track,
                            &mut transition_clip_ids,
                            &mut transitions,
                            &mut diagnostics,
                        );
                    }
                    match qicut_fcpxml_primary_asset_kind(item, &resolved_assets) {
                        Some(QiCutAssetKind::Audio) => {
                            previous_primary_audio_clip_id = Some(clip.id.clone());
                        }
                        Some(QiCutAssetKind::Video | QiCutAssetKind::Image) => {
                            previous_primary_picture_clip_id = Some(clip.id.clone());
                        }
                        None => {}
                    }
                    clips_by_track.entry(track_id).or_default().push(clip);
                } else if pending_transition.take().is_some() {
                    diagnostics.insert(
                        "FCPXML transition had no importable incoming media clip and was omitted."
                            .to_owned(),
                    );
                }
                qicut_fcpxml_import_connections(
                    item,
                    timing,
                    sequence,
                    clip_id_prefix,
                    title_track_id.as_deref(),
                    &mut next_clip_number,
                    (sequence.width, sequence.height),
                    &resolved_assets,
                    &destination_tracks,
                    &mut used_lane_keys,
                    &mut clips_by_track,
                    &mut captions_by_track,
                    &mut used_title_track,
                    &mut diagnostics,
                )?;
            }
            "gap" => {
                if pending_transition.take().is_some() {
                    diagnostics.insert(
                        "FCPXML transition was followed by a gap instead of an adjacent media clip and was omitted."
                            .to_owned(),
                    );
                }
                previous_primary_picture_clip_id = None;
                previous_primary_audio_clip_id = None;
                let timing = qicut_fcpxml_read_timing(item, None)?;
                qicut_fcpxml_import_connections(
                    item,
                    timing,
                    sequence,
                    clip_id_prefix,
                    title_track_id.as_deref(),
                    &mut next_clip_number,
                    (sequence.width, sequence.height),
                    &resolved_assets,
                    &destination_tracks,
                    &mut used_lane_keys,
                    &mut clips_by_track,
                    &mut captions_by_track,
                    &mut used_title_track,
                    &mut diagnostics,
                )?;
            }
            "transition" => {
                if pending_transition.take().is_some() {
                    diagnostics.insert(
                        "FCPXML transition had no incoming clip before another transition and was omitted."
                            .to_owned(),
                    );
                }
                let Some(kind) = qicut_fcpxml_transition_kind(&root, item) else {
                    let name = qicut_fcpxml_transition_name(&root, item).unwrap_or("unnamed");
                    diagnostics.insert(format!(
                        "FCPXML transition '{name}' is not a supported dissolve or crossfade and was omitted."
                    ));
                    continue;
                };
                let duration_us = qicut_fcpxml_time_attribute(item, "duration")?;
                if duration_us == 0 || duration_us > 60_000_000 {
                    diagnostics.insert(
                        "FCPXML transition duration must be in the supported 1us..=60s range; the transition was omitted."
                            .to_owned(),
                    );
                    continue;
                }
                let offset_us = qicut_fcpxml_time_attribute(item, "offset")?;
                let cut_us = offset_us
                    .checked_add(duration_us / 2)
                    .ok_or_else(|| "FCPXML transition cut time overflows".to_owned())?;
                let outgoing_clip_id = match kind {
                    QiCutTimelineTransitionKind::Dissolve => {
                        previous_primary_picture_clip_id.as_deref()
                    }
                    QiCutTimelineTransitionKind::Crossfade => {
                        previous_primary_audio_clip_id.as_deref()
                    }
                    _ => None,
                };
                let Some(outgoing_clip_id) = outgoing_clip_id else {
                    diagnostics.insert(
                        "FCPXML transition had no preceding picture/audio clip of a compatible type and was omitted."
                            .to_owned(),
                    );
                    continue;
                };
                let transition_id =
                    qicut_fcpxml_transition_id(clip_id_prefix, next_transition_number);
                next_transition_number = next_transition_number.saturating_add(1);
                pending_transition = Some(QiCutFcpxmlPendingTransition {
                    transition_id,
                    kind,
                    outgoing_clip_id: outgoing_clip_id.to_owned(),
                    cut_us,
                    duration_us,
                });
            }
            "title" => {
                let title_number = next_clip_number;
                next_clip_number = next_clip_number.saturating_add(1);
                qicut_fcpxml_store_title(
                    item,
                    qicut_fcpxml_read_timing(item, None)?,
                    sequence,
                    clip_id_prefix,
                    title_number,
                    title_track_id.as_deref(),
                    &mut captions_by_track,
                    &mut used_title_track,
                    &mut diagnostics,
                )?;
            }
            name => {
                if pending_transition.take().is_some() {
                    diagnostics.insert(format!(
                        "FCPXML transition was followed by unsupported spine element <{name}> and was omitted."
                    ));
                }
                previous_primary_picture_clip_id = None;
                previous_primary_audio_clip_id = None;
                diagnostics.insert(format!("FCPXML spine element <{name}> is not imported."));
            }
        }
        if next_clip_number > QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS + 1 {
            return Err(format!(
                "FCPXML import exceeds the {QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS}-timeline-item limit"
            ));
        }
    }

    if pending_transition.is_some() {
        diagnostics.insert(
            "FCPXML transition has no following compatible media clip and was omitted.".to_owned(),
        );
    }

    for lane_key in &used_lane_keys {
        if !track_map.contains_key(lane_key) {
            return Err(format!(
                "FCPXML lane '{lane_key}' needs a destination track in track_map"
            ));
        }
    }
    for lane_key in track_map.keys() {
        if lane_key == "titles" {
            if !used_title_track {
                diagnostics.insert(
                    "track_map contains a titles mapping but no title cue could be imported."
                        .to_owned(),
                );
            }
        } else if !used_lane_keys.contains(lane_key) {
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
    if clips_by_track.is_empty() && captions_by_track.is_empty() {
        return Err("FCPXML sequence contains no importable media clips or titles".to_owned());
    }
    let mut batches = Vec::with_capacity(clips_by_track.len());
    let mut imported_clip_count = 0_usize;
    for (track_id, clips) in clips_by_track {
        imported_clip_count += clips.len();
        batches.push(QiCutFcpxmlTrackBatch { track_id, clips });
    }
    if imported_clip_count > QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS {
        return Err(format!(
            "FCPXML import exceeds the {QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS}-timeline-item limit"
        ));
    }
    let caption_batches = captions_by_track.into_values().collect::<Vec<_>>();
    let imported_caption_count = caption_batches
        .iter()
        .map(|batch| batch.captions.len())
        .sum::<usize>();
    let imported_transition_count = transitions.len();
    if imported_clip_count.saturating_add(imported_caption_count)
        > QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS
    {
        return Err(format!(
            "FCPXML import exceeds the {QICUT_FCPXML_IMPORT_MAX_TIMELINE_ITEMS}-timeline-item limit"
        ));
    }
    diagnostics.extend(qicut_fcpxml_global_diagnostics(&root));
    Ok(QiCutFcpxmlImport {
        batches,
        caption_batches,
        transitions,
        diagnostics: diagnostics.into_iter().collect(),
        frame_rate,
        imported_clip_count,
        imported_caption_count,
        imported_transition_count,
    })
}

fn qicut_fcpxml_primary_asset_kind(
    item: &QiCutXmlNode,
    resolved_assets: &BTreeMap<String, QiCutFcpxmlResolvedAsset<'_>>,
) -> Option<QiCutAssetKind> {
    let media_node = qicut_fcpxml_primary_media_node(item)?;
    let resource_id = media_node.attribute("ref")?;
    resolved_assets
        .get(resource_id)
        .map(|resolved| resolved.asset.kind)
}

fn qicut_fcpxml_complete_pending_transition(
    pending: QiCutFcpxmlPendingTransition,
    incoming_asset_kind: Option<QiCutAssetKind>,
    incoming: &QiCutClip,
    imported_clips: &BTreeMap<String, Vec<QiCutClip>>,
    used_clip_ids: &mut BTreeSet<String>,
    transitions: &mut Vec<QiCutTrackTransitionBatch>,
    diagnostics: &mut BTreeSet<String>,
) {
    let compatible_asset_kind = match pending.kind {
        QiCutTimelineTransitionKind::Dissolve => {
            matches!(
                incoming_asset_kind,
                Some(QiCutAssetKind::Video | QiCutAssetKind::Image)
            )
        }
        QiCutTimelineTransitionKind::Crossfade => {
            incoming_asset_kind == Some(QiCutAssetKind::Audio)
        }
        _ => false,
    };
    let outgoing = imported_clips
        .values()
        .flat_map(|clips| clips.iter())
        .find(|clip| clip.id == pending.outgoing_clip_id);
    let outgoing_end_us = outgoing.and_then(|clip| {
        clip.timeline_duration_us()
            .and_then(|duration| clip.start_us.checked_add(duration))
    });
    if !compatible_asset_kind || outgoing_end_us != Some(incoming.start_us) {
        diagnostics.insert(
            "FCPXML transition does not join adjacent clips of a compatible media type and was omitted."
                .to_owned(),
        );
        return;
    }
    if pending.cut_us.abs_diff(incoming.start_us) > 1 {
        diagnostics.insert(
            "FCPXML transition time does not align to its adjacent clip cut and was omitted."
                .to_owned(),
        );
        return;
    }
    if used_clip_ids.contains(&pending.outgoing_clip_id) || used_clip_ids.contains(&incoming.id) {
        diagnostics.insert(
            "FCPXML transition reuses a clip that already participates in an imported transition; the later transition was omitted."
                .to_owned(),
        );
        return;
    }
    used_clip_ids.insert(pending.outgoing_clip_id.clone());
    used_clip_ids.insert(incoming.id.clone());
    transitions.push(QiCutTrackTransitionBatch {
        transition_id: pending.transition_id,
        kind: pending.kind,
        first_clip_id: pending.outgoing_clip_id,
        second_clip_id: incoming.id.clone(),
        duration_us: pending.duration_us,
    });
}

fn qicut_fcpxml_transition_name<'a>(
    root: &'a QiCutXmlNode,
    transition: &'a QiCutXmlNode,
) -> Option<&'a str> {
    transition.attribute("name").or_else(|| {
        let reference = transition.attribute("ref")?;
        root.descendants()
            .find(|node| node.attribute("id") == Some(reference))
            .and_then(|node| node.attribute("name"))
    })
}

fn qicut_fcpxml_transition_kind(
    root: &QiCutXmlNode,
    transition: &QiCutXmlNode,
) -> Option<QiCutTimelineTransitionKind> {
    let name = qicut_fcpxml_transition_name(root, transition)?.to_ascii_lowercase();
    if name.trim() == "dissolve" || name.contains("cross dissolve") {
        Some(QiCutTimelineTransitionKind::Dissolve)
    } else if name.contains("crossfade") || name.contains("cross fade") {
        Some(QiCutTimelineTransitionKind::Crossfade)
    } else {
        None
    }
}

fn qicut_fcpxml_transition_id(clip_id_prefix: &str, number: usize) -> String {
    let bounded_prefix = clip_id_prefix.chars().take(100).collect::<String>();
    format!("{bounded_prefix}-tr{number:04}")
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_import_connections(
    parent: &QiCutXmlNode,
    parent_timing: QiCutFcpxmlTiming,
    sequence: &qicut_project::QiCutSequence,
    clip_id_prefix: &str,
    title_track_id: Option<&str>,
    next_clip_number: &mut usize,
    sequence_dimensions: (u32, u32),
    resolved_assets: &BTreeMap<String, QiCutFcpxmlResolvedAsset<'_>>,
    destination_tracks: &BTreeMap<String, &QiCutTrack>,
    used_lane_keys: &mut BTreeSet<String>,
    clips_by_track: &mut BTreeMap<String, Vec<QiCutClip>>,
    captions_by_track: &mut BTreeMap<String, QiCutFcpxmlCaptionBatch>,
    used_title_track: &mut bool,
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
        if name == "title" {
            let title_number = *next_clip_number;
            *next_clip_number = (*next_clip_number).saturating_add(1);
            let Some(title_track_id) = title_track_id else {
                diagnostics.insert(
                    "FCPXML title clips were skipped because track_map has no 'titles' mapping to an enabled captions track.".to_owned(),
                );
                continue;
            };
            let timing =
                qicut_fcpxml_connected_timing(connection, parent_timing, parent_source_start)?;
            qicut_fcpxml_store_title(
                connection,
                timing,
                sequence,
                clip_id_prefix,
                title_number,
                Some(title_track_id),
                captions_by_track,
                used_title_track,
                diagnostics,
            )?;
            continue;
        }
        if !matches!(name, "clip" | "asset-clip" | "ref-clip" | "audio" | "video") {
            diagnostics.insert(format!(
                "FCPXML connected element <{name}> on lane {lane_number} is not imported."
            ));
            continue;
        }
        let timing = qicut_fcpxml_connected_timing(connection, parent_timing, parent_source_start)?;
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

fn qicut_fcpxml_connected_timing(
    connection: &QiCutXmlNode,
    parent_timing: QiCutFcpxmlTiming,
    parent_source_start: u64,
) -> Result<QiCutFcpxmlTiming, String> {
    let offset = qicut_fcpxml_time_attribute(connection, "offset")?;
    let source_delta = offset
        .checked_sub(parent_source_start)
        .ok_or_else(|| "FCPXML connected item offset precedes its parent segment".to_owned())?;
    let timeline_delta = qicut_fcpxml_divide_by_rate(source_delta, parent_timing.playback_rate)?;
    let timeline_start_us = parent_timing
        .timeline_start_us
        .checked_add(timeline_delta)
        .ok_or_else(|| "FCPXML connected item timeline start overflows".to_owned())?;
    qicut_fcpxml_read_timing(connection, Some((timeline_start_us, parent_timing.enabled)))
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_store_title(
    title: &QiCutXmlNode,
    timing: QiCutFcpxmlTiming,
    sequence: &qicut_project::QiCutSequence,
    clip_id_prefix: &str,
    title_number: usize,
    title_track_id: Option<&str>,
    captions_by_track: &mut BTreeMap<String, QiCutFcpxmlCaptionBatch>,
    used_title_track: &mut bool,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let Some(track_id) = title_track_id else {
        diagnostics.insert(
            "FCPXML title clips were skipped because track_map has no 'titles' mapping to an enabled captions track.".to_owned(),
        );
        return Ok(());
    };
    if let Some((caption, styles)) = qicut_fcpxml_import_title(
        title,
        timing,
        sequence,
        clip_id_prefix,
        title_number,
        diagnostics,
    )? {
        let batch = captions_by_track
            .entry(track_id.to_owned())
            .or_insert_with(|| QiCutFcpxmlCaptionBatch {
                track_id: track_id.to_owned(),
                captions: Vec::new(),
                styles: Vec::new(),
            });
        batch.captions.push(caption);
        for style in styles {
            if !batch.styles.contains(&style) {
                batch.styles.push(style);
            }
        }
        *used_title_track = true;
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
    let mut animations = Vec::new();
    if asset.kind != QiCutAssetKind::Audio {
        qicut_fcpxml_apply_transform(
            item,
            &mut visual,
            resolved.source_dimensions,
            sequence_dimensions,
            &timing,
            &mut animations,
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
    if asset.kind != QiCutAssetKind::Audio {
        qicut_fcpxml_read_opacity_keys(item, &timing, &mut animations, diagnostics)?;
    }
    let audio_pan = if asset.kind == QiCutAssetKind::Image {
        let mut image_pan_animations = Vec::new();
        if qicut_fcpxml_read_audio_pan(item, &timing, &mut image_pan_animations, diagnostics)?.abs()
            > f64::EPSILON
            || !image_pan_animations.is_empty()
        {
            diagnostics.insert(
                "FCPXML pan on an image clip has no audio stream and was omitted.".to_owned(),
            );
        }
        0.0
    } else {
        qicut_fcpxml_read_audio_pan(item, &timing, &mut animations, diagnostics)?
    };
    let (audio_gain, audio_fade_in_us, audio_fade_out_us) = match asset.kind {
        QiCutAssetKind::Audio => qicut_fcpxml_read_audio_gain(item, &timing, diagnostics)?,
        QiCutAssetKind::Video => item
            .descendants()
            .find(|child| {
                child.is_element()
                    && child.tag_name().name() == "audio"
                    && child.attribute("ref") == Some(resource_id)
            })
            .map(|audio| qicut_fcpxml_read_audio_gain(audio, &timing, diagnostics))
            .transpose()?
            .unwrap_or((1.0, 0, 0)),
        QiCutAssetKind::Image => (1.0, 0, 0),
    };
    let clip = QiCutClip {
        id,
        link_group_id: None,
        source: QiCutClipSource::Asset {
            asset_id: asset.id.clone(),
        },
        start_us: timing.timeline_start_us,
        source_in_us: timing.source_in_us,
        source_out_us,
        playback_rate: timing.playback_rate,
        enabled: timing.enabled,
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
    timing: &QiCutFcpxmlTiming,
    animations: &mut Vec<QiCutAnimationTrack>,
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
    let source_end = timing
        .source_in_us
        .checked_add(qicut_fcpxml_multiply_by_rate(
            timing.duration_us,
            timing.playback_rate,
        )?)
        .ok_or_else(|| "FCPXML transform source range overflows".to_owned())?;
    for parameter in transform
        .children()
        .filter(|child| child.tag_name().name() == "param")
    {
        let property = match parameter.attribute("name") {
            Some("position") => QiCutAnimatedProperty::Position,
            Some("scale") => QiCutAnimatedProperty::Scale,
            Some("rotation") => QiCutAnimatedProperty::RotationDeg,
            _ => {
                diagnostics.insert(
                    "FCPXML transform contains an unsupported animated parameter.".to_owned(),
                );
                continue;
            }
        };
        let mut keys = BTreeMap::new();
        for key in parameter
            .descendants()
            .filter(|child| child.tag_name().name() == "keyframe")
        {
            let time = qicut_fcpxml_time_attribute(key, "time")?;
            if time < timing.source_in_us || time > source_end {
                diagnostics.insert(
                    "FCPXML transform keyframes outside the clip source range were omitted."
                        .to_owned(),
                );
                continue;
            }
            if key
                .attribute("interp")
                .is_some_and(|interp| interp != "linear")
            {
                diagnostics.insert(
                    "FCPXML transform keyframe interpolation was mapped to linear.".to_owned(),
                );
            }
            let raw = qicut_xml_required_attribute(key, "value")?;
            let value = match property {
                QiCutAnimatedProperty::Position => {
                    let (x, y) = qicut_fcpxml_parse_pair_attribute(
                        Some(raw),
                        "position keyframe",
                        (0.0, 0.0),
                    )?;
                    QiCutValue::Vector2 {
                        x: f64::from(sequence_dimensions.0) / 2.0 + x - f64::from(width_px) / 2.0,
                        y: f64::from(sequence_dimensions.1) / 2.0 - y - f64::from(height_px) / 2.0,
                    }
                }
                QiCutAnimatedProperty::Scale => {
                    let (x, y) =
                        qicut_fcpxml_parse_pair_attribute(Some(raw), "scale keyframe", (1.0, 1.0))?;
                    if x <= 0.0 || y <= 0.0 {
                        return Err("FCPXML scale keyframes must be positive".to_owned());
                    }
                    QiCutValue::Vector2 {
                        x: x / scale.0,
                        y: y / scale.1,
                    }
                }
                _ => QiCutValue::Scalar {
                    value: qicut_fcpxml_finite_value(raw, "rotation keyframe")?,
                },
            };
            let at_us =
                qicut_fcpxml_divide_by_rate(time - timing.source_in_us, timing.playback_rate)?;
            keys.insert(at_us, value);
            if keys.len() > 2048 {
                return Err("FCPXML transform exceeds 2048 keyframes per property".to_owned());
            }
        }
        if !keys.is_empty() {
            if animations.iter().any(|track| track.property == property) {
                diagnostics.insert("Duplicate FCPXML transform animation was omitted.".to_owned());
                continue;
            }
            animations.push(QiCutAnimationTrack {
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

fn qicut_fcpxml_import_title(
    title: &QiCutXmlNode,
    timing: QiCutFcpxmlTiming,
    sequence: &qicut_project::QiCutSequence,
    clip_id_prefix: &str,
    title_number: usize,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Option<(QiCutCaptionCue, Vec<String>)>, String> {
    if !timing.enabled {
        diagnostics.insert(format!(
            "Disabled FCPXML title {} was omitted because QiCut caption cues do not have an enabled state.",
            title_number
        ));
        return Ok(None);
    }
    let Some(text_node) = title
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "text")
    else {
        diagnostics.insert(format!(
            "FCPXML title {} has no text payload and was omitted.",
            title_number
        ));
        return Ok(None);
    };
    let text_runs = text_node
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "text-style")
        .collect::<Vec<_>>();
    let text = if text_runs.is_empty() {
        text_node.text.trim().to_owned()
    } else {
        text_runs
            .iter()
            .map(|node| node.text.as_str())
            .collect::<String>()
    };
    if text.trim().is_empty() {
        diagnostics.insert(format!(
            "FCPXML title {} has empty text and was omitted.",
            title_number
        ));
        return Ok(None);
    }
    if text.chars().count() > 16_384 {
        diagnostics.insert(format!(
            "FCPXML title {} exceeds QiCut's 16,384-character cue limit and was omitted.",
            title_number
        ));
        return Ok(None);
    }
    if text_runs.len() > 1 {
        diagnostics.insert(format!(
            "FCPXML title {} uses multiple inline text styles; its text was imported with the first run's style.",
            title_number
        ));
    }

    let end_us = timing
        .timeline_start_us
        .checked_add(timing.duration_us)
        .ok_or_else(|| "FCPXML title end time overflows".to_owned())?;
    let webvtt_id = format!("qicut-fcpxml-title-{title_number:04}");
    let style_node = qicut_fcpxml_title_style_node(title, &text_runs);
    let styles = qicut_fcpxml_title_css_style(style_node, &webvtt_id, title_number, diagnostics);
    let settings = qicut_fcpxml_title_settings(
        title,
        style_node,
        sequence.width,
        sequence.height,
        title_number,
        diagnostics,
    )?;
    let cue = QiCutCaptionCue {
        id: format!("{clip_id_prefix}-t{title_number:04}"),
        webvtt_id: Some(webvtt_id),
        start_us: timing.timeline_start_us,
        end_us,
        text,
        settings,
    };
    Ok(Some((cue, styles)))
}

fn qicut_fcpxml_title_style_node<'a>(
    title: &'a QiCutXmlNode,
    text_runs: &[&'a QiCutXmlNode],
) -> Option<&'a QiCutXmlNode> {
    let style_reference = text_runs.first()?.attribute("ref")?;
    title
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "text-style-def"
                && node.attribute("id") == Some(style_reference)
        })?
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "text-style")
}

fn qicut_fcpxml_title_css_style(
    style_node: Option<&QiCutXmlNode>,
    webvtt_id: &str,
    title_number: usize,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<String> {
    let Some(style_node) = style_node else {
        diagnostics.insert(format!(
            "FCPXML title {} has no resolvable text-style definition; its text uses the caption track default style.",
            title_number
        ));
        return Vec::new();
    };
    let mut declarations = Vec::new();
    if let Some(font) = style_node.attribute("font") {
        let font = font.trim();
        if !font.is_empty()
            && font.len() <= 128
            && font
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b" _-".contains(&byte))
        {
            declarations.push(format!("font-family: \"{font}\""));
        } else {
            diagnostics.insert(format!(
                "FCPXML title {} font family was not imported because it contains unsupported characters.",
                title_number
            ));
        }
    }
    if let Some(value) = style_node.attribute("fontSize") {
        match value.parse::<f64>() {
            Ok(font_size) if font_size.is_finite() && (1.0..=512.0).contains(&font_size) => {
                declarations.push(format!("font-size: {font_size:.3}px"));
            }
            _ => {
                diagnostics.insert(format!(
                    "FCPXML title {} font size is invalid or outside QiCut's 1..=512 px range.",
                    title_number
                ));
            }
        }
    }
    if let Some(value) = style_node.attribute("fontColor") {
        if let Some(color) = qicut_fcpxml_color_css(value) {
            declarations.push(format!("color: {color}"));
        } else {
            diagnostics.insert(format!(
                "FCPXML title {} font color could not be represented as a CSS color.",
                title_number
            ));
        }
    }
    let stroke_width = style_node
        .attribute("strokeWidth")
        .and_then(|value| value.parse::<f64>().ok());
    let stroke_color = style_node
        .attribute("strokeColor")
        .and_then(qicut_fcpxml_color_css);
    if style_node.attribute("strokeWidth").is_some()
        || style_node.attribute("strokeColor").is_some()
    {
        match (stroke_width, stroke_color) {
            (Some(width), Some(color)) if width.is_finite() && width.abs() > 0.0 => {
                declarations.push(format!(
                    "text-shadow: 0px 0px {:.2}px {color}",
                    width.abs().min(16.0)
                ));
                diagnostics.insert(format!(
                    "FCPXML title {} stroke was approximated with a CSS text shadow.",
                    title_number
                ));
            }
            (Some(0.0), _) => {}
            _ => {
                diagnostics.insert(format!(
                    "FCPXML title {} stroke settings were not imported because the width or color is unsupported.",
                    title_number
                ));
            }
        }
    }
    if style_node.attribute("shadowBlurRadius").is_some()
        || style_node.attribute("shadowOffset").is_some()
        || style_node.attribute("shadowColor").is_some()
    {
        diagnostics.insert(format!(
            "FCPXML title {} drop-shadow settings were not independently preserved.",
            title_number
        ));
    }
    if declarations.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "::cue(#{webvtt_id}) {{ {} }}",
            declarations.join("; ")
        )]
    }
}

fn qicut_fcpxml_color_css(value: &str) -> Option<String> {
    let channels = value
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|channel| !channel.is_empty())
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if !matches!(channels.len(), 3 | 4)
        || channels
            .iter()
            .any(|channel| !channel.is_finite() || !(0.0..=1.0).contains(channel))
    {
        return None;
    }
    let red = (channels[0] * 255.0).round() as u8;
    let green = (channels[1] * 255.0).round() as u8;
    let blue = (channels[2] * 255.0).round() as u8;
    let alpha = channels.get(3).copied().unwrap_or(1.0);
    Some(format!("rgba({red},{green},{blue},{alpha:.3})"))
}

fn qicut_fcpxml_title_settings(
    title: &QiCutXmlNode,
    style_node: Option<&QiCutXmlNode>,
    width: u32,
    height: u32,
    title_number: usize,
    diagnostics: &mut BTreeSet<String>,
) -> Result<String, String> {
    let transform = title
        .children()
        .find(|node| node.is_element() && node.tag_name().name() == "adjust-transform");
    let (position_x, position_y) =
        if let Some(position) = transform.and_then(|node| node.attribute("position")) {
            let values = position.split_ascii_whitespace().collect::<Vec<_>>();
            if values.len() != 2 {
                diagnostics.insert(format!(
                    "FCPXML title {} has a non-2D position and was centered approximately.",
                    title_number
                ));
                (0.0, 0.0)
            } else {
                (
                    qicut_fcpxml_finite_value(values[0], "title position x")?,
                    qicut_fcpxml_finite_value(values[1], "title position y")?,
                )
            }
        } else {
            (0.0, 0.0)
        };
    let non_identity_scale = transform
        .and_then(|node| node.attribute("scale"))
        .is_some_and(|value| {
            let values = value.split_ascii_whitespace().collect::<Vec<_>>();
            values.len() != 2
                || values[0]
                    .parse::<f64>()
                    .map_or(true, |scale| (scale - 1.0).abs() > 1e-6)
                || values[1]
                    .parse::<f64>()
                    .map_or(true, |scale| (scale - 1.0).abs() > 1e-6)
        });
    let nonzero_rotation = transform
        .and_then(|node| node.attribute("rotation"))
        .and_then(|value| value.parse::<f64>().ok())
        .is_some_and(|rotation| rotation.abs() > 1e-6);
    if non_identity_scale || nonzero_rotation {
        diagnostics.insert(format!(
            "FCPXML title {} scale or rotation was omitted when converting it to a caption cue.",
            title_number
        ));
    }
    let raw_position = 50.0 + position_x * 100.0 / f64::from(width.max(1));
    let raw_line = 50.0 - position_y * 100.0 / f64::from(height.max(1));
    let position = raw_position.clamp(0.0, 100.0);
    let line = raw_line.clamp(0.0, 100.0);
    if (raw_position - position).abs() > 1e-6 || (raw_line - line).abs() > 1e-6 {
        diagnostics.insert(format!(
            "FCPXML title {} position was clamped to the WebVTT safe area.",
            title_number
        ));
    }
    let alignment = style_node
        .and_then(|node| node.attribute("alignment"))
        .filter(|value| matches!(*value, "left" | "center" | "right"))
        .unwrap_or("center");
    if alignment != "center" {
        diagnostics.insert(format!(
            "FCPXML title {} non-centered alignment was mapped to WebVTT cue alignment.",
            title_number
        ));
    }
    Ok(format!(
        "line:{line:.2}%,center position:{position:.2}% align:{alignment} size:100%"
    ))
}

fn qicut_fcpxml_global_diagnostics(root: &QiCutXmlNode) -> BTreeSet<String> {
    let mut diagnostics = BTreeSet::new();
    for node in root.descendants().filter(|node| node.is_element()) {
        match node.tag_name().name() {
            "filter-video" | "filter-audio" | "adjust-transform" | "adjust-conform"
            | "adjust-crop" | "adjust-pan" | "adjust-balance" | "adjust-volume"
            | "adjust-panner" | "adjust-blend" => {
                if node.tag_name().name() == "adjust-transform"
                    && node.children().all(|child| {
                        child.tag_name().name() == "param"
                            && matches!(
                                child.attribute("name"),
                                Some("position" | "scale" | "rotation")
                            )
                    })
                {
                    continue;
                }
                if node.tag_name().name() == "adjust-blend"
                    && node.children().all(|child| {
                        child.tag_name().name() == "param"
                            && child.attribute("name") == Some("amount")
                    })
                    && (node.attribute("amount").is_some() || node.children().next().is_some())
                {
                    continue;
                }
                if node.tag_name().name() == "adjust-volume"
                    && (node.attribute("amount").is_some() || node.children().next().is_some())
                    && node.children().all(|child| {
                        child.tag_name().name() == "param"
                            && child.attribute("name") == Some("amount")
                    })
                {
                    continue;
                }
                if node.tag_name().name() == "adjust-panner"
                    && node.attribute("mode") == Some("1")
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

fn qicut_fcpxml_read_opacity_keys(
    item: &QiCutXmlNode,
    timing: &QiCutFcpxmlTiming,
    animations: &mut Vec<QiCutAnimationTrack>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let Some(adjustment) = item
        .descendants()
        .find(|node| node.tag_name().name() == "adjust-blend")
    else {
        return Ok(());
    };
    let Some(animation) = adjustment
        .descendants()
        .find(|node| node.tag_name().name() == "keyframeAnimation")
    else {
        return Ok(());
    };
    let source_end = timing
        .source_in_us
        .checked_add(qicut_fcpxml_multiply_by_rate(
            timing.duration_us,
            timing.playback_rate,
        )?)
        .ok_or_else(|| "FCPXML opacity source range overflows".to_owned())?;
    let mut keys = BTreeMap::new();
    for key in animation
        .children()
        .filter(|node| node.tag_name().name() == "keyframe")
    {
        let time = qicut_fcpxml_time_attribute(key, "time")?;
        let value = qicut_fcpxml_finite_value(
            qicut_xml_required_attribute(key, "value")?,
            "opacity keyframe",
        )?;
        if !(0.0..=1.0).contains(&value) {
            return Err("FCPXML opacity keyframes must be between 0 and 1".to_owned());
        }
        if time < timing.source_in_us || time > source_end {
            diagnostics.insert(
                "FCPXML opacity keyframes outside the clip source range were omitted.".to_owned(),
            );
            continue;
        }
        if key
            .attribute("interp")
            .is_some_and(|interp| interp != "linear")
        {
            diagnostics
                .insert("FCPXML opacity keyframe interpolation was mapped to linear.".to_owned());
        }
        let at_us = qicut_fcpxml_divide_by_rate(time - timing.source_in_us, timing.playback_rate)?;
        keys.insert(at_us, value);
        if keys.len() > 2048 {
            return Err("FCPXML opacity exceeds 2048 keyframes".to_owned());
        }
    }
    if !keys.is_empty() {
        animations.push(QiCutAnimationTrack {
            property: QiCutAnimatedProperty::Opacity,
            keyframes: keys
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

fn qicut_fcpxml_read_audio_gain(
    node: &QiCutXmlNode,
    timing: &QiCutFcpxmlTiming,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(f64, u64, u64), String> {
    let mut gain = 1.0;
    let mut fade_in = 0;
    let mut fade_out = 0;
    for adjustment in node
        .descendants()
        .filter(|child| child.is_element() && child.tag_name().name() == "adjust-volume")
    {
        if let Some(amount) = adjustment.attribute("amount") {
            gain *= qicut_fcpxml_db_gain(amount)?;
        }
        let Some(animation) = adjustment
            .descendants()
            .find(|child| child.tag_name().name() == "keyframeAnimation")
        else {
            continue;
        };
        let source_end = timing
            .source_in_us
            .checked_add(qicut_fcpxml_multiply_by_rate(
                timing.duration_us,
                timing.playback_rate,
            )?)
            .ok_or_else(|| "FCPXML audio source range overflows".to_owned())?;
        let mut keys = BTreeMap::new();
        for key in animation
            .children()
            .filter(|child| child.tag_name().name() == "keyframe")
        {
            let time = qicut_fcpxml_time_attribute(key, "time")?;
            if time < timing.source_in_us || time > source_end {
                diagnostics.insert(
                    "FCPXML audio keyframes outside the clip source range were omitted.".to_owned(),
                );
                continue;
            }
            let value = qicut_fcpxml_db_gain(qicut_xml_required_attribute(key, "value")?)?;
            keys.insert(
                qicut_fcpxml_divide_by_rate(time - timing.source_in_us, timing.playback_rate)?,
                value,
            );
            if keys.len() > 2048 {
                return Err("FCPXML audio exceeds 2048 keyframes".to_owned());
            }
        }
        if let Some(maximum) = keys.values().copied().reduce(f64::max) {
            let (incoming, outgoing, supported) =
                super::qicut_xmeml_import::qicut_xmeml_infer_audio_fades(
                    &keys,
                    maximum,
                    timing.duration_us,
                );
            if supported {
                gain *= maximum;
                fade_in = incoming;
                fade_out = outgoing;
            } else {
                diagnostics.insert("FCPXML audio automation is not a linear fade envelope; only static gain was imported.".to_owned());
            }
        }
    }
    Ok((gain.clamp(0.0, 16.0), fade_in, fade_out))
}

fn qicut_fcpxml_read_audio_pan(
    node: &QiCutXmlNode,
    timing: &QiCutFcpxmlTiming,
    animations: &mut Vec<QiCutAnimationTrack>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<f64, String> {
    let panners = node
        .descendants()
        .filter(|child| child.is_element() && child.tag_name().name() == "adjust-panner")
        .collect::<Vec<_>>();
    if panners.len() > 1 {
        diagnostics
            .insert("FCPXML has multiple audio panner adjustments; all were omitted.".to_owned());
        return Ok(0.0);
    }
    let Some(panner) = panners.first() else {
        return Ok(0.0);
    };
    if panner.attribute("mode") != Some("1") {
        diagnostics.insert(
            "FCPXML audio panner is not a Stereo Left/Right adjustment; it was omitted.".to_owned(),
        );
        return Ok(0.0);
    }
    let amount_parameter = panner.children().find(|child| {
        child.is_element()
            && child.tag_name().name() == "param"
            && child.attribute("name") == Some("amount")
    });
    let amount = panner
        .attribute("amount")
        .or_else(|| amount_parameter.and_then(|parameter| parameter.attribute("value")))
        .map(|value| qicut_fcpxml_finite_value(value, "audio pan amount"))
        .transpose()?
        .unwrap_or(0.0);
    if !(-100.0..=100.0).contains(&amount) {
        diagnostics.insert(
            "FCPXML stereo audio pan is outside the -100..=100 range and was omitted.".to_owned(),
        );
        return Ok(0.0);
    }
    let Some(animation) = amount_parameter.and_then(|parameter| {
        parameter
            .descendants()
            .find(|child| child.is_element() && child.tag_name().name() == "keyframeAnimation")
    }) else {
        return Ok(amount / 100.0);
    };
    let source_end = timing
        .source_in_us
        .checked_add(qicut_fcpxml_multiply_by_rate(
            timing.duration_us,
            timing.playback_rate,
        )?)
        .ok_or_else(|| "FCPXML audio pan source range overflows".to_owned())?;
    let mut keys = BTreeMap::new();
    for key in animation
        .children()
        .filter(|child| child.is_element() && child.tag_name().name() == "keyframe")
    {
        let time = qicut_fcpxml_time_attribute(key, "time")?;
        let value = qicut_fcpxml_finite_value(
            qicut_xml_required_attribute(key, "value")?,
            "audio pan keyframe",
        )?;
        if !(-100.0..=100.0).contains(&value) {
            return Err("FCPXML audio pan keyframes must be between -100 and 100".to_owned());
        }
        if time < timing.source_in_us || time > source_end {
            diagnostics.insert(
                "FCPXML audio pan keyframes outside the clip source range were omitted.".to_owned(),
            );
            continue;
        }
        if key
            .attribute("interp")
            .is_some_and(|interpolation| interpolation != "linear")
        {
            diagnostics.insert("FCPXML audio pan interpolation was mapped to linear.".to_owned());
        }
        let at_us = qicut_fcpxml_divide_by_rate(time - timing.source_in_us, timing.playback_rate)?;
        keys.insert(at_us, value / 100.0);
        if keys.len() > 2048 {
            return Err("FCPXML audio pan exceeds 2048 keyframes".to_owned());
        }
    }
    if !keys.is_empty() {
        animations.push(QiCutAnimationTrack {
            property: QiCutAnimatedProperty::AudioPan,
            keyframes: keys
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
    Ok(amount / 100.0)
}

fn qicut_fcpxml_db_gain(amount: &str) -> Result<f64, String> {
    let decibels =
        qicut_fcpxml_finite_value(amount.strip_suffix("dB").unwrap_or(amount), "audio gain")?;
    if !(-120.0..=24.0).contains(&decibels) {
        return Err("FCPXML audio gain must be between -120 dB and +24 dB".to_owned());
    }
    Ok(if decibels <= -120.0 {
        0.0
    } else {
        10.0_f64.powf(decibels / 20.0)
    })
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
        "primary_video" | "primary_audio" | "titles" => true,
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
            let decoded = qicut_xml_decode_entities(text)?;
            if let Some(parent) = stack.last_mut() {
                parent.text.push_str(&decoded);
            }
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
            let content_start = position + 9;
            let content_end = bytes[content_start..]
                .windows(3)
                .position(|window| window == b"]]>")
                .map(|offset| content_start + offset)
                .ok_or_else(|| "FCPXML CDATA section is not closed".to_owned())?;
            stack
                .last_mut()
                .expect("CDATA parent was validated before content was read")
                .text
                .push_str(&xml[content_start..content_end]);
            position = content_end + 3;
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
                text: String::new(),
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

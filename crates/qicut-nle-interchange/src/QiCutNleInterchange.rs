//! Deterministic CMX 3600 handoff for the parts of a QiCut timeline EDL can represent.

use std::collections::{BTreeMap, BTreeSet};

#[path = "QiCutNleEdlMetadata.rs"]
mod qicut_nle_edl_metadata;
use qicut_nle_edl_metadata::{
    QICUT_NLE_EDL_CLIP_METADATA_MAX_ENCODED_BYTES, QiCutNleEdlClipMetadata,
};
#[path = "QiCutNleRetime.rs"]
mod qicut_nle_retime;
use qicut_nle_retime::qicut_edl_playback_rate;
#[path = "QiCutNleEdlTracks.rs"]
mod qicut_nle_edl_tracks;
pub use qicut_nle_edl_tracks::{
    QiCutEdlTimelineImportBatches, QiCutEdlTrackImportRequest, QiCutEdlTrackImportResult,
    QiCutEdlTrackImportSummary, QiCutEdlTracksImport, qicut_import_cmx3600_edl_tracks,
};
#[path = "QiCutNleEdlBundle.rs"]
mod qicut_nle_edl_bundle;
pub use qicut_nle_edl_bundle::{
    QiCutEdlBundleContents, QiCutEdlBundleDocument, QiCutEdlBundleExportSummary,
    QiCutEdlBundleSequenceInfo, QiCutEdlBundleTrackSummary, qicut_read_cmx3600_edl_bundle,
    qicut_write_cmx3600_edl_bundle,
};
use qicut_project::{
    QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutProject, QiCutRational,
    QiCutTimelineTransition, QiCutTimelineTransitionKind, QiCutTrackKind,
    qicut_timeline_transition_is_current,
};

const QICUT_NLE_MAX_EVENTS: usize = 999;
const QICUT_NLE_EDL_MAX_BYTES: usize = 2 << 20;
const QICUT_NLE_MICROSECONDS_PER_SECOND: u128 = 1_000_000;

#[derive(Debug)]
pub struct QiCutEdlExport {
    pub text: String,
    pub event_count: usize,
    pub diagnostics: Vec<String>,
    pub nominal_frame_rate: u32,
    pub drop_frame: bool,
}

#[derive(Debug)]
pub struct QiCutEdlImport {
    pub clips: Vec<QiCutClip>,
    pub transitions: Vec<QiCutEdlTransition>,
    pub diagnostics: Vec<String>,
    pub nominal_frame_rate: u32,
    pub drop_frame: bool,
    pub reel_asset_bindings: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct QiCutEdlTransition {
    pub transition_id: String,
    pub kind: QiCutTimelineTransitionKind,
    pub first_clip_id: String,
    pub second_clip_id: String,
    pub duration_us: u64,
}

#[derive(Debug)]
struct QiCutEdlEvent {
    number: u16,
    reel: String,
    channel: QiCutEdlChannel,
    source_in: String,
    source_out: String,
    record_in: String,
    record_out: String,
    transition_duration_frames: Option<u32>,
    embedded_asset_id: Option<String>,
    embedded_clip_metadata: Option<String>,
    invalid_embedded_clip_metadata: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutEdlChannel {
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutEdlTimecodeMode {
    NonDrop,
    DropFrame,
}

pub fn qicut_import_cmx3600_edl(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
    clip_id_prefix: &str,
    edl: &str,
    reel_asset_map: &BTreeMap<String, String>,
) -> Result<QiCutEdlImport, String> {
    qicut_import_cmx3600_edl_in_namespace(
        project,
        sequence_id,
        track_id,
        clip_id_prefix,
        edl,
        reel_asset_map,
        clip_id_prefix,
    )
}

fn qicut_import_cmx3600_edl_in_namespace(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
    clip_id_prefix: &str,
    edl: &str,
    reel_asset_map: &BTreeMap<String, String>,
    link_namespace: &str,
) -> Result<QiCutEdlImport, String> {
    if edl.is_empty() || edl.len() > QICUT_NLE_EDL_MAX_BYTES {
        return Err(format!(
            "EDL text must contain 1-{} bytes",
            QICUT_NLE_EDL_MAX_BYTES
        ));
    }
    if !qicut_edl_clip_id_prefix_is_valid(clip_id_prefix) {
        return Err(
            "clip_id_prefix must start with an ASCII letter or digit and contain only ASCII letters, digits, '.', '_' or '-' (maximum 123 characters)".to_owned(),
        );
    }

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id)
        .ok_or_else(|| format!("Track '{track_id}' was not found in sequence '{sequence_id}'"))?;
    if track.kind == QiCutTrackKind::Captions {
        return Err("CMX 3600 events cannot be imported into a captions track".to_owned());
    }
    if !track.enabled || track.locked {
        return Err(
            "The target track must be enabled and unlocked before importing an EDL".to_owned(),
        );
    }

    let (nominal_frame_rate, fps_numerator, fps_denominator) =
        qicut_edl_frame_rate(sequence.frame_rate)?;
    let mut normalized_reel_map = BTreeMap::new();
    for (reel, asset_id) in reel_asset_map {
        if !qicut_edl_reel_is_valid(reel) || asset_id.trim().is_empty() {
            return Err(format!(
                "Invalid EDL reel-to-asset mapping for reel '{reel}'"
            ));
        }
        if !project.assets.iter().any(|asset| asset.id == *asset_id) {
            return Err(format!(
                "EDL reel '{reel}' maps to unregistered project asset '{asset_id}'"
            ));
        }
        let normalized_reel = reel.to_ascii_uppercase();
        if normalized_reel_map
            .insert(normalized_reel.clone(), asset_id.as_str())
            .is_some()
        {
            return Err(format!(
                "More than one reel mapping was provided for '{normalized_reel}'"
            ));
        }
    }

    let mut declared_timecode_mode = None;
    let mut previous_event_number = 0_u16;
    let mut events = Vec::<QiCutEdlEvent>::new();
    for (line_index, raw_line) in edl.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("TITLE:") {
            continue;
        }
        if upper.starts_with("FCM:") {
            let mode = upper.trim_start_matches("FCM:").trim();
            let parsed_mode = match mode {
                "DROP FRAME" => QiCutEdlTimecodeMode::DropFrame,
                "NON-DROP FRAME" => QiCutEdlTimecodeMode::NonDrop,
                _ => {
                    return Err(format!(
                        "EDL line {line_number} has an unsupported FCM mode '{mode}'"
                    ));
                }
            };
            if parsed_mode == QiCutEdlTimecodeMode::DropFrame
                && qicut_edl_drop_frames_per_minute(fps_numerator, fps_denominator).is_none()
            {
                return Err(format!(
                    "EDL line {line_number} declares drop-frame timecode, which QiCut supports only at 30000/1001 or 60000/1001 fps"
                ));
            }
            if declared_timecode_mode.is_some_and(|declared| declared != parsed_mode) {
                return Err(format!(
                    "EDL line {line_number} conflicts with an earlier FCM timecode mode"
                ));
            }
            declared_timecode_mode = Some(parsed_mode);
            continue;
        }
        if let Some(comment) = line.strip_prefix('*') {
            let Some(event) = events.last_mut() else {
                continue;
            };
            let Some((key, value)) = comment.trim().split_once(':') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case("QiCut ASSET ID") {
                let asset_id = value.trim();
                if asset_id.is_empty()
                    || asset_id.len() > 128
                    || asset_id.chars().any(char::is_control)
                {
                    return Err(format!(
                        "EDL line {line_number} has an invalid QiCut asset ID comment"
                    ));
                }
                if event
                    .embedded_asset_id
                    .replace(asset_id.to_owned())
                    .is_some_and(|previous| previous != asset_id)
                {
                    return Err(format!(
                        "EDL event {} contains conflicting QiCut asset ID comments",
                        event.number
                    ));
                }
            }
            if key.trim().eq_ignore_ascii_case("QiCut CLIP META V1") {
                let metadata = value.trim();
                if event.invalid_embedded_clip_metadata {
                    continue;
                }
                let invalid_metadata = metadata.is_empty()
                    || metadata.len() > QICUT_NLE_EDL_CLIP_METADATA_MAX_ENCODED_BYTES
                    || !metadata
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
                let conflicting_metadata = event
                    .embedded_clip_metadata
                    .as_deref()
                    .is_some_and(|previous| previous != metadata);
                if invalid_metadata || conflicting_metadata {
                    event.embedded_clip_metadata = None;
                    event.invalid_embedded_clip_metadata = true;
                } else {
                    event.embedded_clip_metadata = Some(metadata.to_owned());
                }
            }
            continue;
        }

        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() != 8 && fields.len() != 9 {
            return Err(format!(
                "EDL line {line_number} must contain eight cut fields or nine dissolve fields"
            ));
        }
        let number = fields[0]
            .parse::<u16>()
            .map_err(|_| format!("EDL line {line_number} has an invalid event number"))?;
        if number == 0 || number > QICUT_NLE_MAX_EVENTS as u16 || number <= previous_event_number {
            return Err(format!(
                "EDL event numbers must increase from 001 through {QICUT_NLE_MAX_EVENTS:03}"
            ));
        }
        previous_event_number = number;
        let reel = fields[1];
        if !qicut_edl_reel_is_valid(reel) {
            return Err(format!("EDL line {line_number} has an invalid reel name"));
        }
        let channel = if fields[2].eq_ignore_ascii_case("V") {
            QiCutEdlChannel::Video
        } else if fields[2].to_ascii_uppercase().starts_with('A')
            && fields[2].bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            QiCutEdlChannel::Audio
        } else {
            return Err(format!(
                "EDL line {line_number} uses unsupported track channel '{}'",
                fields[2]
            ));
        };
        let edit_type = fields[3].to_ascii_uppercase();
        let transition_duration_frames = match (fields.len(), edit_type.as_str()) {
            (8, "C") => None,
            (9, "D") => {
                let duration = fields[4];
                if duration.len() != 3 || !duration.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(format!(
                        "EDL line {line_number} has an invalid three-digit dissolve duration"
                    ));
                }
                let frames = duration.parse::<u32>().map_err(|_| {
                    format!("EDL line {line_number} has an invalid dissolve duration")
                })?;
                if frames == 0 {
                    return Err(format!(
                        "EDL line {line_number} dissolve duration must be at least one frame"
                    ));
                }
                Some(frames)
            }
            (8, compact) if compact.len() == 4 && compact.starts_with('D') => {
                let duration = &compact[1..];
                if !duration.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(format!(
                        "EDL line {line_number} has an invalid three-digit dissolve duration"
                    ));
                }
                let frames = duration.parse::<u32>().map_err(|_| {
                    format!("EDL line {line_number} has an invalid dissolve duration")
                })?;
                if frames == 0 {
                    return Err(format!(
                        "EDL line {line_number} dissolve duration must be at least one frame"
                    ));
                }
                Some(frames)
            }
            (_, edit_type) => {
                return Err(format!(
                    "EDL line {line_number} uses unsupported edit type '{edit_type}'; only cuts and dissolves are supported"
                ));
            }
        };
        if channel != qicut_edl_channel_for_track(track.kind)? {
            return Err(format!(
                "EDL line {line_number} uses a {:?} channel, which is incompatible with the selected {:?} track",
                channel, track.kind
            ));
        }
        events.push(QiCutEdlEvent {
            number,
            reel: reel.to_ascii_uppercase(),
            channel,
            source_in: fields[if transition_duration_frames.is_some() {
                5
            } else {
                4
            }]
            .to_owned(),
            source_out: fields[if transition_duration_frames.is_some() {
                6
            } else {
                5
            }]
            .to_owned(),
            record_in: fields[if transition_duration_frames.is_some() {
                7
            } else {
                6
            }]
            .to_owned(),
            record_out: fields[if transition_duration_frames.is_some() {
                8
            } else {
                7
            }]
            .to_owned(),
            transition_duration_frames,
            embedded_asset_id: None,
            embedded_clip_metadata: None,
            invalid_embedded_clip_metadata: false,
        });
        if events.len() > QICUT_NLE_MAX_EVENTS {
            return Err(format!(
                "EDL import is limited to {QICUT_NLE_MAX_EVENTS} events per track"
            ));
        }
    }
    let timecode_mode = declared_timecode_mode.ok_or_else(|| {
        "EDL must explicitly declare `FCM: DROP FRAME` or `FCM: NON-DROP FRAME`".to_owned()
    })?;
    if events.is_empty() {
        return Err("EDL contains no CMX 3600 edit events".to_owned());
    }

    let mut diagnostics = BTreeSet::from([
        "CMX 3600 cuts and adjacent D-frame dissolves are imported using registered media. Constant positive retimes are inferred from source/record frame ranges; matching bounded QiCut CLIP META V1 comments restore QiCut-only visual, effect, animation, and audio state. Standard EDL fields do not carry those properties; variable-speed ramps remain unsupported.".to_owned(),
    ]);
    let mut clips = Vec::with_capacity(events.len());
    let mut transitions = Vec::new();
    let mut reel_asset_bindings = BTreeMap::new();
    let mut previous_record_out = 0_u64;
    let mut previous_clip_id: Option<String> = None;
    let mut previous_asset_kind = None;
    let mut previous_event_had_transition = false;
    for event in events {
        if event.invalid_embedded_clip_metadata {
            diagnostics.insert(format!(
                "EDL event {:03} ignored malformed, oversized, or conflicting QiCut clip metadata comments.",
                event.number
            ));
        }
        let source_in_frames = qicut_timecode_to_frames(
            &event.source_in,
            nominal_frame_rate,
            timecode_mode,
            &event.number.to_string(),
        )?;
        let source_out_frames = qicut_timecode_to_frames(
            &event.source_out,
            nominal_frame_rate,
            timecode_mode,
            &event.number.to_string(),
        )?;
        let record_in_frames = qicut_timecode_to_frames(
            &event.record_in,
            nominal_frame_rate,
            timecode_mode,
            &event.number.to_string(),
        )?;
        let record_out_frames = qicut_timecode_to_frames(
            &event.record_out,
            nominal_frame_rate,
            timecode_mode,
            &event.number.to_string(),
        )?;
        if record_out_frames <= record_in_frames {
            return Err(format!(
                "EDL event {:03} has an empty or reversed time range",
                event.number
            ));
        }
        if record_in_frames < previous_record_out {
            return Err(format!(
                "EDL event {:03} overlaps or is out of order; one serial CMX 3600 track cannot preserve it",
                event.number
            ));
        }
        if event.transition_duration_frames.is_some()
            && (previous_clip_id.is_none()
                || record_in_frames != previous_record_out
                || previous_event_had_transition)
        {
            return Err(format!(
                "EDL event {:03} dissolve requires one immediately adjacent prior event, with no other transition on that clip",
                event.number
            ));
        }
        previous_record_out = record_out_frames;

        let asset_id = qicut_resolve_edl_event_asset(
            project,
            &event,
            normalized_reel_map.get(event.reel.as_str()).copied(),
            &mut diagnostics,
        )?;
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| {
                format!(
                    "EDL reel '{}' maps to missing asset '{asset_id}'",
                    event.reel
                )
            })?;
        if event.transition_duration_frames.is_some()
            && event.channel == QiCutEdlChannel::Audio
            && (asset.kind != QiCutAssetKind::Audio
                || previous_asset_kind != Some(QiCutAssetKind::Audio))
        {
            return Err(format!(
                "EDL event {:03} audio dissolve requires registered audio assets on both sides of the cut",
                event.number
            ));
        }
        match (event.channel, asset.kind) {
            (QiCutEdlChannel::Video, QiCutAssetKind::Video | QiCutAssetKind::Image) => {}
            (QiCutEdlChannel::Audio, QiCutAssetKind::Audio | QiCutAssetKind::Video) => {}
            (QiCutEdlChannel::Audio, QiCutAssetKind::Image) => {
                return Err(format!(
                    "EDL event {:03} maps a still image to an audio channel",
                    event.number
                ));
            }
            (QiCutEdlChannel::Video, _) => {
                return Err(format!(
                    "EDL event {:03} maps to non-video asset '{}' on a video channel",
                    event.number, asset.id
                ));
            }
        }

        if asset.kind != QiCutAssetKind::Image && source_out_frames <= source_in_frames {
            return Err(format!(
                "EDL event {:03} has an empty or reversed source time range",
                event.number
            ));
        }
        let record_duration_frames = record_out_frames - record_in_frames;
        let source_duration_frames = if asset.kind == QiCutAssetKind::Image {
            record_duration_frames
        } else {
            source_out_frames - source_in_frames
        };
        let playback_rate = if asset.kind == QiCutAssetKind::Image {
            QiCutRational::ONE
        } else {
            qicut_edl_playback_rate(source_duration_frames, record_duration_frames)
                .map_err(|message| format!("EDL event {:03} {message}", event.number))?
        };
        if playback_rate != QiCutRational::ONE {
            diagnostics.insert(format!(
                "EDL event {:03} imports a constant positive retime of {}/{}× from {source_duration_frames} source frames over {record_duration_frames} record frames.",
                event.number, playback_rate.numerator, playback_rate.denominator
            ));
        }
        let start_us = qicut_frames_to_time_us(record_in_frames, fps_numerator, fps_denominator)?;
        let record_end_us =
            qicut_frames_to_time_us(record_out_frames, fps_numerator, fps_denominator)?;
        let timeline_duration_us = record_end_us
            .checked_sub(start_us)
            .filter(|duration| *duration > 0)
            .ok_or_else(|| {
                format!(
                    "EDL event {:03} becomes shorter than one microsecond",
                    event.number
                )
            })?;
        if let Some(duration_frames) = event.transition_duration_frames {
            if u64::from(duration_frames) >= record_out_frames - record_in_frames {
                return Err(format!(
                    "EDL event {:03} dissolve must leave at least one frame of incoming clip after the transition head",
                    event.number
                ));
            }
            let duration_us = qicut_frames_to_time_us(
                u64::from(duration_frames),
                fps_numerator,
                fps_denominator,
            )?;
            if duration_us == 0
                || qicut_time_to_frames(duration_us, fps_numerator, fps_denominator)?
                    != u64::from(duration_frames)
            {
                return Err(format!(
                    "EDL event {:03} dissolve duration cannot be represented on QiCut's microsecond timeline",
                    event.number
                ));
            }
            let first_clip_id = previous_clip_id.clone().ok_or_else(|| {
                format!(
                    "EDL event {:03} dissolve has no preceding clip",
                    event.number
                )
            })?;
            let kind = match event.channel {
                QiCutEdlChannel::Video => QiCutTimelineTransitionKind::Dissolve,
                QiCutEdlChannel::Audio => QiCutTimelineTransitionKind::Crossfade,
            };
            let transition_id = format!("{clip_id_prefix}-t-{:03}", event.number);
            if transition_id.len() > 128 {
                return Err(
                    "clip_id_prefix must be at most 122 characters when importing dissolve events"
                        .to_owned(),
                );
            }
            transitions.push(QiCutEdlTransition {
                transition_id,
                kind,
                first_clip_id,
                second_clip_id: format!("{clip_id_prefix}-{:03}", event.number),
                duration_us,
            });
        }
        let (source_in_us, source_out_us) = if asset.kind == QiCutAssetKind::Image {
            diagnostics.insert(format!(
                "EDL event {:03} maps a still image; its record in/out points define duration and source timecodes are ignored.",
                event.number
            ));
            (0, timeline_duration_us)
        } else {
            let source_in_us =
                qicut_frames_to_time_us(source_in_frames, fps_numerator, fps_denominator)?;
            let source_out_us =
                qicut_frames_to_time_us(source_out_frames, fps_numerator, fps_denominator)?;
            if qicut_time_to_frames(source_in_us, fps_numerator, fps_denominator)?
                != source_in_frames
                || qicut_time_to_frames(source_out_us, fps_numerator, fps_denominator)?
                    != source_out_frames
            {
                return Err(format!(
                    "EDL event {:03} cannot be represented on QiCut's microsecond timeline without shifting a source frame",
                    event.number
                ));
            }
            if asset
                .duration_us
                .is_some_and(|duration| source_out_us > duration)
            {
                return Err(format!(
                    "EDL event {:03} source out exceeds the registered duration of asset '{}'",
                    event.number, asset.id
                ));
            }
            (source_in_us, source_out_us)
        };
        reel_asset_bindings.insert(event.reel.clone(), asset.id.clone());
        let clip_id = format!("{clip_id_prefix}-{:03}", event.number);
        let imported_clip = QiCutClip {
            id: clip_id,
            link_group_id: None,
            source: QiCutClipSource::Asset {
                asset_id: asset.id.clone(),
            },
            start_us,
            source_in_us,
            source_out_us,
            playback_rate,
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
        let mut imported_clip = imported_clip;
        if let Some(encoded_metadata) = event.embedded_clip_metadata.as_deref() {
            match QiCutNleEdlClipMetadata::decode(encoded_metadata) {
                Err(message) => {
                    diagnostics.insert(format!(
                        "EDL event {:03} ignored invalid QiCut clip metadata: {message}.",
                        event.number
                    ));
                }
                Ok(metadata)
                    if !metadata.matches_event(
                        &asset.id,
                        u64::from(fps_numerator),
                        u64::from(fps_denominator),
                        source_in_frames,
                        source_out_frames,
                        record_duration_frames,
                    ) =>
                {
                    diagnostics.insert(format!(
                        "EDL event {:03} ignored QiCut clip metadata because its asset or frame-range fingerprint no longer matches.",
                        event.number
                    ));
                }
                Ok(metadata) => {
                    let missing_grade =
                        metadata
                            .visual_color_grade_layer_ids()
                            .iter()
                            .any(|layer_id| {
                                !project
                                    .color_grade_layers
                                    .iter()
                                    .any(|layer| layer.id == *layer_id)
                            });
                    let missing_lut = metadata
                        .lut_ids()
                        .iter()
                        .any(|lut_id| !project.luts.iter().any(|lut| lut.id == *lut_id));
                    let has_video_state_on_audio_track =
                        track.kind == QiCutTrackKind::Audio && metadata.has_video_state();
                    if missing_grade || missing_lut || has_video_state_on_audio_track {
                        diagnostics.insert(format!(
                            "EDL event {:03} ignored QiCut clip metadata because its project references are missing or its visual state is incompatible with the destination track.",
                            event.number
                        ));
                    } else {
                        if let Some(group) = metadata.link_group_id() {
                            imported_clip.link_group_id =
                                Some(qicut_edl_link_group(project, link_namespace, group));
                        }
                        let exact_playback_rate =
                            metadata.restore_non_timing_state(&mut imported_clip);
                        if exact_playback_rate.is_valid_playback_rate() {
                            imported_clip.playback_rate = exact_playback_rate;
                            let exact_end_us = imported_clip
                                .start_us
                                .checked_add(imported_clip.timeline_duration_us().unwrap_or(0));
                            if exact_end_us.and_then(|end_us| {
                                qicut_time_to_frames(end_us, fps_numerator, fps_denominator).ok()
                            }) != Some(record_out_frames)
                            {
                                imported_clip.playback_rate = playback_rate;
                                diagnostics.insert(format!(
                                    "EDL event {:03} restored QiCut clip state but retained the frame-derived retime because its exact stored rate shifts the record-out frame.",
                                    event.number
                                ));
                            }
                        } else {
                            imported_clip.playback_rate = playback_rate;
                            diagnostics.insert(format!(
                                "EDL event {:03} restored QiCut clip state but ignored an invalid stored playback rate.",
                                event.number
                            ));
                        }
                        diagnostics.insert(format!(
                            "EDL event {:03} restored matching QiCut CLIP META V1 state.",
                            event.number
                        ));
                    }
                }
            }
        }
        let imported_end_us = imported_clip
            .start_us
            .checked_add(imported_clip.timeline_duration_us().ok_or_else(|| {
                format!(
                    "Imported EDL event {:03} has an invalid retimed duration",
                    event.number
                )
            })?)
            .ok_or_else(|| format!("EDL event {:03} timeline end overflows", event.number))?;
        if qicut_time_to_frames(imported_end_us, fps_numerator, fps_denominator)?
            != record_out_frames
        {
            return Err(format!(
                "EDL event {:03} retime cannot preserve its record-out frame on QiCut's microsecond timeline",
                event.number
            ));
        }
        clips.push(imported_clip);
        previous_clip_id = Some(format!("{clip_id_prefix}-{:03}", event.number));
        previous_asset_kind = Some(asset.kind);
        previous_event_had_transition = event.transition_duration_frames.is_some();
    }

    let mut imported_intervals = clips
        .iter()
        .map(|clip| {
            let end_us = clip
                .start_us
                .checked_add(clip.timeline_duration_us().ok_or_else(|| {
                    format!("Imported clip '{}' has an invalid source range", clip.id)
                })?)
                .ok_or_else(|| format!("Imported clip '{}' timeline end overflows", clip.id))?;
            Ok((clip.start_us, end_us, clip.id.as_str()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut existing_intervals = track
        .clips
        .iter()
        .filter(|clip| clip.enabled)
        .map(|clip| {
            let end_us = clip
                .start_us
                .checked_add(clip.timeline_duration_us().ok_or_else(|| {
                    format!(
                        "Existing clip '{}' has an invalid timeline duration",
                        clip.id
                    )
                })?)
                .ok_or_else(|| format!("Existing clip '{}' timeline end overflows", clip.id))?;
            Ok((clip.start_us, end_us, clip.id.as_str()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    imported_intervals.sort_by_key(|interval| interval.0);
    existing_intervals.sort_by_key(|interval| interval.0);
    let (mut imported_index, mut existing_index) = (0, 0);
    while let (Some(imported), Some(existing)) = (
        imported_intervals.get(imported_index),
        existing_intervals.get(existing_index),
    ) {
        if imported.0 < existing.1 && existing.0 < imported.1 {
            return Err(format!(
                "Imported clip '{}' overlaps existing clip '{}' on the target track",
                imported.2, existing.2
            ));
        }
        if imported.1 <= existing.0 {
            imported_index += 1;
        } else {
            existing_index += 1;
        }
    }

    Ok(QiCutEdlImport {
        clips,
        transitions,
        diagnostics: diagnostics.into_iter().collect(),
        nominal_frame_rate,
        drop_frame: timecode_mode == QiCutEdlTimecodeMode::DropFrame,
        reel_asset_bindings: reel_asset_bindings.into_iter().collect(),
    })
}

fn qicut_edl_link_group(project: &QiCutProject, namespace: &str, group: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(namespace.as_bytes());
    hash.update([0]);
    hash.update(group.as_bytes());
    let digest = format!("{:x}", hash.finalize());
    let base = format!("qicut-edl-link-{}", &digest[..32]);
    let mut candidate = base.clone();
    let mut suffix = 0_u64;
    while project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .any(|clip| clip.link_group_id.as_deref() == Some(candidate.as_str()))
    {
        suffix += 1;
        candidate = format!("{base}-{suffix}");
    }
    candidate
}

fn qicut_edl_clip_id_prefix_is_valid(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix.len() <= 123
        && prefix.as_bytes()[0].is_ascii_alphanumeric()
        && prefix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn qicut_edl_reel_is_valid(reel: &str) -> bool {
    !reel.is_empty()
        && reel.len() <= 8
        && reel
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn qicut_edl_channel_for_track(track_kind: QiCutTrackKind) -> Result<QiCutEdlChannel, String> {
    match track_kind {
        QiCutTrackKind::Video | QiCutTrackKind::Overlay => Ok(QiCutEdlChannel::Video),
        QiCutTrackKind::Audio => Ok(QiCutEdlChannel::Audio),
        QiCutTrackKind::Captions => {
            Err("CMX 3600 events cannot be imported into a captions track".to_owned())
        }
    }
}

fn qicut_timecode_to_frames(
    timecode: &str,
    nominal_frame_rate: u32,
    timecode_mode: QiCutEdlTimecodeMode,
    event: &str,
) -> Result<u64, String> {
    let fields = match timecode_mode {
        QiCutEdlTimecodeMode::NonDrop => {
            if timecode.contains(';') {
                return Err(format!(
                    "EDL event {event} has invalid timecode '{timecode}'"
                ));
            }
            timecode.split(':').collect::<Vec<_>>()
        }
        QiCutEdlTimecodeMode::DropFrame => {
            if timecode.matches(';').count() != 1 || timecode.matches(':').count() != 2 {
                return Err(format!(
                    "EDL event {event} has invalid timecode '{timecode}'"
                ));
            }
            let (clock, frame) = timecode
                .split_once(';')
                .ok_or_else(|| format!("EDL event {event} has invalid timecode '{timecode}'"))?;
            let mut fields = clock.split(':').collect::<Vec<_>>();
            fields.push(frame);
            fields
        }
    };
    if fields.len() != 4
        || fields
            .iter()
            .any(|field| field.len() != 2 || !field.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(format!(
            "EDL event {event} has invalid timecode '{timecode}'"
        ));
    }
    let parse_field = |field: &str| {
        field
            .parse::<u64>()
            .map_err(|_| format!("EDL event {event} has invalid timecode '{timecode}'"))
    };
    let hours = parse_field(fields[0])?;
    let minutes = parse_field(fields[1])?;
    let seconds = parse_field(fields[2])?;
    let frame = parse_field(fields[3])?;
    if minutes >= 60 || seconds >= 60 || frame >= u64::from(nominal_frame_rate) {
        return Err(format!(
            "EDL event {event} has out-of-range timecode '{timecode}'"
        ));
    }
    let total_seconds = hours * 3_600 + minutes * 60 + seconds;
    let labeled_frames = total_seconds
        .checked_mul(u64::from(nominal_frame_rate))
        .and_then(|frames| frames.checked_add(frame))
        .ok_or_else(|| format!("EDL event {event} timecode overflows"))?;
    match timecode_mode {
        QiCutEdlTimecodeMode::NonDrop => Ok(labeled_frames),
        QiCutEdlTimecodeMode::DropFrame => {
            let dropped_per_minute = qicut_edl_drop_frames_per_minute_for_nominal(nominal_frame_rate)
                .ok_or_else(|| {
                    format!(
                        "EDL event {event} uses drop-frame timecode at unsupported nominal rate {nominal_frame_rate}"
                    )
                })?;
            if seconds == 0 && minutes % 10 != 0 && frame < u64::from(dropped_per_minute) {
                return Err(format!(
                    "EDL event {event} uses a skipped drop-frame label '{timecode}'"
                ));
            }
            let total_minutes = hours * 60 + minutes;
            let dropped_labels = u64::from(dropped_per_minute)
                .checked_mul(total_minutes - total_minutes / 10)
                .ok_or_else(|| format!("EDL event {event} timecode overflows"))?;
            labeled_frames
                .checked_sub(dropped_labels)
                .ok_or_else(|| format!("EDL event {event} timecode underflows"))
        }
    }
}

fn qicut_frames_to_time_us(
    frames: u64,
    fps_numerator: u32,
    fps_denominator: u32,
) -> Result<u64, String> {
    let numerator = u128::from(frames)
        .checked_mul(QICUT_NLE_MICROSECONDS_PER_SECOND)
        .and_then(|value| value.checked_mul(u128::from(fps_denominator)))
        .ok_or_else(|| "EDL timecode exceeds the QiCut timeline range".to_owned())?;
    let rounded = numerator
        .checked_add(u128::from(fps_numerator) / 2)
        .ok_or_else(|| "EDL timecode exceeds the QiCut timeline range".to_owned())?
        / u128::from(fps_numerator);
    u64::try_from(rounded).map_err(|_| "EDL timecode exceeds the QiCut timeline range".to_owned())
}

fn qicut_resolve_edl_event_asset<'a>(
    project: &'a QiCutProject,
    event: &QiCutEdlEvent,
    explicit_asset_id: Option<&'a str>,
    diagnostics: &mut BTreeSet<String>,
) -> Result<&'a str, String> {
    let embedded_asset = event
        .embedded_asset_id
        .as_deref()
        .and_then(|asset_id| project.assets.iter().find(|asset| asset.id == asset_id));
    let explicit_asset = explicit_asset_id
        .and_then(|asset_id| project.assets.iter().find(|asset| asset.id == asset_id));
    let chosen = match (embedded_asset, explicit_asset) {
        (Some(embedded), Some(explicit)) if embedded.id != explicit.id => {
            diagnostics.insert(format!(
                "Reel '{}' was explicitly remapped from embedded asset '{}' to '{}'.",
                event.reel, embedded.id, explicit.id
            ));
            explicit
        }
        (Some(embedded), _) => embedded,
        (None, Some(explicit)) => {
            if event.embedded_asset_id.is_some() {
                diagnostics.insert(format!(
                    "Reel '{}' used its explicit mapping because embedded QiCut asset '{}' is not registered in this project.",
                    event.reel,
                    event.embedded_asset_id.as_deref().unwrap_or_default()
                ));
            }
            explicit
        }
        (None, None) => {
            return Err(format!(
                "EDL event {:03} reel '{}' has no registered QiCut asset; provide reel_asset_map",
                event.number, event.reel
            ));
        }
    };
    Ok(&chosen.id)
}

pub fn qicut_render_cmx3600_edl(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
) -> Result<QiCutEdlExport, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id)
        .ok_or_else(|| format!("Track '{track_id}' was not found in sequence '{sequence_id}'"))?;

    if !track.enabled {
        return Err("The selected track is disabled; enable it before exporting an EDL".to_owned());
    }
    if track.kind == QiCutTrackKind::Captions {
        return Err(
            "Captions tracks are not representable as CMX 3600 EDL; export captions as WebVTT"
                .to_owned(),
        );
    }
    if track.kind == QiCutTrackKind::Audio && track.muted {
        return Err(
            "The selected audio track is muted; unmute it before exporting an EDL".to_owned(),
        );
    }

    let (nominal_frame_rate, fps_numerator, fps_denominator) =
        qicut_edl_frame_rate(sequence.frame_rate)?;
    let timecode_mode =
        if qicut_edl_drop_frames_per_minute(fps_numerator, fps_denominator).is_some() {
            QiCutEdlTimecodeMode::DropFrame
        } else {
            QiCutEdlTimecodeMode::NonDrop
        };
    let mut diagnostics = BTreeSet::new();
    diagnostics.insert(
        "Standard CMX 3600 carries edit events only. QiCut CLIP META V1 comments can preserve bounded QiCut clip visuals, effects, animation, audio automation, and exact retime on a matching QiCut import; third-party NLEs may ignore or drop this private extension. Sequence size, unsupported transitions, full media relink metadata, and standard cross-editor effect fidelity remain limited.".to_owned(),
    );
    diagnostics.insert(match timecode_mode {
        QiCutEdlTimecodeMode::DropFrame => {
            "EDL uses SMPTE drop-frame timecode for the sequence's 30000/1001 or 60000/1001 fps rate.".to_owned()
        }
        QiCutEdlTimecodeMode::NonDrop => {
            "EDL uses non-drop timecode; integer and 24000/1001 rates use nominal frame counting.".to_owned()
        }
    });

    let mut imported_transitions = BTreeMap::<String, (&QiCutTimelineTransition, u64)>::new();
    let mut replaced_rest_clip_ids = BTreeSet::new();
    for transition in project.transitions.iter().filter(|transition| {
        transition.sequence_id == sequence_id
            && transition
                .split
                .as_ref()
                .is_some_and(|split| split.source_track_id == track_id)
    }) {
        let split = transition
            .split
            .as_ref()
            .expect("source-track transition filter requires a split");
        if !qicut_timeline_transition_is_current(project, transition) {
            return Err(format!(
                "Transition '{}' was edited outside its transition transaction; reconcile it before EDL export",
                transition.id
            ));
        }
        if !matches!(
            (track.kind, transition.kind),
            (
                QiCutTrackKind::Video | QiCutTrackKind::Overlay,
                QiCutTimelineTransitionKind::Dissolve
            ) | (
                QiCutTrackKind::Audio,
                QiCutTimelineTransitionKind::Crossfade
            )
        ) {
            diagnostics.insert(format!(
                "Transition '{}' uses a type or lane combination not representable as a CMX dissolve and was omitted.",
                qicut_comment(&transition.id)
            ));
            continue;
        }
        if !track
            .clips
            .iter()
            .any(|clip| clip.id == split.expected_rest_clip.id)
            || !track
                .clips
                .iter()
                .any(|clip| clip.id == transition.first_clip_id)
        {
            diagnostics.insert(format!(
                "Transition '{}' spans multiple tracks and was omitted from this single-track EDL.",
                qicut_comment(&transition.id)
            ));
            continue;
        }
        let duration_frames =
            qicut_time_to_frames(transition.duration_us, fps_numerator, fps_denominator)?;
        if duration_frames == 0
            || duration_frames > 999
            || qicut_frames_to_time_us(duration_frames, fps_numerator, fps_denominator)?
                != transition.duration_us
        {
            return Err(format!(
                "Transition '{}' duration does not fit a three-digit frame-aligned CMX dissolve",
                transition.id
            ));
        }
        if !replaced_rest_clip_ids.insert(split.expected_rest_clip.id.clone())
            || imported_transitions
                .insert(
                    split.original_clip.id.clone(),
                    (transition, duration_frames),
                )
                .is_some()
        {
            return Err(format!(
                "Multiple transitions claim the same logical clip in the selected track near '{}'",
                split.original_clip.id
            ));
        }
    }
    let mut clips = track
        .clips
        .iter()
        .filter(|clip| !replaced_rest_clip_ids.contains(&clip.id))
        .collect::<Vec<_>>();
    for (transition, _) in imported_transitions.values() {
        let original = &transition
            .split
            .as_ref()
            .expect("registered transition has a split")
            .original_clip;
        clips.push(original);
    }
    clips.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.id.cmp(&right.id))
    });

    let mut events = Vec::new();
    let mut prior_end_us = 0_u64;
    let mut prior_event_clip_id: Option<&str> = None;
    for clip in clips {
        if !clip.enabled {
            if imported_transitions.contains_key(&clip.id) {
                return Err(format!(
                    "Incoming clip '{}' in a saved transition is disabled and cannot be exported as a CMX dissolve",
                    clip.id
                ));
            }
            diagnostics.insert(format!(
                "Disabled clip '{}' was omitted from the EDL.",
                qicut_comment(&clip.id)
            ));
            continue;
        }

        if clip.start_us < prior_end_us {
            return Err(format!(
                "Track contains overlapping enabled clips near '{}'; a single CMX 3600 track cannot preserve that overlap",
                clip.id
            ));
        }
        let duration_us = clip.timeline_duration_us().ok_or_else(|| {
            format!(
                "Clip '{}' has an invalid playback range or duration",
                clip.id
            )
        })?;
        prior_end_us = clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
        if let Some((transition, duration_frames)) = imported_transitions.get(&clip.id) {
            let incoming_start = clip.start_us;
            let outgoing_end = track
                .clips
                .iter()
                .find(|candidate| candidate.id == transition.first_clip_id)
                .and_then(|outgoing| {
                    outgoing
                        .timeline_duration_us()
                        .and_then(|length| outgoing.start_us.checked_add(length))
                })
                .ok_or_else(|| {
                    format!(
                        "Transition '{}' has no valid outgoing clip in the selected track",
                        transition.id
                    )
                })?;
            if prior_event_clip_id != Some(transition.first_clip_id.as_str())
                || outgoing_end != incoming_start
                || *duration_frames >= duration_us
            {
                return Err(format!(
                    "Transition '{}' is not a single adjacent cut with an incoming handle for CMX dissolve export",
                    transition.id
                ));
            }
        }

        if !clip.playback_rate.is_valid_playback_rate() {
            return Err(format!(
                "Clip '{}' uses a playback rate outside QiCut's valid 0.1×–100× range",
                clip.id
            ));
        }

        let QiCutClipSource::Asset { asset_id } = &clip.source else {
            return Err(format!(
                "Clip '{}' is a native composition; CMX 3600 cannot represent nested QiCut compositions",
                clip.id
            ));
        };
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .ok_or_else(|| format!("Clip '{}' references missing asset '{asset_id}'", clip.id))?;
        let expected_kind = match track.kind {
            QiCutTrackKind::Audio => None,
            QiCutTrackKind::Video | QiCutTrackKind::Overlay => Some(QiCutAssetKind::Video),
            QiCutTrackKind::Captions => unreachable!("caption tracks are rejected above"),
        };
        if track.kind == QiCutTrackKind::Audio && asset.kind == QiCutAssetKind::Image {
            return Err(format!(
                "Clip '{}' uses a still image on an audio track; CMX 3600 image events require a video or overlay track",
                clip.id
            ));
        }
        if expected_kind
            .is_some_and(|kind| asset.kind != kind && asset.kind != QiCutAssetKind::Image)
        {
            return Err(format!(
                "Clip '{}' uses {:?} media on a {:?} track; move it to a compatible track before EDL export",
                clip.id, asset.kind, track.kind
            ));
        }

        let record_in = qicut_time_to_frames(clip.start_us, fps_numerator, fps_denominator)?;
        let record_end_us = clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
        let record_out = qicut_time_to_frames(record_end_us, fps_numerator, fps_denominator)?;
        let (source_in, source_out) = if asset.kind == QiCutAssetKind::Image {
            diagnostics.insert(format!(
                "Still image clip '{}' is exported with a zero-origin synthetic source range; its record in/out points carry the duration.",
                qicut_comment(&clip.id)
            ));
            (0, record_out.saturating_sub(record_in))
        } else {
            (
                qicut_time_to_frames(clip.source_in_us, fps_numerator, fps_denominator)?,
                qicut_time_to_frames(clip.source_out_us, fps_numerator, fps_denominator)?,
            )
        };
        if source_out <= source_in || record_out <= record_in {
            return Err(format!(
                "Clip '{}' becomes shorter than one frame at the sequence frame rate",
                clip.id
            ));
        }
        if asset.kind != QiCutAssetKind::Image {
            let source_frame_count = source_out - source_in;
            let record_frame_count = record_out - record_in;
            let exact_rate_matches = u128::from(source_frame_count)
                * u128::from(clip.playback_rate.denominator)
                == u128::from(record_frame_count) * u128::from(clip.playback_rate.numerator);
            if !exact_rate_matches {
                diagnostics.insert(format!(
                    "Clip '{}' playback rate {}/{}× is approximated by EDL frame ranges {source_frame_count}/{record_frame_count}×; source and record endpoints remain frame-aligned.",
                    qicut_comment(&clip.id),
                    clip.playback_rate.numerator,
                    clip.playback_rate.denominator
                ));
            }
        }
        qicut_validate_timecode_range(source_in, nominal_frame_rate, timecode_mode, &clip.id)?;
        qicut_validate_timecode_range(source_out, nominal_frame_rate, timecode_mode, &clip.id)?;
        qicut_validate_timecode_range(record_in, nominal_frame_rate, timecode_mode, &clip.id)?;
        qicut_validate_timecode_range(record_out, nominal_frame_rate, timecode_mode, &clip.id)?;

        if !clip.animations.is_empty() || !clip.motion_presets.is_empty() {
            diagnostics.insert(format!(
                "Clip '{}' has animation keyframes or motion preset state; these are preserved only in bounded QiCut EDL metadata and are not represented by standard CMX fields.",
                qicut_comment(&clip.id)
            ));
        }
        if clip.visual != Default::default()
            || clip.visual_fade_in_us > 0
            || clip.visual_fade_out_us > 0
        {
            diagnostics.insert(format!(
                "Clip '{}' has visual transforms, grading, effects, or fades; these are preserved only in bounded QiCut EDL metadata and are not represented by standard CMX fields.",
                qicut_comment(&clip.id)
            ));
        }
        if clip.audio_gain != 1.0
            || clip.audio_pan != 0.0
            || clip.audio_fade_in_us > 0
            || clip.audio_fade_out_us > 0
        {
            diagnostics.insert(format!(
                "Clip '{}' has audio gain, pan, or fades; these are preserved only in bounded QiCut EDL metadata and are not represented by standard CMX fields.",
                qicut_comment(&clip.id)
            ));
        }

        events.push((
            clip,
            asset.relative_path.as_str(),
            source_in,
            source_out,
            record_in,
            record_out,
        ));
        prior_event_clip_id = Some(clip.id.as_str());
        if events.len() > QICUT_NLE_MAX_EVENTS {
            return Err(format!(
                "EDL export is limited to {QICUT_NLE_MAX_EVENTS} enabled clips per track"
            ));
        }
    }

    let asset_ids = events
        .iter()
        .filter_map(|(clip, _, _, _, _, _)| match &clip.source {
            QiCutClipSource::Asset { asset_id } => Some(asset_id.clone()),
            QiCutClipSource::Composition { .. } => None,
        })
        .collect::<BTreeSet<_>>();
    let reels = asset_ids
        .into_iter()
        .enumerate()
        .map(|(index, asset_id)| (asset_id, format!("Q{:07}", index + 1)))
        .collect::<BTreeMap<_, _>>();

    let title = qicut_comment(&format!("{} - {}", sequence.name, track.name));
    let fcm = match timecode_mode {
        QiCutEdlTimecodeMode::NonDrop => "NON-DROP FRAME",
        QiCutEdlTimecodeMode::DropFrame => "DROP FRAME",
    };
    let mut text = format!("TITLE: {title}\nFCM: {fcm}\n\n");
    for (index, (clip, relative_path, source_in, source_out, record_in, record_out)) in
        events.iter().enumerate()
    {
        let QiCutClipSource::Asset { asset_id } = &clip.source else {
            unreachable!("composition clips are rejected above")
        };
        let reel = &reels[asset_id];
        let channel = if track.kind == QiCutTrackKind::Audio {
            "A"
        } else {
            "V"
        };
        let edit_type = imported_transitions
            .get(&clip.id)
            .map(|(_, duration_frames)| format!("D {duration_frames:03}"))
            .unwrap_or_else(|| "C".to_owned());
        text.push_str(&format!(
            "{:03} {reel} {channel} {edit_type} {} {} {} {}\n",
            index + 1,
            qicut_frames_to_timecode(*source_in, nominal_frame_rate, timecode_mode)?,
            qicut_frames_to_timecode(*source_out, nominal_frame_rate, timecode_mode)?,
            qicut_frames_to_timecode(*record_in, nominal_frame_rate, timecode_mode)?,
            qicut_frames_to_timecode(*record_out, nominal_frame_rate, timecode_mode)?,
        ));
        text.push_str(&format!("* QiCut CLIP ID: {}\n", qicut_comment(&clip.id)));
        text.push_str(&format!("* QiCut ASSET ID: {}\n", qicut_comment(asset_id)));
        text.push_str(&format!(
            "* QiCut PROJECT RELATIVE MEDIA: {}\n",
            qicut_comment(relative_path)
        ));
        let metadata = QiCutNleEdlClipMetadata::from_clip(
            clip,
            asset_id,
            u64::from(fps_numerator),
            u64::from(fps_denominator),
            *source_in,
            *source_out,
            record_out.saturating_sub(*record_in),
        );
        match metadata.encode()? {
            Some(encoded) => {
                let comment = format!("* QiCut CLIP META V1: {encoded}\n");
                if text.len().saturating_add(comment.len()).saturating_add(1)
                    <= QICUT_NLE_EDL_MAX_BYTES
                {
                    text.push_str(&comment);
                } else {
                    diagnostics.insert(format!(
                        "Clip '{}' QiCut metadata was omitted to keep the EDL within the 2 MiB document limit.",
                        qicut_comment(&clip.id)
                    ));
                }
            }
            None => {
                diagnostics.insert(format!(
                    "Clip '{}' QiCut metadata exceeds the 96 KiB decoded payload limit and was omitted.",
                    qicut_comment(&clip.id)
                ));
            }
        }
        text.push('\n');
    }

    if text.len() > QICUT_NLE_EDL_MAX_BYTES {
        return Err(format!(
            "Rendered EDL exceeds the {QICUT_NLE_EDL_MAX_BYTES}-byte document limit"
        ));
    }

    Ok(QiCutEdlExport {
        text,
        event_count: events.len(),
        diagnostics: diagnostics.into_iter().collect(),
        nominal_frame_rate,
        drop_frame: timecode_mode == QiCutEdlTimecodeMode::DropFrame,
    })
}

fn qicut_edl_frame_rate(frame_rate: QiCutRational) -> Result<(u32, u32, u32), String> {
    let nominal = match (frame_rate.numerator, frame_rate.denominator) {
        (24, 1) | (24_000, 1_001) => 24,
        (25, 1) => 25,
        (30, 1) | (30_000, 1_001) => 30,
        (50, 1) => 50,
        (60, 1) | (60_000, 1_001) => 60,
        _ => {
            return Err(format!(
                "Sequence frame rate {}/{} is not supported by the CMX 3600 interchange tools",
                frame_rate.numerator, frame_rate.denominator
            ));
        }
    };
    Ok((nominal, frame_rate.numerator, frame_rate.denominator))
}

fn qicut_edl_drop_frames_per_minute(fps_numerator: u32, fps_denominator: u32) -> Option<u32> {
    match (fps_numerator, fps_denominator) {
        (30_000, 1_001) => Some(2),
        (60_000, 1_001) => Some(4),
        _ => None,
    }
}

fn qicut_edl_drop_frames_per_minute_for_nominal(nominal_frame_rate: u32) -> Option<u32> {
    match nominal_frame_rate {
        30 => Some(2),
        60 => Some(4),
        _ => None,
    }
}

fn qicut_time_to_frames(
    time_us: u64,
    fps_numerator: u32,
    fps_denominator: u32,
) -> Result<u64, String> {
    let numerator = u128::from(time_us)
        .checked_mul(u128::from(fps_numerator))
        .ok_or_else(|| "Timestamp exceeds the CMX 3600 frame range".to_owned())?;
    let denominator = QICUT_NLE_MICROSECONDS_PER_SECOND * u128::from(fps_denominator);
    let frames = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "Timestamp exceeds the CMX 3600 frame range".to_owned())?
        / denominator;
    u64::try_from(frames).map_err(|_| "Timestamp exceeds the CMX 3600 frame range".to_owned())
}

fn qicut_validate_timecode_range(
    frames: u64,
    nominal_frame_rate: u32,
    timecode_mode: QiCutEdlTimecodeMode,
    clip_id: &str,
) -> Result<(), String> {
    let nominal_max_frames = u64::from(nominal_frame_rate) * 100 * 60 * 60;
    let max_frames = match timecode_mode {
        QiCutEdlTimecodeMode::NonDrop => nominal_max_frames,
        QiCutEdlTimecodeMode::DropFrame => {
            let dropped_per_minute = qicut_edl_drop_frames_per_minute_for_nominal(nominal_frame_rate)
                .ok_or_else(|| {
                    format!(
                        "Clip '{clip_id}' uses drop-frame timecode at unsupported nominal rate {nominal_frame_rate}"
                    )
                })?;
            nominal_max_frames - u64::from(dropped_per_minute) * (6_000 - 600)
        }
    };
    if frames >= max_frames {
        return Err(format!(
            "Clip '{clip_id}' has a timecode at or beyond 100 hours, outside the supported EDL range"
        ));
    }
    Ok(())
}

fn qicut_frames_to_timecode(
    frames: u64,
    nominal_frame_rate: u32,
    timecode_mode: QiCutEdlTimecodeMode,
) -> Result<String, String> {
    let (labeled_frames, separator) = match timecode_mode {
        QiCutEdlTimecodeMode::NonDrop => (frames, ':'),
        QiCutEdlTimecodeMode::DropFrame => {
            let dropped_per_minute = qicut_edl_drop_frames_per_minute_for_nominal(
                nominal_frame_rate,
            )
            .ok_or_else(|| {
                format!("Drop-frame timecode is unsupported at nominal rate {nominal_frame_rate}")
            })?;
            let frames_per_ten_minutes =
                u64::from(nominal_frame_rate) * 600 - u64::from(dropped_per_minute) * 9;
            let frames_per_drop_minute =
                u64::from(nominal_frame_rate) * 60 - u64::from(dropped_per_minute);
            let ten_minute_blocks = frames / frames_per_ten_minutes;
            let remainder = frames % frames_per_ten_minutes;
            let mut dropped_labels = ten_minute_blocks * u64::from(dropped_per_minute) * 9;
            if remainder >= u64::from(dropped_per_minute) {
                dropped_labels += u64::from(dropped_per_minute)
                    * ((remainder - u64::from(dropped_per_minute)) / frames_per_drop_minute);
            }
            (frames + dropped_labels, ';')
        }
    };
    let frame = labeled_frames % u64::from(nominal_frame_rate);
    let total_seconds = labeled_frames / u64::from(nominal_frame_rate);
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let hours = total_minutes / 60;
    if hours >= 100 {
        return Err("EDL timecode exceeds the supported 99-hour range".to_owned());
    }
    Ok(format!(
        "{hours:02}:{minutes:02}:{seconds:02}{separator}{frame:02}"
    ))
}

fn qicut_comment(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

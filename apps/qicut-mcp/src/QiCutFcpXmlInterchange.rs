//! QiCut's linked-media Final Cut Pro XML export adapter.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutObjectFit, QiCutProject,
    QiCutRational, QiCutSequence, QiCutTrack, QiCutTrackKind,
};

const QICUT_FCPXML_TITLE_UID: &str =
    ".../Titles.localized/Bumper:Opener.localized/Basic Title.localized/Basic Title.moti";
const QICUT_MICROSECONDS_PER_SECOND: u64 = 1_000_000;

#[derive(Clone, Debug)]
pub struct QiCutNleXmlAssetMedia {
    pub source_url: String,
    pub probed_duration_us: Option<u64>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
    pub video_frame_rate: Option<QiCutRational>,
    pub video_alpha: Option<bool>,
    pub audio_channels: Option<u32>,
    pub audio_sample_rate_hz: Option<u32>,
}

#[derive(Debug)]
pub struct QiCutFcpxmlExport {
    pub text: String,
    pub media_count: usize,
    pub clip_count: usize,
    pub title_count: usize,
    pub diagnostics: Vec<String>,
    pub drop_frame: bool,
}

/// Return each native composition referenced by the selected sequence, in stable ID order.
pub fn qicut_fcpxml_composition_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let sequence = qicut_fcpxml_sequence(project, sequence_id)?;
    let mut composition_ids = BTreeSet::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            if let QiCutClipSource::Composition { composition_id } = &clip.source {
                if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                    return Err(format!(
                        "Composition clip '{}' is not on a video or overlay track",
                        clip.id
                    ));
                }
                if !project
                    .compositions
                    .iter()
                    .any(|composition| composition.id == *composition_id)
                {
                    return Err(format!(
                        "Clip '{}' references missing composition '{composition_id}'",
                        clip.id
                    ));
                }
                composition_ids.insert(composition_id.clone());
            }
        }
    }
    Ok(composition_ids.into_iter().collect())
}

struct QiCutFcpxmlMediaResource<'a> {
    asset: &'a QiCutAsset,
    media: &'a QiCutNleXmlAssetMedia,
    reference: String,
    format_reference: Option<String>,
    duration_us: u64,
    width: u32,
    height: u32,
    frame_rate: QiCutRational,
}

struct QiCutFcpxmlLane<'a> {
    track: &'a QiCutTrack,
    clips: Vec<&'a QiCutClip>,
    lane: i32,
}

struct QiCutFcpxmlStorySegment<'a> {
    start_us: u64,
    end_us: u64,
    source_start_us: u64,
    speed: QiCutRational,
    track: Option<&'a QiCutTrack>,
    clip: Option<&'a QiCutClip>,
    children: Vec<String>,
}

struct QiCutFcpxmlCaptionItem<'a> {
    track: &'a QiCutTrack,
    cue: &'a qicut_project::QiCutCaptionCue,
}

/// Return the assets an export must resolve, in stable ID order.
pub fn qicut_fcpxml_asset_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let sequence = qicut_fcpxml_sequence(project, sequence_id)?;
    let mut asset_ids = BTreeSet::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    asset_ids.insert(asset_id.clone());
                }
                QiCutClipSource::Composition { .. } => {
                    return Err(format!(
                        "Clip '{}' uses a native composition; render it to media before FCPXML export",
                        clip.id
                    ));
                }
            }
        }
    }
    Ok(asset_ids.into_iter().collect())
}

/// Render one QiCut sequence as an FCPXML 1.10 document with linked original media.
pub fn qicut_render_fcpxml(
    project: &QiCutProject,
    sequence_id: &str,
    resolved_media: &BTreeMap<String, QiCutNleXmlAssetMedia>,
) -> Result<QiCutFcpxmlExport, String> {
    let sequence = qicut_fcpxml_sequence(project, sequence_id)?;
    if sequence.width == 0 || sequence.height == 0 || !sequence.frame_rate.is_valid() {
        return Err("FCPXML export requires a valid sequence size and frame rate".to_owned());
    }
    let required_assets = qicut_fcpxml_asset_ids(project, sequence_id)?;
    let mut resources = Vec::with_capacity(required_assets.len());
    let mut asset_by_id = BTreeMap::new();
    let mut diagnostics = BTreeSet::new();
    for asset_id in &required_assets {
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .ok_or_else(|| format!("FCPXML clip references missing asset '{asset_id}'"))?;
        let media = resolved_media
            .get(asset_id)
            .ok_or_else(|| format!("FCPXML export did not resolve asset '{asset_id}'"))?;
        if media.source_url.trim().is_empty() || media.source_url.chars().any(char::is_control) {
            return Err(format!(
                "Asset '{asset_id}' has an invalid linked-media URL"
            ));
        }
        match asset.kind {
            QiCutAssetKind::Audio if media.audio_channels.is_none() => {
                return Err(format!(
                    "Audio asset '{asset_id}' has no probed audio stream"
                ));
            }
            QiCutAssetKind::Video
                if media.video_width.is_none() || media.video_height.is_none() =>
            {
                return Err(format!(
                    "Video asset '{asset_id}' has no probed video dimensions"
                ));
            }
            QiCutAssetKind::Image
                if media.video_width.is_none() || media.video_height.is_none() =>
            {
                return Err(format!(
                    "Image asset '{asset_id}' has no probed image dimensions"
                ));
            }
            _ => {}
        }
        let (duration_us, width, height, frame_rate) =
            qicut_fcpxml_media_geometry(sequence, asset, media)?;
        let resource_index = resources.len() + 1;
        let reference = format!("asset-{resource_index}");
        let format_reference =
            (asset.kind != QiCutAssetKind::Audio).then(|| format!("format-asset-{resource_index}"));
        let resource = QiCutFcpxmlMediaResource {
            asset,
            media,
            reference,
            format_reference,
            duration_us,
            width,
            height,
            frame_rate,
        };
        asset_by_id.insert(asset_id.as_str(), resources.len());
        resources.push(resource);
    }

    let mut timeline_duration_us = 0_u64;
    for track in &sequence.tracks {
        for clip in &track.clips {
            let duration = clip
                .timeline_duration_us()
                .ok_or_else(|| format!("Clip '{}' has an invalid playback range", clip.id))?;
            let end = clip
                .start_us
                .checked_add(duration)
                .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
            timeline_duration_us = timeline_duration_us.max(end);
        }
        for cue in &track.captions {
            timeline_duration_us = timeline_duration_us.max(cue.end_us);
        }
    }
    let frame_duration_us = qicut_fcpxml_time_us_from_rate(sequence.frame_rate)?;
    timeline_duration_us = timeline_duration_us.max(frame_duration_us);

    let video_tracks = sequence
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .collect::<Vec<_>>();
    let primary_track_index = video_tracks
        .iter()
        .find(|(_, track)| track.kind == QiCutTrackKind::Video)
        .or_else(|| video_tracks.first())
        .map(|(index, _)| *index);

    let mut primary_clips = Vec::new();
    let mut primary_track = None;
    let mut visual_lanes = Vec::<QiCutFcpxmlLane>::new();
    let mut next_visual_lane = 1_i32;
    let mut audio_lanes = Vec::<QiCutFcpxmlLane>::new();
    let mut next_audio_lane = -1_i32;
    for (track_index, track) in sequence.tracks.iter().enumerate() {
        if track.kind == QiCutTrackKind::Captions {
            if !track.clips.is_empty() {
                return Err(format!(
                    "Caption track '{}' contains media clips instead of timed cues",
                    track.name
                ));
            }
            continue;
        }
        let track_has_audio = (track.kind == QiCutTrackKind::Audio && !track.clips.is_empty())
            || track.clips.iter().any(|clip| {
                let QiCutClipSource::Asset { asset_id } = &clip.source else {
                    return false;
                };
                resolved_media
                    .get(asset_id)
                    .is_some_and(|media| media.audio_channels.is_some())
            });
        if track_has_audio && track.audio_pan.abs() > f64::EPSILON {
            diagnostics.insert(format!(
                "Track '{}' uses track-level audio pan that FCPXML export does not preserve.",
                qicut_fcpxml_comment(&track.name)
            ));
        }
        let allocated_lanes = qicut_fcpxml_allocate_clip_lanes(track)?;
        for (lane_index, clips) in allocated_lanes.into_iter().enumerate() {
            if clips.is_empty() {
                continue;
            }
            match track.kind {
                QiCutTrackKind::Video | QiCutTrackKind::Overlay => {
                    for clip in &clips {
                        let QiCutClipSource::Asset { asset_id } = &clip.source else {
                            unreachable!("composition clips were rejected during asset discovery")
                        };
                        if !matches!(
                            project
                                .assets
                                .iter()
                                .find(|asset| asset.id == *asset_id)
                                .map(|a| a.kind),
                            Some(QiCutAssetKind::Video | QiCutAssetKind::Image)
                        ) {
                            return Err(format!(
                                "Video lane '{}' contains non-visual asset '{asset_id}'",
                                track.name
                            ));
                        }
                    }
                    if Some(track_index) == primary_track_index && lane_index == 0 {
                        primary_track = Some(track);
                        primary_clips = clips;
                    } else {
                        visual_lanes.push(QiCutFcpxmlLane {
                            track,
                            clips,
                            lane: next_visual_lane,
                        });
                        next_visual_lane = next_visual_lane.checked_add(1).ok_or_else(|| {
                            "FCPXML visual lane count exceeds the supported range".to_owned()
                        })?;
                    }
                }
                QiCutTrackKind::Audio => {
                    for clip in &clips {
                        let QiCutClipSource::Asset { asset_id } = &clip.source else {
                            unreachable!("composition clips were rejected during asset discovery")
                        };
                        let asset = project
                            .assets
                            .iter()
                            .find(|asset| asset.id == *asset_id)
                            .ok_or_else(|| format!("Missing asset '{asset_id}'"))?;
                        if asset.kind == QiCutAssetKind::Image {
                            return Err(format!(
                                "Audio lane '{}' contains still image asset '{asset_id}'",
                                track.name
                            ));
                        }
                        if asset.kind == QiCutAssetKind::Video
                            && resolved_media
                                .get(asset_id)
                                .is_none_or(|media| media.audio_channels.is_none())
                        {
                            return Err(format!(
                                "Video asset '{asset_id}' has no probed audio stream for audio-track export"
                            ));
                        }
                    }
                    audio_lanes.push(QiCutFcpxmlLane {
                        track,
                        clips,
                        lane: next_audio_lane,
                    });
                    next_audio_lane = next_audio_lane.checked_sub(1).ok_or_else(|| {
                        "FCPXML audio lane count exceeds the supported range".to_owned()
                    })?;
                }
                QiCutTrackKind::Captions => unreachable!("caption tracks are handled above"),
            }
        }
    }

    let mut primary = qicut_fcpxml_storyline(&primary_clips, primary_track, timeline_duration_us)?;
    for lane in &visual_lanes {
        qicut_fcpxml_attach_media_lane(
            project,
            sequence,
            lane,
            &asset_by_id,
            &resources,
            &mut primary,
            &mut diagnostics,
        )?;
    }
    for lane in &audio_lanes {
        qicut_fcpxml_attach_media_lane(
            project,
            sequence,
            lane,
            &asset_by_id,
            &resources,
            &mut primary,
            &mut diagnostics,
        )?;
    }

    let caption_items = qicut_fcpxml_caption_lanes(sequence);
    let mut title_count = 0_usize;
    let mut next_title_style = 0_usize;
    for (lane_index, items) in caption_items.iter().enumerate() {
        let lane = next_visual_lane
            .checked_add(
                i32::try_from(lane_index).map_err(|_| {
                    "FCPXML subtitle lane count exceeds the supported range".to_owned()
                })?,
            )
            .ok_or_else(|| "FCPXML subtitle lane count exceeds the supported range".to_owned())?;
        for item in items {
            if item.cue.text.trim().is_empty() || item.cue.end_us <= item.cue.start_us {
                continue;
            }
            if !item.cue.settings.is_empty() || !item.track.caption_styles.is_empty() {
                diagnostics.insert(format!(
                    "Caption track '{}' uses WebVTT placement or CSS styling that FCPXML Basic Titles do not preserve.",
                    qicut_fcpxml_comment(&item.track.name)
                ));
            }
            if item.cue.text.contains('<') {
                diagnostics.insert(format!(
                    "Caption '{}' uses inline WebVTT markup; FCPXML export flattens it to plain title text.",
                    qicut_fcpxml_comment(&item.cue.id)
                ));
            }
            for segment in &mut primary {
                let part_start = item.cue.start_us.max(segment.start_us);
                let part_end = item.cue.end_us.min(segment.end_us);
                if part_end <= part_start {
                    continue;
                }
                next_title_style += 1;
                title_count += 1;
                let parent_offset = qicut_fcpxml_parent_offset(segment, part_start)?;
                let parent_duration =
                    qicut_fcpxml_multiply_by_rate(part_end - part_start, segment.speed)?;
                segment.children.extend(qicut_fcpxml_title_lines(
                    sequence,
                    item.track,
                    item.cue,
                    lane,
                    parent_offset,
                    parent_duration,
                    next_title_style,
                ));
            }
        }
    }

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.10\">\n  <resources>\n");
    xml.push_str(&format!(
        "    <format id=\"sequence-format\" frameDuration=\"{}\" width=\"{}\" height=\"{}\" colorSpace=\"1-1-1 (Rec. 709)\"/>\n",
        qicut_fcpxml_frame_duration(sequence.frame_rate)?,
        sequence.width,
        sequence.height,
    ));
    for resource in &resources {
        if let Some(format_reference) = &resource.format_reference {
            xml.push_str(&format!(
                "    <format id=\"{}\" frameDuration=\"{}\" width=\"{}\" height=\"{}\" colorSpace=\"1-1-1 (Rec. 709)\"/>\n",
                format_reference,
                qicut_fcpxml_frame_duration(resource.frame_rate)?,
                resource.width,
                resource.height,
            ));
        }
        let mut attributes = vec![
            format!("id=\"{}\"", resource.reference),
            format!(
                "name=\"{}\"",
                qicut_fcpxml_attribute(qicut_fcpxml_asset_name(resource.asset))
            ),
            "start=\"0s\"".to_owned(),
            format!("duration=\"{}\"", qicut_fcpxml_time(resource.duration_us)),
        ];
        if resource.asset.kind != QiCutAssetKind::Audio {
            attributes.push("hasVideo=\"1\"".to_owned());
            attributes.push(format!(
                "format=\"{}\"",
                resource
                    .format_reference
                    .as_deref()
                    .unwrap_or("sequence-format")
            ));
            attributes.push("videoSources=\"1\"".to_owned());
        }
        if resource.asset.kind == QiCutAssetKind::Audio || resource.media.audio_channels.is_some() {
            attributes.push("hasAudio=\"1\"".to_owned());
            attributes.push("audioSources=\"1\"".to_owned());
            if let Some(channels) = resource.media.audio_channels {
                attributes.push(format!("audioChannels=\"{channels}\""));
            }
            if let Some(sample_rate) = resource.media.audio_sample_rate_hz {
                attributes.push(format!("audioRate=\"{sample_rate}\""));
            }
        }
        xml.push_str(&format!("    <asset {}>\n", attributes.join(" ")));
        xml.push_str(&format!(
            "      <media-rep kind=\"original-media\" src=\"{}\"/>\n",
            qicut_fcpxml_attribute(&resource.media.source_url)
        ));
        xml.push_str(&format!(
            "      <metadata><md key=\"com.qicut.asset-id\" value=\"{}\"/></metadata>\n",
            qicut_fcpxml_attribute(&resource.asset.id)
        ));
        xml.push_str("    </asset>\n");
    }
    if title_count > 0 {
        xml.push_str(&format!(
            "    <effect id=\"qicut-basic-title\" name=\"Basic Title\" uid=\"{}\"/>\n",
            qicut_fcpxml_attribute(QICUT_FCPXML_TITLE_UID)
        ));
    }
    xml.push_str("  </resources>\n  <library>\n");
    xml.push_str(&format!(
        "    <event name=\"{}\">\n      <project name=\"{}\">\n        <sequence format=\"sequence-format\" duration=\"{}\" tcStart=\"0s\" tcFormat=\"{}\" audioLayout=\"stereo\" audioRate=\"{}\">\n          <spine>\n",
        qicut_fcpxml_attribute(&sequence.name),
        qicut_fcpxml_attribute(&sequence.name),
        qicut_fcpxml_time(timeline_duration_us),
        if qicut_fcpxml_drop_frame(sequence.frame_rate) {
            "DF"
        } else {
            "NDF"
        },
        qicut_fcpxml_audio_rate(sequence.audio_sample_rate),
    ));
    for segment in &primary {
        qicut_fcpxml_write_story_segment(
            &mut xml,
            project,
            sequence,
            segment,
            &asset_by_id,
            &resources,
            &mut diagnostics,
        )?;
    }
    xml.push_str(
        "          </spine>\n        </sequence>\n      </project>\n    </event>\n  </library>\n</fcpxml>\n",
    );

    Ok(QiCutFcpxmlExport {
        text: xml,
        media_count: resources.len(),
        clip_count: sequence.tracks.iter().map(|track| track.clips.len()).sum(),
        title_count,
        diagnostics: diagnostics.into_iter().collect(),
        drop_frame: qicut_fcpxml_drop_frame(sequence.frame_rate),
    })
}

fn qicut_fcpxml_sequence<'a>(
    project: &'a QiCutProject,
    sequence_id: &str,
) -> Result<&'a QiCutSequence, String> {
    project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))
}

fn qicut_fcpxml_media_geometry(
    sequence: &QiCutSequence,
    asset: &QiCutAsset,
    media: &QiCutNleXmlAssetMedia,
) -> Result<(u64, u32, u32, QiCutRational), String> {
    let used_source_duration = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| {
            matches!(&clip.source, QiCutClipSource::Asset { asset_id } if asset_id == &asset.id)
        })
        .map(|clip| clip.source_out_us)
        .max()
        .unwrap_or(0);
    let duration = asset
        .duration_us
        .or(media.probed_duration_us)
        .unwrap_or(used_source_duration)
        .max(used_source_duration);
    if duration == 0 {
        return Err(format!(
            "Asset '{}' has no usable duration for FCPXML export",
            asset.id
        ));
    }
    let width = media.video_width.unwrap_or(sequence.width).max(1);
    let height = media.video_height.unwrap_or(sequence.height).max(1);
    let frame_rate = media
        .video_frame_rate
        .filter(|rate| rate.is_valid())
        .unwrap_or(sequence.frame_rate);
    if frame_rate.numerator == 0 || frame_rate.denominator == 0 {
        return Err(format!(
            "Asset '{}' has an invalid source frame rate",
            asset.id
        ));
    }
    Ok((duration, width, height, frame_rate))
}

fn qicut_fcpxml_allocate_clip_lanes(track: &QiCutTrack) -> Result<Vec<Vec<&QiCutClip>>, String> {
    let mut clips = track.clips.iter().collect::<Vec<_>>();
    clips.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut lanes = Vec::<Vec<&QiCutClip>>::new();
    let mut lane_ends = Vec::<u64>::new();
    for clip in clips {
        let duration = clip
            .timeline_duration_us()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| format!("Clip '{}' has an invalid playback range", clip.id))?;
        let end = clip
            .start_us
            .checked_add(duration)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
        let lane_index = lane_ends
            .iter()
            .position(|lane_end| *lane_end <= clip.start_us)
            .unwrap_or(lane_ends.len());
        if lane_index == lanes.len() {
            lanes.push(Vec::new());
            lane_ends.push(end);
        } else {
            lane_ends[lane_index] = end;
        }
        lanes[lane_index].push(clip);
    }
    Ok(lanes)
}

fn qicut_fcpxml_storyline<'a>(
    clips: &[&'a QiCutClip],
    track: Option<&'a QiCutTrack>,
    duration_us: u64,
) -> Result<Vec<QiCutFcpxmlStorySegment<'a>>, String> {
    let mut ordered = clips.to_vec();
    ordered.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut segments = Vec::new();
    let mut cursor = 0_u64;
    for clip in ordered {
        let clip_duration = clip
            .timeline_duration_us()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| format!("Primary clip '{}' has an invalid duration", clip.id))?;
        let clip_end = clip
            .start_us
            .checked_add(clip_duration)
            .ok_or_else(|| format!("Primary clip '{}' timeline end overflows", clip.id))?;
        if clip.start_us < cursor {
            return Err(format!(
                "Primary storyline contains overlapping clips near '{}'",
                clip.id
            ));
        }
        if clip.start_us > cursor {
            segments.push(QiCutFcpxmlStorySegment {
                start_us: cursor,
                end_us: clip.start_us,
                source_start_us: 0,
                speed: QiCutRational::ONE,
                track: None,
                clip: None,
                children: Vec::new(),
            });
        }
        segments.push(QiCutFcpxmlStorySegment {
            start_us: clip.start_us,
            end_us: clip_end,
            source_start_us: clip.source_in_us,
            speed: clip.playback_rate,
            track: Some(
                track.ok_or_else(|| {
                    format!("Primary clip '{}' has no owning QiCut track", clip.id)
                })?,
            ),
            clip: Some(clip),
            children: Vec::new(),
        });
        cursor = clip_end;
    }
    if cursor < duration_us {
        segments.push(QiCutFcpxmlStorySegment {
            start_us: cursor,
            end_us: duration_us,
            source_start_us: 0,
            speed: QiCutRational::ONE,
            track: None,
            clip: None,
            children: Vec::new(),
        });
    }
    if segments.is_empty() {
        segments.push(QiCutFcpxmlStorySegment {
            start_us: 0,
            end_us: duration_us,
            source_start_us: 0,
            speed: QiCutRational::ONE,
            track: None,
            clip: None,
            children: Vec::new(),
        });
    }
    Ok(segments)
}

fn qicut_fcpxml_attach_media_lane(
    project: &QiCutProject,
    sequence: &QiCutSequence,
    lane: &QiCutFcpxmlLane<'_>,
    asset_by_id: &BTreeMap<&str, usize>,
    resources: &[QiCutFcpxmlMediaResource<'_>],
    primary: &mut [QiCutFcpxmlStorySegment<'_>],
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    for clip in &lane.clips {
        let duration = clip
            .timeline_duration_us()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| format!("Clip '{}' has an invalid duration", clip.id))?;
        let clip_end = clip
            .start_us
            .checked_add(duration)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
        let QiCutClipSource::Asset { asset_id } = &clip.source else {
            return Err(format!(
                "Clip '{}' uses a composition that was not converted to companion media before FCPXML generation",
                clip.id
            ));
        };
        let resource_index = *asset_by_id
            .get(asset_id.as_str())
            .ok_or_else(|| format!("FCPXML asset '{asset_id}' was not prepared"))?;
        let resource = &resources[resource_index];
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .ok_or_else(|| format!("FCPXML asset '{asset_id}' is missing"))?;
        for segment in primary.iter_mut() {
            let part_start = clip.start_us.max(segment.start_us);
            let part_end = clip_end.min(segment.end_us);
            if part_end <= part_start {
                continue;
            }
            let clip_delta = part_start - clip.start_us;
            let source_delta = qicut_fcpxml_multiply_by_rate(clip_delta, clip.playback_rate)?;
            let source_in = clip
                .source_in_us
                .checked_add(source_delta)
                .ok_or_else(|| format!("Clip '{}' source offset overflows", clip.id))?;
            let offset = qicut_fcpxml_parent_offset(segment, part_start)?;
            let part_duration = part_end - part_start;
            let visual = matches!(
                lane.track.kind,
                QiCutTrackKind::Video | QiCutTrackKind::Overlay
            );
            let mut lines = qicut_fcpxml_clip_lines(
                sequence,
                lane.track,
                clip,
                asset,
                resource,
                lane.lane,
                offset,
                segment.speed,
                source_in,
                part_duration,
                clip_delta,
                visual,
                lane.track.enabled
                    && (!matches!(lane.track.kind, QiCutTrackKind::Audio) || !lane.track.muted),
                diagnostics,
            )?;
            segment.children.append(&mut lines);
        }
    }
    Ok(())
}

fn qicut_fcpxml_parent_offset(
    segment: &QiCutFcpxmlStorySegment<'_>,
    timeline_time_us: u64,
) -> Result<u64, String> {
    let local_time = timeline_time_us
        .checked_sub(segment.start_us)
        .ok_or_else(|| "FCPXML connection begins before its parent segment".to_owned())?;
    segment
        .source_start_us
        .checked_add(qicut_fcpxml_multiply_by_rate(local_time, segment.speed)?)
        .ok_or_else(|| "FCPXML connection offset overflows".to_owned())
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_clip_lines(
    sequence: &QiCutSequence,
    track: &QiCutTrack,
    clip: &QiCutClip,
    asset: &QiCutAsset,
    resource: &QiCutFcpxmlMediaResource<'_>,
    lane: i32,
    offset_us: u64,
    parent_speed: QiCutRational,
    source_in_us: u64,
    timeline_duration_us: u64,
    local_clip_offset_us: u64,
    visual: bool,
    track_enabled: bool,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let (speed_numerator, speed_denominator) =
        qicut_fcpxml_relative_speed(clip.playback_rate, parent_speed)?;
    let speed = speed_numerator as f64 / speed_denominator as f64;
    let parent_duration_us = qicut_fcpxml_multiply_by_rate(timeline_duration_us, parent_speed)?;
    let start_us = if visual {
        source_in_us
    } else {
        qicut_fcpxml_divide_by_speed(source_in_us, speed_numerator, speed_denominator)?
    };
    let mut lines = Vec::new();
    let name = format!("{} · {}", track.name, qicut_fcpxml_asset_name(asset));
    let enabled = track_enabled && clip.enabled;
    if visual {
        lines.push(format!(
            "              <clip format=\"sequence-format\" name=\"{}\" lane=\"{lane}\" offset=\"{}\" start=\"{}\" duration=\"{}\" enabled=\"{}\">",
            qicut_fcpxml_attribute(&name),
            qicut_fcpxml_time(offset_us),
            qicut_fcpxml_time(source_in_us),
            qicut_fcpxml_time(parent_duration_us),
            u8::from(enabled),
        ));
        lines.push(format!(
            "                <video ref=\"{}\" name=\"{}\" offset=\"{}\" start=\"{}\" duration=\"{}\">",
            resource.reference,
            qicut_fcpxml_attribute(&name),
            qicut_fcpxml_time(source_in_us),
            qicut_fcpxml_time(qicut_fcpxml_divide_by_speed(
                source_in_us,
                speed_numerator,
                speed_denominator,
            )?),
            qicut_fcpxml_time(parent_duration_us),
        ));
        if (speed - 1.0).abs() > f64::EPSILON {
            let map_time_us = qicut_fcpxml_divide_by_speed(
                resource.duration_us,
                speed_numerator,
                speed_denominator,
            )?;
            lines.extend([
                "                  <timeMap preservesPitch=\"1\">".to_owned(),
                "                    <timept time=\"0s\" value=\"0s\" interp=\"linear\"/>"
                    .to_owned(),
                format!(
                    "                    <timept time=\"{}\" value=\"{}\" interp=\"linear\"/>",
                    qicut_fcpxml_time(map_time_us),
                    qicut_fcpxml_time(resource.duration_us),
                ),
                "                  </timeMap>".to_owned(),
            ]);
        }
        lines.push("                  <adjust-conform type=\"none\"/>".to_owned());
        lines.extend(qicut_fcpxml_visual_adjustments(
            sequence,
            clip,
            resource,
            source_in_us,
            timeline_duration_us,
            local_clip_offset_us,
            diagnostics,
        )?);
        lines.extend(qicut_fcpxml_opacity_adjustment(
            clip,
            source_in_us,
            timeline_duration_us,
            local_clip_offset_us,
            diagnostics,
        )?);
        if resource.media.audio_channels.is_some() {
            lines.push(format!(
                "                  <audio ref=\"{}\" name=\"{} audio\" lane=\"-1\" offset=\"{}\" start=\"{}\" duration=\"{}\" enabled=\"{}\" role=\"dialogue.QiCut Footage\">",
                resource.reference,
                qicut_fcpxml_attribute(&name),
                qicut_fcpxml_time(source_in_us),
                qicut_fcpxml_time(source_in_us),
                qicut_fcpxml_time(parent_duration_us),
                u8::from(track_enabled && clip.enabled && !track.muted),
            ));
            lines.extend(qicut_fcpxml_audio_adjustments(
                clip,
                source_in_us,
                timeline_duration_us,
                local_clip_offset_us,
                diagnostics,
            )?);
            lines.push("                  </audio>".to_owned());
        }
        lines.extend([
            "                </video>".to_owned(),
            "              </clip>".to_owned(),
        ]);
    } else {
        let role = format!("dialogue.QiCut {}", qicut_fcpxml_role_name(&track.name));
        lines.push(format!(
            "              <audio ref=\"{}\" name=\"{}\" lane=\"{lane}\" offset=\"{}\" start=\"{}\" duration=\"{}\" enabled=\"{}\" role=\"{}\">",
            resource.reference,
            qicut_fcpxml_attribute(&name),
            qicut_fcpxml_time(offset_us),
            qicut_fcpxml_time(start_us),
            qicut_fcpxml_time(parent_duration_us),
            u8::from(enabled),
            qicut_fcpxml_attribute(&role),
        ));
        if (speed - 1.0).abs() > f64::EPSILON {
            let map_time_us = qicut_fcpxml_divide_by_speed(
                resource.duration_us,
                speed_numerator,
                speed_denominator,
            )?;
            lines.extend([
                "                <timeMap preservesPitch=\"1\">".to_owned(),
                "                  <timept time=\"0s\" value=\"0s\" interp=\"linear\"/>".to_owned(),
                format!(
                    "                  <timept time=\"{}\" value=\"{}\" interp=\"linear\"/>",
                    qicut_fcpxml_time(map_time_us),
                    qicut_fcpxml_time(resource.duration_us),
                ),
                "                </timeMap>".to_owned(),
            ]);
        }
        lines.extend(qicut_fcpxml_audio_adjustments(
            clip,
            source_in_us,
            timeline_duration_us,
            local_clip_offset_us,
            diagnostics,
        )?);
        lines.push("              </audio>".to_owned());
    }
    let _ = asset;
    Ok(lines)
}

#[allow(clippy::too_many_arguments)]
fn qicut_fcpxml_visual_adjustments(
    sequence: &QiCutSequence,
    clip: &QiCutClip,
    resource: &QiCutFcpxmlMediaResource<'_>,
    source_in_us: u64,
    timeline_duration_us: u64,
    local_clip_offset_us: u64,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let visual = &clip.visual;
    let (box_width, box_height) = match (visual.width_px, visual.height_px) {
        (Some(width), Some(height)) => (f64::from(width), f64::from(height)),
        (Some(width), None) => (
            f64::from(width),
            f64::from(width) * f64::from(resource.height) / f64::from(resource.width),
        ),
        (None, Some(height)) => (
            f64::from(height) * f64::from(resource.width) / f64::from(resource.height),
            f64::from(height),
        ),
        (None, None) => (f64::from(sequence.width), f64::from(sequence.height)),
    };
    let source_width = f64::from(resource.width);
    let source_height = f64::from(resource.height);
    if visual.object_position != Default::default() {
        diagnostics.insert(format!(
            "Clip '{}' uses non-center object-position; FCPXML does not preserve QiCut media framing.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    let (scale_x, scale_y) = match visual.fit {
        QiCutObjectFit::Contain => {
            let scale = (box_width / source_width).min(box_height / source_height);
            (scale, scale)
        }
        QiCutObjectFit::Cover => {
            let scale = (box_width / source_width).max(box_height / source_height);
            diagnostics.insert(format!(
                "Clip '{}' uses object-fit cover; FCPXML scale is preserved but the QiCut box crop may need manual adjustment.",
                qicut_fcpxml_comment(&clip.id)
            ));
            (scale, scale)
        }
        QiCutObjectFit::Fill => (box_width / source_width, box_height / source_height),
    };
    let position_x = visual.x_px + box_width / 2.0 - f64::from(sequence.width) / 2.0;
    let position_y = f64::from(sequence.height) / 2.0 - (visual.y_px + box_height / 2.0);
    let mut lines = Vec::new();
    let mut parameters = Vec::new();
    for (property, name) in [
        (qicut_project::QiCutAnimatedProperty::Position, "position"),
        (qicut_project::QiCutAnimatedProperty::Scale, "scale"),
        (
            qicut_project::QiCutAnimatedProperty::RotationDeg,
            "rotation",
        ),
    ] {
        let Some(track) = clip
            .animations
            .iter()
            .find(|track| track.property == property)
        else {
            continue;
        };
        let times = qicut_fcpxml_animation_times(
            track,
            clip.animation_offset_us
                .saturating_add(local_clip_offset_us),
            timeline_duration_us,
            diagnostics,
            &clip.id,
        );
        let mut keys = Vec::new();
        for local in times {
            let Some(value) = track.sample(
                clip.animation_offset_us
                    .saturating_add(local_clip_offset_us)
                    .saturating_add(local),
            ) else {
                continue;
            };
            let value = match (property, value) {
                (
                    qicut_project::QiCutAnimatedProperty::Position,
                    qicut_project::QiCutValue::Vector2 { x, y },
                ) => format!(
                    "{} {}",
                    qicut_fcpxml_decimal(x + box_width / 2.0 - f64::from(sequence.width) / 2.0),
                    qicut_fcpxml_decimal(f64::from(sequence.height) / 2.0 - y - box_height / 2.0)
                ),
                (
                    qicut_project::QiCutAnimatedProperty::Scale,
                    qicut_project::QiCutValue::Vector2 { x, y },
                ) => format!(
                    "{} {}",
                    qicut_fcpxml_decimal(scale_x * x),
                    qicut_fcpxml_decimal(scale_y * y)
                ),
                (
                    qicut_project::QiCutAnimatedProperty::RotationDeg,
                    qicut_project::QiCutValue::Scalar { value },
                ) => qicut_fcpxml_decimal(value),
                _ => continue,
            };
            let source = source_in_us
                .checked_add(qicut_fcpxml_multiply_by_rate(local, clip.playback_rate)?)
                .ok_or_else(|| "FCPXML animation source time overflows".to_owned())?;
            keys.push(format!(
                "                    <keyframe time=\"{}\" value=\"{value}\" interp=\"linear\"/>",
                qicut_fcpxml_time(source)
            ));
        }
        if !keys.is_empty() {
            parameters.push(format!("                  <param name=\"{name}\"><keyframeAnimation>\n{}\n                  </keyframeAnimation></param>", keys.join("\n")));
        }
    }
    if !parameters.is_empty() {
        lines.push(format!("                  <adjust-transform position=\"{} {}\" scale=\"{} {}\" rotation=\"{}\">\n{}\n                  </adjust-transform>", qicut_fcpxml_decimal(position_x), qicut_fcpxml_decimal(position_y), qicut_fcpxml_decimal(scale_x), qicut_fcpxml_decimal(scale_y), qicut_fcpxml_decimal(visual.rotation_deg), parameters.join("\n")));
    } else if position_x.abs() > 1e-9
        || position_y.abs() > 1e-9
        || (scale_x - 1.0).abs() > 1e-9
        || (scale_y - 1.0).abs() > 1e-9
        || visual.rotation_deg.abs() > 1e-9
    {
        lines.push(format!(
            "                  <adjust-transform position=\"{} {}\" scale=\"{} {}\" rotation=\"{}\"/>",
            qicut_fcpxml_decimal(position_x),
            qicut_fcpxml_decimal(position_y),
            qicut_fcpxml_decimal(scale_x),
            qicut_fcpxml_decimal(scale_y),
            qicut_fcpxml_decimal(visual.rotation_deg),
        ));
    }
    if visual.crop != Default::default()
        || visual.mask.is_some()
        || visual.mask_fade.is_some()
        || visual.mask_stroke.is_some()
    {
        diagnostics.insert(format!(
            "Clip '{}' uses a crop or mask that FCPXML export does not preserve.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    if visual.anchor != Default::default() {
        diagnostics.insert(format!(
            "Clip '{}' uses a non-center transform anchor that FCPXML export does not preserve.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    if visual.blend_mode != Default::default()
        || visual.color_adjust != Default::default()
        || *visual.color_wheels != Default::default()
        || !visual.effects.is_empty()
    {
        diagnostics.insert(format!(
            "Clip '{}' has blend, grade, or effect settings that FCPXML export does not preserve.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    let has_audio_pan = clip.audio_pan.abs() > f64::EPSILON
        || clip
            .animations
            .iter()
            .any(|track| track.property == qicut_project::QiCutAnimatedProperty::AudioPan);
    if has_audio_pan && resource.media.audio_channels.is_none() {
        diagnostics.insert(format!(
            "Clip '{}' uses audio pan but has no audio stream in the FCPXML media resource.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    if clip.animations.iter().any(|track| !match track.property {
        qicut_project::QiCutAnimatedProperty::Position
        | qicut_project::QiCutAnimatedProperty::Scale
        | qicut_project::QiCutAnimatedProperty::RotationDeg
        | qicut_project::QiCutAnimatedProperty::Opacity => true,
        qicut_project::QiCutAnimatedProperty::AudioPan => resource.media.audio_channels.is_some(),
        _ => false,
    }) {
        diagnostics.insert(format!(
            "Clip '{}' has animation tracks that FCPXML export does not preserve.",
            qicut_fcpxml_comment(&clip.id)
        ));
    }
    Ok(lines)
}

fn qicut_fcpxml_animation_times(
    track: &qicut_project::QiCutAnimationTrack,
    offset: u64,
    duration: u64,
    diagnostics: &mut BTreeSet<String>,
    clip_id: &str,
) -> BTreeSet<u64> {
    let end = offset.saturating_add(duration);
    let mut times = BTreeSet::from([0, duration]);
    for key in &track.keyframes {
        if let Some(local) = key
            .at_us
            .checked_sub(offset)
            .filter(|local| *local <= duration)
        {
            times.insert(local);
        }
    }
    for pair in track.keyframes.windows(2) {
        let (left, right) = (&pair[0], &pair[1]);
        if right.at_us <= offset || left.at_us >= end {
            continue;
        }
        if left.easing == qicut_project::QiCutEasing::Bezier {
            for step in 1..32u64 {
                let time = left.at_us.saturating_add(
                    (u128::from(right.at_us - left.at_us) * u128::from(step) / 32) as u64,
                );
                if let Some(local) = time.checked_sub(offset).filter(|local| *local <= duration) {
                    times.insert(local);
                }
            }
            diagnostics.insert(format!(
                "Clip '{clip_id}' Bezier curves are sampled into linear FCPXML keys."
            ));
        } else if left.easing == qicut_project::QiCutEasing::Hold {
            let time = right.at_us.saturating_sub(1);
            if let Some(local) = time.checked_sub(offset).filter(|local| *local <= duration) {
                times.insert(local);
            }
            diagnostics.insert(format!(
                "Clip '{clip_id}' hold curves are approximated by linear FCPXML keys."
            ));
        }
    }
    if times.len() > 2_048 {
        let ordered = times.into_iter().collect::<Vec<_>>();
        let mut reduced = BTreeSet::new();
        for index in 0..2_048 {
            reduced.insert(ordered[index * (ordered.len() - 1) / 2_047]);
        }
        diagnostics.insert(format!(
            "Clip '{clip_id}' FCPXML animation was reduced to 2048 samples."
        ));
        return reduced;
    }
    times
}

fn qicut_fcpxml_opacity_adjustment(
    clip: &QiCutClip,
    source_in_us: u64,
    duration: u64,
    local_offset: u64,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let track = clip
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity);
    let mut times = track.map_or_else(
        || BTreeSet::from([0, duration]),
        |track| {
            qicut_fcpxml_animation_times(
                track,
                clip.animation_offset_us.saturating_add(local_offset),
                duration,
                diagnostics,
                &clip.id,
            )
        },
    );
    if clip.visual_fade_in_us > 0 || clip.visual_fade_out_us > 0 {
        let origin = if clip.visual_fade_origin_duration_us == 0 {
            clip.timeline_duration_us()
                .ok_or_else(|| "Invalid clip duration".to_owned())?
        } else {
            clip.visual_fade_origin_duration_us
        };
        let start = clip.visual_fade_offset_us.saturating_add(local_offset);
        for boundary in [
            clip.visual_fade_in_us,
            origin.saturating_sub(clip.visual_fade_out_us),
        ] {
            if let Some(local) = boundary
                .checked_sub(start)
                .filter(|local| *local <= duration)
            {
                times.insert(local);
            }
        }
    }
    if track.is_none() && clip.visual_fade_in_us == 0 && clip.visual_fade_out_us == 0 {
        return Ok(if clip.visual.opacity < 1.0 {
            vec![format!(
                "                  <adjust-blend amount=\"{}\"/>",
                qicut_fcpxml_decimal(clip.visual.opacity)
            )]
        } else {
            Vec::new()
        });
    }
    let origin = if clip.visual_fade_origin_duration_us == 0 {
        clip.timeline_duration_us()
            .ok_or_else(|| "Invalid clip duration".to_owned())?
    } else {
        clip.visual_fade_origin_duration_us
    };
    let mut lines = vec![
        "                  <adjust-blend><param name=\"amount\"><keyframeAnimation>".to_owned(),
    ];
    for local in times {
        let mut opacity = track
            .and_then(|track| {
                track.sample(
                    clip.animation_offset_us
                        .saturating_add(local_offset)
                        .saturating_add(local),
                )
            })
            .and_then(|value| match value {
                qicut_project::QiCutValue::Scalar { value } => Some(value),
                _ => None,
            })
            .unwrap_or(clip.visual.opacity);
        let elapsed = clip
            .visual_fade_offset_us
            .saturating_add(local_offset)
            .saturating_add(local);
        if clip.visual_fade_in_us > 0 {
            opacity *= (elapsed as f64 / clip.visual_fade_in_us as f64).clamp(0.0, 1.0);
        }
        if clip.visual_fade_out_us > 0 {
            opacity *= (origin.saturating_sub(elapsed) as f64 / clip.visual_fade_out_us as f64)
                .clamp(0.0, 1.0);
        }
        let source = source_in_us
            .checked_add(qicut_fcpxml_multiply_by_rate(local, clip.playback_rate)?)
            .ok_or_else(|| "FCPXML opacity source time overflows".to_owned())?;
        lines.push(format!(
            "                    <keyframe time=\"{}\" value=\"{}\" interp=\"linear\"/>",
            qicut_fcpxml_time(source),
            qicut_fcpxml_decimal(opacity.clamp(0.0, 1.0))
        ));
    }
    lines.push("                  </keyframeAnimation></param></adjust-blend>".to_owned());
    Ok(lines)
}

fn qicut_fcpxml_audio_adjustments(
    clip: &QiCutClip,
    source_in_us: u64,
    timeline_duration_us: u64,
    local_clip_offset_us: u64,
    diagnostics: &mut BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let pan_track = clip
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::AudioPan)
        .filter(|track| !track.keyframes.is_empty());
    if let Some(track) = pan_track {
        let times = qicut_fcpxml_animation_times(
            track,
            clip.animation_offset_us
                .saturating_add(local_clip_offset_us),
            timeline_duration_us,
            diagnostics,
            &clip.id,
        );
        let mut keys = Vec::new();
        for local in times {
            let Some(qicut_project::QiCutValue::Scalar { value }) = track.sample(
                clip.animation_offset_us
                    .saturating_add(local_clip_offset_us)
                    .saturating_add(local),
            ) else {
                continue;
            };
            let source_time = source_in_us
                .checked_add(qicut_fcpxml_multiply_by_rate(
                    local_clip_offset_us.saturating_add(local),
                    clip.playback_rate,
                )?)
                .ok_or_else(|| format!("Clip '{}' audio pan source time overflows", clip.id))?;
            keys.push(format!(
                "                    <keyframe time=\"{}\" value=\"{}\" interp=\"linear\"/>",
                qicut_fcpxml_time(source_time),
                qicut_fcpxml_decimal(value.clamp(-1.0, 1.0) * 100.0),
            ));
        }
        if !keys.is_empty() {
            lines.push(format!(
                "                <adjust-panner mode=\"1\" amount=\"{}\"><param name=\"amount\"><keyframeAnimation>\n{}\n                </keyframeAnimation></param></adjust-panner>",
                qicut_fcpxml_decimal(clip.audio_pan * 100.0),
                keys.join("\n")
            ));
        }
    } else if clip.audio_pan.abs() > f64::EPSILON {
        lines.push(format!(
            "                <adjust-panner mode=\"1\" amount=\"{}\"/>",
            qicut_fcpxml_decimal(clip.audio_pan * 100.0)
        ));
    }
    if clip.audio_fade_in_us == 0 && clip.audio_fade_out_us == 0 {
        if (clip.audio_gain - 1.0).abs() > f64::EPSILON {
            lines.push(format!(
                "                <adjust-volume amount=\"{}\"/>",
                qicut_fcpxml_db(clip.audio_gain)
            ));
        }
        return Ok(lines);
    }

    let origin_duration_us = if clip.audio_fade_origin_duration_us == 0 {
        clip.timeline_duration_us()
            .ok_or_else(|| format!("Clip '{}' has an invalid audio fade duration", clip.id))?
    } else {
        clip.audio_fade_origin_duration_us
    };
    let segment_fade_start = clip
        .audio_fade_offset_us
        .checked_add(local_clip_offset_us)
        .ok_or_else(|| format!("Clip '{}' audio fade offset overflows", clip.id))?;
    let segment_fade_end = segment_fade_start
        .checked_add(timeline_duration_us)
        .ok_or_else(|| format!("Clip '{}' audio fade end overflows", clip.id))?;
    let fade_out_start = origin_duration_us.saturating_sub(clip.audio_fade_out_us);
    let mut sample_times = BTreeSet::from([segment_fade_start, segment_fade_end]);
    for boundary in [0, clip.audio_fade_in_us, fade_out_start, origin_duration_us] {
        if (segment_fade_start..=segment_fade_end).contains(&boundary) {
            sample_times.insert(boundary);
        }
    }
    lines.extend([
        "                <adjust-volume>".to_owned(),
        "                  <param name=\"amount\">".to_owned(),
        "                    <keyframeAnimation>".to_owned(),
    ]);
    for global_time in sample_times {
        let local_time = global_time.saturating_sub(segment_fade_start);
        let mut gain = clip.audio_gain;
        if clip.audio_fade_in_us > 0 {
            gain *= (global_time as f64 / clip.audio_fade_in_us as f64).clamp(0.0, 1.0);
        }
        if clip.audio_fade_out_us > 0 && global_time > fade_out_start {
            gain *= (origin_duration_us.saturating_sub(global_time) as f64
                / clip.audio_fade_out_us as f64)
                .clamp(0.0, 1.0);
        }
        let source_time = source_in_us
            .checked_add(qicut_fcpxml_multiply_by_rate(
                local_time,
                clip.playback_rate,
            )?)
            .ok_or_else(|| format!("Clip '{}' audio keyframe time overflows", clip.id))?;
        lines.push(format!(
            "                      <keyframe time=\"{}\" value=\"{}\"/>",
            qicut_fcpxml_time(source_time),
            qicut_fcpxml_db(gain),
        ));
    }
    lines.extend([
        "                    </keyframeAnimation>".to_owned(),
        "                  </param>".to_owned(),
        "                </adjust-volume>".to_owned(),
    ]);
    Ok(lines)
}

fn qicut_fcpxml_caption_lanes<'a>(
    sequence: &'a QiCutSequence,
) -> Vec<Vec<QiCutFcpxmlCaptionItem<'a>>> {
    let mut cues = sequence
        .tracks
        .iter()
        .filter(|track| track.kind == QiCutTrackKind::Captions)
        .flat_map(|track| track.captions.iter().map(move |cue| (track, cue)))
        .collect::<Vec<_>>();
    cues.sort_by(|(left_track, left), (right_track, right)| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.end_us.cmp(&right.end_us))
            .then_with(|| left_track.id.cmp(&right_track.id))
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut lanes = Vec::<Vec<QiCutFcpxmlCaptionItem>>::new();
    let mut lane_ends = Vec::<u64>::new();
    for (track, cue) in cues {
        let lane_index = lane_ends
            .iter()
            .position(|end| *end <= cue.start_us)
            .unwrap_or(lane_ends.len());
        if lane_index == lanes.len() {
            lanes.push(Vec::new());
            lane_ends.push(cue.end_us);
        } else {
            lane_ends[lane_index] = cue.end_us;
        }
        lanes[lane_index].push(QiCutFcpxmlCaptionItem { track, cue });
    }
    lanes
}

fn qicut_fcpxml_title_lines(
    sequence: &QiCutSequence,
    track: &QiCutTrack,
    cue: &qicut_project::QiCutCaptionCue,
    lane: i32,
    offset_us: u64,
    duration_us: u64,
    style_index: usize,
) -> Vec<String> {
    let font_size =
        48.0 * f64::from(sequence.width.min(sequence.height)) / f64::from(sequence.height);
    let title_name = if let Some(webvtt_id) = &cue.webvtt_id {
        format!("{} · {}", track.name, webvtt_id)
    } else {
        track.name.clone()
    };
    let style = format!("qicut-subtitle-style-{style_index}");
    vec![
        format!(
            "              <title ref=\"qicut-basic-title\" name=\"{}\" lane=\"{lane}\" offset=\"{}\" start=\"0s\" duration=\"{}\" enabled=\"{}\" role=\"titles.QiCut Subtitles\">",
            qicut_fcpxml_attribute(&title_name),
            qicut_fcpxml_time(offset_us),
            qicut_fcpxml_time(duration_us),
            u8::from(track.enabled),
        ),
        format!(
            "                <text><text-style ref=\"{style}\">{}</text-style></text>",
            qicut_fcpxml_text(&qicut_fcpxml_caption_text(&cue.text))
        ),
        format!("                <text-style-def id=\"{style}\">"),
        format!(
            "                  <text-style font=\"Helvetica\" fontSize=\"{}\" fontColor=\"1 1 1 1\" strokeColor=\"0 0 0 1\" strokeWidth=\"-2\" shadowColor=\"0 0 0 0.72\" shadowOffset=\"{} 270\" shadowBlurRadius=\"{}\" alignment=\"center\"/>",
            qicut_fcpxml_decimal(font_size),
            qicut_fcpxml_decimal(font_size * 0.05),
            qicut_fcpxml_decimal(font_size * 0.44),
        ),
        "                </text-style-def>".to_owned(),
        "                <adjust-transform position=\"0 -40\"/>".to_owned(),
        "              </title>".to_owned(),
    ]
}

fn qicut_fcpxml_write_story_segment(
    xml: &mut String,
    project: &QiCutProject,
    sequence: &QiCutSequence,
    segment: &QiCutFcpxmlStorySegment<'_>,
    asset_by_id: &BTreeMap<&str, usize>,
    resources: &[QiCutFcpxmlMediaResource<'_>],
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let duration_us = segment.end_us.saturating_sub(segment.start_us);
    if let Some(clip) = segment.clip {
        let QiCutClipSource::Asset { asset_id } = &clip.source else {
            return Err(format!(
                "Primary clip '{}' uses a composition that was not converted to companion media before FCPXML generation",
                clip.id
            ));
        };
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .ok_or_else(|| format!("FCPXML asset '{asset_id}' is missing"))?;
        let resource_index = *asset_by_id
            .get(asset_id.as_str())
            .ok_or_else(|| format!("FCPXML asset '{asset_id}' was not prepared"))?;
        let resource = &resources[resource_index];
        if asset.kind == QiCutAssetKind::Audio {
            return Err(format!(
                "Primary picture lane contains audio asset '{asset_id}'"
            ));
        }
        let track = segment
            .track
            .ok_or_else(|| format!("Primary clip '{}' has no owning QiCut track", clip.id))?;
        let mut lines = qicut_fcpxml_clip_lines(
            sequence,
            track,
            clip,
            asset,
            resource,
            0,
            segment.start_us,
            QiCutRational::ONE,
            clip.source_in_us,
            duration_us,
            0,
            track.enabled,
            true,
            diagnostics,
        )?;
        if let Some(closing) = lines.pop() {
            lines.extend(segment.children.iter().cloned());
            lines.push(closing);
        }
        for line in lines {
            xml.push_str(&line);
            xml.push('\n');
        }
    } else {
        xml.push_str(&format!(
            "            <gap name=\"QiCut\" offset=\"{}\" start=\"0s\" duration=\"{}\">\n",
            qicut_fcpxml_time(segment.start_us),
            qicut_fcpxml_time(duration_us),
        ));
        for child in &segment.children {
            xml.push_str(child);
            xml.push('\n');
        }
        xml.push_str("            </gap>\n");
    }
    Ok(())
}

fn qicut_fcpxml_frame_duration(rate: QiCutRational) -> Result<String, String> {
    if !rate.is_valid() {
        return Err("FCPXML frame rate must be a positive rational".to_owned());
    }
    Ok(format!("{}/{}s", rate.denominator, rate.numerator))
}

fn qicut_fcpxml_time_us_from_rate(rate: QiCutRational) -> Result<u64, String> {
    let numerator = u128::from(rate.denominator)
        .checked_mul(u128::from(QICUT_MICROSECONDS_PER_SECOND))
        .ok_or_else(|| "FCPXML frame duration overflows".to_owned())?;
    let rounded = numerator
        .checked_add(u128::from(rate.numerator) / 2)
        .ok_or_else(|| "FCPXML frame duration overflows".to_owned())?
        / u128::from(rate.numerator);
    u64::try_from(rounded).map_err(|_| "FCPXML frame duration overflows".to_owned())
}

fn qicut_fcpxml_time(time_us: u64) -> String {
    if time_us == 0 {
        return "0s".to_owned();
    }
    let divisor = qicut_fcpxml_gcd(time_us, QICUT_MICROSECONDS_PER_SECOND);
    format!(
        "{}/{}s",
        time_us / divisor,
        QICUT_MICROSECONDS_PER_SECOND / divisor
    )
}

fn qicut_fcpxml_multiply_by_rate(time_us: u64, rate: QiCutRational) -> Result<u64, String> {
    if !rate.is_valid() {
        return Err("FCPXML encountered an invalid playback rate".to_owned());
    }
    let numerator = u128::from(time_us)
        .checked_mul(u128::from(rate.numerator))
        .ok_or_else(|| "FCPXML timestamp overflows".to_owned())?;
    let rounded = numerator
        .checked_add(u128::from(rate.denominator) / 2)
        .ok_or_else(|| "FCPXML timestamp overflows".to_owned())?
        / u128::from(rate.denominator);
    u64::try_from(rounded).map_err(|_| "FCPXML timestamp overflows".to_owned())
}

fn qicut_fcpxml_relative_speed(
    clip_speed: QiCutRational,
    parent_speed: QiCutRational,
) -> Result<(u64, u64), String> {
    if !clip_speed.is_valid() || !parent_speed.is_valid() {
        return Err("FCPXML encountered an invalid nested playback rate".to_owned());
    }
    let numerator = u64::from(clip_speed.numerator)
        .checked_mul(u64::from(parent_speed.denominator))
        .ok_or_else(|| "FCPXML playback rate overflows".to_owned())?;
    let denominator = u64::from(clip_speed.denominator)
        .checked_mul(u64::from(parent_speed.numerator))
        .ok_or_else(|| "FCPXML playback rate overflows".to_owned())?;
    let divisor = qicut_fcpxml_gcd(numerator, denominator);
    Ok((numerator / divisor, denominator / divisor))
}

fn qicut_fcpxml_divide_by_speed(
    time_us: u64,
    speed_numerator: u64,
    speed_denominator: u64,
) -> Result<u64, String> {
    if speed_numerator == 0 || speed_denominator == 0 {
        return Err("FCPXML encountered a zero playback rate".to_owned());
    }
    let numerator = u128::from(time_us)
        .checked_mul(u128::from(speed_denominator))
        .ok_or_else(|| "FCPXML timestamp overflows".to_owned())?;
    let rounded = numerator
        .checked_add(u128::from(speed_numerator) / 2)
        .ok_or_else(|| "FCPXML timestamp overflows".to_owned())?
        / u128::from(speed_numerator);
    u64::try_from(rounded).map_err(|_| "FCPXML timestamp overflows".to_owned())
}

fn qicut_fcpxml_drop_frame(rate: QiCutRational) -> bool {
    matches!(
        (rate.numerator, rate.denominator),
        (30_000, 1_001) | (60_000, 1_001)
    )
}

fn qicut_fcpxml_gcd(left: u64, right: u64) -> u64 {
    let (mut left, mut right) = (left, right);
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}

fn qicut_fcpxml_db(gain: f64) -> String {
    let decibels = if gain <= 0.0 {
        -120.0
    } else {
        20.0 * gain.log10()
    };
    format!("{}dB", qicut_fcpxml_decimal(decibels))
}

fn qicut_fcpxml_decimal(value: f64) -> String {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        rounded.to_string()
    }
}

fn qicut_fcpxml_asset_name(asset: &QiCutAsset) -> &str {
    asset
        .relative_path
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(&asset.id)
}

fn qicut_fcpxml_role_name(name: &str) -> String {
    let role = name
        .chars()
        .map(|character| {
            if character.is_control() || matches!(character, ':' | '/' | '\\') {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if role.is_empty() {
        "Audio".to_owned()
    } else {
        role.chars().take(64).collect()
    }
}

fn qicut_fcpxml_attribute(value: &str) -> String {
    qicut_fcpxml_text(value)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('\t', "&#9;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
}

fn qicut_fcpxml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars().filter(|character| {
        matches!(*character, '\u{9}' | '\u{A}' | '\u{D}')
            || matches!(
                *character as u32,
                0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF
            )
    }) {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            character => escaped.push(character),
        }
    }
    escaped
}

pub(super) fn qicut_fcpxml_caption_text(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut cursor = 0;
    while cursor < value.len() {
        let remaining = &value[cursor..];
        if remaining.starts_with('<')
            && let Some(relative_end) = remaining.find('>')
        {
            let tag = remaining[1..relative_end].trim();
            if tag.eq_ignore_ascii_case("br") || tag.eq_ignore_ascii_case("br/") {
                plain.push('\n');
            }
            cursor += relative_end + 1;
            continue;
        }
        if remaining.starts_with('&')
            && let Some(relative_end) = remaining
                .get(1..)
                .and_then(|tail| tail.find(';'))
                .filter(|end| *end <= 16)
        {
            let end = relative_end + 1;
            let entity = &remaining[1..end];
            if let Some(character) = qicut_fcpxml_decode_caption_entity(entity) {
                plain.push(character);
                cursor += end + 1;
                continue;
            }
        }
        let character = remaining
            .chars()
            .next()
            .expect("cursor stays on a UTF-8 boundary");
        plain.push(character);
        cursor += character.len_utf8();
    }
    plain
}

fn qicut_fcpxml_decode_caption_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "lrm" => Some('\u{200E}'),
        "rlm" => Some('\u{200F}'),
        "nbsp" => Some('\u{00A0}'),
        _ => {
            let value = entity.strip_prefix('#')?;
            if let Some(hexadecimal) = value.strip_prefix('x').or_else(|| value.strip_prefix('X')) {
                u32::from_str_radix(hexadecimal, 16)
                    .ok()
                    .and_then(char::from_u32)
            } else {
                value.parse::<u32>().ok().and_then(char::from_u32)
            }
        }
    }
}

fn qicut_fcpxml_audio_rate(sample_rate: u32) -> String {
    let whole = sample_rate / 1_000;
    let fraction = format!("{:03}", sample_rate % 1_000);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        format!("{whole}k")
    } else {
        format!("{whole}.{fraction}k")
    }
}

fn qicut_fcpxml_comment(value: &str) -> String {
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
        .replace("--", "—")
        .trim()
        .to_owned()
}

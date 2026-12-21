//! Native xmeml v4 (Premiere Pro / DaVinci Resolve XML) sequence export.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use qicut_project::{
    QiCutAsset, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutObjectFit, QiCutProject,
    QiCutRational, QiCutSequence, QiCutTrack, QiCutTrackKind,
};

use super::qicut_fcpxml_interchange::QiCutNleXmlAssetMedia;

#[derive(Debug)]
pub(super) struct QiCutXmemlExport {
    pub text: String,
    pub media_count: usize,
    pub clip_count: usize,
    pub diagnostics: Vec<String>,
    pub drop_frame: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutXmemlMediaKind {
    Video,
    Audio,
}

struct QiCutXmemlFile<'a> {
    asset: &'a QiCutAsset,
    media: &'a QiCutNleXmlAssetMedia,
    file_id: String,
    name: String,
    source_rate: QiCutRational,
    duration_us: u64,
    width: u32,
    height: u32,
}

struct QiCutXmemlTrack<'a> {
    track: &'a QiCutTrack,
    kind: QiCutXmemlMediaKind,
    clips: Vec<Vec<&'a QiCutClip>>,
    track_index: usize,
    lane_index: usize,
}

#[derive(Clone)]
struct QiCutXmemlPlacement {
    clip_item_id: String,
    kind: QiCutXmemlMediaKind,
    track_index: usize,
    clip_index: usize,
}

pub(super) fn qicut_render_xmeml(
    project: &QiCutProject,
    sequence_id: &str,
    resolved_media: &BTreeMap<String, QiCutNleXmlAssetMedia>,
) -> Result<QiCutXmemlExport, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    if sequence.width == 0 || sequence.height == 0 || !sequence.frame_rate.is_valid() {
        return Err("xmeml export requires a valid sequence size and frame rate".to_owned());
    }
    if !qicut_xmeml_supported_rate(sequence.frame_rate) {
        return Err(
            "xmeml v4 export supports 24, 25, 30, 50, 60, 24000/1001, 30000/1001, or 60000/1001 fps"
                .to_owned(),
        );
    }
    let required_asset_ids =
        super::qicut_fcpxml_interchange::qicut_fcpxml_asset_ids(project, sequence_id)?;
    let mut files = Vec::with_capacity(required_asset_ids.len());
    let mut file_index = BTreeMap::new();
    let mut diagnostics = BTreeSet::new();
    for asset_id in required_asset_ids {
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| format!("xmeml clip references missing asset '{asset_id}'"))?;
        let media = resolved_media
            .get(&asset_id)
            .ok_or_else(|| format!("xmeml export did not resolve asset '{asset_id}'"))?;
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
            QiCutAssetKind::Video | QiCutAssetKind::Image
                if media.video_width.is_none() || media.video_height.is_none() =>
            {
                return Err(format!(
                    "Visual asset '{asset_id}' has no probed dimensions"
                ));
            }
            _ => {}
        }
        let used_source_duration = sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| {
                matches!(&clip.source, QiCutClipSource::Asset { asset_id: linked } if linked == &asset_id)
            })
            .map(|clip| clip.source_out_us)
            .max()
            .unwrap_or(0);
        let duration_us = asset
            .duration_us
            .or(media.probed_duration_us)
            .unwrap_or(used_source_duration)
            .max(used_source_duration);
        if duration_us == 0 {
            return Err(format!("Asset '{asset_id}' has no usable source duration"));
        }
        let source_rate = if asset.kind == QiCutAssetKind::Audio {
            sequence.frame_rate
        } else {
            media
                .video_frame_rate
                .filter(|rate| rate.is_valid())
                .unwrap_or(sequence.frame_rate)
        };
        let file_index_value = files.len() + 1;
        let name = asset
            .metadata
            .display_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| {
                Path::new(&asset.relative_path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| asset.id.clone());
        file_index.insert(asset_id, files.len());
        files.push(QiCutXmemlFile {
            asset,
            media,
            file_id: format!("qicut-file-{file_index_value}"),
            name,
            source_rate,
            duration_us,
            width: media.video_width.unwrap_or(sequence.width),
            height: media.video_height.unwrap_or(sequence.height),
        });
    }

    let mut video_tracks = Vec::new();
    let mut audio_tracks = Vec::new();
    for track in &sequence.tracks {
        let kind = match track.kind {
            QiCutTrackKind::Video | QiCutTrackKind::Overlay => QiCutXmemlMediaKind::Video,
            QiCutTrackKind::Audio => QiCutXmemlMediaKind::Audio,
            QiCutTrackKind::Captions => {
                if !track.captions.is_empty() {
                    diagnostics.insert(format!(
                        "Caption track '{}' is not represented in xmeml v4; active captions are delivered as a separate plain-text SRT.",
                        track.name
                    ));
                }
                if !track.clips.is_empty() {
                    return Err(format!(
                        "Caption track '{}' contains media clips",
                        track.name
                    ));
                }
                continue;
            }
        };
        let lanes = qicut_xmeml_allocate_lanes(track, sequence.frame_rate)?;
        for (lane_index, clips) in lanes.into_iter().enumerate() {
            let output = QiCutXmemlTrack {
                track,
                kind,
                clips: vec![clips],
                track_index: 0,
                lane_index,
            };
            if kind == QiCutXmemlMediaKind::Video {
                video_tracks.push(output);
            } else {
                audio_tracks.push(output);
            }
        }
    }
    for (index, track) in video_tracks.iter_mut().enumerate() {
        track.track_index = index + 1;
    }
    for (index, track) in audio_tracks.iter_mut().enumerate() {
        track.track_index = index + 1;
    }

    let mut placements = BTreeMap::new();
    let mut link_groups = BTreeMap::<String, Vec<(String, QiCutXmemlPlacement)>>::new();
    let mut next_clip_index = 1_usize;
    let mut duration_frames = 0_u64;
    for track in video_tracks.iter().chain(&audio_tracks) {
        for lane in &track.clips {
            for (clip_index, clip) in lane.iter().enumerate() {
                let clip_duration = clip
                    .timeline_duration_us()
                    .ok_or_else(|| format!("Clip '{}' has an invalid playback range", clip.id))?;
                let clip_end_us = clip
                    .start_us
                    .checked_add(clip_duration)
                    .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
                let start = qicut_xmeml_frame(clip.start_us, sequence.frame_rate)?;
                let end = qicut_xmeml_frame(clip_end_us, sequence.frame_rate)?;
                if end <= start {
                    return Err(format!(
                        "Clip '{}' is shorter than one xmeml sequence frame",
                        clip.id
                    ));
                }
                duration_frames = duration_frames.max(end);
                let clip_item_id = format!("qicut-clipitem-{next_clip_index}");
                next_clip_index += 1;
                let placement = QiCutXmemlPlacement {
                    clip_item_id: clip_item_id.clone(),
                    kind: track.kind,
                    track_index: track.track_index,
                    clip_index: clip_index + 1,
                };
                placements.insert(clip.id.as_str(), placement.clone());
                if let Some(group_id) = clip.link_group_id.as_ref() {
                    link_groups
                        .entry(group_id.clone())
                        .or_default()
                        .push((clip.id.clone(), placement));
                }
            }
        }
    }

    let mut written_files = BTreeSet::new();
    let mut xml = vec![
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_owned(),
        "<!DOCTYPE xmeml>".to_owned(),
        "<xmeml version=\"4\">".to_owned(),
        "  <sequence id=\"qicut-sequence-1\">".to_owned(),
        format!("    <name>{}</name>", qicut_xmeml_escape(&sequence.name)),
        format!("    <duration>{duration_frames}</duration>"),
        qicut_xmeml_rate_xml(sequence.frame_rate, "    "),
        qicut_xmeml_timecode_xml(sequence.frame_rate, "    "),
        "    <in>-1</in>".to_owned(),
        format!(
            "    <out>{}</out>",
            if duration_frames == 0 {
                -1_i64
            } else {
                i64::try_from(duration_frames - 1).unwrap_or(i64::MAX)
            }
        ),
        "    <media>".to_owned(),
        "      <video>".to_owned(),
        "        <format>".to_owned(),
        "          <samplecharacteristics>".to_owned(),
        qicut_xmeml_rate_xml(sequence.frame_rate, "            "),
        format!("            <width>{}</width>", sequence.width),
        format!("            <height>{}</height>", sequence.height),
        "            <anamorphic>FALSE</anamorphic>".to_owned(),
        "            <pixelaspectratio>square</pixelaspectratio>".to_owned(),
        "            <fielddominance>none</fielddominance>".to_owned(),
        "          </samplecharacteristics>".to_owned(),
        "        </format>".to_owned(),
    ];
    for track in &video_tracks {
        qicut_xmeml_write_track(
            &mut xml,
            track,
            sequence,
            &files,
            &file_index,
            &placements,
            &link_groups,
            &mut written_files,
            &mut diagnostics,
            8,
        )?;
    }
    xml.push("      </video>".to_owned());
    xml.extend([
        "      <audio>".to_owned(),
        "        <numOutputChannels>2</numOutputChannels>".to_owned(),
        "        <format>".to_owned(),
        "          <samplecharacteristics>".to_owned(),
        "            <depth>16</depth>".to_owned(),
        format!(
            "            <samplerate>{}</samplerate>",
            sequence.audio_sample_rate
        ),
        "          </samplecharacteristics>".to_owned(),
        "        </format>".to_owned(),
    ]);
    for track in &audio_tracks {
        qicut_xmeml_write_track(
            &mut xml,
            track,
            sequence,
            &files,
            &file_index,
            &placements,
            &link_groups,
            &mut written_files,
            &mut diagnostics,
            8,
        )?;
    }
    xml.extend([
        "      </audio>".to_owned(),
        "    </media>".to_owned(),
        "  </sequence>".to_owned(),
        "</xmeml>".to_owned(),
        String::new(),
    ]);
    Ok(QiCutXmemlExport {
        text: xml.join("\n"),
        media_count: files.len(),
        clip_count: next_clip_index.saturating_sub(1),
        diagnostics: diagnostics.into_iter().collect(),
        drop_frame: qicut_xmeml_drop_frame(sequence.frame_rate),
    })
}

fn qicut_xmeml_allocate_lanes(
    track: &QiCutTrack,
    sequence_rate: QiCutRational,
) -> Result<Vec<Vec<&QiCutClip>>, String> {
    let mut ordered = track.clips.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        left.start_us
            .cmp(&right.start_us)
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut lanes = Vec::<Vec<&QiCutClip>>::new();
    let mut lane_ends = Vec::<u64>::new();
    for clip in ordered {
        let duration = clip
            .timeline_duration_us()
            .filter(|duration| *duration > 0)
            .ok_or_else(|| format!("Clip '{}' has an invalid playback range", clip.id))?;
        let end_us = clip
            .start_us
            .checked_add(duration)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?;
        let start = qicut_xmeml_frame(clip.start_us, sequence_rate)?;
        let end = qicut_xmeml_frame(end_us, sequence_rate)?;
        if end <= start {
            return Err(format!(
                "Clip '{}' is shorter than one xmeml sequence frame",
                clip.id
            ));
        }
        let lane_index = lane_ends
            .iter()
            .position(|lane_end| *lane_end <= start)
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

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_write_track(
    output: &mut Vec<String>,
    track: &QiCutXmemlTrack<'_>,
    sequence: &QiCutSequence,
    files: &[QiCutXmemlFile<'_>],
    file_index: &BTreeMap<String, usize>,
    placements: &BTreeMap<&str, QiCutXmemlPlacement>,
    link_groups: &BTreeMap<String, Vec<(String, QiCutXmemlPlacement)>>,
    written_files: &mut BTreeSet<String>,
    diagnostics: &mut BTreeSet<String>,
    indent: usize,
) -> Result<(), String> {
    let pad = " ".repeat(indent);
    if track.kind == QiCutXmemlMediaKind::Audio && track.track.audio_pan.abs() > 1e-6 {
        diagnostics.insert(format!(
            "Audio track '{}' has pan {}; xmeml handoff does not preserve track-level audio pan.",
            track.track.name, track.track.audio_pan
        ));
    }
    for clips in &track.clips {
        if track.kind == QiCutXmemlMediaKind::Audio {
            output.push(format!("{pad}<track premiereTrackType=\"Stereo\">"));
        } else {
            output.push(format!("{pad}<track>"));
        }
        output.push(format!(
            "{}<name>{}</name>",
            " ".repeat(indent + 2),
            qicut_xmeml_escape(&if track.lane_index > 0 {
                format!("{} ({})", track.track.name, track.lane_index + 1)
            } else {
                track.track.name.clone()
            })
        ));
        for clip in clips {
            qicut_xmeml_write_clip(
                output,
                clip,
                track,
                sequence,
                files,
                file_index,
                placements,
                link_groups,
                written_files,
                diagnostics,
                indent + 2,
            )?;
        }
        let pad2 = " ".repeat(indent + 2);
        output.extend([
            format!(
                "{pad2}<enabled>{}</enabled>",
                qicut_xmeml_bool(track.track.enabled)
            ),
            format!(
                "{pad2}<locked>{}</locked>",
                qicut_xmeml_bool(track.track.locked)
            ),
            format!("{pad}</track>"),
        ]);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_write_clip(
    output: &mut Vec<String>,
    clip: &QiCutClip,
    track: &QiCutXmemlTrack<'_>,
    sequence: &QiCutSequence,
    files: &[QiCutXmemlFile<'_>],
    file_index: &BTreeMap<String, usize>,
    placements: &BTreeMap<&str, QiCutXmemlPlacement>,
    link_groups: &BTreeMap<String, Vec<(String, QiCutXmemlPlacement)>>,
    written_files: &mut BTreeSet<String>,
    diagnostics: &mut BTreeSet<String>,
    indent: usize,
) -> Result<(), String> {
    let QiCutClipSource::Asset { asset_id } = &clip.source else {
        return Err(format!(
            "Clip '{}' uses a native composition that was not rendered to companion media",
            clip.id
        ));
    };
    let index = *file_index
        .get(asset_id)
        .ok_or_else(|| format!("Clip '{}' references missing asset '{asset_id}'", clip.id))?;
    let file = &files[index];
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 2);
    let pad4 = " ".repeat(indent + 4);
    let placement = placements
        .get(clip.id.as_str())
        .ok_or_else(|| format!("Clip '{}' has no xmeml placement", clip.id))?;
    let timeline_duration = clip
        .timeline_duration_us()
        .ok_or_else(|| format!("Clip '{}' has an invalid playback range", clip.id))?;
    let start = qicut_xmeml_frame(clip.start_us, sequence.frame_rate)?;
    let end = qicut_xmeml_frame(
        clip.start_us
            .checked_add(timeline_duration)
            .ok_or_else(|| format!("Clip '{}' timeline end overflows", clip.id))?,
        sequence.frame_rate,
    )?;
    let source_in = qicut_xmeml_frame(clip.source_in_us, file.source_rate)?;
    let source_out = qicut_xmeml_frame(clip.source_out_us, file.source_rate)?;
    let source_duration = qicut_xmeml_frame(file.duration_us, file.source_rate)?;
    let clip_enabled = clip.enabled
        && track.track.enabled
        && (track.kind != QiCutXmemlMediaKind::Audio || !track.track.muted);
    let name = file.name.as_str();
    output.extend([
        format!("{pad}<clipitem id=\"{}\">", placement.clip_item_id),
        format!("{pad2}<name>{}</name>", qicut_xmeml_escape(name)),
        format!(
            "{pad2}<enabled>{}</enabled>",
            qicut_xmeml_bool(clip_enabled)
        ),
        format!("{pad2}<duration>{source_duration}</duration>"),
        qicut_xmeml_rate_xml(file.source_rate, &pad2),
        format!("{pad2}<start>{start}</start>"),
        format!("{pad2}<end>{end}</end>"),
        format!("{pad2}<in>{source_in}</in>"),
        format!("{pad2}<out>{source_out}</out>"),
    ]);
    if track.kind == QiCutXmemlMediaKind::Video {
        output.extend([
            format!(
                "{pad2}<alphatype>{}</alphatype>",
                if file.media.video_alpha.unwrap_or(false)
                    && file.asset.kind != QiCutAssetKind::Audio
                {
                    "straight"
                } else {
                    "none"
                }
            ),
            format!("{pad2}<pixelaspectratio>square</pixelaspectratio>"),
            format!("{pad2}<anamorphic>FALSE</anamorphic>"),
        ]);
    }
    if written_files.insert(file.file_id.clone()) {
        qicut_xmeml_write_file(output, file, indent + 2)?;
    } else {
        output.push(format!("{pad2}<file id=\"{}\"/>", file.file_id));
    }
    if track.kind == QiCutXmemlMediaKind::Audio {
        output.extend([
            format!("{pad2}<sourcetrack>"),
            format!("{pad4}<mediatype>audio</mediatype>"),
            format!("{pad4}<trackindex>1</trackindex>"),
            format!("{pad2}</sourcetrack>"),
        ]);
        let fade_keys = qicut_xmeml_audio_fade_keys(clip, file.source_rate)?;
        if (clip.audio_gain - 1.0).abs() > 1e-6 || !fade_keys.is_empty() {
            qicut_xmeml_write_audio_levels(output, clip.audio_gain, &fade_keys, indent + 2);
        }
        qicut_xmeml_write_audio_pan(output, clip, file.source_rate, indent + 2, diagnostics)?;
    } else {
        qicut_xmeml_write_motion(output, clip, file, sequence, diagnostics, indent + 2)?;
        qicut_xmeml_write_opacity(output, clip, file.source_rate, indent + 2)?;
        if clip.visual.crop != Default::default()
            || clip.visual.mask.is_some()
            || clip.visual.custom_mask_css.is_some()
            || clip.visual.mask_fade.is_some()
            || clip.visual.mask_stroke.is_some()
            || clip.visual.border_radius_percent.is_some()
        {
            diagnostics.insert(format!(
                "Video clip '{}' uses a crop or mask that xmeml v4 does not preserve.",
                clip.id
            ));
        }
        if clip.visual.blend_mode != Default::default()
            || clip.visual.color_adjust != Default::default()
            || *clip.visual.color_wheels != Default::default()
            || !clip.visual.effects.is_empty()
            || !clip.visual.color_grade_layer_ids.is_empty()
            || clip.animations.iter().any(|track| {
                !matches!(
                    track.property,
                    qicut_project::QiCutAnimatedProperty::Position
                        | qicut_project::QiCutAnimatedProperty::Scale
                        | qicut_project::QiCutAnimatedProperty::RotationDeg
                        | qicut_project::QiCutAnimatedProperty::Opacity
                )
            })
        {
            diagnostics.insert(format!(
                "Video clip '{}' has grading, effects, shared layers, or animation that xmeml v4 does not preserve.",
                clip.id
            ));
        }
        if clip.visual.transform_3d != Default::default() {
            diagnostics.insert(format!(
                "Video clip '{}' uses 3D transforms that xmeml v4 does not preserve.",
                clip.id
            ));
        }
        if clip.visual.anchor != Default::default() {
            diagnostics.insert(format!(
                "Video clip '{}' uses a non-center anchor that xmeml Basic Motion does not preserve.",
                clip.id
            ));
        }
    }
    if clip.playback_rate != QiCutRational::ONE {
        qicut_xmeml_write_speed(output, clip.playback_rate, track.kind, indent + 2);
    }
    if let Some(group_id) = &clip.link_group_id
        && let Some(group) = link_groups.get(group_id)
        && group.len() > 1
    {
        for (_, linked) in group {
            output.extend([
                format!("{pad2}<link>"),
                format!("{pad4}<linkclipref>{}</linkclipref>", linked.clip_item_id),
                format!(
                    "{pad4}<mediatype>{}</mediatype>",
                    if linked.kind == QiCutXmemlMediaKind::Video {
                        "video"
                    } else {
                        "audio"
                    }
                ),
                format!("{pad4}<trackindex>{}</trackindex>", linked.track_index),
                format!("{pad4}<clipindex>{}</clipindex>", linked.clip_index),
            ]);
            if linked.kind == QiCutXmemlMediaKind::Audio {
                output.push(format!("{pad4}<groupindex>1</groupindex>"));
            }
            output.push(format!("{pad2}</link>"));
        }
    }
    output.push(format!("{pad}</clipitem>"));
    Ok(())
}

fn qicut_xmeml_write_file(
    output: &mut Vec<String>,
    file: &QiCutXmemlFile<'_>,
    indent: usize,
) -> Result<(), String> {
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 2);
    let pad4 = " ".repeat(indent + 4);
    let path_url = file
        .media
        .source_url
        .strip_prefix("file:///")
        .map(|path| format!("file://localhost/{path}"))
        .unwrap_or_else(|| file.media.source_url.clone());
    output.extend([
        format!("{pad}<file id=\"{}\">", file.file_id),
        format!("{pad2}<name>{}</name>", qicut_xmeml_escape(&file.name)),
        format!("{pad2}<pathurl>{}</pathurl>", qicut_xmeml_escape(&path_url)),
        qicut_xmeml_rate_xml(file.source_rate, &pad2),
        format!(
            "{pad2}<duration>{}</duration>",
            qicut_xmeml_frame(file.duration_us, file.source_rate)?
        ),
        qicut_xmeml_timecode_xml(file.source_rate, &pad2),
        format!("{pad2}<media>"),
    ]);
    if file.asset.kind != QiCutAssetKind::Audio {
        output.extend([
            format!("{pad4}<video>"),
            format!("{}<samplecharacteristics>", " ".repeat(indent + 6)),
            qicut_xmeml_rate_xml(file.source_rate, &" ".repeat(indent + 8)),
            format!("{}<width>{}</width>", " ".repeat(indent + 8), file.width),
            format!("{}<height>{}</height>", " ".repeat(indent + 8), file.height),
            format!("{}<anamorphic>FALSE</anamorphic>", " ".repeat(indent + 8)),
            format!(
                "{}<pixelaspectratio>square</pixelaspectratio>",
                " ".repeat(indent + 8)
            ),
            format!(
                "{}<fielddominance>none</fielddominance>",
                " ".repeat(indent + 8)
            ),
            format!("{}</samplecharacteristics>", " ".repeat(indent + 6)),
            format!("{pad4}</video>"),
        ]);
    }
    if let Some(channels) = file.media.audio_channels {
        let sample_rate = file.media.audio_sample_rate_hz.unwrap_or(48_000);
        output.extend([
            format!("{pad4}<audio>"),
            format!("{}<samplecharacteristics>", " ".repeat(indent + 6)),
            format!("{}<depth>16</depth>", " ".repeat(indent + 8)),
            format!(
                "{}<samplerate>{sample_rate}</samplerate>",
                " ".repeat(indent + 8)
            ),
            format!("{}</samplecharacteristics>", " ".repeat(indent + 6)),
            format!(
                "{}<channelcount>{channels}</channelcount>",
                " ".repeat(indent + 6)
            ),
            format!("{pad4}</audio>"),
        ]);
    }
    output.extend([format!("{pad2}</media>"), format!("{pad}</file>")]);
    Ok(())
}

fn qicut_xmeml_write_motion(
    output: &mut Vec<String>,
    clip: &QiCutClip,
    file: &QiCutXmemlFile<'_>,
    sequence: &QiCutSequence,
    diagnostics: &mut BTreeSet<String>,
    indent: usize,
) -> Result<(), String> {
    let visual = &clip.visual;
    let (box_width, box_height) = match (visual.width_px, visual.height_px) {
        (Some(width), Some(height)) => (f64::from(width), f64::from(height)),
        (Some(width), None) => (
            f64::from(width),
            f64::from(width) * f64::from(file.height) / f64::from(file.width),
        ),
        (None, Some(height)) => (
            f64::from(height) * f64::from(file.width) / f64::from(file.height),
            f64::from(height),
        ),
        (None, None) => (f64::from(sequence.width), f64::from(sequence.height)),
    };
    let (scale_x, scale_y) = match visual.fit {
        QiCutObjectFit::Contain => {
            let scale =
                (box_width / f64::from(file.width)).min(box_height / f64::from(file.height));
            (scale, scale)
        }
        QiCutObjectFit::Cover => {
            let scale =
                (box_width / f64::from(file.width)).max(box_height / f64::from(file.height));
            (scale, scale)
        }
        QiCutObjectFit::Fill => (
            box_width / f64::from(file.width),
            box_height / f64::from(file.height),
        ),
    };
    let center_x = visual.x_px + box_width / 2.0;
    let center_y = visual.y_px + box_height / 2.0;
    let scale = (scale_x + scale_y) / 2.0;
    if (scale_x - scale_y).abs() > 1e-6 {
        diagnostics.insert(format!(
            "Video clip '{}' uses non-uniform fill; xmeml Basic Motion uses a uniform scale approximation.",
            clip.id
        ));
    }
    if visual.object_position != Default::default() || visual.fit == QiCutObjectFit::Cover {
        diagnostics.insert(format!(
            "Video clip '{}' uses object-position or cover framing that xmeml v4 cannot preserve exactly.",
            clip.id
        ));
    }
    let has_motion_keys = clip.animations.iter().any(|track| {
        matches!(
            track.property,
            qicut_project::QiCutAnimatedProperty::Position
                | qicut_project::QiCutAnimatedProperty::Scale
                | qicut_project::QiCutAnimatedProperty::RotationDeg
        )
    });
    if has_motion_keys
        || (scale - 1.0).abs() > 1e-6
        || (center_x - f64::from(sequence.width) / 2.0).abs() > 1e-6
        || (center_y - f64::from(sequence.height) / 2.0).abs() > 1e-6
        || visual.rotation_deg.abs() > 1e-6
    {
        let pad = " ".repeat(indent);
        let pad2 = " ".repeat(indent + 2);
        let pad4 = " ".repeat(indent + 4);
        output.extend([
            format!("{pad}<filter>"),
            format!("{pad2}<effect>"),
            format!("{pad4}<name>Basic Motion</name>"),
            format!("{pad4}<effectid>basic</effectid>"),
            format!("{pad4}<effectcategory>motion</effectcategory>"),
            format!("{pad4}<effecttype>motion</effecttype>"),
            format!("{pad4}<mediatype>video</mediatype>"),
            format!("{pad4}<parameter>"),
            format!("{}<parameterid>scale</parameterid>", " ".repeat(indent + 6)),
            format!("{}<name>Scale</name>", " ".repeat(indent + 6)),
            format!("{}<valuemin>0</valuemin>", " ".repeat(indent + 6)),
            format!("{}<valuemax>1000</valuemax>", " ".repeat(indent + 6)),
            format!(
                "{}<value>{}</value>",
                " ".repeat(indent + 6),
                qicut_xmeml_number(scale * 100.0)
            ),
        ]);
        qicut_xmeml_write_motion_keys(
            output,
            clip,
            file.source_rate,
            qicut_project::QiCutAnimatedProperty::Scale,
            scale,
            box_width,
            box_height,
            indent + 6,
            diagnostics,
        )?;
        output.extend([
            format!("{pad4}</parameter>"),
            format!("{pad4}<parameter>"),
            format!(
                "{}<parameterid>center</parameterid>",
                " ".repeat(indent + 6)
            ),
            format!("{}<name>Center</name>", " ".repeat(indent + 6)),
            format!("{}<value>", " ".repeat(indent + 6)),
            format!(
                "{}<horiz>{}</horiz>",
                " ".repeat(indent + 8),
                qicut_xmeml_number(center_x)
            ),
            format!(
                "{}<vert>{}</vert>",
                " ".repeat(indent + 8),
                qicut_xmeml_number(center_y)
            ),
            format!("{}</value>", " ".repeat(indent + 6)),
        ]);
        qicut_xmeml_write_motion_keys(
            output,
            clip,
            file.source_rate,
            qicut_project::QiCutAnimatedProperty::Position,
            scale,
            box_width,
            box_height,
            indent + 6,
            diagnostics,
        )?;
        output.extend([
            format!("{pad4}</parameter>"),
            format!("{pad4}<parameter>"),
            format!(
                "{}<parameterid>rotation</parameterid>",
                " ".repeat(indent + 6)
            ),
            format!("{}<name>Rotation</name>", " ".repeat(indent + 6)),
            format!(
                "{}<value>{}</value>",
                " ".repeat(indent + 6),
                qicut_xmeml_number(visual.rotation_deg)
            ),
        ]);
        qicut_xmeml_write_motion_keys(
            output,
            clip,
            file.source_rate,
            qicut_project::QiCutAnimatedProperty::RotationDeg,
            scale,
            box_width,
            box_height,
            indent + 6,
            diagnostics,
        )?;
        output.extend([
            format!("{pad4}</parameter>"),
            format!("{pad2}</effect>"),
            format!("{pad}</filter>"),
        ]);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_xmeml_write_motion_keys(
    output: &mut Vec<String>,
    clip: &QiCutClip,
    source_rate: QiCutRational,
    property: qicut_project::QiCutAnimatedProperty,
    scale: f64,
    width: f64,
    height: f64,
    indent: usize,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    use qicut_project::{QiCutAnimatedProperty as Property, QiCutEasing, QiCutValue};
    let Some(track) = clip
        .animations
        .iter()
        .find(|track| track.property == property)
    else {
        return Ok(());
    };
    let duration = clip
        .timeline_duration_us()
        .ok_or_else(|| format!("Invalid duration for {}", clip.id))?;
    let offset = clip.animation_offset_us;
    let end = offset.saturating_add(duration);
    let mut times = BTreeSet::from([offset, end]);
    for key in &track.keyframes {
        if (offset..=end).contains(&key.at_us) {
            times.insert(key.at_us);
        }
    }
    for pair in track.keyframes.windows(2) {
        let (left, right) = (&pair[0], &pair[1]);
        if right.at_us <= offset || left.at_us >= end {
            continue;
        }
        if left.easing == QiCutEasing::Bezier {
            for step in 1..32u64 {
                let time = left.at_us.saturating_add(
                    ((u128::from(right.at_us - left.at_us) * u128::from(step)) / 32) as u64,
                );
                if (offset..=end).contains(&time) {
                    times.insert(time);
                }
            }
            diagnostics.insert(format!(
                "Clip '{}' motion Bezier curves are sampled into xmeml linear keys.",
                clip.id
            ));
        } else if left.easing == QiCutEasing::Hold && right.at_us > offset {
            let frame_us = (1_000_000u64 * u64::from(source_rate.denominator)
                / u64::from(source_rate.numerator))
            .max(1);
            let time = right.at_us.saturating_sub(frame_us);
            if (offset..=end).contains(&time) {
                times.insert(time);
            }
            diagnostics.insert(format!(
                "Clip '{}' hold motion is approximated at source frame boundaries.",
                clip.id
            ));
        }
    }
    let pad = " ".repeat(indent);
    let inner = " ".repeat(indent + 2);
    let mut frames = BTreeMap::new();
    for time in times {
        let Some(value) = track.sample(time) else {
            continue;
        };
        let source_time = qicut_xmeml_source_time_at(clip, time.saturating_sub(offset))?;
        let frame = qicut_xmeml_frame(source_time, source_rate)?;
        let text = match (property, value) {
            (Property::Scale, QiCutValue::Vector2 { x, y }) => {
                if (x - y).abs() > 1e-6 {
                    diagnostics.insert(format!("Clip '{}' nonuniform animated scale is approximated by uniform xmeml scale.", clip.id));
                }
                format!(
                    "{inner}<value>{}</value>",
                    qicut_xmeml_number(scale * (x + y) * 50.0)
                )
            }
            (Property::Position, QiCutValue::Vector2 { x, y }) => format!(
                "{inner}<value><horiz>{}</horiz><vert>{}</vert></value>",
                qicut_xmeml_number(x + width / 2.0),
                qicut_xmeml_number(y + height / 2.0)
            ),
            (Property::RotationDeg, QiCutValue::Scalar { value }) => {
                format!("{inner}<value>{}</value>", qicut_xmeml_number(value))
            }
            _ => continue,
        };
        frames.insert(frame, text);
    }
    for (frame, value) in frames {
        output.extend([
            format!("{pad}<keyframe>"),
            format!("{inner}<when>{frame}</when>"),
            value,
            format!("{pad}</keyframe>"),
        ]);
    }
    Ok(())
}

fn qicut_xmeml_write_opacity(
    output: &mut Vec<String>,
    clip: &QiCutClip,
    source_rate: QiCutRational,
    indent: usize,
) -> Result<(), String> {
    let duration = clip
        .timeline_duration_us()
        .ok_or_else(|| format!("Clip '{}' has an invalid visual fade range", clip.id))?;
    let mut fade_offsets = qicut_xmeml_fade_sample_offsets(
        duration,
        clip.visual_fade_origin_duration_us,
        clip.visual_fade_offset_us,
        clip.visual_fade_in_us,
        clip.visual_fade_out_us,
    );
    let opacity_track = clip
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::Opacity);
    if let Some(track) = opacity_track {
        fade_offsets.extend([0, duration]);
        for key in &track.keyframes {
            if let Some(local) = key
                .at_us
                .checked_sub(clip.animation_offset_us)
                .filter(|time| *time <= duration)
            {
                fade_offsets.push(local);
            }
        }
        for pair in track.keyframes.windows(2) {
            if pair[0].easing == qicut_project::QiCutEasing::Bezier {
                for step in 1..32u64 {
                    let time = pair[0].at_us.saturating_add(
                        ((u128::from(pair[1].at_us - pair[0].at_us) * u128::from(step)) / 32)
                            as u64,
                    );
                    if let Some(local) = time
                        .checked_sub(clip.animation_offset_us)
                        .filter(|time| *time <= duration)
                    {
                        fade_offsets.push(local);
                    }
                }
            } else if pair[0].easing == qicut_project::QiCutEasing::Hold {
                let frame_us = (1_000_000u64 * u64::from(source_rate.denominator)
                    / u64::from(source_rate.numerator))
                .max(1);
                if let Some(local) = pair[1]
                    .at_us
                    .saturating_sub(frame_us)
                    .checked_sub(clip.animation_offset_us)
                    .filter(|time| *time <= duration)
                {
                    fade_offsets.push(local);
                }
            }
        }
    }
    let mut keys = BTreeMap::new();
    for timeline_offset in fade_offsets {
        let origin_offset = clip.visual_fade_offset_us.saturating_add(timeline_offset);
        let envelope = qicut_xmeml_fade_envelope(
            origin_offset,
            clip.visual_fade_origin_duration_us,
            duration,
            clip.visual_fade_in_us,
            clip.visual_fade_out_us,
        );
        let source_time = qicut_xmeml_source_time_at(clip, timeline_offset)?;
        let source_frame = qicut_xmeml_frame(source_time, source_rate)?;
        let opacity = opacity_track
            .and_then(|track| {
                track.sample(clip.animation_offset_us.saturating_add(timeline_offset))
            })
            .and_then(|value| match value {
                qicut_project::QiCutValue::Scalar { value } => Some(value),
                _ => None,
            })
            .unwrap_or(clip.visual.opacity);
        keys.insert(source_frame, 100.0 * opacity * envelope);
    }
    if clip.visual.opacity < 1.0 || !keys.is_empty() {
        let pad = " ".repeat(indent);
        let pad2 = " ".repeat(indent + 2);
        let pad4 = " ".repeat(indent + 4);
        output.extend([
            format!("{pad}<filter>"),
            format!("{pad2}<effect>"),
            format!("{pad4}<name>Opacity</name>"),
            format!("{pad4}<effectid>opacity</effectid>"),
            format!("{pad4}<effectcategory>motion</effectcategory>"),
            format!("{pad4}<effecttype>motion</effecttype>"),
            format!("{pad4}<mediatype>video</mediatype>"),
            format!("{pad4}<parameter>"),
            format!(
                "{}<parameterid>opacity</parameterid>",
                " ".repeat(indent + 6)
            ),
            format!("{}<name>Opacity</name>", " ".repeat(indent + 6)),
            format!("{}<valuemin>0</valuemin>", " ".repeat(indent + 6)),
            format!("{}<valuemax>100</valuemax>", " ".repeat(indent + 6)),
            format!(
                "{}<value>{}</value>",
                " ".repeat(indent + 6),
                qicut_xmeml_number(100.0 * clip.visual.opacity)
            ),
        ]);
        for (source_frame, value) in keys {
            output.extend([
                format!("{}<keyframe>", " ".repeat(indent + 6)),
                format!("{}<when>{source_frame}</when>", " ".repeat(indent + 8)),
                format!(
                    "{}<value>{}</value>",
                    " ".repeat(indent + 8),
                    qicut_xmeml_number(value)
                ),
                format!("{}</keyframe>", " ".repeat(indent + 6)),
            ]);
        }
        output.extend([
            format!("{pad4}</parameter>"),
            format!("{pad2}</effect>"),
            format!("{pad}</filter>"),
        ]);
    }
    Ok(())
}

fn qicut_xmeml_audio_fade_keys(
    clip: &QiCutClip,
    source_rate: QiCutRational,
) -> Result<Vec<(u64, f64)>, String> {
    let duration = clip
        .timeline_duration_us()
        .ok_or_else(|| format!("Clip '{}' has an invalid audio fade range", clip.id))?;
    if clip.audio_fade_in_us == 0 && clip.audio_fade_out_us == 0 {
        return Ok(Vec::new());
    }
    let fade_offsets = qicut_xmeml_fade_sample_offsets(
        duration,
        clip.audio_fade_origin_duration_us,
        clip.audio_fade_offset_us,
        clip.audio_fade_in_us,
        clip.audio_fade_out_us,
    );
    let mut keys = BTreeMap::new();
    for timeline_offset in fade_offsets {
        let origin_offset = clip.audio_fade_offset_us.saturating_add(timeline_offset);
        let envelope = qicut_xmeml_fade_envelope(
            origin_offset,
            clip.audio_fade_origin_duration_us,
            duration,
            clip.audio_fade_in_us,
            clip.audio_fade_out_us,
        );
        let source_time = qicut_xmeml_source_time_at(clip, timeline_offset)?;
        let source_frame = qicut_xmeml_frame(source_time, source_rate)?;
        keys.insert(source_frame, clip.audio_gain * envelope);
    }
    Ok(keys.into_iter().collect())
}

fn qicut_xmeml_fade_sample_offsets(
    duration: u64,
    stored_origin_duration: u64,
    offset: u64,
    fade_in: u64,
    fade_out: u64,
) -> Vec<u64> {
    if fade_in == 0 && fade_out == 0 {
        return Vec::new();
    }
    let origin_duration = if stored_origin_duration > 0 {
        stored_origin_duration
    } else {
        duration
    };
    let segment_start = offset;
    let segment_end = offset.saturating_add(duration).min(origin_duration);
    let fade_out_start = origin_duration.saturating_sub(fade_out);
    let mut points = BTreeSet::from([segment_start, segment_end]);
    for boundary in [0, fade_in, fade_out_start, origin_duration] {
        if (segment_start..=segment_end).contains(&boundary) {
            points.insert(boundary);
        }
    }
    points
        .into_iter()
        .map(|point| point.saturating_sub(segment_start))
        .collect()
}

fn qicut_xmeml_fade_envelope(
    origin_offset: u64,
    stored_origin_duration: u64,
    duration: u64,
    fade_in: u64,
    fade_out: u64,
) -> f64 {
    let origin_duration = if stored_origin_duration > 0 {
        stored_origin_duration
    } else {
        duration
    };
    let fade_in_gain = if fade_in > 0 {
        (origin_offset as f64 / fade_in as f64).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fade_out_gain = if fade_out > 0 {
        (origin_duration.saturating_sub(origin_offset) as f64 / fade_out as f64).clamp(0.0, 1.0)
    } else {
        1.0
    };
    fade_in_gain * fade_out_gain
}

fn qicut_xmeml_source_time_at(clip: &QiCutClip, timeline_offset: u64) -> Result<u64, String> {
    let source_delta = u128::from(timeline_offset)
        .checked_mul(u128::from(clip.playback_rate.numerator))
        .ok_or_else(|| format!("Clip '{}' fade source time overflows", clip.id))?
        / u128::from(clip.playback_rate.denominator);
    clip.source_in_us
        .checked_add(
            u64::try_from(source_delta)
                .map_err(|_| format!("Clip '{}' fade source time overflows", clip.id))?,
        )
        .ok_or_else(|| format!("Clip '{}' fade source time overflows", clip.id))
}

fn qicut_xmeml_write_audio_levels(
    output: &mut Vec<String>,
    gain: f64,
    keys: &[(u64, f64)],
    indent: usize,
) {
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 2);
    let pad4 = " ".repeat(indent + 4);
    let pad6 = " ".repeat(indent + 6);
    output.extend([
        format!("{pad}<filter>"),
        format!("{pad2}<effect>"),
        format!("{pad4}<name>Audio Levels</name>"),
        format!("{pad4}<effectid>audiolevels</effectid>"),
        format!("{pad4}<effectcategory>audiolevels</effectcategory>"),
        format!("{pad4}<effecttype>audiolevels</effecttype>"),
        format!("{pad4}<mediatype>audio</mediatype>"),
        format!("{pad4}<parameter>"),
        format!("{pad6}<parameterid>level</parameterid>"),
        format!("{pad6}<name>Level</name>"),
        format!("{pad6}<valuemin>0</valuemin>"),
        format!("{pad6}<valuemax>3.98109</valuemax>"),
        format!("{pad6}<value>{}</value>", qicut_xmeml_number(gain)),
    ]);
    for (when, value) in keys {
        output.extend([
            format!("{pad6}<keyframe>"),
            format!("{}<when>{when}</when>", " ".repeat(indent + 8)),
            format!(
                "{}<value>{}</value>",
                " ".repeat(indent + 8),
                qicut_xmeml_number(*value)
            ),
            format!("{pad6}</keyframe>"),
        ]);
    }
    output.extend([
        format!("{pad4}</parameter>"),
        format!("{pad2}</effect>"),
        format!("{pad}</filter>"),
    ]);
}

fn qicut_xmeml_write_audio_pan(
    output: &mut Vec<String>,
    clip: &QiCutClip,
    source_rate: QiCutRational,
    indent: usize,
    diagnostics: &mut BTreeSet<String>,
) -> Result<(), String> {
    let track = clip
        .animations
        .iter()
        .find(|track| track.property == qicut_project::QiCutAnimatedProperty::AudioPan)
        .filter(|track| !track.keyframes.is_empty());
    if track.is_none() && clip.audio_pan.abs() <= 1e-6 {
        return Ok(());
    }
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 2);
    let pad4 = " ".repeat(indent + 4);
    let pad6 = " ".repeat(indent + 6);
    output.extend([
        format!("{pad}<filter>"),
        format!("{pad2}<effect>"),
        format!("{pad4}<name>Audio Pan</name>"),
        format!("{pad4}<effectid>audiopan</effectid>"),
        format!("{pad4}<effectcategory>audiopan</effectcategory>"),
        format!("{pad4}<effecttype>audiopan</effecttype>"),
        format!("{pad4}<mediatype>audio</mediatype>"),
        format!("{pad4}<parameter>"),
        format!("{pad6}<name>Pan</name>"),
        format!("{pad6}<parameterid>pan</parameterid>"),
        format!("{pad6}<valuemin>-1</valuemin>"),
        format!("{pad6}<valuemax>1</valuemax>"),
        format!(
            "{pad6}<value>{}</value>",
            qicut_xmeml_number(clip.audio_pan)
        ),
    ]);
    if let Some(track) = track {
        let duration = clip
            .timeline_duration_us()
            .ok_or_else(|| format!("Clip '{}' has an invalid audio pan duration", clip.id))?;
        let offset = clip.animation_offset_us;
        let end = offset.saturating_add(duration);
        let mut times = BTreeSet::from([offset, end]);
        for key in &track.keyframes {
            if (offset..=end).contains(&key.at_us) {
                times.insert(key.at_us);
            }
        }
        for pair in track.keyframes.windows(2) {
            if pair[1].at_us <= offset || pair[0].at_us >= end {
                continue;
            }
            if pair[0].easing == qicut_project::QiCutEasing::Bezier {
                for step in 1..32u64 {
                    let time = pair[0].at_us.saturating_add(
                        ((u128::from(pair[1].at_us - pair[0].at_us) * u128::from(step)) / 32)
                            as u64,
                    );
                    if (offset..=end).contains(&time) {
                        times.insert(time);
                    }
                }
                diagnostics.insert(format!(
                    "Clip '{}' audio pan Bezier curves are sampled into xmeml linear keys.",
                    clip.id
                ));
            } else if pair[0].easing == qicut_project::QiCutEasing::Hold {
                let frame_us = (1_000_000u64 * u64::from(source_rate.denominator)
                    / u64::from(source_rate.numerator))
                .max(1);
                let time = pair[1].at_us.saturating_sub(frame_us);
                if (offset..=end).contains(&time) {
                    times.insert(time);
                }
                diagnostics.insert(format!(
                    "Clip '{}' audio pan hold keys are approximated at source frame boundaries.",
                    clip.id
                ));
            }
        }
        let mut frames = BTreeMap::new();
        for time in times {
            let Some(qicut_project::QiCutValue::Scalar { value }) = track.sample(time) else {
                continue;
            };
            let source_time = qicut_xmeml_source_time_at(clip, time.saturating_sub(offset))?;
            frames.insert(
                qicut_xmeml_frame(source_time, source_rate)?,
                value.clamp(-1.0, 1.0),
            );
        }
        for (frame, value) in frames {
            output.extend([
                format!("{pad6}<keyframe>"),
                format!("{pad6}  <when>{frame}</when>"),
                format!("{pad6}  <value>{}</value>", qicut_xmeml_number(value)),
                format!("{pad6}</keyframe>"),
            ]);
        }
    }
    output.extend([
        format!("{pad4}</parameter>"),
        format!("{pad2}</effect>"),
        format!("{pad}</filter>"),
    ]);
    Ok(())
}

fn qicut_xmeml_write_speed(
    output: &mut Vec<String>,
    speed: QiCutRational,
    kind: QiCutXmemlMediaKind,
    indent: usize,
) {
    let pad = " ".repeat(indent);
    let pad2 = " ".repeat(indent + 2);
    let pad4 = " ".repeat(indent + 4);
    output.extend([
        format!("{pad}<filter>"),
        format!("{pad2}<effect>"),
        format!("{pad4}<name>Time Remap</name>"),
        format!("{pad4}<effectid>timeremap</effectid>"),
        format!("{pad4}<effectcategory>motion</effectcategory>"),
        format!("{pad4}<effecttype>motion</effecttype>"),
        format!(
            "{pad4}<mediatype>{}</mediatype>",
            if kind == QiCutXmemlMediaKind::Video {
                "video"
            } else {
                "audio"
            }
        ),
    ]);
    for (id, name, value) in [
        ("variablespeed", "variablespeed", "0".to_owned()),
        (
            "speed",
            "speed",
            qicut_xmeml_number(speed.numerator as f64 * 100.0 / speed.denominator as f64),
        ),
        ("reverse", "reverse", "FALSE".to_owned()),
        ("frameblending", "frameblending", "FALSE".to_owned()),
    ] {
        output.extend([
            format!("{pad4}<parameter authoringApp=\"PremierePro\">"),
            format!("{}<parameterid>{id}</parameterid>", " ".repeat(indent + 6)),
            format!("{}<name>{name}</name>", " ".repeat(indent + 6)),
            format!("{}<value>{value}</value>", " ".repeat(indent + 6)),
            format!("{pad4}</parameter>"),
        ]);
    }
    output.extend([format!("{pad2}</effect>"), format!("{pad}</filter>")]);
}

fn qicut_xmeml_rate_xml(rate: QiCutRational, pad: &str) -> String {
    let nominal = ((rate.numerator as f64) / (rate.denominator as f64)).round() as u32;
    let ntsc = u64::from(nominal) * u64::from(rate.denominator) != u64::from(rate.numerator);
    format!(
        "{pad}<rate>\n{pad}  <timebase>{nominal}</timebase>\n{pad}  <ntsc>{}</ntsc>\n{pad}</rate>",
        qicut_xmeml_bool(ntsc)
    )
}

fn qicut_xmeml_timecode_xml(rate: QiCutRational, pad: &str) -> String {
    let display = if qicut_xmeml_drop_frame(rate) {
        "DF"
    } else {
        "NDF"
    };
    format!(
        "{pad}<timecode>\n{}\n{pad}  <string>00:00:00:00</string>\n{pad}  <frame>0</frame>\n{pad}  <displayformat>{display}</displayformat>\n{pad}</timecode>",
        qicut_xmeml_rate_xml(rate, &format!("{pad}  "))
    )
}

fn qicut_xmeml_frame(time_us: u64, rate: QiCutRational) -> Result<u64, String> {
    if !rate.is_valid() {
        return Err("xmeml encountered an invalid frame rate".to_owned());
    }
    let denominator = u128::from(rate.denominator)
        .checked_mul(1_000_000)
        .ok_or_else(|| "xmeml frame conversion overflows".to_owned())?;
    let numerator = u128::from(time_us)
        .checked_mul(u128::from(rate.numerator))
        .ok_or_else(|| "xmeml frame conversion overflows".to_owned())?;
    let rounded = numerator
        .checked_add(denominator / 2)
        .ok_or_else(|| "xmeml frame conversion overflows".to_owned())?
        / denominator;
    u64::try_from(rounded).map_err(|_| "xmeml frame conversion overflows".to_owned())
}

fn qicut_xmeml_drop_frame(rate: QiCutRational) -> bool {
    matches!(
        (rate.numerator, rate.denominator),
        (30_000, 1_001) | (60_000, 1_001)
    )
}

fn qicut_xmeml_supported_rate(rate: QiCutRational) -> bool {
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

fn qicut_xmeml_bool(value: bool) -> &'static str {
    if value { "TRUE" } else { "FALSE" }
}

fn qicut_xmeml_number(value: f64) -> String {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        rounded.to_string()
    }
}

fn qicut_xmeml_escape(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
        .flat_map(|character| match character {
            '&' => "&amp;".chars().collect::<Vec<_>>(),
            '<' => "&lt;".chars().collect(),
            '>' => "&gt;".chars().collect(),
            '"' => "&quot;".chars().collect(),
            '\'' => "&apos;".chars().collect(),
            other => vec![other],
        })
        .collect()
}

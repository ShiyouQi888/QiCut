//! Bounded FFprobe facts retained with QiCut media assets.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::QiCutRational;

pub const QICUT_ASSET_MEDIA_STREAM_LIMIT: usize = 128;

#[derive(Clone, Debug, Default, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutAssetMediaProbe {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_rate_bps: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub format_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub video_streams: Vec<QiCutAssetVideoStream>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_streams: Vec<QiCutAssetAudioStream>,
}

impl QiCutAssetMediaProbe {
    pub fn validate(&self) -> Result<(), String> {
        if self.video_streams.len() + self.audio_streams.len() > QICUT_ASSET_MEDIA_STREAM_LIMIT {
            return Err("asset media probe exceeds the stream limit".to_owned());
        }
        if self.format_names.len() > 16
            || self.format_names.iter().any(|name| {
                name.is_empty() || name.len() > 128 || name.chars().any(char::is_control)
            })
        {
            return Err("asset media probe contains invalid format names".to_owned());
        }
        let mut indices = std::collections::HashSet::with_capacity(
            self.video_streams.len() + self.audio_streams.len(),
        );
        for stream in &self.video_streams {
            if !indices.insert(stream.index)
                || stream.codec.as_ref().is_some_and(|codec| {
                    codec.is_empty() || codec.len() > 128 || codec.chars().any(char::is_control)
                })
                || stream
                    .width
                    .is_some_and(|width| width == 0 || width > 131_072)
                || stream
                    .height
                    .is_some_and(|height| height == 0 || height > 131_072)
                || stream.width.is_some() != stream.height.is_some()
                || stream.frame_rate.is_some_and(|rate| !rate.is_valid())
                || stream.pixel_format.as_ref().is_some_and(|format| {
                    format.is_empty() || format.len() > 128 || format.chars().any(char::is_control)
                })
                || [
                    stream.color_primaries.as_ref(),
                    stream.color_transfer.as_ref(),
                    stream.color_matrix.as_ref(),
                    stream.color_range.as_ref(),
                    stream.chroma_location.as_ref(),
                ]
                .into_iter()
                .flatten()
                .any(|tag| !qicut_valid_ffprobe_color_tag(tag))
                || stream
                    .bits_per_raw_sample
                    .is_some_and(|bits| !(1..=64).contains(&bits))
            {
                return Err("asset media probe contains an invalid video stream".to_owned());
            }
        }
        for stream in &self.audio_streams {
            if !indices.insert(stream.index)
                || stream.codec.as_ref().is_some_and(|codec| {
                    codec.is_empty() || codec.len() > 128 || codec.chars().any(char::is_control)
                })
                || stream
                    .sample_rate_hz
                    .is_some_and(|rate| rate == 0 || rate > 768_000)
                || stream
                    .channels
                    .is_some_and(|channels| channels == 0 || channels > 256)
                || stream.channel_layout.as_ref().is_some_and(|layout| {
                    layout.is_empty() || layout.len() > 128 || layout.chars().any(char::is_control)
                })
            {
                return Err("asset media probe contains an invalid audio stream".to_owned());
            }
        }
        Ok(())
    }
}

fn qicut_valid_ffprobe_color_tag(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutAssetVideoStream {
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<QiCutRational>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_primaries: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_transfer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_matrix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chroma_location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits_per_raw_sample: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutAssetAudioStream {
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate_hz: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_layout: Option<String>,
}

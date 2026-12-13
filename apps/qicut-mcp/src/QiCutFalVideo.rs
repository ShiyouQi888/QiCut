//! Fal AI video model catalog, queue protocol, and bounded input validation for QiCut.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const QICUT_FAL_QUEUE_ORIGIN: &str = "https://queue.fal.run";
const QICUT_FAL_QUEUE_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_FAL_VIDEO_REQUEST_LIMIT: usize = 64 << 20;
pub const QICUT_FAL_INLINE_REFERENCE_VIDEO_BUDGET_BYTES: usize = 14 << 20;
pub const QICUT_FAL_INLINE_REFERENCE_AUDIO_BUDGET_BYTES: usize = 14 << 20;
pub const QICUT_FAL_INLINE_REFERENCE_AUDIO_FILE_BUDGET_BYTES: usize = 10 << 20;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutFalVideoModel {
    pub id: &'static str,
    pub name: &'static str,
    pub text_endpoint: &'static str,
    pub image_endpoint: &'static str,
    pub reference_endpoint: Option<&'static str>,
    pub min_duration_seconds: u32,
    pub max_duration_seconds: u32,
    pub aspect_ratios: &'static [&'static str],
    pub resolution: Option<&'static str>,
    pub reference_image_limit: u8,
}

const QICUT_FAL_VIDEO_MODELS: &[QiCutFalVideoModel] = &[
    QiCutFalVideoModel {
        id: "seedance-2.0",
        name: "Seedance 2.0",
        text_endpoint: "bytedance/seedance-2.0/text-to-video",
        image_endpoint: "bytedance/seedance-2.0/image-to-video",
        reference_endpoint: Some("bytedance/seedance-2.0/reference-to-video"),
        min_duration_seconds: 4,
        max_duration_seconds: 15,
        aspect_ratios: &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        resolution: Some("1080p"),
        reference_image_limit: 9,
    },
    QiCutFalVideoModel {
        id: "seedance-2.0-fast",
        name: "Seedance 2.0 Fast",
        text_endpoint: "bytedance/seedance-2.0/fast/text-to-video",
        image_endpoint: "bytedance/seedance-2.0/fast/image-to-video",
        reference_endpoint: Some("bytedance/seedance-2.0/fast/reference-to-video"),
        min_duration_seconds: 4,
        max_duration_seconds: 15,
        aspect_ratios: &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        resolution: Some("720p"),
        reference_image_limit: 9,
    },
    QiCutFalVideoModel {
        id: "kling-3.0-pro",
        name: "Kling 3.0 Pro",
        text_endpoint: "fal-ai/kling-video/v3/pro/text-to-video",
        image_endpoint: "fal-ai/kling-video/v3/pro/image-to-video",
        reference_endpoint: None,
        min_duration_seconds: 3,
        max_duration_seconds: 15,
        aspect_ratios: &["16:9", "9:16", "1:1"],
        resolution: None,
        reference_image_limit: 0,
    },
    QiCutFalVideoModel {
        id: "kling-3.0-standard",
        name: "Kling 3.0 Standard",
        text_endpoint: "fal-ai/kling-video/v3/standard/text-to-video",
        image_endpoint: "fal-ai/kling-video/v3/standard/image-to-video",
        reference_endpoint: None,
        min_duration_seconds: 3,
        max_duration_seconds: 15,
        aspect_ratios: &["16:9", "9:16", "1:1"],
        resolution: None,
        reference_image_limit: 0,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFalVideoClipOperation {
    Edit,
    Follow,
    Modify,
    Recast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFalVideoClipDurationPolicy {
    PreserveSource,
    Requested,
    FiveOrTenFromSource,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutFalVideoClipModel {
    pub id: &'static str,
    pub name: &'static str,
    pub endpoint: &'static str,
    pub operation: QiCutFalVideoClipOperation,
    pub source_duration_min_seconds: u32,
    pub source_duration_max_seconds: u32,
    pub output_duration_policy: QiCutFalVideoClipDurationPolicy,
    pub aspect_ratios: &'static [&'static str],
    pub min_reference_image_count: u8,
    pub max_reference_image_count: u8,
}

const QICUT_FAL_VIDEO_CLIP_MODELS: &[QiCutFalVideoClipModel] = &[
    QiCutFalVideoClipModel {
        id: "kling-o3-edit",
        name: "Kling O3 Edit",
        endpoint: "fal-ai/kling-video/o3/pro/video-to-video/edit",
        operation: QiCutFalVideoClipOperation::Edit,
        source_duration_min_seconds: 3,
        source_duration_max_seconds: 15,
        output_duration_policy: QiCutFalVideoClipDurationPolicy::PreserveSource,
        aspect_ratios: &[],
        min_reference_image_count: 0,
        max_reference_image_count: 4,
    },
    QiCutFalVideoClipModel {
        id: "kling-o3-reference",
        name: "Kling O3 Reference",
        endpoint: "fal-ai/kling-video/o3/pro/video-to-video/reference",
        operation: QiCutFalVideoClipOperation::Follow,
        source_duration_min_seconds: 3,
        source_duration_max_seconds: 15,
        output_duration_policy: QiCutFalVideoClipDurationPolicy::Requested,
        aspect_ratios: &["16:9", "9:16", "1:1"],
        min_reference_image_count: 0,
        max_reference_image_count: 4,
    },
    QiCutFalVideoClipModel {
        id: "luma-ray-3.2",
        name: "Luma Ray 3.2 Modify",
        endpoint: "luma/agent/ray/v3.2/video-to-video",
        operation: QiCutFalVideoClipOperation::Modify,
        source_duration_min_seconds: 1,
        source_duration_max_seconds: 18,
        output_duration_policy: QiCutFalVideoClipDurationPolicy::FiveOrTenFromSource,
        aspect_ratios: &[],
        min_reference_image_count: 0,
        max_reference_image_count: 1,
    },
    QiCutFalVideoClipModel {
        id: "minimax-h3-max-recast",
        name: "MiniMax H3 Max Recast",
        endpoint: "minimax/h3-max/recast",
        operation: QiCutFalVideoClipOperation::Recast,
        source_duration_min_seconds: 5,
        source_duration_max_seconds: 30,
        output_duration_policy: QiCutFalVideoClipDurationPolicy::PreserveSource,
        aspect_ratios: &[],
        min_reference_image_count: 1,
        max_reference_image_count: 4,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFalVideoSpeechSource {
    Picture,
    Clip,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutFalVideoSpeechModel {
    pub id: &'static str,
    pub name: &'static str,
    pub endpoint: &'static str,
    pub source: QiCutFalVideoSpeechSource,
    pub audio_duration_min_seconds: u32,
    pub audio_duration_max_seconds: u32,
}

const QICUT_FAL_VIDEO_SPEECH_MODELS: &[QiCutFalVideoSpeechModel] = &[
    QiCutFalVideoSpeechModel {
        id: "omnihuman-v2",
        name: "OmniHuman v2",
        endpoint: "bytedance/omnihuman/v2",
        source: QiCutFalVideoSpeechSource::Picture,
        audio_duration_min_seconds: 4,
        audio_duration_max_seconds: 300,
    },
    QiCutFalVideoSpeechModel {
        id: "kling-avatar-v2",
        name: "Kling Avatar v2",
        endpoint: "fal-ai/kling-video/ai-avatar/v2/pro",
        source: QiCutFalVideoSpeechSource::Picture,
        audio_duration_min_seconds: 2,
        audio_duration_max_seconds: 300,
    },
    QiCutFalVideoSpeechModel {
        id: "sync-3",
        name: "Sync-3 Lip Sync",
        endpoint: "fal-ai/sync-lipsync/v3",
        source: QiCutFalVideoSpeechSource::Clip,
        audio_duration_min_seconds: 1,
        audio_duration_max_seconds: 600,
    },
];

pub fn qicut_fal_video_speech_models() -> &'static [QiCutFalVideoSpeechModel] {
    QICUT_FAL_VIDEO_SPEECH_MODELS
}

pub fn qicut_fal_video_speech_model(model_id: &str) -> Option<&'static QiCutFalVideoSpeechModel> {
    QICUT_FAL_VIDEO_SPEECH_MODELS
        .iter()
        .find(|model| model.id == model_id)
}

pub fn qicut_fal_video_models() -> &'static [QiCutFalVideoModel] {
    QICUT_FAL_VIDEO_MODELS
}

pub fn qicut_fal_video_model(model_id: &str) -> Option<&'static QiCutFalVideoModel> {
    QICUT_FAL_VIDEO_MODELS
        .iter()
        .find(|model| model.id == model_id)
}

pub fn qicut_fal_video_clip_models() -> &'static [QiCutFalVideoClipModel] {
    QICUT_FAL_VIDEO_CLIP_MODELS
}

pub fn qicut_fal_video_clip_model(model_id: &str) -> Option<&'static QiCutFalVideoClipModel> {
    QICUT_FAL_VIDEO_CLIP_MODELS
        .iter()
        .find(|model| model.id == model_id)
}

pub fn qicut_fal_video_endpoint_is_valid(model_id: &str, endpoint: &str) -> bool {
    qicut_fal_video_model(model_id).is_some_and(|model| {
        endpoint == model.text_endpoint
            || endpoint == model.image_endpoint
            || model.reference_endpoint == Some(endpoint)
    }) || qicut_fal_video_clip_model(model_id).is_some_and(|model| model.endpoint == endpoint)
        || qicut_fal_video_speech_model(model_id).is_some_and(|model| model.endpoint == endpoint)
}

#[derive(Clone, Copy, Debug)]
pub struct QiCutFalVideoInputProfile {
    pub has_first_frame: bool,
    pub has_last_frame: bool,
    pub reference_image_count: usize,
    pub has_reference_video: bool,
    pub has_reference_audio: bool,
    pub source_video_duration_us: Option<u64>,
    pub source_audio_duration_us: Option<u64>,
}

pub struct QiCutFalVideoBodyInput<'a> {
    pub model_id: &'a str,
    pub prompt: &'a str,
    pub duration_seconds: u32,
    pub aspect_ratio: Option<&'a str>,
    pub first_frame_data_uri: Option<&'a str>,
    pub last_frame_data_uri: Option<&'a str>,
    pub reference_image_data_uris: &'a [String],
    pub reference_video_data_uri: Option<&'a str>,
    pub reference_audio_data_uri: Option<&'a str>,
    pub source_video_data_uri: Option<&'a str>,
    pub source_video_duration_us: Option<u64>,
    pub source_audio_duration_us: Option<u64>,
}

pub fn qicut_fal_video_validate_request(
    model_id: &str,
    prompt: &str,
    duration_seconds: u32,
    aspect_ratio: Option<&str>,
    input_profile: QiCutFalVideoInputProfile,
) -> Result<(), String> {
    let QiCutFalVideoInputProfile {
        has_first_frame: first_frame,
        has_last_frame: last_frame,
        reference_image_count,
        has_reference_video: reference_video,
        has_reference_audio: reference_audio,
        source_video_duration_us,
        source_audio_duration_us,
    } = input_profile;
    let speech_model = qicut_fal_video_speech_model(model_id);
    let prompt_allowed_empty = speech_model.is_some()
        || qicut_fal_video_clip_model(model_id)
            .is_some_and(|model| model.operation == QiCutFalVideoClipOperation::Recast);
    if (prompt.trim().is_empty() && !prompt_allowed_empty)
        || prompt.chars().count() > 8192
        || prompt
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("prompt must contain 1-8192 printable characters for this model".to_owned());
    }
    if reference_audio != source_audio_duration_us.is_some() {
        return Err(
            "reference_audio_asset_id and its known duration must be supplied together".to_owned(),
        );
    }
    if let Some(audio_duration_us) = source_audio_duration_us
        && (audio_duration_us == 0 || audio_duration_us > 600_000_000)
    {
        return Err("audio input must have a known duration no longer than 600 seconds".to_owned());
    }
    if let Some(model) = speech_model {
        let audio_duration_us = source_audio_duration_us.ok_or_else(|| {
            format!(
                "{} requires a registered reference_audio_asset_id",
                model.name
            )
        })?;
        let minimum_us = u64::from(model.audio_duration_min_seconds) * 1_000_000;
        let maximum_us = u64::from(model.audio_duration_max_seconds) * 1_000_000;
        if audio_duration_us < minimum_us || audio_duration_us > maximum_us {
            return Err(format!(
                "{} audio must be {} through {} seconds",
                model.name, model.audio_duration_min_seconds, model.audio_duration_max_seconds
            ));
        }
        let expected_seconds = audio_duration_us.saturating_add(500_000) / 1_000_000;
        if duration_seconds != expected_seconds as u32 {
            return Err(format!(
                "{} follows the audio duration; set duration_seconds to its nearest whole second ({expected_seconds})",
                model.name
            ));
        }
        if aspect_ratio.is_some() {
            return Err(format!(
                "{} derives its framing from the supplied picture or clip",
                model.name
            ));
        }
        match model.source {
            QiCutFalVideoSpeechSource::Picture => {
                if source_video_duration_us.is_some()
                    || reference_video
                    || last_frame
                    || (usize::from(first_frame) + reference_image_count != 1)
                {
                    return Err(format!(
                        "{} requires exactly one registered picture and one audio asset; omit video and last-frame inputs",
                        model.name
                    ));
                }
            }
            QiCutFalVideoSpeechSource::Clip => {
                if source_video_duration_us
                    .is_none_or(|duration| duration == 0 || duration > 600_050_000)
                    || first_frame
                    || last_frame
                    || reference_image_count != 0
                    || reference_video
                {
                    return Err(format!(
                        "{} requires one registered source video and one audio asset without image-frame inputs",
                        model.name
                    ));
                }
            }
        }
        return Ok(());
    }
    if let Some(model) = qicut_fal_video_clip_model(model_id) {
        if reference_audio {
            return Err(
                "audio-driven video models cannot be combined with video-to-video editing"
                    .to_owned(),
            );
        }
        let source_duration_us = source_video_duration_us.ok_or_else(|| {
            format!(
                "{} requires a registered source_video_asset_id with known duration",
                model.name
            )
        })?;
        if first_frame || last_frame || reference_video {
            return Err("video-to-video editing cannot be combined with frame or Seedance reference-video inputs".to_owned());
        }
        let minimum_us = u64::from(model.source_duration_min_seconds) * 1_000_000;
        let maximum_us = u64::from(model.source_duration_max_seconds) * 1_000_000;
        if source_duration_us.saturating_add(50_000) < minimum_us
            || source_duration_us > maximum_us.saturating_add(50_000)
        {
            return Err(format!(
                "{} source clip must be {} through {} seconds",
                model.name, model.source_duration_min_seconds, model.source_duration_max_seconds
            ));
        }
        if reference_image_count < model.min_reference_image_count as usize
            || reference_image_count > model.max_reference_image_count as usize
        {
            return Err(format!(
                "{} requires {} through {} registered reference images",
                model.name, model.min_reference_image_count, model.max_reference_image_count
            ));
        }
        match model.output_duration_policy {
            QiCutFalVideoClipDurationPolicy::PreserveSource => {
                let source_seconds = source_duration_us.saturating_add(500_000) / 1_000_000;
                if duration_seconds != source_seconds as u32 {
                    return Err(format!(
                        "{} preserves source duration; set duration_seconds to the source clip rounded to the nearest second ({source_seconds})",
                        model.name
                    ));
                }
            }
            QiCutFalVideoClipDurationPolicy::Requested => {
                if !(3..=15).contains(&duration_seconds) {
                    return Err(format!(
                        "{} output duration must be 3 through 15 seconds",
                        model.name
                    ));
                }
            }
            QiCutFalVideoClipDurationPolicy::FiveOrTenFromSource => {
                let expected = if source_duration_us > 5_000_000 {
                    10
                } else {
                    5
                };
                if duration_seconds != expected {
                    return Err(format!(
                        "{} selects a {expected}-second output from the source clip duration",
                        model.name
                    ));
                }
            }
        }
        if let Some(ratio) = aspect_ratio
            && !model.aspect_ratios.contains(&ratio)
        {
            return Err(format!(
                "{} aspect_ratio must be omitted or one of {}",
                model.name,
                model.aspect_ratios.join(", ")
            ));
        }
        if model.operation != QiCutFalVideoClipOperation::Follow && aspect_ratio.is_some() {
            return Err(format!("{} does not accept aspect_ratio", model.name));
        }
        return Ok(());
    }
    if source_video_duration_us.is_some() {
        return Err(
            "source_video_asset_id is only valid with a Fal video edit or speech-driven model"
                .to_owned(),
        );
    }
    let model = qicut_fal_video_model(model_id)
        .ok_or_else(|| format!("model is not in QiCut's Fal video catalog: {model_id}"))?;
    if !(model.min_duration_seconds..=model.max_duration_seconds).contains(&duration_seconds) {
        return Err(format!(
            "{} duration must be {} through {} seconds",
            model.name, model.min_duration_seconds, model.max_duration_seconds
        ));
    }
    if let Some(ratio) = aspect_ratio
        && !model.aspect_ratios.contains(&ratio)
    {
        return Err(format!(
            "{} aspect_ratio must be one of {}",
            model.name,
            model.aspect_ratios.join(", ")
        ));
    }
    if reference_image_count > model.reference_image_limit as usize {
        return Err(format!(
            "{} accepts at most {} reference images",
            model.name, model.reference_image_limit
        ));
    }
    if reference_video && model.reference_endpoint.is_none() {
        return Err(format!("{} does not accept a reference video", model.name));
    }
    if reference_audio {
        if model.reference_endpoint.is_none() {
            return Err(format!(
                "{} does not accept a reference audio recording",
                model.name
            ));
        }
        if !(first_frame || last_frame || reference_video || reference_image_count > 0) {
            return Err(
                "Seedance voice reference requires a registered picture or reference video"
                    .to_owned(),
            );
        }
        if last_frame || (first_frame && reference_video) {
            return Err("Seedance voice reference cannot be combined with a last frame or a first frame plus reference video".to_owned());
        }
        if reference_image_count + usize::from(first_frame) > model.reference_image_limit as usize {
            return Err(format!(
                "{} accepts at most {} total voice-reference images",
                model.name, model.reference_image_limit
            ));
        }
    }
    if reference_video && (first_frame || last_frame) {
        return Err("a reference video cannot be combined with first/last-frame inputs".to_owned());
    }
    if model.id.starts_with("kling-") && first_frame && aspect_ratio.is_some() {
        return Err(
            "Kling image-to-video derives its aspect ratio from the starting frame; omit aspect_ratio"
                .to_owned(),
        );
    }
    if reference_image_count > 0 && (first_frame || last_frame) && !reference_audio {
        return Err("reference images cannot be combined with first/last-frame inputs; choose one image input mode".to_owned());
    }
    Ok(())
}

pub fn qicut_fal_video_build_request(
    input: QiCutFalVideoBodyInput<'_>,
) -> Result<(String, Vec<u8>), String> {
    let QiCutFalVideoBodyInput {
        model_id,
        prompt,
        duration_seconds,
        aspect_ratio,
        first_frame_data_uri,
        last_frame_data_uri,
        reference_image_data_uris,
        reference_video_data_uri,
        reference_audio_data_uri,
        source_video_data_uri,
        source_video_duration_us,
        source_audio_duration_us,
    } = input;
    qicut_fal_video_validate_request(
        model_id,
        prompt,
        duration_seconds,
        aspect_ratio,
        QiCutFalVideoInputProfile {
            has_first_frame: first_frame_data_uri.is_some(),
            has_last_frame: last_frame_data_uri.is_some(),
            reference_image_count: reference_image_data_uris.len(),
            has_reference_video: reference_video_data_uri.is_some(),
            has_reference_audio: reference_audio_data_uri.is_some(),
            source_video_duration_us,
            source_audio_duration_us,
        },
    )?;
    for (label, data_uri) in [
        ("first frame", first_frame_data_uri),
        ("last frame", last_frame_data_uri),
    ] {
        if data_uri.is_some_and(|uri| !qicut_fal_video_image_data_uri_is_valid(uri)) {
            return Err(format!(
                "{label} must use an inline PNG, JPEG, or WebP image"
            ));
        }
    }
    if reference_image_data_uris
        .iter()
        .any(|uri| !qicut_fal_video_image_data_uri_is_valid(uri))
    {
        return Err("reference images must use inline PNG, JPEG, or WebP data URIs".to_owned());
    }
    if reference_audio_data_uri.is_some_and(|uri| {
        !uri.starts_with("data:audio/")
            || !uri.contains(";base64,")
            || uri.len() > QICUT_FAL_INLINE_REFERENCE_AUDIO_BUDGET_BYTES
    }) {
        return Err(
            "reference audio must use a bounded inline audio data URI within 14 MiB encoded"
                .to_owned(),
        );
    }
    for (label, data_uri) in [
        ("Seedance reference video", reference_video_data_uri),
        ("video-to-video source", source_video_data_uri),
    ] {
        if data_uri.is_some_and(|uri| {
            !(uri.starts_with("data:video/mp4;base64,")
                || uri.starts_with("data:video/quicktime;base64,")
                || uri.starts_with("data:video/webm;base64,"))
                || uri.len() > QICUT_FAL_INLINE_REFERENCE_VIDEO_BUDGET_BYTES
        }) {
            return Err(format!(
                "{label} must use a bounded inline MP4, QuickTime, or WebM data URI"
            ));
        }
    }
    let inline_bytes = first_frame_data_uri.map_or(0, str::len)
        + last_frame_data_uri.map_or(0, str::len)
        + reference_image_data_uris
            .iter()
            .map(String::len)
            .sum::<usize>()
        + reference_video_data_uri.map_or(0, str::len)
        + reference_audio_data_uri.map_or(0, str::len)
        + source_video_data_uri.map_or(0, str::len);
    if inline_bytes > QICUT_FAL_VIDEO_REQUEST_LIMIT {
        return Err("Fal inline reference media exceed QiCut's 64 MiB request limit".to_owned());
    }

    if let Some(model) = qicut_fal_video_speech_model(model_id) {
        let audio = reference_audio_data_uri
            .ok_or_else(|| format!("{} requires reference_audio_asset_id", model.name))?;
        let body = match model.source {
            QiCutFalVideoSpeechSource::Picture => {
                let image = first_frame_data_uri
                    .or_else(|| reference_image_data_uris.first().map(String::as_str))
                    .ok_or_else(|| format!("{} requires one registered picture", model.name))?;
                json!({
                    "image_url": image,
                    "audio_url": audio,
                    "prompt": if prompt.trim().is_empty() { "." } else { prompt }
                })
            }
            QiCutFalVideoSpeechSource::Clip => {
                let video = source_video_data_uri
                    .ok_or_else(|| format!("{} requires source_video_asset_id", model.name))?;
                json!({"video_url": video, "audio_url": audio, "sync_mode": "cut_off"})
            }
        };
        let bytes = serde_json::to_vec(&body)
            .map_err(|error| format!("could not encode Fal video request: {error}"))?;
        if bytes.len() > QICUT_FAL_VIDEO_REQUEST_LIMIT {
            return Err("Fal video request exceeds QiCut's 64 MiB request limit".to_owned());
        }
        return Ok((model.endpoint.to_owned(), bytes));
    }

    if let Some(model) = qicut_fal_video_clip_model(model_id) {
        let video = source_video_data_uri
            .ok_or_else(|| format!("{} requires source_video_asset_id", model.name))?;
        let mut body = json!({"video_url": video});
        let named_prompt = if prompt.contains("@Video1") {
            prompt.to_owned()
        } else {
            format!("@Video1: {prompt}")
        };
        match model.operation {
            QiCutFalVideoClipOperation::Edit => {
                body["prompt"] = json!(named_prompt);
                body["keep_audio"] = json!(true);
                if !reference_image_data_uris.is_empty() {
                    body["image_urls"] = json!(reference_image_data_uris);
                }
            }
            QiCutFalVideoClipOperation::Follow => {
                body["prompt"] = json!(named_prompt);
                body["duration"] = json!(duration_seconds.to_string());
                body["aspect_ratio"] = json!(aspect_ratio.unwrap_or("auto"));
                body["keep_audio"] = json!(true);
                if !reference_image_data_uris.is_empty() {
                    body["image_urls"] = json!(reference_image_data_uris);
                }
            }
            QiCutFalVideoClipOperation::Modify => {
                body["prompt"] = json!(prompt);
                body["duration"] = json!(format!("{duration_seconds}s"));
                body["resolution"] = json!("720p");
                if let Some(reference_image) = reference_image_data_uris.first() {
                    body["start_image_url"] = json!(reference_image);
                }
            }
            QiCutFalVideoClipOperation::Recast => {
                body["resolution"] = json!("1080P");
                body["reference_image_urls"] = json!(reference_image_data_uris);
                if !prompt.trim().is_empty() {
                    body["prompt"] = json!(prompt);
                }
            }
        }
        let bytes = serde_json::to_vec(&body)
            .map_err(|error| format!("could not encode Fal video request: {error}"))?;
        if bytes.len() > QICUT_FAL_VIDEO_REQUEST_LIMIT {
            return Err("Fal video request exceeds QiCut's 64 MiB request limit".to_owned());
        }
        return Ok((model.endpoint.to_owned(), bytes));
    }

    if source_video_data_uri.is_some() {
        return Err(
            "source_video_asset_id is only valid with a Fal video-to-video model".to_owned(),
        );
    }
    let model = qicut_fal_video_model(model_id).expect("validated Fal video model");
    let mut effective_reference_images = reference_image_data_uris.to_vec();
    if reference_audio_data_uri.is_some()
        && let Some(first_frame) = first_frame_data_uri
    {
        effective_reference_images.insert(0, first_frame.to_owned());
    }
    let endpoint = if !effective_reference_images.is_empty()
        || reference_video_data_uri.is_some()
        || reference_audio_data_uri.is_some()
    {
        model
            .reference_endpoint
            .ok_or_else(|| format!("{} does not accept reference media", model.name))?
    } else if first_frame_data_uri.is_some() {
        model.image_endpoint
    } else {
        model.text_endpoint
    };
    let mut body = json!({"prompt": prompt, "duration": duration_seconds.to_string()});
    if let Some(resolution) = model.resolution {
        body["resolution"] = json!(resolution);
    }
    if let Some(ratio) = aspect_ratio
        && !(model.id.starts_with("kling-") && first_frame_data_uri.is_some())
    {
        body["aspect_ratio"] = json!(ratio);
    }
    if !effective_reference_images.is_empty() {
        body["image_urls"] = json!(effective_reference_images);
    }
    if let Some(video) = reference_video_data_uri {
        body["video_urls"] = json!([video]);
    }
    if let Some(audio) = reference_audio_data_uri {
        body["audio_urls"] = json!([audio]);
    }
    if effective_reference_images.is_empty() {
        if let Some(frame) = first_frame_data_uri {
            let field = if model.id.starts_with("kling-") {
                "start_image_url"
            } else {
                "image_url"
            };
            body[field] = json!(frame);
        }
        if let Some(frame) = last_frame_data_uri {
            body["end_image_url"] = json!(frame);
        }
    }
    let bytes = serde_json::to_vec(&body)
        .map_err(|error| format!("could not encode Fal video request: {error}"))?;
    if bytes.len() > QICUT_FAL_VIDEO_REQUEST_LIMIT {
        return Err("Fal video request exceeds QiCut's 64 MiB request limit".to_owned());
    }
    Ok((endpoint.to_owned(), bytes))
}

pub fn qicut_fal_video_request_fingerprint(endpoint: &str, request_body: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(endpoint.as_bytes());
    hash.update([0]);
    hash.update(request_body);
    format!("{:x}", hash.finalize())
}

pub fn qicut_fal_video_submit(
    services: &QiCutServiceStore,
    service_id: &str,
    endpoint: &str,
    request_body: &[u8],
) -> Result<Value, String> {
    qicut_fal_video_json_request(services, service_id, "POST", endpoint, Some(request_body))
}

pub fn qicut_fal_video_status(
    services: &QiCutServiceStore,
    service_id: &str,
    model_id: &str,
    endpoint: &str,
    request_id: &str,
) -> Result<Value, String> {
    let path = qicut_fal_video_queue_path(model_id, endpoint, request_id, true)?;
    qicut_fal_video_json_request(services, service_id, "GET", &path, None)
}

pub fn qicut_fal_video_result(
    services: &QiCutServiceStore,
    service_id: &str,
    model_id: &str,
    endpoint: &str,
    request_id: &str,
) -> Result<Value, String> {
    let path = qicut_fal_video_queue_path(model_id, endpoint, request_id, false)?;
    qicut_fal_video_json_request(services, service_id, "GET", &path, None)
}

pub fn qicut_fal_video_validate_receipt(
    model_id: &str,
    endpoint: &str,
    receipt: &Value,
) -> Result<String, String> {
    if !qicut_fal_video_endpoint_is_valid(model_id, endpoint) {
        return Err("Fal endpoint is not part of the selected video model".to_owned());
    }
    let request_id = receipt
        .get("request_id")
        .and_then(Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .ok_or_else(|| "Fal did not return a valid request_id".to_owned())?;
    let expected_status =
        format!("{QICUT_FAL_QUEUE_ORIGIN}{endpoint}/requests/{request_id}/status");
    let expected_response = format!("{QICUT_FAL_QUEUE_ORIGIN}{endpoint}/requests/{request_id}");
    if receipt.get("status_url").and_then(Value::as_str) != Some(expected_status.as_str())
        || receipt.get("response_url").and_then(Value::as_str) != Some(expected_response.as_str())
    {
        return Err(
            "Fal returned a status or response URL outside the matching fixed queue path"
                .to_owned(),
        );
    }
    Ok(request_id.to_owned())
}

fn qicut_fal_video_queue_path(
    model_id: &str,
    endpoint: &str,
    request_id: &str,
    status: bool,
) -> Result<String, String> {
    if !qicut_fal_video_endpoint_is_valid(model_id, endpoint)
        || request_id.is_empty()
        || request_id.len() > 256
        || !request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("Fal queue task path did not match the saved model and request ID".to_owned());
    }
    Ok(if status {
        format!("{endpoint}/requests/{request_id}/status")
    } else {
        format!("{endpoint}/requests/{request_id}")
    })
}

fn qicut_fal_video_json_request(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<Value, String> {
    let headers = [("Authorization".to_owned(), "Key {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_FAL_QUEUE_ORIGIN,
            QiCutServiceRequest {
                method,
                path,
                headers: &headers,
                content_type: body.map(|_| "application/json"),
                body,
                response_completion: None,
            },
            QICUT_FAL_QUEUE_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        let detail = String::from_utf8_lossy(&response.body);
        return Err(format!(
            "Fal queue returned HTTP {}: {}",
            response.status,
            detail.chars().take(2000).collect::<String>()
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Fal queue returned invalid JSON: {error}"))
}

fn qicut_fal_video_image_data_uri_is_valid(value: &str) -> bool {
    value.starts_with("data:image/png;base64,")
        || value.starts_with("data:image/jpeg;base64,")
        || value.starts_with("data:image/webp;base64,")
}

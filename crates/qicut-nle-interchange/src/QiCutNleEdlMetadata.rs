use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use qicut_project::{
    QiCutAnimationTrack, QiCutClip, QiCutClipMotionSlotState, QiCutClipVisual, QiCutEffect,
    QiCutRational,
};
use serde::{Deserialize, Serialize};

pub(super) const QICUT_NLE_EDL_CLIP_METADATA_MAX_JSON_BYTES: usize = 96 * 1024;
pub(super) const QICUT_NLE_EDL_CLIP_METADATA_MAX_ENCODED_BYTES: usize =
    QICUT_NLE_EDL_CLIP_METADATA_MAX_JSON_BYTES * 4 / 3 + 8;

/// QiCut-only clip state attached to a CMX event. Standard NLEs ignore this comment.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QiCutNleEdlClipMetadata {
    version: u8,
    asset_id: String,
    frame_rate_numerator: u64,
    frame_rate_denominator: u64,
    source_in_frames: u64,
    source_out_frames: u64,
    record_duration_frames: u64,
    playback_rate: QiCutRational,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link_group_id: Option<String>,
    audio_gain: f64,
    audio_pan: f64,
    audio_fade_in_us: u64,
    audio_fade_out_us: u64,
    audio_fade_origin_duration_us: u64,
    audio_fade_offset_us: u64,
    visual_fade_in_us: u64,
    visual_fade_out_us: u64,
    visual_fade_origin_duration_us: u64,
    visual_fade_offset_us: u64,
    visual: QiCutClipVisual,
    animations: Vec<QiCutAnimationTrack>,
    motion_presets: Vec<QiCutClipMotionSlotState>,
    animation_offset_us: u64,
}

impl QiCutNleEdlClipMetadata {
    pub(super) fn from_clip(
        clip: &QiCutClip,
        asset_id: &str,
        frame_rate_numerator: u64,
        frame_rate_denominator: u64,
        source_in_frames: u64,
        source_out_frames: u64,
        record_duration_frames: u64,
    ) -> Self {
        Self {
            version: 1,
            asset_id: asset_id.to_owned(),
            frame_rate_numerator,
            frame_rate_denominator,
            source_in_frames,
            source_out_frames,
            record_duration_frames,
            playback_rate: clip.playback_rate,
            link_group_id: clip.link_group_id.clone(),
            audio_gain: clip.audio_gain,
            audio_pan: clip.audio_pan,
            audio_fade_in_us: clip.audio_fade_in_us,
            audio_fade_out_us: clip.audio_fade_out_us,
            audio_fade_origin_duration_us: clip.audio_fade_origin_duration_us,
            audio_fade_offset_us: clip.audio_fade_offset_us,
            visual_fade_in_us: clip.visual_fade_in_us,
            visual_fade_out_us: clip.visual_fade_out_us,
            visual_fade_origin_duration_us: clip.visual_fade_origin_duration_us,
            visual_fade_offset_us: clip.visual_fade_offset_us,
            visual: clip.visual.clone(),
            animations: clip.animations.clone(),
            motion_presets: clip.motion_presets.clone(),
            animation_offset_us: clip.animation_offset_us,
        }
    }

    pub(super) fn encode(&self) -> Result<Option<String>, String> {
        let json = serde_json::to_vec(self)
            .map_err(|error| format!("Could not serialize QiCut EDL clip metadata: {error}"))?;
        if json.len() > QICUT_NLE_EDL_CLIP_METADATA_MAX_JSON_BYTES {
            return Ok(None);
        }
        Ok(Some(URL_SAFE_NO_PAD.encode(json)))
    }

    pub(super) fn decode(encoded: &str) -> Result<Self, String> {
        if encoded.is_empty() || encoded.len() > QICUT_NLE_EDL_CLIP_METADATA_MAX_ENCODED_BYTES {
            return Err(format!(
                "QiCut EDL clip metadata must contain 1–{} encoded bytes",
                QICUT_NLE_EDL_CLIP_METADATA_MAX_ENCODED_BYTES
            ));
        }
        let json = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|error| format!("QiCut EDL clip metadata is not valid base64url: {error}"))?;
        if json.len() > QICUT_NLE_EDL_CLIP_METADATA_MAX_JSON_BYTES {
            return Err("QiCut EDL clip metadata exceeds the 96 KiB decoded limit".to_owned());
        }
        let metadata: Self = serde_json::from_slice(&json)
            .map_err(|error| format!("QiCut EDL clip metadata is invalid: {error}"))?;
        if metadata.version != 1
            || metadata.asset_id.is_empty()
            || metadata.asset_id.len() > 128
            || metadata.frame_rate_numerator == 0
            || metadata.frame_rate_denominator == 0
            || metadata.source_out_frames <= metadata.source_in_frames
            || metadata.record_duration_frames == 0
            || metadata.link_group_id.as_ref().is_some_and(|id| {
                id.trim().is_empty() || id.chars().count() > 128 || id.chars().any(char::is_control)
            })
        {
            return Err("QiCut EDL clip metadata has invalid version or event identity".to_owned());
        }
        Ok(metadata)
    }

    pub(super) fn matches_event(
        &self,
        asset_id: &str,
        frame_rate_numerator: u64,
        frame_rate_denominator: u64,
        source_in_frames: u64,
        source_out_frames: u64,
        record_duration_frames: u64,
    ) -> bool {
        self.asset_id == asset_id
            && self.frame_rate_numerator == frame_rate_numerator
            && self.frame_rate_denominator == frame_rate_denominator
            && self.source_in_frames == source_in_frames
            && self.source_out_frames == source_out_frames
            && self.record_duration_frames == record_duration_frames
    }

    pub(super) fn visual_color_grade_layer_ids(&self) -> &[String] {
        &self.visual.color_grade_layer_ids
    }

    pub(super) fn lut_ids(&self) -> Vec<&str> {
        self.visual
            .effects
            .iter()
            .filter_map(|effect| match effect {
                QiCutEffect::Lut3d { lut_id }
                | QiCutEffect::ColorInputTransform { lut_id }
                | QiCutEffect::ColorOutputTransform { lut_id } => Some(lut_id.as_str()),
                _ => None,
            })
            .collect()
    }

    pub(super) fn has_video_state(&self) -> bool {
        self.visual != QiCutClipVisual::default()
            || self.visual_fade_in_us > 0
            || self.visual_fade_out_us > 0
            || !self.animations.is_empty()
            || !self.motion_presets.is_empty()
    }

    pub(super) fn restore_non_timing_state(&self, clip: &mut QiCutClip) -> QiCutRational {
        clip.audio_gain = self.audio_gain;
        clip.audio_pan = self.audio_pan;
        clip.audio_fade_in_us = self.audio_fade_in_us;
        clip.audio_fade_out_us = self.audio_fade_out_us;
        clip.audio_fade_origin_duration_us = self.audio_fade_origin_duration_us;
        clip.audio_fade_offset_us = self.audio_fade_offset_us;
        clip.visual_fade_in_us = self.visual_fade_in_us;
        clip.visual_fade_out_us = self.visual_fade_out_us;
        clip.visual_fade_origin_duration_us = self.visual_fade_origin_duration_us;
        clip.visual_fade_offset_us = self.visual_fade_offset_us;
        clip.visual.clone_from(&self.visual);
        clip.animations.clone_from(&self.animations);
        clip.motion_presets.clone_from(&self.motion_presets);
        clip.animation_offset_us = self.animation_offset_us;
        self.playback_rate
    }

    pub(super) fn link_group_id(&self) -> Option<&str> {
        self.link_group_id.as_deref()
    }
}

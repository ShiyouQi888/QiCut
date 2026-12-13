//! Bounded inline video references from explicitly registered QiCut project assets.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetKind, QiCutProject};
use std::{fs, io::Read};

pub fn qicut_prepare_registered_video_reference(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    max_duration_seconds: u32,
    max_file_bytes: usize,
    remaining_encoded_budget: usize,
) -> Result<String, String> {
    if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
        return Err("reference asset ID must contain 1-128 printable characters".to_owned());
    }
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            format!("reference video asset {asset_id} is not registered in this project")
        })?;
    if asset.kind != QiCutAssetKind::Video {
        return Err(format!("reference asset {asset_id} is not a video"));
    }
    let max_duration_us = u64::from(max_duration_seconds)
        .checked_mul(1_000_000)
        .ok_or_else(|| "reference video duration limit overflowed".to_owned())?;
    if asset
        .duration_us
        .is_none_or(|duration| duration == 0 || duration > max_duration_us.saturating_add(50_000))
    {
        return Err(format!(
            "reference video asset {asset_id} must have a known duration no longer than {max_duration_seconds} seconds"
        ));
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve reference video asset {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect reference video asset {asset_id}: {error}"))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > max_file_bytes as u64 {
        return Err(format!(
            "reference video asset {asset_id} must be a regular file within QiCut's bounded inline size limit"
        ));
    }
    let file = fs::File::open(&path)
        .map_err(|error| format!("cannot read reference video asset {asset_id}: {error}"))?;
    let read_limit = u64::try_from(max_file_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut bytes = Vec::new();
    file.take(read_limit)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read reference video asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() > max_file_bytes {
        return Err(format!(
            "reference video asset {asset_id} exceeds QiCut's bounded inline size limit"
        ));
    }
    let content_type = if bytes.get(4..8) == Some(b"ftyp") {
        if bytes.get(8..12) == Some(b"qt  ") {
            "video/quicktime"
        } else {
            "video/mp4"
        }
    } else if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        "video/webm"
    } else {
        return Err(format!(
            "reference video asset {asset_id} must be a valid MP4, QuickTime, or WebM file"
        ));
    };
    let prefix_bytes = format!("data:{content_type};base64,").len();
    let encoded_bytes = bytes
        .len()
        .checked_add(2)
        .and_then(|length| length.checked_div(3))
        .and_then(|groups| groups.checked_mul(4))
        .and_then(|length| length.checked_add(prefix_bytes))
        .ok_or_else(|| "inline reference media size calculation overflowed".to_owned())?;
    if encoded_bytes > remaining_encoded_budget {
        return Err(
            "inline reference video exceeds the remaining encoded request budget".to_owned(),
        );
    }
    Ok(format!(
        "data:{content_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

/// Bounded inline audio references from explicitly registered QiCut project assets.
pub fn qicut_prepare_registered_audio_reference(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    max_file_bytes: usize,
    remaining_encoded_budget: usize,
) -> Result<String, String> {
    if asset_id.is_empty() || asset_id.len() > 128 || asset_id.chars().any(char::is_control) {
        return Err("audio reference asset ID must contain 1-128 printable characters".to_owned());
    }
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| {
            format!("audio reference asset {asset_id} is not registered in this project")
        })?;
    if asset.kind != QiCutAssetKind::Audio {
        return Err(format!("reference asset {asset_id} is not an audio asset"));
    }
    if asset.duration_us.is_none_or(|duration| duration == 0) {
        return Err(format!(
            "audio reference asset {asset_id} must have a known nonzero duration"
        ));
    }
    let extension = std::path::Path::new(&asset.relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let content_type = match extension.as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "flac" => "audio/flac",
        _ => {
            return Err(format!(
                "audio reference asset {asset_id} must be WAV, MP3, M4A, AAC, OGG, Opus, or FLAC"
            ));
        }
    };
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("cannot resolve audio reference asset {asset_id}: {error}"))?;
    let metadata = fs::metadata(&path)
        .map_err(|error| format!("cannot inspect audio reference asset {asset_id}: {error}"))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > max_file_bytes as u64 {
        return Err(format!(
            "audio reference asset {asset_id} must be a regular file within QiCut's bounded inline size limit"
        ));
    }
    let file = fs::File::open(&path)
        .map_err(|error| format!("cannot read audio reference asset {asset_id}: {error}"))?;
    let read_limit = u64::try_from(max_file_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut bytes = Vec::new();
    file.take(read_limit)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read audio reference asset {asset_id}: {error}"))?;
    if bytes.is_empty() || bytes.len() > max_file_bytes {
        return Err(format!(
            "audio reference asset {asset_id} exceeds QiCut's bounded inline size limit"
        ));
    }
    let signature_valid = match extension.as_str() {
        "wav" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"),
        "mp3" => {
            bytes.starts_with(b"ID3")
                || (bytes.first() == Some(&0xff)
                    && bytes.get(1).is_some_and(|byte| byte & 0xe0 == 0xe0))
        }
        "m4a" | "mp4" => bytes.get(4..8) == Some(b"ftyp"),
        "aac" => {
            bytes.first() == Some(&0xff) && bytes.get(1).is_some_and(|byte| byte & 0xf6 == 0xf0)
        }
        "ogg" | "opus" => bytes.starts_with(b"OggS"),
        "flac" => bytes.starts_with(b"fLaC"),
        _ => false,
    };
    if !signature_valid {
        return Err(format!(
            "audio reference asset {asset_id} file signature does not match its registered format"
        ));
    }
    let prefix_bytes = format!("data:{content_type};base64,").len();
    let encoded_bytes = bytes
        .len()
        .checked_add(2)
        .and_then(|length| length.checked_div(3))
        .and_then(|groups| groups.checked_mul(4))
        .and_then(|length| length.checked_add(prefix_bytes))
        .ok_or_else(|| "inline audio size calculation overflowed".to_owned())?;
    if encoded_bytes > remaining_encoded_budget {
        return Err(
            "inline audio reference exceeds the remaining encoded request budget".to_owned(),
        );
    }
    Ok(format!(
        "data:{content_type};base64,{}",
        STANDARD.encode(bytes)
    ))
}

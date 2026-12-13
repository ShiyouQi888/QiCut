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

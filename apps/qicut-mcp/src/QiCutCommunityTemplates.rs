//! Bounded parsing and native wrapper construction for OpenFilm community group templates.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use serde_json::Value;

const QICUT_COMMUNITY_TEMPLATE_MAX_CLIPS: usize = 256;
const QICUT_COMMUNITY_TEMPLATE_MAX_TRACKS: usize = 32;
const QICUT_COMMUNITY_TEMPLATE_MAX_FILES: usize = 29;
type QiCutCommunityTemplatePlacement = (u32, u32, u32, u32);

struct QiCutCommunityTemplateAttributes {
    properties: Option<String>,
    slot: Option<u8>,
    placement: Option<QiCutCommunityTemplatePlacement>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutCommunityTemplateWrapper {
    pub html: String,
    pub declared_duration_ms: u64,
    /// Timeline extent after accounting for clips that extend past the declared group duration.
    pub duration_ms: u64,
    pub clip_count: usize,
    pub track_count: usize,
    pub composition_count: usize,
    pub slots: Vec<QiCutCommunityTemplateSlot>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutCommunityTemplateSlot {
    pub slot: u8,
    pub source_clip_id: String,
    pub source_file: String,
}

#[derive(Clone, Debug)]
struct QiCutCommunityTemplateClip {
    index: usize,
    track: usize,
    at_ms: u64,
    source_in_ms: u64,
    duration_ms: u64,
    source: String,
    is_page: bool,
    style: Option<String>,
    properties: Option<String>,
    overrides: Option<String>,
    slot: Option<u8>,
    placement: Option<(u32, u32, u32, u32)>,
}

fn qicut_template_seconds(value: &Value, label: &str) -> Result<u64, String> {
    let seconds = value
        .as_f64()
        .filter(|value| value.is_finite() && *value >= 0.0 && *value <= 3_600.0)
        .ok_or_else(|| {
            format!("community template {label} must be finite seconds from 0 to 3600")
        })?;
    let milliseconds = (seconds * 1_000.0).round();
    if milliseconds > 3_600_000.0 {
        return Err(format!("community template {label} exceeds one hour"));
    }
    Ok(milliseconds as u64)
}

fn qicut_template_safe_filename(value: &str) -> Option<bool> {
    let (slug, extension) = value.rsplit_once('.')?;
    if slug.is_empty()
        || slug.len() > 31
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        || !slug
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    {
        return None;
    }
    match extension {
        "html" => Some(true),
        "jpg" => Some(false),
        _ => None,
    }
}

fn qicut_template_place(
    raw_attrs: Option<&Value>,
    raw_size: Option<&Value>,
    canvas: (u32, u32),
) -> Result<QiCutCommunityTemplateAttributes, String> {
    let attrs = raw_attrs
        .map(|value| {
            value
                .as_object()
                .ok_or_else(|| "community template clip attrs must be an object".to_owned())
        })
        .transpose()?;
    let properties = attrs
        .and_then(|attrs| attrs.get("data-props"))
        .map(|value| {
            value
                .as_str()
                .filter(|value| value.len() <= 16_384)
                .map(str::to_owned)
                .ok_or_else(|| "community template data-props must be a bounded string".to_owned())
        })
        .transpose()?;
    let slot = attrs
        .and_then(|attrs| attrs.get("data-slot"))
        .map(|value| {
            value
                .as_str()
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|value| (1..=24).contains(value))
                .ok_or_else(|| "community template data-slot must be between 1 and 24".to_owned())
        })
        .transpose()?;
    let placement = attrs
        .and_then(|attrs| attrs.get("data-place"))
        .map(|value| {
            let raw = value
                .as_str()
                .filter(|value| value.len() <= 512)
                .ok_or_else(|| {
                    "community template data-place must be a bounded JSON string".to_owned()
                })?;
            let place: Value = serde_json::from_str(raw)
                .map_err(|_| "community template data-place is invalid JSON".to_owned())?;
            let component = |key: &str, fallback: f64| {
                place
                    .get(key)
                    .and_then(Value::as_f64)
                    .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
                    .or(Some(fallback))
            };
            let x = component("x", 0.5).expect("fallback is finite");
            let y = component("y", 0.5).expect("fallback is finite");
            let fit = place
                .get("fit")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && *value > 0.0 && *value <= 1.0)
                .unwrap_or(0.3);
            let size = raw_size
                .and_then(Value::as_object)
                .ok_or_else(|| "community template data-place requires a size object".to_owned())?;
            let width = size
                .get("w")
                .and_then(Value::as_u64)
                .filter(|value| (1..=10_000).contains(value))
                .ok_or_else(|| "community template page width is invalid".to_owned())?
                as f64;
            let height = size
                .get("h")
                .and_then(Value::as_u64)
                .filter(|value| (1..=10_000).contains(value))
                .ok_or_else(|| "community template page height is invalid".to_owned())?
                as f64;
            let mut h = (canvas.1 as f64 * fit).round();
            let mut w = (h * width / height).round();
            let max_width = (canvas.0 as f64 * 0.92).round();
            if w > max_width {
                w = max_width;
                h = (w * height / width).round();
            }
            let w = (w as u32).clamp(1, canvas.0);
            let h = (h as u32).clamp(1, canvas.1);
            let left = (canvas.0 as f64 * x - f64::from(w) / 2.0)
                .round()
                .clamp(0.0, f64::from(canvas.0 - w)) as u32;
            let top = (canvas.1 as f64 * y - f64::from(h) / 2.0)
                .round()
                .clamp(0.0, f64::from(canvas.1 - h)) as u32;
            Ok::<_, String>((left, top, w, h))
        })
        .transpose()?;
    Ok(QiCutCommunityTemplateAttributes {
        properties,
        slot,
        placement,
    })
}

fn qicut_decode_community_template(
    saved_json: &[u8],
    expected_duration_ms: u64,
    expected_slots: u8,
    package_files: &BTreeMap<String, Vec<u8>>,
    canvas: (u32, u32),
) -> Result<Vec<QiCutCommunityTemplateClip>, String> {
    if package_files.is_empty() || package_files.len() > QICUT_COMMUNITY_TEMPLATE_MAX_FILES {
        return Err("community template must contain 1 to 29 local page/image files".to_owned());
    }
    if package_files.iter().any(|(path, bytes)| {
        !path.starts_with("files/")
            || !path
                .strip_prefix("files/")
                .is_some_and(|name| qicut_template_safe_filename(name).is_some())
            || bytes.is_empty()
            || bytes.len() > 8 << 20
    }) {
        return Err("community template contains an invalid or oversized local file".to_owned());
    }
    let saved: Value = serde_json::from_slice(saved_json)
        .map_err(|_| "community template saved.json is not valid JSON".to_owned())?;
    if saved.get("version").and_then(Value::as_u64) != Some(2)
        || saved.get("kind").and_then(Value::as_str) != Some("group")
        || saved.get("durationMs").and_then(Value::as_u64) != Some(expected_duration_ms)
    {
        return Err(
            "community template saved.json does not match the verified group schema".to_owned(),
        );
    }
    let entries = saved
        .get("clips")
        .and_then(Value::as_array)
        .filter(|clips| !clips.is_empty() && clips.len() <= QICUT_COMMUNITY_TEMPLATE_MAX_CLIPS)
        .ok_or_else(|| "community template must contain 1 to 256 group clips".to_owned())?;
    let mut out = Vec::with_capacity(entries.len());
    let mut max_track = 0usize;
    let mut slots = HashSet::new();
    for (index, entry) in entries.iter().enumerate() {
        let track = entry
            .get("track")
            .and_then(Value::as_u64)
            .filter(|track| *track < QICUT_COMMUNITY_TEMPLATE_MAX_TRACKS as u64)
            .ok_or_else(|| "community template track index is invalid".to_owned())?
            as usize;
        max_track = max_track.max(track);
        let at_ms = qicut_template_seconds(
            entry
                .get("at")
                .ok_or_else(|| "community template clip has no start".to_owned())?,
            "clip start",
        )?;
        let clip = entry
            .get("clip")
            .and_then(Value::as_object)
            .ok_or_else(|| "community template clip body is missing".to_owned())?;
        let source = clip
            .get("src")
            .and_then(Value::as_str)
            .filter(|source| source.len() <= 64)
            .ok_or_else(|| "community template clip source is invalid".to_owned())?;
        let is_page = qicut_template_safe_filename(source).ok_or_else(|| {
            "community template clip source must be a local HTML or JPEG file".to_owned()
        })?;
        if !package_files.contains_key(&format!("files/{source}")) {
            return Err(format!("community template is missing files/{source}"));
        }
        let range = clip
            .get("time")
            .and_then(Value::as_array)
            .filter(|range| range.len() == 2)
            .ok_or_else(|| "community template clip time must contain an in/out pair".to_owned())?;
        let source_in_ms = qicut_template_seconds(&range[0], "source in")?;
        let source_out_ms = qicut_template_seconds(&range[1], "source out")?;
        if source_out_ms <= source_in_ms {
            return Err("community template clip source out must follow source in".to_owned());
        }
        let duration_ms = source_out_ms - source_in_ms;
        let clip_end_ms = at_ms
            .checked_add(duration_ms)
            .filter(|end| *end <= 3_600_000)
            .ok_or_else(|| {
                "community template clip end exceeds the one-hour import limit".to_owned()
            })?;
        let _ = clip_end_ms;
        let attrs = clip.get("attrs");
        let QiCutCommunityTemplateAttributes {
            properties,
            slot,
            placement,
        } = qicut_template_place(attrs, clip.get("size"), canvas)?;
        if let Some(slot) = slot
            && !slots.insert(slot)
        {
            return Err("community template repeats a picture slot number".to_owned());
        }
        let style = clip
            .get("style")
            .map(|style| {
                style
                    .as_str()
                    .filter(|style| style.len() <= 4_096)
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        "community template clip style must be a bounded string".to_owned()
                    })
            })
            .transpose()?;
        let overrides = clip
            .get("overrides")
            .map(|overrides| {
                let serialized = serde_json::to_string(overrides)
                    .map_err(|_| "community template overrides cannot be encoded".to_owned())?;
                if serialized.len() > 1 << 20 {
                    return Err("community template overrides exceed 1 MiB".to_owned());
                }
                Ok(serialized)
            })
            .transpose()?;
        out.push(QiCutCommunityTemplateClip {
            index,
            track,
            at_ms,
            source_in_ms,
            duration_ms,
            source: source.to_owned(),
            is_page,
            style,
            properties,
            overrides,
            slot,
            placement,
        });
    }
    let tracks = (0..=max_track)
        .map(|track| out.iter().any(|clip| clip.track == track))
        .collect::<Vec<_>>();
    if tracks.iter().any(|has_clips| !has_clips) {
        return Err("community template track numbers must be contiguous from zero".to_owned());
    }
    if slots.len() != usize::from(expected_slots)
        || (1..=expected_slots).any(|slot| !slots.contains(&slot))
    {
        return Err(
            "community template picture slots do not match its catalog metadata".to_owned(),
        );
    }
    Ok(out)
}

pub(super) fn qicut_validate_community_template_saved_json(
    saved_json: &[u8],
    expected_duration_ms: u64,
    expected_slots: u8,
    package_files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    qicut_decode_community_template(
        saved_json,
        expected_duration_ms,
        expected_slots,
        package_files,
        (1920, 1080),
    )
    .map(|_| ())
}

pub(super) fn qicut_build_community_template_wrapper(
    saved_json: &[u8],
    expected_duration_ms: u64,
    expected_slots: u8,
    package_files: &BTreeMap<String, Vec<u8>>,
    canvas: (u32, u32),
) -> Result<QiCutCommunityTemplateWrapper, String> {
    if canvas.0 == 0 || canvas.1 == 0 || canvas.0 > 16_384 || canvas.1 > 16_384 {
        return Err("target sequence dimensions are invalid".to_owned());
    }
    let clips = qicut_decode_community_template(
        saved_json,
        expected_duration_ms,
        expected_slots,
        package_files,
        canvas,
    )?;
    let max_track = clips.iter().map(|clip| clip.track).max().unwrap_or(0);
    let timeline_duration_ms = clips
        .iter()
        .map(|clip| clip.at_ms + clip.duration_ms)
        .max()
        .unwrap_or(0)
        .max(expected_duration_ms);
    let mut sections = (0..=max_track)
        .map(|track| format!("<section id=\"qicut_template_track_{track}\">"))
        .collect::<Vec<_>>();
    let mut slots = Vec::new();
    let composition_count = clips.iter().filter(|clip| clip.is_page).count();
    for clip in &clips {
        let mut style = clip.style.clone().unwrap_or_default();
        if let Some((left, top, width, height)) = clip.placement {
            if !style.is_empty() && !style.trim_end().ends_with(';') {
                style.push(';');
            }
            style.push_str(&format!(
                "position:absolute;left:{left}px;top:{top}px;width:{width}px;height:{height}px;"
            ));
        }
        let mut attrs = format!(
            "id=\"qicut_tpl_clip_{}\" at=\"{:.3}\"",
            clip.index,
            clip.at_ms as f64 / 1000.0
        );
        if !style.is_empty() {
            attrs.push_str(&format!(" style=\"{}\"", qicut_escape_html_attr(&style)));
        }
        if let Some(properties) = &clip.properties {
            attrs.push_str(&format!(
                " data-props=\"{}\"",
                qicut_escape_html_attr(properties)
            ));
        }
        if let Some(slot) = clip.slot {
            attrs.push_str(&format!(" data-slot=\"{slot}\""));
            slots.push(QiCutCommunityTemplateSlot {
                slot,
                source_clip_id: format!("clip_qicut_tpl_clip_{}", clip.index),
                source_file: clip.source.clone(),
            });
        }
        if let Some(overrides) = &clip.overrides {
            attrs.push_str(&format!(
                " overrides=\"{}\"",
                qicut_escape_html_attr(overrides)
            ));
        }
        let tag = if clip.is_page { "iframe" } else { "img" };
        let (source_in, source_out) = if clip.is_page {
            (clip.source_in_ms, clip.source_in_ms + clip.duration_ms)
        } else {
            (0, clip.duration_ms)
        };
        let src = format!(
            "files/{}#t={:.3},{:.3}",
            clip.source,
            source_in as f64 / 1000.0,
            source_out as f64 / 1000.0
        );
        sections[clip.track].push_str(&format!(
            "<{tag} src=\"{}\" {attrs}></{tag}>",
            qicut_escape_html_attr(&src)
        ));
    }
    for section in &mut sections {
        section.push_str("</section>");
    }
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width={0},height={1}\"><style>html,body{{margin:0;width:{0}px;height:{1}px;overflow:hidden}} section{{position:relative;width:{0}px;height:{1}px;overflow:hidden}}</style></head><body>{2}</body></html>",
        canvas.0,
        canvas.1,
        sections.join("\n")
    );
    Ok(QiCutCommunityTemplateWrapper {
        html,
        declared_duration_ms: expected_duration_ms,
        duration_ms: timeline_duration_ms,
        clip_count: clips.len(),
        track_count: max_track + 1,
        composition_count,
        slots,
    })
}

fn qicut_escape_html_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

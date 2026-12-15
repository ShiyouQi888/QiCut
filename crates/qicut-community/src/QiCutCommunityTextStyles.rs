//! Validation and native-layer mapping for OpenFilm community text styles.

use std::collections::BTreeMap;

use qicut_openfilm::{
    qicut_openfilm_text_style_color, qicut_openfilm_text_style_font_family,
    qicut_openfilm_text_style_glow, qicut_openfilm_text_style_gradient,
    qicut_openfilm_text_style_shadows,
};
use qicut_project::{
    QiCutEffect, QiCutFontStyle, QiCutLayerContent, QiCutLayerVisual, QiCutTextAlign,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutCommunityTextStyleItem {
    /// Exact versioned ID accepted by `layer.apply_community_text_style`.
    pub id: String,
    /// Alias matching the MCP argument name.
    pub text_style_id: String,
    pub source_id: String,
    pub category: String,
    pub revision: String,
    pub version: u64,
    pub name: BTreeMap<String, String>,
    pub about: String,
    pub tags: Vec<String>,
    pub by: String,
    pub group_id: String,
    pub group_name: BTreeMap<String, String>,
    pub group_by: String,
    pub license: Option<String>,
    pub duration_ms: u64,
    pub vars: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutCommunityTextStyleApplyResult {
    pub applied_properties: Vec<String>,
    pub unsupported_properties: Vec<String>,
}

pub fn qicut_decode_community_text_style_item(
    raw: &Value,
    source_id: &str,
    packs: &std::collections::HashMap<String, super::QiCutCommunityPack>,
    group_origins: &mut std::collections::HashMap<String, bool>,
) -> Result<QiCutCommunityTextStyleItem, String> {
    let version = super::qicut_required_u64(raw, "version", "community text style version")?;
    if version == 0 || version > 9_007_199_254_740_991 {
        return Err("community text style version must be positive".to_owned());
    }
    let revision = super::qicut_required_sha(raw, "revision", "community text style revision")?;
    let by = super::qicut_required_string(raw, "by", 39, "community text style creator")?;
    if !super::qicut_valid_creator(&by) {
        return Err("community text style creator is invalid".to_owned());
    }
    let name = super::qicut_required_localized_names(raw.get("name"), "community text style name")?;
    let about =
        super::qicut_required_string(raw, "about", 300, "community text style description")?;
    let tags = super::qicut_decode_tags(raw.get("tags"))?;
    let duration_ms =
        super::qicut_required_u64(raw, "durationMs", "community text style duration")?;
    if duration_ms != 0 {
        return Err("community text style duration must be zero".to_owned());
    }
    let vars = qicut_decode_community_text_style_vars(raw.get("vars"))?;
    if raw
        .get("files")
        .and_then(Value::as_object)
        .is_none_or(|files| !files.is_empty())
    {
        return Err("community text styles must not contain downloadable files".to_owned());
    }
    let (group_id, group_name, group_by, license) = if let Some(pack) = packs.get(source_id) {
        if !pack.by.eq_ignore_ascii_case(&by) || !pack.item_ids.iter().any(|item| item == source_id)
        {
            return Err(
                "community text style pack creator or membership does not match its item"
                    .to_owned(),
            );
        }
        (
            format!("{}/{}", pack.by.to_lowercase(), pack.id),
            pack.name.clone(),
            pack.by.clone(),
            pack.license.clone(),
        )
    } else {
        (
            format!("{}/{}", by.to_lowercase(), source_id.replace('/', "-")),
            name.clone(),
            by.clone(),
            None,
        )
    };
    let is_pack_group = packs.contains_key(source_id);
    match group_origins.get(&group_id) {
        Some(true) if is_pack_group => {}
        Some(_) => return Err("community catalog contains a duplicate pack group ID".to_owned()),
        None => {
            group_origins.insert(group_id.clone(), is_pack_group);
        }
    }
    let id = format!("community/v1/{source_id}-v{version}-{revision}");
    Ok(QiCutCommunityTextStyleItem {
        id: id.clone(),
        text_style_id: id,
        source_id: source_id.to_owned(),
        category: "text".to_owned(),
        revision,
        version,
        name,
        about,
        tags,
        by,
        group_id,
        group_name,
        group_by,
        license,
        duration_ms,
        vars,
    })
}

fn qicut_decode_community_text_style_vars(
    value: Option<&Value>,
) -> Result<BTreeMap<String, String>, String> {
    let vars = value
        .and_then(Value::as_object)
        .filter(|vars| (1..=24).contains(&vars.len()))
        .ok_or_else(|| "community text style vars must contain 1 through 24 entries".to_owned())?;
    let mut result = BTreeMap::new();
    for (key, value) in vars {
        let valid_key = key
            .strip_prefix("--")
            .filter(|name| (1..=40).contains(&name.len()))
            .is_some_and(|name| {
                name.as_bytes()[0].is_ascii_lowercase()
                    && name.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                    })
            });
        let value = value
            .as_str()
            .filter(|value| {
                value.len() <= 200 && value.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
            })
            .ok_or_else(|| {
                "community text style contains a non-ASCII or oversized variable value".to_owned()
            })?;
        if !valid_key
            || value
                .bytes()
                .any(|byte| matches!(byte, b'<' | b'>' | b'{' | b'}' | b';' | b'\\' | b'@'))
            || qicut_contains_forbidden_css_function(value)
        {
            return Err("community text style contains an unsafe CSS variable".to_owned());
        }
        result.insert(key.clone(), value.to_owned());
    }
    Ok(result)
}

fn qicut_contains_forbidden_css_function(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    ["url", "image-set", "image", "src", "expression", "var"]
        .into_iter()
        .any(|function| {
            value.match_indices(function).any(|(index, _)| {
                let before_is_boundary = index == 0
                    || !value.as_bytes()[index - 1].is_ascii_alphanumeric()
                        && value.as_bytes()[index - 1] != b'_';
                before_is_boundary
                    && value[index + function.len()..]
                        .trim_start_matches(|character: char| character.is_ascii_whitespace())
                        .starts_with('(')
            })
        })
}

pub fn qicut_apply_community_text_style(
    content: &mut QiCutLayerContent,
    visual: &mut QiCutLayerVisual,
    vars: &BTreeMap<String, String>,
    stage_dimensions: (u32, u32),
) -> Result<QiCutCommunityTextStyleApplyResult, String> {
    let QiCutLayerContent::Text {
        font_family,
        font_size_px,
        letter_spacing_px,
        text_outline_width_px,
        text_outline_color,
        text_shadows,
        font_weight,
        font_style,
        color,
        text_fill_color,
        text_gradient_fill,
        text_align,
        ..
    } = content
    else {
        return Err("community text styles can only be applied to a native text layer".to_owned());
    };
    let mut applied_properties = Vec::new();
    let mut unsupported_properties = Vec::new();
    let mut ordered_vars = vars.iter().collect::<Vec<_>>();
    ordered_vars.sort_by_key(|(key, _)| match key.as_str() {
        "--font" => 0,
        "--size" => 1,
        "--color" => 2,
        "--fill" => 3,
        "--stroke-color" => 4,
        "--stroke" => 5,
        "--shadow" => 6,
        "--glow" => 7,
        "--spacing" => 8,
        "--weight" => 9,
        "--italic" => 10,
        "--align" => 11,
        _ => 12,
    });
    for (key, value) in ordered_vars {
        match key.as_str() {
            "--font" => {
                let family = qicut_openfilm_text_style_font_family(value);
                if family.trim().is_empty() {
                    return Err("community text style --font is empty".to_owned());
                }
                *font_family = family;
                applied_properties.push(key.clone());
            }
            "--size" => {
                *font_size_px =
                    qicut_resolve_community_text_length(value, *font_size_px, stage_dimensions)
                        .filter(|size| (1.0..=16_384.0).contains(size))
                        .ok_or_else(|| {
                            "community text style --size cannot be represented by this composition"
                                .to_owned()
                        })?;
                applied_properties.push(key.clone());
            }
            "--weight" => {
                *font_weight = qicut_parse_community_font_weight(value)
                    .ok_or_else(|| "community text style --weight is invalid".to_owned())?;
                applied_properties.push(key.clone());
            }
            "--color" => {
                *color =
                    qicut_resolve_community_text_style_color(value, color).ok_or_else(|| {
                        "community text style --color is not a supported CSS color".to_owned()
                    })?;
                applied_properties.push(key.clone());
            }
            "--fill" => {
                if value.eq_ignore_ascii_case("none") {
                    *text_fill_color = None;
                    *text_gradient_fill = None;
                } else if let Some(fill) = qicut_resolve_community_text_style_color(value, color) {
                    *text_fill_color = Some(fill);
                    *text_gradient_fill = None;
                } else if let Some(gradient) = qicut_openfilm_text_style_gradient(value) {
                    *text_fill_color = None;
                    *text_gradient_fill = Some(Box::new(gradient));
                } else {
                    return Err(
                        "community text style --fill is not a supported color or gradient"
                            .to_owned(),
                    );
                }
                applied_properties.push(key.clone());
            }
            "--stroke" => {
                let width = if value.eq_ignore_ascii_case("none") {
                    0.0
                } else {
                    qicut_resolve_community_text_length(value, *font_size_px, stage_dimensions)
                        .filter(|width| (0.0..=64.0).contains(width))
                        .ok_or_else(|| {
                            "community text style --stroke must resolve to 0..64 px".to_owned()
                        })?
                };
                *text_outline_width_px = (width > 0.0).then_some(width);
                if let Some(stroke_color) = vars.get("--stroke-color") {
                    *text_outline_color = Some(
                        qicut_resolve_community_text_style_color(stroke_color, color).ok_or_else(
                            || {
                                "community text style --stroke-color is not a supported CSS color"
                                    .to_owned()
                            },
                        )?,
                    );
                }
                applied_properties.push(key.clone());
            }
            "--stroke-color" => {
                *text_outline_color = Some(
                    qicut_resolve_community_text_style_color(value, color).ok_or_else(|| {
                        "community text style --stroke-color is not a supported CSS color"
                            .to_owned()
                    })?,
                );
                applied_properties.push(key.clone());
            }
            "--shadow" => {
                *text_shadows = qicut_openfilm_text_style_shadows(
                    value,
                    *font_size_px,
                    stage_dimensions,
                    color,
                )
                .map_err(|error| format!("community text style --shadow: {error}"))?;
                applied_properties.push(key.clone());
            }
            "--glow" => {
                let glow = match qicut_openfilm_text_style_glow(
                    value,
                    *font_size_px,
                    stage_dimensions,
                    color,
                ) {
                    Ok(glow) => glow,
                    Err(_) => {
                        unsupported_properties.push(key.clone());
                        continue;
                    }
                };
                let retained_effect_count = visual
                    .effects
                    .iter()
                    .filter(|effect| !matches!(effect, QiCutEffect::CssDropShadow { .. }))
                    .count();
                if retained_effect_count + glow.len() > 64 {
                    unsupported_properties.push(key.clone());
                    continue;
                }
                let mut effects = Vec::with_capacity(retained_effect_count + glow.len());
                let mut inserted = false;
                for effect in &visual.effects {
                    if matches!(effect, QiCutEffect::CssDropShadow { .. }) {
                        if !inserted {
                            effects.extend(glow.iter().cloned());
                            inserted = true;
                        }
                    } else {
                        effects.push(effect.clone());
                    }
                }
                if !inserted {
                    effects.extend(glow);
                }
                visual.effects = effects;
                applied_properties.push(key.clone());
            }
            "--spacing" => {
                *letter_spacing_px = if value.eq_ignore_ascii_case("normal") {
                    None
                } else {
                    Some(
                        qicut_resolve_community_text_length(value, *font_size_px, stage_dimensions)
                            .filter(|spacing| (-64.0..=64.0).contains(spacing))
                            .ok_or_else(|| {
                                "community text style --spacing must resolve to -64..64 px"
                                    .to_owned()
                            })?,
                    )
                };
                applied_properties.push(key.clone());
            }
            "--italic" => {
                *font_style = match value.to_ascii_lowercase().as_str() {
                    "normal" => QiCutFontStyle::Normal,
                    "italic" => QiCutFontStyle::Italic,
                    "oblique" => QiCutFontStyle::Oblique,
                    _ => {
                        return Err(
                            "community text style --italic must be normal, italic, or oblique"
                                .to_owned(),
                        );
                    }
                };
                applied_properties.push(key.clone());
            }
            "--align" => {
                *text_align = match value.to_ascii_lowercase().as_str() {
                    "left" => QiCutTextAlign::Left,
                    "center" => QiCutTextAlign::Center,
                    "right" => QiCutTextAlign::Right,
                    _ => {
                        return Err(
                            "community text style --align must be left, center, or right"
                                .to_owned(),
                        );
                    }
                };
                applied_properties.push(key.clone());
            }
            _ => unsupported_properties.push(key.clone()),
        }
    }
    Ok(QiCutCommunityTextStyleApplyResult {
        applied_properties,
        unsupported_properties,
    })
}

fn qicut_resolve_community_text_style_color(value: &str, current_color: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "currentcolor" => Some(current_color.to_owned()),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer" => None,
        _ => qicut_openfilm_text_style_color(value),
    }
}

fn qicut_parse_community_font_weight(value: &str) -> Option<f64> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(400.0),
        "bold" => Some(700.0),
        value => value
            .parse::<f64>()
            .ok()
            .filter(|weight| weight.is_finite() && (1.0..=1000.0).contains(weight)),
    }
}

fn qicut_resolve_community_text_length(
    value: &str,
    font_size_px: f64,
    stage_dimensions: (u32, u32),
) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let (number, scale) = if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("vh") {
        (number, f64::from(stage_dimensions.1) / 100.0)
    } else if let Some(number) = value.strip_suffix("vw") {
        (number, f64::from(stage_dimensions.0) / 100.0)
    } else if let Some(number) = value.strip_suffix("vmin") {
        (
            number,
            f64::from(stage_dimensions.0.min(stage_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("vmax") {
        (
            number,
            f64::from(stage_dimensions.0.max(stage_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("cqmin") {
        (
            number,
            f64::from(stage_dimensions.0.min(stage_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("cqmax") {
        (
            number,
            f64::from(stage_dimensions.0.max(stage_dimensions.1)) / 100.0,
        )
    } else if let Some(number) = value.strip_suffix("em") {
        (number, font_size_px)
    } else if value == "0" {
        return Some(0.0);
    } else {
        return None;
    };
    let number = number.trim().parse::<f64>().ok()?;
    let resolved = number * scale;
    resolved.is_finite().then_some(resolved)
}

pub fn qicut_community_text_style_search_text(item: &QiCutCommunityTextStyleItem) -> String {
    format!(
        "{} {} {} {} {} {} {}",
        item.source_id,
        item.name.values().cloned().collect::<Vec<_>>().join(" "),
        item.about,
        item.by,
        item.group_id,
        item.group_name
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
        item.tags.join(" ")
    )
    .to_lowercase()
}

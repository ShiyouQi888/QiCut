//! Conversion of the bounded CSS box-shadow subset used by static OpenFilm pages.

use qicut_project::QiCutEffect;

pub(super) fn qicut_parse_page_box_shadows(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<Vec<QiCutEffect>, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    let layers = super::qicut_css_split_top_level(value, ',');
    if layers.is_empty() || layers.len() > 8 {
        return Err("box-shadow supports one through eight comma-separated layers".to_owned());
    }
    layers
        .into_iter()
        .map(|layer| {
            qicut_parse_page_box_shadow_layer(
                layer,
                font_size_px,
                viewport_dimensions,
                current_color,
            )
        })
        .collect()
}

/// Map a CSS shadow list to a native per-shadow animation track set.
///
/// CSS list interpolation repeats the shorter list only when its length divides the longer
/// list. Returning an error for other length pairs lets the caller reject the complete animated
/// `box-shadow` property instead of interpolating unrelated shadow indices.
pub(super) fn qicut_align_page_box_shadow_list(
    effects: &[QiCutEffect],
    target_count: usize,
) -> Result<Vec<Option<QiCutEffect>>, String> {
    if target_count == 0 {
        return Ok(Vec::new());
    }
    if effects.is_empty() {
        return Ok(vec![None; target_count]);
    }
    if effects.len() > target_count || !target_count.is_multiple_of(effects.len()) {
        return Err(format!(
            "box-shadow lists with {} and {target_count} layers cannot be interpolated by CSS list repetition",
            effects.len()
        ));
    }
    Ok((0..target_count)
        .map(|index| Some(effects[index % effects.len()].clone()))
        .collect())
}

fn qicut_parse_page_box_shadow_layer(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<QiCutEffect, String> {
    let mut lengths = Vec::new();
    let mut color = None;
    let mut inset = false;
    for token in super::qicut_css_whitespace_tokens(value) {
        if token.eq_ignore_ascii_case("inset") {
            if inset {
                return Err("box-shadow contains inset more than once".to_owned());
            }
            inset = true;
            continue;
        }
        let normalized = token.to_ascii_lowercase();
        if ["px", "em", "vw", "vh", "vmin", "vmax"]
            .iter()
            .any(|unit| normalized.ends_with(unit))
            || token
                .parse::<f64>()
                .ok()
                .is_some_and(|number| number == 0.0)
        {
            lengths.push(
                super::qicut_parse_page_text_shadow_length(
                    token,
                    font_size_px,
                    viewport_dimensions,
                )
                .map_err(|_| {
                    "box-shadow lengths must use px, em, vw, vh, vmin, vmax, or zero".to_owned()
                })?,
            );
        } else {
            let parsed_color = if token.eq_ignore_ascii_case("currentcolor") {
                super::qicut_openfilm_shadow::qicut_parse_css_shadow_color(current_color)
            } else {
                super::qicut_openfilm_shadow::qicut_parse_css_shadow_color(token)
            };
            let Some(parsed_color) = parsed_color else {
                return Err(
                    "box-shadow accepts two offsets, an optional blur radius, and one supported CSS color"
                        .to_owned(),
                );
            };
            if color.replace(parsed_color).is_some() {
                return Err("box-shadow accepts only one color".to_owned());
            }
        }
    }

    if !(2..=4).contains(&lengths.len()) {
        return Err(
            "box-shadow needs two offsets, an optional blur, and optional spread".to_owned(),
        );
    }

    let offset_x_px = lengths[0];
    let offset_y_px = lengths[1];
    let blur_radius_px = lengths.get(2).copied().unwrap_or(0.0);
    let spread_px = lengths.get(3).copied().unwrap_or(0.0);
    if blur_radius_px < 0.0 {
        return Err("box-shadow blur radius cannot be negative".to_owned());
    }
    let (color, alpha) = color
        .or_else(|| super::qicut_openfilm_shadow::qicut_parse_css_shadow_color(current_color))
        .ok_or_else(|| {
            "box-shadow currentColor did not resolve to a supported CSS color".to_owned()
        })?;
    // CSS specifies a blur radius while the native renderer accepts Gaussian sigma. This
    // bounded conversion keeps the visible blur footprint close to the CSS two-sigma spread.
    let sigma_px = blur_radius_px / 2.0;
    if !qicut_project::qicut_effect_is_valid(&QiCutEffect::CssDropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px,
        inset,
        color: color.clone(),
        alpha,
    }) {
        return Err("box-shadow exceeds the native offset or blur limits".to_owned());
    }
    Ok(QiCutEffect::CssDropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px,
        inset,
        color,
        alpha,
    })
}

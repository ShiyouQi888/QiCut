//! Fixed-canvas CSS font metrics and filter lengths for static OpenFilm conversion.

use super::{
    QiCutOpenFilmNode, qicut_page_color_to_native, qicut_page_css_value,
    qicut_parse_page_signed_css_number, qicut_parse_page_text_shadow,
};
use qicut_project::QiCutEffect;

/// Expand the supported CSS font shorthand in declaration order.
pub(super) fn qicut_expand_page_font_shorthand(
    declarations: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut expanded = Vec::new();
    for (property, value) in declarations {
        if property == "font" {
            let tokens = super::qicut_css_whitespace_tokens(&value);
            let size_index = tokens.iter().position(|token| {
                let (size, _) = qicut_page_font_shorthand_size_parts(token);
                [
                    "px", "pt", "pc", "em", "rem", "vw", "vh", "vmin", "vmax", "in", "cm", "mm",
                    "%",
                ]
                .iter()
                .any(|suffix| size.ends_with(suffix))
                    || size
                        .get(..5)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("calc("))
            });
            if let Some(index) = size_index {
                let mut family_index = index + 1;
                let (size, inline_line_height) =
                    qicut_page_font_shorthand_size_parts(tokens[index]);
                let mut line_height = inline_line_height.filter(|height| !height.is_empty());
                if inline_line_height.is_some() && line_height.is_none() {
                    line_height = tokens.get(family_index).copied();
                    family_index += 1;
                } else if line_height.is_none()
                    && tokens
                        .get(family_index)
                        .is_some_and(|token| token.starts_with('/'))
                {
                    let slash_token = tokens[family_index];
                    family_index += 1;
                    line_height = slash_token
                        .strip_prefix('/')
                        .filter(|height| !height.is_empty())
                        .or_else(|| tokens.get(family_index).copied());
                    if slash_token == "/" {
                        family_index += 1;
                    }
                }
                if family_index < tokens.len() {
                    let mut supported_prefix = true;
                    let mut attributes = Vec::new();
                    for token in &tokens[..index] {
                        if super::qicut_parse_page_font_weight(token).is_some() {
                            attributes.push(("font-weight".to_owned(), (*token).to_owned()));
                        } else if super::qicut_parse_page_font_style(token).is_some() {
                            attributes.push(("font-style".to_owned(), (*token).to_owned()));
                        } else {
                            supported_prefix = false;
                            break;
                        }
                    }
                    if !supported_prefix {
                        expanded.push((property, value));
                        continue;
                    }
                    expanded.push(("font-style".to_owned(), "normal".to_owned()));
                    expanded.push(("font-weight".to_owned(), "400".to_owned()));
                    expanded.extend(attributes);
                    expanded.push(("font-size".to_owned(), size.to_owned()));
                    if let Some(height) = line_height {
                        expanded.push(("line-height".to_owned(), height.to_owned()));
                    }
                    expanded.push(("font-family".to_owned(), tokens[family_index..].join(" ")));
                    continue;
                }
            }
        }
        expanded.push((property, value));
    }
    expanded
}

fn qicut_page_font_shorthand_size_parts(value: &str) -> (&str, Option<&str>) {
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in value.bytes().enumerate() {
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.saturating_add(1),
            b')' => depth = depth.saturating_sub(1),
            b'/' if depth == 0 => return (&value[..index], Some(&value[index + 1..])),
            _ => {}
        }
    }
    (value, None)
}

/// Resolve CSS font-size against the parent size and the selected fixed canvas.
pub(super) fn qicut_page_parse_font_size(
    value: &str,
    parent_font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    let parse_number = |raw: &str| {
        qicut_parse_page_signed_css_number(raw, "font-size")
            .ok()
            .filter(|number| *number >= 0.0)
    };
    let size_px = if value.starts_with("calc(") && value.ends_with(')') {
        let percentage_reference_px = parent_font_size_px.round().clamp(0.0, 16_384.0) as u32;
        super::qicut_openfilm_page_box::qicut_page_css_length(
            &value,
            percentage_reference_px,
            viewport_dimensions,
            parent_font_size_px,
        )
        .ok()?
    } else if let Some(raw) = value.strip_suffix("px") {
        parse_number(raw)?
    } else if let Some(raw) = value.strip_suffix("rem") {
        parse_number(raw)? * 16.0
    } else if let Some(raw) = value.strip_suffix("em") {
        parse_number(raw)? * parent_font_size_px
    } else if let Some(raw) = value.strip_suffix('%') {
        parse_number(raw)? * parent_font_size_px / 100.0
    } else if let Some(raw) = value.strip_suffix("vw") {
        parse_number(raw)? * f64::from(viewport_dimensions.0) / 100.0
    } else if let Some(raw) = value.strip_suffix("vh") {
        parse_number(raw)? * f64::from(viewport_dimensions.1) / 100.0
    } else if let Some(raw) = value.strip_suffix("vmin") {
        parse_number(raw)? * f64::from(viewport_dimensions.0.min(viewport_dimensions.1)) / 100.0
    } else if let Some(raw) = value.strip_suffix("vmax") {
        parse_number(raw)? * f64::from(viewport_dimensions.0.max(viewport_dimensions.1)) / 100.0
    } else if let Some(raw) = value.strip_suffix("pt") {
        parse_number(raw)? * 96.0 / 72.0
    } else if let Some(raw) = value.strip_suffix("pc") {
        parse_number(raw)? * 16.0
    } else if let Some(raw) = value.strip_suffix("in") {
        parse_number(raw)? * 96.0
    } else if let Some(raw) = value.strip_suffix("cm") {
        parse_number(raw)? * 96.0 / 2.54
    } else if let Some(raw) = value.strip_suffix("mm") {
        parse_number(raw)? * 96.0 / 25.4
    } else if value
        .parse::<f64>()
        .ok()
        .is_some_and(|number| number == 0.0)
    {
        0.0
    } else {
        parse_number(&value)?
    };
    (size_px.is_finite() && (1.0..=16_384.0).contains(&size_px)).then_some(size_px)
}

/// Compute the final font size by applying font-size declarations from the root to this node.
pub(super) fn qicut_page_computed_font_size_px(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    viewport_dimensions: (u32, u32),
) -> Option<f64> {
    let mut chain = Vec::new();
    let mut current = Some(node_index);
    while let Some(index) = current {
        chain.push(index);
        current = nodes.get(index)?.parent;
    }
    let mut font_size_px = 16.0;
    let mut has_explicit_size = false;
    for index in chain.into_iter().rev() {
        let declarations = css_node_styles.get(index)?;
        if let Some(value) = qicut_page_css_value(declarations, "font-size") {
            if value.eq_ignore_ascii_case("inherit") || value.eq_ignore_ascii_case("unset") {
                continue;
            }
            font_size_px = if value.eq_ignore_ascii_case("initial") {
                16.0
            } else {
                qicut_page_parse_font_size(value, font_size_px, viewport_dimensions)?
            };
            has_explicit_size = true;
        }
    }
    Some(if has_explicit_size {
        font_size_px
    } else {
        32.0
    })
}

/// Resolve a pseudo-element's local font-size on its originating node's computed size.
pub(super) fn qicut_page_pseudo_font_size_px(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    css_node_styles: &[Vec<(String, String)>],
    pseudo_declarations: &[(String, String)],
    viewport_dimensions: (u32, u32),
) -> Option<f64> {
    let inherited =
        qicut_page_computed_font_size_px(node_index, nodes, css_node_styles, viewport_dimensions)?;
    let Some(value) = qicut_page_css_value(pseudo_declarations, "font-size") else {
        return Some(inherited);
    };
    if value.eq_ignore_ascii_case("inherit") || value.eq_ignore_ascii_case("unset") {
        return Some(inherited);
    }
    if value.eq_ignore_ascii_case("initial") {
        return Some(16.0);
    }
    qicut_page_parse_font_size(value, inherited, viewport_dimensions)
}

/// Parse one CSS drop-shadow after the existing px path, resolving supported relative lengths.
pub(super) fn qicut_parse_page_css_drop_shadow(
    arguments: &str,
    declarations: &[(String, String)],
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<QiCutEffect, String> {
    if let Ok(effect) =
        super::qicut_openfilm_shadow::qicut_parse_css_drop_shadow(arguments, declarations)
    {
        return Ok(effect);
    }
    let mut shadows = qicut_parse_page_text_shadow(arguments, font_size_px, viewport_dimensions)?;
    if shadows.len() != 1 {
        return Err("drop-shadow must contain one set of offsets, blur, and color".to_owned());
    }
    let mut shadow = shadows.remove(0);
    if shadow.color.eq_ignore_ascii_case("currentcolor") {
        shadow.color = declarations
            .iter()
            .rev()
            .find(|(property, _)| property.eq_ignore_ascii_case("color"))
            .and_then(|(_, color)| qicut_page_color_to_native(color))
            .unwrap_or_else(|| "black".to_owned());
    }
    let normalized = format!(
        "{}px {}px {}px {}",
        shadow.offset_x_px, shadow.offset_y_px, shadow.blur_radius_px, shadow.color
    );
    super::qicut_openfilm_shadow::qicut_parse_css_drop_shadow(&normalized, declarations)
}

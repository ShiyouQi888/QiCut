//! Bounded parser for interoperable CSS drop-shadow filter functions.

use qicut_project::{QiCutEffect, QiCutValue, qicut_css_color_rgba, qicut_css_color_to_hex};

pub(super) fn qicut_parse_css_drop_shadow_value(
    arguments: &str,
    declarations: &[(String, String)],
) -> Result<QiCutValue, String> {
    let effect = qicut_parse_css_drop_shadow(arguments, declarations)?;
    qicut_css_drop_shadow_effect_value(effect)
}

pub(super) fn qicut_css_drop_shadow_effect_value(
    effect: QiCutEffect,
) -> Result<QiCutValue, String> {
    let (offset_x_px, offset_y_px, sigma_px, spread_px, color, alpha, inset) = match effect {
        QiCutEffect::CssGlow { sigma_px } => {
            (0.0, 0.0, sigma_px, 0.0, "FFFFFF".to_owned(), 0.85, false)
        }
        QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            inset,
            color,
            alpha,
        } => (
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            color,
            alpha,
            inset,
        ),
        _ => return Err("expected one CSS drop-shadow effect".to_owned()),
    };
    let parse_channel = |start| {
        u8::from_str_radix(color.get(start..start + 2)?, 16)
            .ok()
            .map(f64::from)
    };
    let (Some(red), Some(green), Some(blue)) =
        (parse_channel(0), parse_channel(2), parse_channel(4))
    else {
        return Err("drop-shadow color must be a six-digit sRGB value".to_owned());
    };
    Ok(QiCutValue::DropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px,
        red,
        green,
        blue,
        alpha,
        inset,
    })
}

pub(super) fn qicut_parse_css_drop_shadow(
    arguments: &str,
    declarations: &[(String, String)],
) -> Result<QiCutEffect, String> {
    let tokens = qicut_css_whitespace_tokens(arguments);
    if !(2..=4).contains(&tokens.len()) {
        return Err(
            "drop-shadow needs two offsets, an optional blur, and an optional color".to_owned(),
        );
    }
    let mut lengths = tokens;
    let mut color = "000000".to_owned();
    let mut alpha = 1.0;
    let leading_color = qicut_parse_css_shadow_color(lengths[0]);
    let trailing_color = qicut_parse_css_shadow_color(lengths[lengths.len() - 1]);
    if let Some(parsed) = leading_color {
        (color, alpha) = parsed;
        lengths.remove(0);
    } else if let Some(parsed) = trailing_color {
        (color, alpha) = parsed;
        lengths.pop();
    }
    if !(2..=3).contains(&lengths.len()) {
        return Err("drop-shadow needs exactly two offsets and at most one blur length".to_owned());
    }
    let offset_x_px = qicut_css_length(lengths[0])?;
    let offset_y_px = qicut_css_length(lengths[1])?;
    let sigma_px = lengths
        .get(2)
        .map(|value| {
            qicut_resolve_glow_variable(value, declarations)
                .and_then(|resolved| qicut_css_length(&resolved))
        })
        .transpose()?
        .unwrap_or(0.0);
    if !(-4096.0..=4096.0).contains(&offset_x_px) || !(-4096.0..=4096.0).contains(&offset_y_px) {
        return Err("drop-shadow offsets must be within -4096..=4096 px".to_owned());
    }
    if !(0.0..=64.0).contains(&sigma_px) {
        return Err("drop-shadow blur must be within 0..=64 px".to_owned());
    }
    if offset_x_px == 0.0 && offset_y_px == 0.0 && alpha == 0.85 && color == "FFFFFF" {
        return Ok(QiCutEffect::CssGlow { sigma_px });
    }
    Ok(QiCutEffect::CssDropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px: 0.0,
        inset: false,
        color,
        alpha,
    })
}

fn qicut_resolve_glow_variable(
    value: &str,
    declarations: &[(String, String)],
) -> Result<String, String> {
    let value = value.trim();
    let Some(inner) = value
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("var("))
        .and_then(|_| value.get(4..))
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return Ok(value.to_owned());
    };
    let mut parts = inner.splitn(2, ',').map(str::trim);
    if parts
        .next()
        .is_none_or(|name| !name.eq_ignore_ascii_case("--fx-glow"))
    {
        return Err("expected var(--fx-glow, …) or a literal pixel value".to_owned());
    }
    let resolved = declarations
        .iter()
        .rev()
        .find(|(name, _)| name == "--fx-glow")
        .map(|(_, declared)| declared.clone())
        .or_else(|| parts.next().map(str::to_owned));
    resolved.ok_or_else(|| {
        "var(--fx-glow) has no declaration or fallback value in this CSS context".to_owned()
    })
}

fn qicut_css_length(value: &str) -> Result<f64, String> {
    let raw = value.trim();
    if raw.ends_with('%') || raw.ends_with("vw") || raw.ends_with("vh") {
        return Err("relative CSS shadow lengths require a native layout conversion".to_owned());
    }
    let number = raw.strip_suffix("px").unwrap_or(raw).trim();
    let length = number
        .parse::<f64>()
        .map_err(|_| "expected a pixel value".to_owned())?;
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("length is outside the supported range".to_owned());
    }
    Ok(length)
}

pub(super) fn qicut_parse_css_shadow_color(value: &str) -> Option<(String, f64)> {
    let rgba = qicut_css_color_rgba(value)?;
    Some((
        format!("{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2]),
        f64::from(rgba[3]) / 255.0,
    ))
}

pub(super) fn qicut_css_function_color_to_hex(value: &str) -> Option<String> {
    let function = value.trim().split_once('(')?.0.trim();
    if ![
        "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color",
    ]
    .iter()
    .any(|supported| function.eq_ignore_ascii_case(supported))
    {
        return None;
    }
    qicut_css_color_to_hex(value)
}
fn qicut_css_whitespace_tokens(value: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = value.as_bytes();
    let mut start = None;
    let mut depth = 0_u32;
    for (index, byte) in bytes.iter().copied().enumerate() {
        match byte {
            b'(' => {
                depth = depth.saturating_add(1);
                start.get_or_insert(index);
            }
            b')' => depth = depth.saturating_sub(1),
            byte if byte.is_ascii_whitespace() && depth == 0 => {
                if let Some(token_start) = start.take() {
                    tokens.push(&value[token_start..index]);
                }
            }
            _ => {
                start.get_or_insert(index);
            }
        }
    }
    if let Some(token_start) = start {
        tokens.push(&value[token_start..]);
    }
    tokens
}

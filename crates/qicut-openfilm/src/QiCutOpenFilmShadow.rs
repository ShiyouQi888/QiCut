//! Bounded parser for interoperable CSS drop-shadow filter functions.

use qicut_project::{QiCutEffect, QiCutValue};

pub(super) fn qicut_parse_css_drop_shadow_value(
    arguments: &str,
    declarations: &[(String, String)],
) -> Result<QiCutValue, String> {
    let effect = qicut_parse_css_drop_shadow(arguments, declarations)?;
    let (offset_x_px, offset_y_px, sigma_px, color, alpha) = match effect {
        QiCutEffect::CssGlow { sigma_px } => (0.0, 0.0, sigma_px, "FFFFFF".to_owned(), 0.85),
        QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            color,
            alpha,
        } => (offset_x_px, offset_y_px, sigma_px, color, alpha),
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
        red,
        green,
        blue,
        alpha,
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
    let value = value.trim().to_ascii_lowercase();
    let named = match value.as_str() {
        "black" => Some(("000000".to_owned(), 1.0)),
        "white" => Some(("FFFFFF".to_owned(), 1.0)),
        "red" => Some(("FF0000".to_owned(), 1.0)),
        "green" => Some(("008000".to_owned(), 1.0)),
        "blue" => Some(("0000FF".to_owned(), 1.0)),
        "transparent" => Some(("000000".to_owned(), 0.0)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let expand_nibble =
            |character: u8| -> Option<u8> { Some((character as char).to_digit(16)? as u8 * 17) };
        let (rgb, alpha) = match hex.len() {
            3 => {
                let bytes = hex.as_bytes();
                let red = expand_nibble(*bytes.first()?)?;
                let green = expand_nibble(*bytes.get(1)?)?;
                let blue = expand_nibble(*bytes.get(2)?)?;
                (format!("{red:02X}{green:02X}{blue:02X}"), 1.0)
            }
            4 => {
                let bytes = hex.as_bytes();
                let red = expand_nibble(*bytes.first()?)?;
                let green = expand_nibble(*bytes.get(1)?)?;
                let blue = expand_nibble(*bytes.get(2)?)?;
                let alpha = f64::from(expand_nibble(*bytes.get(3)?)?) / 255.0;
                (format!("{red:02X}{green:02X}{blue:02X}"), alpha)
            }
            6 | 8 => {
                let alpha = if hex.len() == 8 {
                    f64::from(u8::from_str_radix(&hex[6..8], 16).ok()?) / 255.0
                } else {
                    1.0
                };
                (hex[..6].to_ascii_uppercase(), alpha)
            }
            _ => return None,
        };
        return Some((rgb, alpha));
    }
    let open = value.find('(')?;
    let name = &value[..open];
    if name == "hsl" || name == "hsla" {
        return qicut_parse_css_hsl_color(name, value.get(open + 1..)?.strip_suffix(')')?);
    }
    if name != "rgb" && name != "rgba" {
        return None;
    }
    let inside = value.get(open + 1..)?.strip_suffix(')')?;
    let normalized = inside.replace(',', " ").replace('/', " / ");
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();
    let slash = tokens.iter().position(|token| *token == "/");
    let (channels, alpha_token) = match slash {
        Some(index) if index == 3 && tokens.len() == 5 => (&tokens[..3], Some(tokens[4])),
        None if tokens.len() == 3 => (&tokens[..3], None),
        None if name == "rgba" && tokens.len() == 4 => (&tokens[..3], Some(tokens[3])),
        _ => return None,
    };
    let mut rgb = [0_u8; 3];
    for (index, channel) in channels.iter().enumerate() {
        let number = if let Some(percent) = channel.strip_suffix('%') {
            percent.parse::<f64>().ok()? * 2.55
        } else {
            channel.parse::<f64>().ok()?
        };
        if !number.is_finite() {
            return None;
        }
        rgb[index] = number.clamp(0.0, 255.0).round() as u8;
    }
    let alpha = alpha_token.map_or(Some(1.0), |token| {
        let amount = if let Some(percent) = token.strip_suffix('%') {
            percent.parse::<f64>().ok()? / 100.0
        } else {
            token.parse::<f64>().ok()?
        };
        amount.is_finite().then_some(amount.clamp(0.0, 1.0))
    })?;
    Some((format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]), alpha))
}

fn qicut_parse_css_hsl_color(name: &str, inside: &str) -> Option<(String, f64)> {
    let normalized = inside.replace(',', " ").replace('/', " / ");
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();
    let slash = tokens.iter().position(|token| *token == "/");
    let (channels, alpha_token) = match slash {
        Some(index) if index == 3 && tokens.len() == 5 => (&tokens[..3], Some(tokens[4])),
        None if tokens.len() == 3 => (&tokens[..3], None),
        None if name == "hsla" && tokens.len() == 4 => (&tokens[..3], Some(tokens[3])),
        _ => return None,
    };
    let hue_token = *channels.first()?;
    let hue = if let Some(value) = hue_token.strip_suffix("deg") {
        value.parse::<f64>().ok()?
    } else if let Some(value) = hue_token.strip_suffix("grad") {
        value.parse::<f64>().ok()? * 0.9
    } else if let Some(value) = hue_token.strip_suffix("rad") {
        value.parse::<f64>().ok()?.to_degrees()
    } else if let Some(value) = hue_token.strip_suffix("turn") {
        value.parse::<f64>().ok()? * 360.0
    } else {
        hue_token.parse::<f64>().ok()?
    };
    let parse_percent = |token: &str| {
        let percent = token.strip_suffix('%')?.parse::<f64>().ok()?;
        percent
            .is_finite()
            .then_some((percent / 100.0).clamp(0.0, 1.0))
    };
    if !hue.is_finite() {
        return None;
    }
    let saturation = parse_percent(channels.get(1)?)?;
    let lightness = parse_percent(channels.get(2)?)?;
    let alpha = alpha_token.map_or(Some(1.0), |token| {
        let amount = if let Some(percent) = token.strip_suffix('%') {
            percent.parse::<f64>().ok()? / 100.0
        } else {
            token.parse::<f64>().ok()?
        };
        amount.is_finite().then_some(amount.clamp(0.0, 1.0))
    })?;
    let hue = hue.rem_euclid(360.0) / 360.0;
    let channels = qicut_hsl_to_rgb(hue, saturation, lightness);
    Some((
        format!("{:02X}{:02X}{:02X}", channels[0], channels[1], channels[2]),
        alpha,
    ))
}

fn qicut_hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [u8; 3] {
    if saturation == 0.0 {
        let channel = (lightness * 255.0).round() as u8;
        return [channel; 3];
    }
    let upper = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let lower = 2.0 * lightness - upper;
    let channel = |offset: f64| {
        let position = (hue + offset).rem_euclid(1.0);
        let value = if position < 1.0 / 6.0 {
            lower + (upper - lower) * 6.0 * position
        } else if position < 0.5 {
            upper
        } else if position < 2.0 / 3.0 {
            lower + (upper - lower) * 6.0 * (2.0 / 3.0 - position)
        } else {
            lower
        };
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [channel(1.0 / 3.0), channel(0.0), channel(-1.0 / 3.0)]
}

pub(super) fn qicut_css_function_color_to_hex(value: &str) -> Option<String> {
    let function = value.trim().split_once('(')?.0.trim();
    if !["rgb", "rgba", "hsl", "hsla"]
        .iter()
        .any(|supported| function.eq_ignore_ascii_case(supported))
    {
        return None;
    }
    let (rgb, alpha) = qicut_parse_css_shadow_color(value)?;
    if alpha >= 1.0 {
        Some(format!("#{rgb}"))
    } else {
        Some(format!("#{rgb}{:02X}", (alpha * 255.0).round() as u8))
    }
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

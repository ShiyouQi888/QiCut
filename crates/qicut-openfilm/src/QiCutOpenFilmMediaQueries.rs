//! Resolve the bounded CSS media-query subset against QiCut's fixed render canvas.

use super::{QiCutDiagnostic, qicut_push_diagnostic};

const QICUT_OPENFILM_MAX_CSS_MEDIA_NESTING: usize = 8;
const QICUT_OPENFILM_MAX_CSS_MEDIA_QUERIES: usize = 32;
const QICUT_OPENFILM_MAX_CSS_MEDIA_FEATURES: usize = 16;
const QICUT_OPENFILM_MAX_CSS_MEDIA_QUERY_BYTES: usize = 512;
const QICUT_OPENFILM_MAX_CSS_MEDIA_RULES: usize = 1_024;
const QICUT_OPENFILM_MAX_CSS_MEDIA_LENGTH_PX: f64 = 1_000_000.0;

/// Flatten media groups that deterministically match the fixed QiCut render canvas.
///
/// `css` must have comments removed before calling this function. Unsupported media
/// conditions are omitted as a unit and reported, so nested rules cannot accidentally
/// leak into the screen render.
pub(super) fn qicut_expand_openfilm_media_queries(
    css: &str,
    viewport: (u32, u32),
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> String {
    qicut_expand_openfilm_media_queries_at_depth(css, viewport, 0, diagnostics)
}

fn qicut_expand_openfilm_media_queries_at_depth(
    css: &str,
    viewport: (u32, u32),
    depth: usize,
    diagnostics: &mut Vec<QiCutDiagnostic>,
) -> String {
    let mut output = String::with_capacity(css.len());
    for (header, body) in qicut_css_media_blocks(css) {
        let header = header.trim();
        let Some(media) = qicut_css_media_prelude(header) else {
            qicut_push_media_block(&mut output, header, body);
            continue;
        };

        match qicut_css_media_matches(media, viewport) {
            Some(true) if depth < QICUT_OPENFILM_MAX_CSS_MEDIA_NESTING => {
                output.push_str(&qicut_expand_openfilm_media_queries_at_depth(
                    body,
                    viewport,
                    depth + 1,
                    diagnostics,
                ));
            }
            Some(true) => qicut_push_diagnostic(
                diagnostics,
                "css_media_nesting_limit_reached",
                1,
                format!(
                    "CSS @media nesting exceeds the {}-level static import limit; this group was skipped.",
                    QICUT_OPENFILM_MAX_CSS_MEDIA_NESTING
                ),
            ),
            Some(false) => {}
            None => qicut_push_diagnostic(
                diagnostics,
                "css_media_condition_not_supported",
                1,
                format!(
                    "CSS @media query `{media}` uses a device or media feature outside the bounded native viewport subset; this group was skipped."
                ),
            ),
        }
    }
    output
}

fn qicut_push_media_block(output: &mut String, header: &str, body: &str) {
    output.push_str(header);
    output.push('{');
    output.push_str(body);
    output.push('}');
}

fn qicut_css_media_prelude(header: &str) -> Option<&str> {
    let prefix = header.get(..6)?;
    if !prefix.eq_ignore_ascii_case("@media")
        || !header
            .as_bytes()
            .get(6)
            .is_some_and(u8::is_ascii_whitespace)
    {
        return None;
    }
    header
        .get(6..)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn qicut_css_media_matches(media: &str, viewport: (u32, u32)) -> Option<bool> {
    if media.len() > QICUT_OPENFILM_MAX_CSS_MEDIA_QUERY_BYTES {
        return None;
    }
    let queries = qicut_css_split_top_level(media, b',')?;
    if queries.is_empty() || queries.len() > QICUT_OPENFILM_MAX_CSS_MEDIA_QUERIES {
        return None;
    }

    let mut has_unknown_query = false;
    for query in queries {
        match qicut_css_media_query_matches(query, viewport) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => has_unknown_query = true,
        }
    }
    if has_unknown_query { None } else { Some(false) }
}

pub(super) fn qicut_openfilm_css_media_matches(
    media: Option<&str>,
    viewport: (u32, u32),
) -> Option<bool> {
    match media.map(str::trim) {
        None | Some("") => Some(true),
        Some(media) => qicut_css_media_matches(media, viewport),
    }
}

fn qicut_css_media_query_matches(query: &str, viewport: (u32, u32)) -> Option<bool> {
    let conditions = qicut_css_split_media_conjunctions(query)?;
    if conditions.is_empty() || conditions.len() > QICUT_OPENFILM_MAX_CSS_MEDIA_FEATURES + 1 {
        return None;
    }
    let first = conditions[0].trim();
    let first_lower = first.to_ascii_lowercase();
    let (media_type_matches, first_feature) = if first.starts_with('(') {
        (Some(true), 0)
    } else {
        match first_lower.as_str() {
            "all" | "screen" | "only all" | "only screen" => (Some(true), 1),
            "print" | "only print" => (Some(false), 1),
            "not screen" | "not all" if conditions.len() == 1 => (Some(false), 1),
            "not print" if conditions.len() == 1 => (Some(true), 1),
            "not print" | "not screen" | "not all" => return None,
            _ => return None,
        }
    };
    let media_type_matches = media_type_matches?;
    if !media_type_matches {
        return Some(false);
    }
    if first_feature == conditions.len() {
        return Some(true);
    }

    for feature in &conditions[first_feature..] {
        if !qicut_css_media_feature_matches(feature, viewport)? {
            return Some(false);
        }
    }
    Some(true)
}

fn qicut_css_media_feature_matches(feature: &str, viewport: (u32, u32)) -> Option<bool> {
    let inner = feature.trim().strip_prefix('(')?.strip_suffix(')')?.trim();
    if inner.eq_ignore_ascii_case("color") {
        return Some(true);
    }
    let (name, value) = inner.split_once(':')?;
    let name = name.trim().to_ascii_lowercase();
    let value = value.trim();
    let width = f64::from(viewport.0);
    let height = f64::from(viewport.1);
    let ratio = width / height;
    match name.as_str() {
        "min-width" => Some(width >= qicut_css_media_px(value)?),
        "max-width" => Some(width <= qicut_css_media_px(value)?),
        "width" => Some((width - qicut_css_media_px(value)?).abs() <= f64::EPSILON),
        "min-height" => Some(height >= qicut_css_media_px(value)?),
        "max-height" => Some(height <= qicut_css_media_px(value)?),
        "height" => Some((height - qicut_css_media_px(value)?).abs() <= f64::EPSILON),
        "orientation" => match value.to_ascii_lowercase().as_str() {
            "landscape" => Some(width > height),
            "portrait" => Some(height >= width),
            _ => None,
        },
        "aspect-ratio" => Some((ratio - qicut_css_media_ratio(value)?).abs() <= f64::EPSILON),
        "min-aspect-ratio" => Some(ratio >= qicut_css_media_ratio(value)?),
        "max-aspect-ratio" => Some(ratio <= qicut_css_media_ratio(value)?),
        _ => None,
    }
}

fn qicut_css_media_px(value: &str) -> Option<f64> {
    let unit_start = value.len().checked_sub(2)?;
    if !value.get(unit_start..)?.eq_ignore_ascii_case("px") {
        return None;
    }
    let number = value.get(..unit_start)?;
    let value = number.trim().parse::<f64>().ok()?;
    (value.is_finite() && (0.0..=QICUT_OPENFILM_MAX_CSS_MEDIA_LENGTH_PX).contains(&value))
        .then_some(value)
}

fn qicut_css_media_ratio(value: &str) -> Option<f64> {
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.trim().parse::<f64>().ok()?;
    let denominator = denominator.trim().parse::<f64>().ok()?;
    let ratio = numerator / denominator;
    (numerator.is_finite()
        && denominator.is_finite()
        && numerator > 0.0
        && denominator > 0.0
        && ratio.is_finite()
        && ratio <= 1_000.0)
        .then_some(ratio)
}

fn qicut_css_split_media_conjunctions(input: &str) -> Option<Vec<&str>> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            index += 1;
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth = depth.checked_add(1)?,
            b')' => {
                depth = depth.checked_sub(1)?;
            }
            b'a' | b'A'
                if depth == 0
                    && index > start
                    && bytes[index - 1].is_ascii_whitespace()
                    && bytes
                        .get(index..index + 3)
                        .is_some_and(|token| token.eq_ignore_ascii_case(b"and"))
                    && bytes.get(index + 3).is_some_and(u8::is_ascii_whitespace) =>
            {
                parts.push(input[start..index].trim());
                index += 3;
                start = index;
            }
            _ => {}
        }
        index += 1;
    }
    if depth != 0 || quote.is_some() {
        return None;
    }
    parts.push(input[start..].trim());
    Some(parts)
}

fn qicut_css_split_top_level(input: &str, delimiter: u8) -> Option<Vec<&str>> {
    let bytes = input.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate() {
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
            b'(' => depth = depth.checked_add(1)?,
            b')' => depth = depth.checked_sub(1)?,
            _ if byte == delimiter && depth == 0 => {
                parts.push(input[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if depth != 0 || quote.is_some() {
        return None;
    }
    parts.push(input[start..].trim());
    Some(parts)
}

fn qicut_css_media_blocks(css: &str) -> Vec<(&str, &str)> {
    let mut blocks = Vec::new();
    let mut cursor = 0;
    while cursor < css.len() && blocks.len() <= QICUT_OPENFILM_MAX_CSS_MEDIA_RULES {
        let Some(relative_open) = css[cursor..].find('{') else {
            break;
        };
        let open = cursor + relative_open;
        let header = css[cursor..open].trim();
        let mut depth = 1_usize;
        let mut close = open + 1;
        let mut quote = None;
        let mut escaped = false;
        while close < css.len() && depth > 0 {
            let byte = css.as_bytes()[close];
            if let Some(quote_byte) = quote {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == quote_byte {
                    quote = None;
                }
            } else {
                match byte {
                    b'\'' | b'"' => quote = Some(byte),
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
            }
            close += 1;
        }
        if depth != 0 {
            break;
        }
        blocks.push((header, &css[open + 1..close - 1]));
        cursor = close;
    }
    blocks
}

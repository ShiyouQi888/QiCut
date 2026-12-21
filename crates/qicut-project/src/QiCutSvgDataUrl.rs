use base64::{Engine as _, engine::general_purpose::STANDARD};

const QICUT_SVG_DATA_URL_MAX_BYTES: usize = 1_048_576;
const QICUT_SVG_DATA_URL_MAX_URI_BYTES: usize = 8_192;

/// Decode and validate the self-contained SVG data URLs emitted by OpenFilm's native mask editor.
/// Non-data URLs return `Ok(None)` so callers can continue resolving them as project-local files.
pub fn qicut_decode_css_svg_data_url(source: &str) -> Result<Option<String>, String> {
    if !source
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        return Ok(None);
    }
    if source.len() > QICUT_SVG_DATA_URL_MAX_URI_BYTES {
        return Err(format!(
            "inline SVG data URLs are limited to {QICUT_SVG_DATA_URL_MAX_URI_BYTES} bytes"
        ));
    }

    let (metadata, payload) = source
        .get(5..)
        .and_then(|data| data.split_once(','))
        .ok_or_else(|| "inline SVG data URL is missing its comma separator".to_owned())?;
    let mut metadata_parts = metadata.split(';');
    let media_type = metadata_parts.next().unwrap_or_default();
    if !media_type.eq_ignore_ascii_case("image/svg+xml") {
        return Err("CSS mask data URLs must use image/svg+xml".to_owned());
    }

    let mut base64_encoded = false;
    for parameter in metadata_parts {
        if parameter.eq_ignore_ascii_case("base64") {
            if base64_encoded {
                return Err("inline SVG data URL repeats its base64 marker".to_owned());
            }
            base64_encoded = true;
        } else if !parameter.eq_ignore_ascii_case("utf8")
            && !parameter.eq_ignore_ascii_case("charset=utf-8")
            && !parameter.eq_ignore_ascii_case("charset=utf8")
        {
            return Err("inline SVG data URL has an unsupported media parameter".to_owned());
        }
    }
    if payload.contains('#') {
        return Err(
            "inline SVG data URL fragments are not supported; encode SVG # characters as %23"
                .to_owned(),
        );
    }

    let bytes = if base64_encoded {
        STANDARD
            .decode(payload)
            .map_err(|_| "inline SVG data URL contains invalid base64".to_owned())?
    } else {
        qicut_decode_svg_data_url_percent_bytes(payload)?
    };
    if bytes.is_empty() || bytes.len() > QICUT_SVG_DATA_URL_MAX_BYTES {
        return Err(format!(
            "inline SVG data must contain 1 to {QICUT_SVG_DATA_URL_MAX_BYTES} bytes"
        ));
    }
    let svg = String::from_utf8(bytes)
        .map_err(|_| "inline SVG data URL is not valid UTF-8".to_owned())?;
    super::qicut_validate_vector_svg(&svg).map_err(|error| {
        format!("inline SVG mask is not in QiCut's safe vector subset: {error}")
    })?;
    Ok(Some(svg))
}

fn qicut_decode_svg_data_url_percent_bytes(payload: &str) -> Result<Vec<u8>, String> {
    let bytes = payload.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'%' {
            decoded.push(bytes[cursor]);
            cursor += 1;
            continue;
        }
        if cursor + 2 >= bytes.len() {
            return Err("inline SVG data URL contains an incomplete percent escape".to_owned());
        }
        let high = qicut_svg_data_url_hex(bytes[cursor + 1])
            .ok_or_else(|| "inline SVG data URL contains an invalid percent escape".to_owned())?;
        let low = qicut_svg_data_url_hex(bytes[cursor + 2])
            .ok_or_else(|| "inline SVG data URL contains an invalid percent escape".to_owned())?;
        decoded.push(high * 16 + low);
        cursor += 3;
    }
    Ok(decoded)
}

fn qicut_svg_data_url_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

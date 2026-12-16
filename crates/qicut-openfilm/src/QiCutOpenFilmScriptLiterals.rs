//! Recover simple literal text assignments without executing page scripts.
use super::QiCutOpenFilmNode;
use qicut_project::{QiCutAnimatedProperty, QiCutAnimationTrack};

/// Convert recognized opacity and translation expressions inside frame(t).
/// Other JavaScript remains unexecuted and retains the import diagnostic.
pub(super) fn qicut_apply_frame_assignments(
    script: &str,
    nodes: &mut [QiCutOpenFilmNode],
    duration_us: u64,
) {
    let Some((_, film)) = script.split_once("window.film") else {
        return;
    };
    let Some((_, frame)) = film.split_once("frame(t)") else {
        return;
    };
    let Some(body) = frame.trim_start().strip_prefix('{') else {
        return;
    };
    let Some(body) = qicut_frame_body(body) else {
        return;
    };
    if body.contains("//") || body.contains("/*") || body.contains('\\') {
        return;
    }
    let mut assignments = Vec::new();
    for statement in qicut_top_level_statements(body)
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Some(rest) = statement.strip_prefix("document.getElementById(") else {
            return;
        };
        let Some((id, rest)) = qicut_string_literal(rest.trim_start()) else {
            return;
        };
        let Some(rest) = rest.trim_start().strip_prefix(')') else {
            return;
        };
        let Some(rest) = rest.trim_start().strip_prefix(".style.") else {
            return;
        };
        let Some((property, value)) = rest.trim_start().split_once('=') else {
            return;
        };
        let track = match property.trim() {
            "opacity" => {
                let Some(expression) = value
                    .trim()
                    .strip_prefix("String(")
                    .and_then(|s| s.strip_suffix(')'))
                else {
                    return;
                };
                let Some(envelope) =
                    super::qicut_openfilm_opacity::QiCutOpacityEnvelope::parse(expression)
                else {
                    return;
                };
                QiCutAnimationTrack {
                    property: QiCutAnimatedProperty::Opacity,
                    keyframes: envelope.keyframes(duration_us),
                }
            }
            "transform" => {
                let Some(track) =
                    super::qicut_openfilm_motion::qicut_translation(value, duration_us)
                else {
                    return;
                };
                track
            }
            _ => return,
        };
        if duration_us == 0
            || assignments
                .iter()
                .any(|(previous, existing): &(String, QiCutAnimationTrack)| {
                    previous == &id && existing.property == track.property
                })
        {
            return;
        }
        assignments.push((id, track));
    }
    if assignments.iter().any(|(id, track)| {
        let mut matching = nodes
            .iter()
            .filter(|node| node.element.attrs.get("id") == Some(id));
        matching.next().is_none_or(|node| {
            node.script_animations
                .iter()
                .any(|a| a.property == track.property)
        }) || matching.next().is_some()
    }) {
        return;
    }
    for (id, track) in assignments {
        let mut matching = nodes
            .iter_mut()
            .filter(|node| node.element.attrs.get("id") == Some(&id));
        let Some(node) = matching.next() else {
            return;
        };
        if matching.next().is_some()
            || node
                .script_animations
                .iter()
                .any(|a| a.property == track.property)
        {
            return;
        }

        node.script_animations.push(track);
    }
}

fn qicut_frame_body(input: &str) -> Option<&str> {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in input.char_indices() {
        if escaped {
            escaped = false;
        } else if quote.is_some() && ch == '\\' {
            escaped = true;
        } else if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            }
        } else if matches!(ch, '\'' | '"' | '`') {
            quote = Some(ch);
        } else if ch == '}' {
            return Some(&input[..index]);
        } else if ch == '{' {
            return None;
        }
    }
    None
}

fn qicut_string_literal(input: &str) -> Option<(String, &str)> {
    let quote = input.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let mut value = String::new();
    let mut escaped = false;
    for (offset, ch) in input[1..].char_indices() {
        if escaped {
            value.push(match ch {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '\\' => '\\',
                '\'' => '\'',
                '"' => '"',
                _ => return None,
            });
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Some((value, &input[1 + offset + ch.len_utf8()..]));
        } else if ch == '\n' || ch == '\r' || value.len() >= 16_384 {
            return None;
        } else {
            value.push(ch);
        }
    }
    None
}

pub(super) fn qicut_apply_literal_text(script: &str, nodes: &mut [QiCutOpenFilmNode]) {
    // Only standalone direct assignments are recognized. Expressions and calls
    // remain unconverted and the script diagnostic is retained.
    for statement in qicut_top_level_statements(script) {
        let Some(rest) = statement.trim().strip_prefix("document.getElementById(") else {
            continue;
        };
        let Some((id, rest)) = qicut_string_literal(rest.trim_start()) else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix(')') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix(".textContent") else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let Some((text, rest)) = qicut_string_literal(rest.trim_start()) else {
            continue;
        };
        if !rest.trim().is_empty() {
            continue;
        }
        let mut matching = nodes
            .iter_mut()
            .filter(|n| n.element.attrs.get("id") == Some(&id));
        if let Some(node) = matching.next()
            && matching.next().is_none()
        {
            node.replacement_text = Some(text);
        }
    }
}

fn qicut_top_level_statements(script: &str) -> Vec<&str> {
    let mut statements = Vec::new();
    let mut start = 0;
    let mut depth = 0_u32;
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    let mut block_comment = false;
    let bytes = script.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let next = bytes.get(i + 1).copied();
        if comment {
            if c == b'\n' {
                comment = false;
                start = i + 1;
            }
        } else if block_comment {
            if c == b'*' && next == Some(b'/') {
                block_comment = false;
                i += 1;
                start = i + 1;
            }
        } else if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
        } else if c == b'/' && next == Some(b'/') {
            comment = true;
            i += 1;
        } else if c == b'/' && next == Some(b'*') {
            block_comment = true;
            i += 1;
        } else if matches!(c, b'\'' | b'"' | b'`') {
            quote = Some(c);
        } else if matches!(c, b'{' | b'(' | b'[') {
            depth = depth.saturating_add(1);
        } else if matches!(c, b'}' | b')' | b']') {
            depth = depth.saturating_sub(1);
        } else if c == b';' && depth == 0 {
            statements.push(&script[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    if depth == 0 && quote.is_none() && !comment && !block_comment {
        statements.push(&script[start..]);
    }
    statements
}

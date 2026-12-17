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
    let mut declarations: Vec<(String, String)> = Vec::new();
    let mut points = std::collections::HashSet::new();
    let mut aliases: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut lengths = std::collections::HashMap::new();
    let prelude = script
        .split_once("window.film")
        .map_or("", |(before, _)| before);
    for (prefix, _) in prelude.match_indices("document.getElementById(") {
        let before = &prelude[..prefix];
        let Some((name, _)) = before
            .trim_end()
            .strip_suffix('=')
            .map(|s| (s.trim_end(), ()))
        else {
            continue;
        };
        let name = name
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        let Some((id, _)) =
            qicut_string_literal(prelude[prefix + "document.getElementById(".len()..].trim_start())
        else {
            continue;
        };
        if !name.is_empty() && aliases.len() < 32 {
            aliases.insert(name.to_owned(), id);
        }
    }
    for (offset, _) in prelude.match_indices(".getTotalLength()") {
        let before = &prelude[..offset];
        let Some((name, target)) = before.rsplit_once('=') else {
            continue;
        };
        let name = name
            .trim()
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        let target = target.trim();
        if let Some(id) = aliases.get(target)
            && let Some(length) = super::qicut_openfilm_svg_motion::qicut_path_length(nodes, id)
        {
            lengths.insert(name.to_owned(), (id.clone(), length));
        }
    }
    let compact_script: String = script.chars().filter(|c| !c.is_whitespace()).collect();
    for statement in qicut_top_level_statements(body)
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(declaration) = statement.strip_prefix("const ") {
            for entry in qicut_statements(declaration, b',') {
                let Some((name, expression)) = entry.split_once('=') else {
                    return;
                };
                let name = name.trim();
                let expression = expression.trim();
                if name.is_empty()
                    || name == "t"
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || declarations.iter().any(|(n, _)| n == name)
                    || aliases.contains_key(name)
                    || declarations.len() + aliases.len() >= 32
                {
                    return;
                }
                if let Some(argument) = expression
                    .strip_prefix("document.getElementById(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    let Some((id, rest)) = qicut_string_literal(argument.trim()) else {
                        return;
                    };
                    if !rest.trim().is_empty() {
                        return;
                    }
                    aliases.insert(name.to_owned(), id);
                } else if let Some((path, _)) = expression.split_once(".getPointAtLength(")
                    && aliases.contains_key(path.trim())
                    && expression.ends_with(')')
                {
                    // Point coordinates require separate SVG geometry animation.
                    points.insert(name.to_owned());
                } else {
                    declarations.push((name.to_owned(), expression.to_owned()));
                }
            }
            continue;
        }
        if let Some((target, args)) = statement.split_once(".setAttribute(")
            && aliases.contains_key(target.trim())
            && args.strip_suffix(')').is_some_and(|args| {
                let Some((attribute, value)) = args.split_once(',') else {
                    return false;
                };
                let Some((attribute, rest)) = qicut_string_literal(attribute.trim()) else {
                    return false;
                };
                rest.trim().is_empty()
                    && matches!(attribute.as_str(), "cx" | "cy")
                    && value.trim().rsplit_once('.').is_some_and(|(point, axis)| {
                        points.contains(point) && matches!(axis, "x" | "y")
                    })
            })
        {
            continue;
        }
        let (id, rest) = if let Some(rest) = statement.strip_prefix("document.getElementById(") {
            let Some((id, rest)) = qicut_string_literal(rest.trim_start()) else {
                return;
            };
            let Some(rest) = rest.trim_start().strip_prefix(')') else {
                return;
            };
            (id, rest)
        } else if let Some((alias, rest)) = statement.split_once(".textContent") {
            let Some(id) = aliases.get(alias.trim()) else {
                return;
            };
            (id.clone(), rest)
        } else {
            let Some((alias, rest)) = statement.split_once(".style.") else {
                return;
            };
            let Some(id) = aliases.get(alias.trim()) else {
                return;
            };
            (id.clone(), rest)
        };
        let rest = if statement.starts_with("document.getElementById(") {
            rest.trim_start().strip_prefix(".style.").or_else(|| {
                rest.trim_start().strip_prefix(".textContent").map(|r| {
                    if r.trim_start().starts_with('=') {
                        r
                    } else {
                        "invalid"
                    }
                })
            })
        } else {
            Some(rest)
        };
        let Some(rest) = rest else {
            return;
        };
        let text_value = rest.trim_start().strip_prefix('=').map(str::trim);
        let (property, value) = if let Some(value) = text_value {
            ("textContent", value)
        } else if let Some(parts) = rest.trim_start().split_once('=') {
            parts
        } else {
            return;
        };
        let track = match property.trim() {
            "textContent" => {
                if !qicut_helpers_supported(value, &declarations, &compact_script) {
                    return;
                }
                let Some(track) = super::qicut_openfilm_frame_expression::qicut_text_counter(
                    value,
                    &declarations,
                    duration_us,
                ) else {
                    return;
                };
                track
            }
            "strokeDashoffset" => {
                let Some(expression) = value
                    .trim()
                    .strip_prefix("String(")
                    .and_then(|s| s.strip_suffix(')'))
                else {
                    return;
                };
                let Some((length_name, _)) = expression.split_once(" * ") else {
                    return;
                };
                let Some((target, _)) = lengths.get(length_name.trim()) else {
                    return;
                };
                if target != &id
                    || !qicut_helpers_supported(expression, &declarations, &compact_script)
                {
                    return;
                }
                let Some(track) = super::qicut_openfilm_frame_expression::qicut_stroke_trim(
                    value,
                    &declarations,
                    duration_us,
                ) else {
                    return;
                };
                track
            }
            "opacity" => {
                let Some(expression) = value
                    .trim()
                    .strip_prefix("String(")
                    .and_then(|s| s.strip_suffix(')'))
                else {
                    return;
                };
                if let Some(envelope) =
                    super::qicut_openfilm_opacity::QiCutOpacityEnvelope::parse(expression)
                {
                    QiCutAnimationTrack {
                        property: QiCutAnimatedProperty::Opacity,
                        keyframes: envelope.keyframes(duration_us),
                    }
                } else {
                    if !qicut_helpers_supported(expression, &declarations, &compact_script) {
                        return;
                    }
                    let Some(track) = super::qicut_openfilm_frame_expression::qicut_sample(
                        value,
                        &declarations,
                        QiCutAnimatedProperty::Opacity,
                        duration_us,
                    ) else {
                        return;
                    };
                    track
                }
            }
            "transform" => {
                if let Some(track) =
                    super::qicut_openfilm_motion::qicut_translation(value, duration_us)
                {
                    track
                } else {
                    if !qicut_helpers_supported(value, &declarations, &compact_script) {
                        return;
                    }
                    let Some(track) = super::qicut_openfilm_frame_expression::qicut_sample(
                        value,
                        &declarations,
                        QiCutAnimatedProperty::Position,
                        duration_us,
                    ) else {
                        return;
                    };
                    track
                }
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

        if track.property == QiCutAnimatedProperty::StrokeTrimPercent
            && let Some((_, length)) = lengths.values().find(|(target, _)| target == &id)
        {
            node.element.attrs.insert(
                "stroke-dasharray".to_owned(),
                format!("{length:.6} {length:.6}"),
            );
            node.element
                .attrs
                .insert("stroke-dashoffset".to_owned(), format!("{length:.6}"));
        }
        node.script_animations.push(track);
    }
}

fn qicut_helpers_supported(
    expression: &str,
    declarations: &[(String, String)],
    script: &str,
) -> bool {
    let expressions = std::iter::once(expression)
        .chain(declarations.iter().map(|(_, value)| value.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    (!expressions.contains("clamp(")
        || script.contains("constclamp=(x)=>Math.max(0,Math.min(1,x))"))
        && (!expressions.contains("out3(")
            || script.contains("constout3=(x)=>1-Math.pow(1-clamp(x),3)"))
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
    qicut_statements(script, b';')
}

fn qicut_statements(script: &str, delimiter: u8) -> Vec<&str> {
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
        } else if c == delimiter && depth == 0 {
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

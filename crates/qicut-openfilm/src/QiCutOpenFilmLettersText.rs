//! Import a bounded subset of OpenFilm per-character DOM animation helpers.

use super::{
    QiCutOpenFilmNode,
    qicut_openfilm_frame_expression::qicut_evaluate,
    qicut_openfilm_script_literals::{
        qicut_helpers_supported, qicut_statements, qicut_string_literal,
    },
    qicut_openfilm_staggered_text::qicut_advances,
    qicut_unique_id,
};
use qicut_project::{
    QiCutAnimatedProperty as Property, QiCutAnimationTrack, QiCutEasing, QiCutEffect,
    QiCutKeyframe, QiCutLayer, QiCutLayerContent, QiCutTextAlign, QiCutValue,
};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy)]
enum QiCutLettersUnit {
    Pixels,
    ViewportHeight,
}

#[derive(Default)]
struct QiCutLettersTransform {
    x: Option<(String, QiCutLettersUnit)>,
    y: Option<(String, QiCutLettersUnit)>,
    rotation: Option<String>,
    scale: Option<String>,
}

pub(super) struct QiCutLettersText {
    target_name: String,
    target_text: String,
    declarations: Vec<(String, String)>,
    has_count_parameter: bool,
    transform: QiCutLettersTransform,
    opacity: Option<String>,
    blur: Option<(String, QiCutLettersUnit)>,
}

/// Recognize complete, statically evaluable letters(selector, callback) calls.
///
/// Calls using conditional expressions, unsupported CSS properties, multiline
/// text, or ambiguous selectors remain under the static-import diagnostic.
pub(super) fn qicut_parse_letters_text(
    script: &str,
    nodes: &[QiCutOpenFilmNode],
    duration: u64,
) -> Vec<QiCutLettersText> {
    if duration == 0 || duration > 60_000_000 || script.len() > 4_000_000 {
        return Vec::new();
    }

    let compact_script: String = script
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let mut plans = Vec::new();
    for (offset, _) in script.match_indices("letters(") {
        let Some(plan) =
            qicut_parse_letters_call(&script[offset + "letters(".len()..], nodes, &compact_script)
        else {
            continue;
        };
        if plans
            .iter()
            .any(|existing: &QiCutLettersText| existing.target_name == plan.target_name)
        {
            continue;
        }
        plans.push(plan);
        if plans.len() >= 32 {
            break;
        }
    }
    plans
}

fn qicut_parse_letters_call(
    call: &str,
    nodes: &[QiCutOpenFilmNode],
    compact_script: &str,
) -> Option<QiCutLettersText> {
    let (selector, rest) = qicut_string_literal(call.trim_start())?;
    if selector.len() > 256 || !(selector.starts_with('.') || selector.starts_with('#')) {
        return None;
    }
    let rest = rest.trim_start().strip_prefix(',')?.trim_start();
    let arrow_at = rest.find("=>")?;
    let parameters = rest[..arrow_at]
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>();
    if parameters.len() < 3
        || parameters.len() > 4
        || parameters[0] != "c"
        || parameters[1] != "t"
        || parameters[2] != "i"
        || parameters.get(3).is_some_and(|parameter| *parameter != "n")
    {
        return None;
    }

    let callback = rest[arrow_at + 2..].trim_start().strip_prefix('{')?;
    let (body, _) = callback.split_once("});")?;
    if body.len() > 16_384 {
        return None;
    }
    let node = qicut_letters_target_node(&selector, nodes)?;
    let text = node
        .replacement_text
        .as_deref()
        .unwrap_or(&node.text)
        .to_owned();
    if text.is_empty() || text.chars().count() > 128 || text.contains('\n') {
        return None;
    }

    let mut declarations = Vec::new();
    let mut transform = None;
    let mut opacity = None;
    let mut blur = None;
    for statement in qicut_statements(body, b';')
        .into_iter()
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
    {
        if let Some(declaration) = statement.strip_prefix("const ") {
            for entry in qicut_statements(declaration, b',') {
                let (name, expression) = entry.split_once('=')?;
                let name = name.trim();
                if name.is_empty()
                    || !name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    || matches!(name, "c" | "t" | "i" | "n")
                    || declarations.iter().any(|(known, _)| known == name)
                    || declarations.len() >= 12
                {
                    return None;
                }
                declarations.push((name.to_owned(), expression.trim().to_owned()));
            }
        } else if let Some(value) = statement.strip_prefix("c.style.transform") {
            if transform.is_some() {
                return None;
            }
            transform = Some(qicut_letters_parse_transform(
                value.trim_start().strip_prefix('=')?.trim(),
            )?);
        } else if let Some(value) = statement.strip_prefix("c.style.opacity") {
            if opacity.is_some() {
                return None;
            }
            opacity = Some(value.trim_start().strip_prefix('=')?.trim().to_owned());
        } else {
            let value = statement.strip_prefix("c.style.filter")?;
            if blur.is_some() {
                return None;
            }
            blur = Some(qicut_letters_parse_blur(
                value.trim_start().strip_prefix('=')?.trim(),
            )?);
        }
    }

    let transform = transform.unwrap_or_default();
    if !qicut_helpers_supported("", &declarations, compact_script) {
        return None;
    }
    let text_len = text.chars().count();
    let variables =
        qicut_letters_variables(&declarations, 0.5, 0, text_len, parameters.len() == 4)?;
    for expression in [
        transform.x.as_ref().map(|(value, _)| value),
        transform.y.as_ref().map(|(value, _)| value),
        transform.rotation.as_ref(),
        transform.scale.as_ref(),
        opacity.as_ref(),
        blur.as_ref().map(|(value, _)| value),
    ]
    .into_iter()
    .flatten()
    {
        if !qicut_helpers_supported(expression, &declarations, compact_script) {
            return None;
        }
        qicut_evaluate(expression, &variables)?;
    }

    Some(QiCutLettersText {
        target_name: node
            .element
            .attrs
            .get("id")
            .cloned()
            .unwrap_or_else(|| format!("{} text", node.element.tag)),
        target_text: text,
        declarations,
        has_count_parameter: parameters.len() == 4,
        transform,
        opacity,
        blur,
    })
}

fn qicut_letters_target_node<'a>(
    selector: &str,
    nodes: &'a [QiCutOpenFilmNode],
) -> Option<&'a QiCutOpenFilmNode> {
    let mut matches = nodes.iter().filter(|node| {
        if let Some(id) = selector.strip_prefix('#') {
            return node
                .element
                .attrs
                .get("id")
                .is_some_and(|value| value == id);
        }
        let Some(class) = selector.strip_prefix('.') else {
            return false;
        };
        !class.is_empty()
            && !class.bytes().any(|byte| {
                byte.is_ascii_whitespace() || matches!(byte, b'.' | b'#' | b':' | b'[' | b']')
            })
            && node.element.attrs.get("class").is_some_and(|classes| {
                classes
                    .split_ascii_whitespace()
                    .any(|candidate| candidate == class)
            })
    });
    let node = matches.next()?;
    matches.next().is_none().then_some(node)
}

fn qicut_letters_parse_transform(template: &str) -> Option<QiCutLettersTransform> {
    let template = template.strip_prefix('\x60')?.strip_suffix('\x60')?;
    let mut transform = QiCutLettersTransform::default();
    let mut rest = template.trim();
    while !rest.is_empty() {
        if let Some(value) = rest.strip_prefix("translateX(") {
            let (expression, unit, remaining) = qicut_letters_template_value(value, true)?;
            if transform.x.replace((expression, unit)).is_some() {
                return None;
            }
            rest = remaining;
        } else if let Some(value) = rest.strip_prefix("translateY(") {
            let (expression, unit, remaining) = qicut_letters_template_value(value, true)?;
            if transform.y.replace((expression, unit)).is_some() {
                return None;
            }
            rest = remaining;
        } else if let Some(value) = rest.strip_prefix("rotate(") {
            let (expression, unit, remaining) = qicut_letters_template_value(value, false)?;
            if !matches!(unit, QiCutLettersUnit::Pixels)
                || transform.rotation.replace(expression).is_some()
            {
                return None;
            }
            rest = remaining;
        } else {
            let value = rest.strip_prefix("scale(")?;
            let (expression, unit, remaining) = qicut_letters_template_value(value, false)?;
            if !matches!(unit, QiCutLettersUnit::Pixels)
                || transform.scale.replace(expression).is_some()
            {
                return None;
            }
            rest = remaining;
        }
        rest = rest.trim_start();
    }
    Some(transform)
}

fn qicut_letters_template_value(
    value: &str,
    has_length_unit: bool,
) -> Option<(String, QiCutLettersUnit, &str)> {
    let expression = value.strip_prefix('$')?.strip_prefix('{')?;
    let (expression, rest) = expression.split_once('}')?;
    let rest = rest.trim_start();
    if has_length_unit {
        let (unit, remaining) = if let Some(remaining) = rest.strip_prefix("vh)") {
            (QiCutLettersUnit::ViewportHeight, remaining)
        } else {
            (QiCutLettersUnit::Pixels, rest.strip_prefix("px)")?)
        };
        Some((expression.trim().to_owned(), unit, remaining))
    } else if let Some(remaining) = rest.strip_prefix("deg)") {
        Some((
            expression.trim().to_owned(),
            QiCutLettersUnit::Pixels,
            remaining,
        ))
    } else if let Some(remaining) = rest.strip_prefix(')') {
        Some((
            expression.trim().to_owned(),
            QiCutLettersUnit::Pixels,
            remaining,
        ))
    } else {
        None
    }
}

fn qicut_letters_parse_blur(template: &str) -> Option<(String, QiCutLettersUnit)> {
    let template = template.strip_prefix('\x60')?.strip_suffix('\x60')?;
    let expression = template.strip_prefix("blur(")?;
    let (expression, rest) = expression
        .strip_prefix('$')?
        .strip_prefix('{')?
        .split_once('}')?;
    if !rest.trim_start().strip_prefix("vh)")?.trim().is_empty() {
        return None;
    }
    Some((
        expression.trim().to_owned(),
        QiCutLettersUnit::ViewportHeight,
    ))
}

fn qicut_letters_variables(
    declarations: &[(String, String)],
    time: f64,
    index: usize,
    count: usize,
    has_count_parameter: bool,
) -> Option<HashMap<String, f64>> {
    let mut variables = HashMap::from([("t".to_owned(), time), ("i".to_owned(), index as f64)]);
    if has_count_parameter {
        variables.insert("n".to_owned(), count as f64);
    }
    for (name, expression) in declarations {
        variables.insert(name.clone(), qicut_evaluate(expression, &variables)?);
    }
    Some(variables)
}

/// Replace supported letter callbacks with independently editable animated layers.
pub(super) fn qicut_expand_letters_text(
    mut layers: Vec<QiCutLayer>,
    plans: &[QiCutLettersText],
    duration: u64,
    page_height: u32,
    used_ids: &mut BTreeSet<String>,
) -> Vec<QiCutLayer> {
    for plan in plans {
        let named = layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.name == plan.target_name)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let matching_text = named
            .iter()
            .copied()
            .filter(|index| {
                matches!(
                    &layers[*index].content,
                    QiCutLayerContent::Text { text, .. } if text == &plan.target_text
                )
            })
            .collect::<Vec<_>>();
        let unique_text_match = layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| {
                matches!(
                    &layer.content,
                    QiCutLayerContent::Text { text, .. } if text == &plan.target_text
                )
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let index = if matching_text.len() == 1 {
            matching_text[0]
        } else if named.len() == 1 {
            named[0]
        } else if unique_text_match.len() == 1 {
            unique_text_match[0]
        } else {
            continue;
        };
        let Some(expanded) =
            qicut_letters_expand_layer(&layers[index], plan, duration, page_height, used_ids)
        else {
            continue;
        };
        let _ = layers.splice(index..=index, expanded);
    }
    layers
}

fn qicut_letters_expand_layer(
    layer: &QiCutLayer,
    plan: &QiCutLettersText,
    duration: u64,
    page_height: u32,
    used_ids: &mut BTreeSet<String>,
) -> Option<Vec<QiCutLayer>> {
    let QiCutLayerContent::Text {
        text,
        font_family,
        font_size_px,
        font_weight,
        letter_spacing_px,
        text_align,
        ..
    } = &layer.content
    else {
        return None;
    };
    if text.is_empty()
        || text.chars().count() > 128
        || text.contains('\n')
        || page_height == 0
        || duration == 0
        || !layer.animations.is_empty()
        || layer.text_animation.is_some()
        || (plan.blur.is_some()
            && layer
                .visual
                .effects
                .iter()
                .any(|effect| matches!(effect, QiCutEffect::GaussianBlur { .. })))
    {
        return None;
    }

    let advances = qicut_advances(text, font_family, *font_weight, *font_size_px);
    let spacing = letter_spacing_px.unwrap_or(0.0);
    let full_width =
        advances.iter().sum::<f64>() + advances.len().saturating_sub(1) as f64 * spacing;
    let box_width = f64::from(layer.visual.width_px?);
    let horizontal_offset = match text_align {
        QiCutTextAlign::Left => 0.0,
        QiCutTextAlign::Center => (box_width - full_width) / 2.0,
        QiCutTextAlign::Right => box_width - full_width,
    };
    let glyph_count = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .count();
    if glyph_count == 0 {
        return None;
    }
    let track_count = if plan.blur.is_some() { 5 } else { 4 };
    let keyframe_budget_steps =
        (262_144 / glyph_count.saturating_mul(track_count)).saturating_sub(1);
    let max_steps = keyframe_budget_steps.clamp(1, 4096) as u64;
    let steps = duration
        .saturating_mul(60)
        .div_ceil(1_000_000)
        .clamp(1, max_steps);
    let mut result = Vec::with_capacity(glyph_count);
    let mut base_x = layer.visual.x_px + horizontal_offset;
    let count = text.chars().count();

    for (index, (character, advance)) in text.chars().zip(advances).enumerate() {
        let glyph_x = base_x;
        base_x += advance + spacing;
        if character.is_whitespace() {
            continue;
        }

        let mut glyph = layer.clone();
        glyph.id = qicut_unique_id("layer", &format!("{}_letter_{index}", layer.id), used_ids);
        glyph.name = format!("{} · {}", layer.name, index + 1);
        glyph.visual.x_px = glyph_x;
        glyph.visual.width_px = Some(advance.ceil().clamp(1.0, 16_384.0) as u32);
        if let QiCutLayerContent::Text {
            text,
            text_fill_color,
            text_gradient_fill,
            text_align,
            letter_spacing_px,
            ..
        } = &mut glyph.content
        {
            *text = character.to_string();
            // OpenFilm keeps the source text transparent and draws a visible animated copy.
            // The native per-glyph layers are that copy, so use the source's regular text color.
            if text_gradient_fill.is_none()
                && text_fill_color
                    .as_deref()
                    .is_some_and(super::qicut_page_color_is_transparent)
            {
                *text_fill_color = None;
            }
            *text_align = QiCutTextAlign::Left;
            *letter_spacing_px = None;
        }
        let mut tracks = [
            Property::Position,
            Property::RotationDeg,
            Property::Scale,
            Property::Opacity,
        ]
        .map(|property| QiCutAnimationTrack {
            property,
            keyframes: Vec::with_capacity(steps as usize + 1),
        })
        .into_iter()
        .collect::<Vec<_>>();
        let mut blur_track = plan.blur.as_ref().map(|_| QiCutAnimationTrack {
            property: Property::FilterBlurPx,
            keyframes: Vec::with_capacity(steps as usize + 1),
        });
        for step in 0..=steps {
            let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
            let variables = qicut_letters_variables(
                &plan.declarations,
                at_us as f64 / 1_000_000.0,
                index,
                count,
                plan.has_count_parameter,
            )?;
            let x =
                qicut_letters_eval_length(plan.transform.x.as_ref(), &variables, page_height, 0.0)?;
            let y =
                qicut_letters_eval_length(plan.transform.y.as_ref(), &variables, page_height, 0.0)?;
            let rotation = qicut_letters_eval(plan.transform.rotation.as_ref(), &variables, 0.0)?;
            let scale = qicut_letters_eval(plan.transform.scale.as_ref(), &variables, 1.0)?;
            let opacity = qicut_letters_eval(plan.opacity.as_ref(), &variables, 1.0)?;
            if x.abs() > 65_536.0
                || y.abs() > 65_536.0
                || rotation.abs() > 36_000.0
                || !((0.01..=32.0).contains(&scale) || scale == 0.0)
            {
                return None;
            }
            let values = [
                QiCutValue::Vector2 {
                    x: glyph_x + x,
                    y: layer.visual.y_px + y,
                },
                QiCutValue::Scalar {
                    value: layer.visual.rotation_deg + rotation,
                },
                QiCutValue::Vector2 { x: scale, y: scale },
                QiCutValue::Scalar {
                    value: (layer.visual.opacity * opacity).clamp(0.0, 1.0),
                },
            ];
            for (track, value) in tracks.iter_mut().zip(values) {
                track.keyframes.push(QiCutKeyframe {
                    at_us,
                    value,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                });
            }
            if let (Some((expression, unit)), Some(track)) = (&plan.blur, &mut blur_track) {
                let blur = qicut_letters_length_to_px(
                    qicut_evaluate(expression, &variables)?,
                    *unit,
                    page_height,
                );
                if !(0.0..=64.0).contains(&blur) {
                    return None;
                }
                track.keyframes.push(QiCutKeyframe {
                    at_us,
                    value: QiCutValue::Scalar { value: blur },
                    easing: QiCutEasing::Linear,
                    bezier: None,
                });
            }
        }
        if let Some(track) = blur_track {
            let sigma_px = track
                .keyframes
                .first()
                .and_then(|keyframe| match &keyframe.value {
                    QiCutValue::Scalar { value } => Some(*value),
                    _ => None,
                })
                .unwrap_or(0.0);
            glyph
                .visual
                .effects
                .push(QiCutEffect::GaussianBlur { sigma_px });
            tracks.push(track);
        }
        glyph.animations = tracks;
        result.push(glyph);
    }
    Some(result)
}

fn qicut_letters_eval(
    expression: Option<&String>,
    variables: &HashMap<String, f64>,
    default: f64,
) -> Option<f64> {
    expression.map_or(Some(default), |expression| {
        qicut_evaluate(expression, variables)
    })
}

fn qicut_letters_eval_length(
    value: Option<&(String, QiCutLettersUnit)>,
    variables: &HashMap<String, f64>,
    page_height: u32,
    default: f64,
) -> Option<f64> {
    let Some((expression, unit)) = value else {
        return Some(default);
    };
    Some(qicut_letters_length_to_px(
        qicut_evaluate(expression, variables)?,
        *unit,
        page_height,
    ))
}

fn qicut_letters_length_to_px(value: f64, unit: QiCutLettersUnit, page_height: u32) -> f64 {
    match unit {
        QiCutLettersUnit::Pixels => value,
        QiCutLettersUnit::ViewportHeight => value * f64::from(page_height) / 100.0,
    }
}

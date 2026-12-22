//! Convert a recognized, bounded DOM character animation into editable text layers.

use super::{
    QiCutOpenFilmNode,
    qicut_openfilm_frame_expression::qicut_evaluate,
    qicut_openfilm_script_literals::{qicut_statements, qicut_string_literal},
    qicut_unique_id,
};
use qicut_project::{
    QiCutAnimatedProperty as Property, QiCutAnimationTrack, QiCutEasing, QiCutKeyframe, QiCutLayer,
    QiCutLayerContent, QiCutTextAlign, QiCutValue,
};
use read_fonts::{FontRef, TableProvider};
use std::collections::{BTreeSet, HashMap};

pub(super) struct QiCutStaggeredText {
    target: String,
    declarations: Vec<(String, String)>,
    y: String,
    rotation: String,
    scale: String,
    opacity: String,
}

pub(super) struct QiCutSpacedText {
    target: String,
    spacing_em: String,
    opacity: Option<String>,
}

/// Recognize an independent text element's animated CSS letter-spacing.
pub(super) fn qicut_parse_spaced_text(script: &str, duration: u64) -> Option<QiCutSpacedText> {
    if duration == 0 || duration > 60_000_000 {
        return None;
    }
    let compact: String = script.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact.contains("constclamp=(x)=>Math.max(0,Math.min(1,x))")
        || !compact.contains("constout3=(x)=>1-Math.pow(1-clamp(x),3)")
    {
        return None;
    }
    let prefix = script.split_once(".style.letterSpacing")?.0;
    let name = prefix.rsplit_once(';')?.1.trim();
    let declaration = format!("const {name} = document.getElementById(");
    let target = if let Some((_, rest)) = script.split_once(&declaration) {
        qicut_string_literal(rest.trim_start())?.0
    } else {
        let compact_declaration = format!("const{name}=document.getElementById(");
        let rest = compact.split_once(&compact_declaration)?.1;
        qicut_string_literal(rest)?.0
    };
    let value = script
        .split_once(".style.letterSpacing")?
        .1
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let template = value.strip_prefix('`')?.split_once('`')?.0;
    let spacing_em = template
        .strip_prefix("${")?
        .strip_suffix("}em")?
        .trim()
        .to_owned();
    for t in [0.0, 1.0] {
        qicut_evaluate(&spacing_em, &HashMap::from([("t".to_owned(), t)]))?;
    }
    let opacity = prefix
        .rsplit_once(".style.opacity")
        .and_then(|(before, after)| {
            if before.rsplit_once(';').map_or(before, |(_, s)| s).trim() != name {
                return None;
            }
            let raw = after
                .trim_start()
                .strip_prefix('=')?
                .trim_start()
                .strip_prefix("String(")?;
            let (raw, following) = raw.rsplit_once(';')?;
            if following.trim() != name {
                return None;
            }
            raw.trim_end().strip_suffix(')').map(str::to_owned)
        });
    Some(QiCutSpacedText {
        target,
        spacing_em,
        opacity,
    })
}

/// Recognize literal character creation and a single forEach animation. Unknown
/// statements are left unconverted and retain the normal script diagnostic.
pub(super) fn qicut_parse_staggered_text(
    script: &str,
    nodes: &mut [QiCutOpenFilmNode],
    duration: u64,
) -> Option<QiCutStaggeredText> {
    if duration == 0 || duration > 60_000_000 {
        return None;
    }
    let compact: String = script.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact.contains("constclamp=(x)=>Math.max(0,Math.min(1,x))")
        || !compact.contains("constout3=(x)=>1-Math.pow(1-clamp(x),3)")
        || !compact.contains(".map((c)=>`<span>${c===''?'&nbsp;':c}</span>`).join('')")
    {
        return None;
    }
    let before = script.split_once("window.film")?.0;
    let literal = before
        .split_once("const TEXT")?
        .1
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let (text, _) = qicut_string_literal(literal)?;
    if text.is_empty() || text.chars().count() > 128 || !text.is_ascii() {
        return None;
    }
    let target = before
        .split_once("line.innerHTML")?
        .0
        .rsplit_once("const line")?
        .1
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .strip_prefix("document.getElementById(")?;
    let (target, rest) = qicut_string_literal(target.trim_start())?;
    if !rest.trim_start().starts_with(')') {
        return None;
    }
    if !compact.contains("constletters=[...line.children]") {
        return None;
    }
    let body = script.split_once("letters.forEach(")?.1;
    let (args, body) = body.split_once("=>")?;
    let args = args.trim().strip_prefix('(')?.strip_suffix(')')?;
    if args.split(',').map(str::trim).collect::<Vec<_>>() != ["s", "i"] {
        return None;
    }
    let body = body.trim_start().strip_prefix('{')?.split_once("});")?.0;
    let statements = qicut_statements(body, b';');
    let mut declarations = Vec::new();
    let mut transform = None;
    let mut opacity = None;
    for statement in statements
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(declaration) = statement.strip_prefix("const ") {
            for entry in qicut_statements(declaration, b',') {
                let (name, expr) = entry.split_once('=')?;
                let name = name.trim();
                if name.is_empty()
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || matches!(name, "t" | "i")
                    || declarations.len() >= 8
                {
                    return None;
                }
                declarations.push((name.to_owned(), expr.trim().to_owned()));
            }
        } else if let Some(value) = statement.strip_prefix("s.style.transform") {
            if transform.is_some() {
                return None;
            }
            let template = value
                .trim_start()
                .strip_prefix('=')?
                .trim()
                .strip_prefix('`')?
                .strip_suffix('`')?;
            let (y, rest) = template.strip_prefix("translateY(${")?.split_once("}px)")?;
            let (rotation, rest) = rest.trim().strip_prefix("rotate(${")?.split_once("}deg)")?;
            let scale = rest.trim().strip_prefix("scale(${")?.strip_suffix("})")?;
            transform = Some((
                y.trim().to_owned(),
                rotation.trim().to_owned(),
                scale.trim().to_owned(),
            ));
        } else {
            let value = statement.strip_prefix("s.style.opacity")?;
            if opacity.is_some() {
                return None;
            }
            opacity = Some(
                value
                    .trim_start()
                    .strip_prefix('=')?
                    .trim()
                    .strip_prefix("String(")?
                    .strip_suffix(')')?
                    .to_owned(),
            );
        }
    }
    let (y, rotation, scale) = transform?;
    let opacity = opacity?;
    let mut found = nodes
        .iter_mut()
        .filter(|n| n.element.attrs.get("id") == Some(&target));
    let node = found.next()?;
    if found.next().is_some() || !node.text.trim().is_empty() {
        return None;
    }
    // Validate every expression before altering the parsed page.
    let variables = qicut_variables(&declarations, 0.5, 0)?;
    for expr in [&y, &rotation, &scale, &opacity] {
        qicut_evaluate(expr, &variables)?;
    }
    node.replacement_text = Some(text);
    Some(QiCutStaggeredText {
        target,
        declarations,
        y,
        rotation,
        scale,
        opacity,
    })
}

fn qicut_variables(
    declarations: &[(String, String)],
    time: f64,
    index: usize,
) -> Option<HashMap<String, f64>> {
    let mut vars = HashMap::from([("t".to_owned(), time), ("i".to_owned(), index as f64)]);
    for (name, expr) in declarations {
        vars.insert(name.clone(), qicut_evaluate(expr, &vars)?);
    }
    Some(vars)
}

pub(super) fn qicut_advances(text: &str, family: &str, weight: f64, size: f64) -> Vec<f64> {
    use fontdb::{Family, Query, Weight};
    static FONTS: std::sync::OnceLock<fontdb::Database> = std::sync::OnceLock::new();
    let db = FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    });
    let names = family
        .split(',')
        .map(|s| s.trim().trim_matches(['\'', '"']))
        .collect::<Vec<_>>();
    let mut families = names
        .iter()
        .map(|s| match s.to_ascii_lowercase().as_str() {
            "system-ui" | "sans-serif" => Family::SansSerif,
            "monospace" => Family::Monospace,
            "serif" => Family::Serif,
            _ => Family::Name(s),
        })
        .collect::<Vec<_>>();
    families.push(Family::SansSerif);
    let measured = db
        .query(&Query {
            families: &families,
            weight: Weight(weight.clamp(1.0, 1000.0) as u16),
            ..Query::default()
        })
        .and_then(|id| {
            db.with_face_data(id, |data, index| {
                let font = FontRef::from_index(data, index).ok()?;
                let cmap = font.cmap().ok()?;
                let hmtx = font.hmtx().ok()?;
                let units = f64::from(font.head().ok()?.units_per_em());
                if units == 0.0 {
                    return None;
                }
                Some(
                    text.chars()
                        .map(|c| {
                            cmap.map_codepoint(c as u32)
                                .and_then(|g| hmtx.advance(g))
                                .map_or(size * 0.6, |a| f64::from(a) * size / units)
                        })
                        .collect(),
                )
            })
            .flatten()
        });
    measured.unwrap_or_else(|| text.chars().map(|_| size * 0.6).collect())
}

/// Expand after normal layout so inherited styling and parent motion are retained.
pub(super) fn qicut_expand_staggered_text(
    layers: Vec<QiCutLayer>,
    plan: Option<&QiCutStaggeredText>,
    duration: u64,
    used_ids: &mut BTreeSet<String>,
) -> Vec<QiCutLayer> {
    let Some(plan) = plan else {
        return layers;
    };
    let Some(index) = layers.iter().position(|layer| layer.name == plan.target) else {
        return layers;
    };
    let Some(expanded) = qicut_expand_layer(&layers[index], plan, duration, used_ids) else {
        return layers;
    };
    layers
        .into_iter()
        .enumerate()
        .flat_map(|(i, layer)| {
            if i == index {
                expanded.clone()
            } else {
                vec![layer]
            }
        })
        .collect()
}

/// Native glyph positions preserve the changing spacing and the text alignment.
pub(super) fn qicut_expand_spaced_text(
    layers: Vec<QiCutLayer>,
    plan: Option<&QiCutSpacedText>,
    duration: u64,
    used_ids: &mut BTreeSet<String>,
) -> Vec<QiCutLayer> {
    let Some(plan) = plan else {
        return layers;
    };
    let Some(index) = layers.iter().position(|layer| layer.name == plan.target) else {
        return layers;
    };
    let Some(expanded) = qicut_expand_spacing_layer(&layers[index], plan, duration, used_ids)
    else {
        return layers;
    };
    let mut expanded = Some(expanded);
    layers
        .into_iter()
        .enumerate()
        .flat_map(|(i, layer)| {
            if i == index {
                expanded.take().unwrap_or_default()
            } else {
                vec![layer]
            }
        })
        .collect()
}

fn qicut_expand_spacing_layer(
    layer: &QiCutLayer,
    plan: &QiCutSpacedText,
    duration: u64,
    used_ids: &mut BTreeSet<String>,
) -> Option<Vec<QiCutLayer>> {
    let QiCutLayerContent::Text {
        text,
        font_family,
        font_size_px,
        font_weight,
        text_align,
        ..
    } = &layer.content
    else {
        return None;
    };
    if text.is_empty()
        || text.chars().count() > 128
        || !text.is_ascii()
        || text.contains('\n')
        || layer.text_animation.is_some()
        || layer
            .animations
            .iter()
            .any(|a| !matches!(a.property, Property::Position | Property::Opacity))
    {
        return None;
    }
    let advances = qicut_advances(text, font_family, *font_weight, *font_size_px);
    let box_width = f64::from(layer.visual.width_px?);
    let steps = duration
        .saturating_mul(30)
        .div_ceil(1_000_000)
        .clamp(1, 1800);
    let mut glyphs = Vec::new();
    for (index, (character, advance)) in text.chars().zip(advances.iter()).enumerate() {
        if character.is_ascii_whitespace() {
            continue;
        }
        let mut glyph = layer.clone();
        glyph.id = qicut_unique_id("layer", &format!("{}_spacing_{index}", layer.id), used_ids);
        glyph.name = format!("{} · {}", layer.name, index + 1);
        glyph.visual.width_px = Some(advance.ceil().clamp(1.0, 16384.0) as u32);
        if let QiCutLayerContent::Text {
            text,
            text_align,
            letter_spacing_px,
            ..
        } = &mut glyph.content
        {
            *text = character.to_string();
            *text_align = QiCutTextAlign::Left;
            *letter_spacing_px = None;
        }
        let mut position = QiCutAnimationTrack {
            property: Property::Position,
            keyframes: Vec::new(),
        };
        let mut opacity = QiCutAnimationTrack {
            property: Property::Opacity,
            keyframes: Vec::new(),
        };
        for step in 0..=steps {
            let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
            let vars = HashMap::from([("t".to_owned(), at_us as f64 / 1_000_000.0)]);
            let spacing = qicut_evaluate(&plan.spacing_em, &vars)? * font_size_px;
            if spacing.abs() > 64.0 {
                return None;
            }
            let width =
                advances.iter().sum::<f64>() + advances.len().saturating_sub(1) as f64 * spacing;
            let align = match text_align {
                QiCutTextAlign::Left => 0.0,
                QiCutTextAlign::Center => (box_width - width) / 2.0,
                QiCutTextAlign::Right => box_width - width,
            };
            let (base_x, base_y) = layer
                .animations
                .iter()
                .find(|a| a.property == Property::Position)
                .and_then(|a| a.sample(at_us))
                .and_then(|v| match v {
                    QiCutValue::Vector2 { x, y } => Some((x, y)),
                    _ => None,
                })
                .unwrap_or((layer.visual.x_px, layer.visual.y_px));
            let x = base_x + align + advances[..index].iter().sum::<f64>() + index as f64 * spacing;
            let inherited_opacity = layer
                .animations
                .iter()
                .find(|a| a.property == Property::Opacity)
                .and_then(|a| a.sample(at_us))
                .and_then(|v| match v {
                    QiCutValue::Scalar { value } => Some(value),
                    _ => None,
                })
                .unwrap_or(layer.visual.opacity);
            let alpha = plan
                .opacity
                .as_ref()
                .map(|expr| qicut_evaluate(expr, &vars))
                .unwrap_or(Some(1.0))?;
            position.keyframes.push(QiCutKeyframe {
                at_us,
                value: QiCutValue::Vector2 { x, y: base_y },
                easing: QiCutEasing::Linear,
                bezier: None,
            });
            opacity.keyframes.push(QiCutKeyframe {
                at_us,
                value: QiCutValue::Scalar {
                    value: (inherited_opacity * alpha).clamp(0.0, 1.0),
                },
                easing: QiCutEasing::Linear,
                bezier: None,
            });
        }
        glyph.animations = vec![position, opacity];
        glyphs.push(glyph);
    }
    Some(glyphs)
}

fn qicut_expand_layer(
    layer: &QiCutLayer,
    plan: &QiCutStaggeredText,
    duration: u64,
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
    if !layer.animations.is_empty() || layer.text_animation.is_some() || text.contains('\n') {
        return None;
    }
    let advances = qicut_advances(text, font_family, *font_weight, *font_size_px);
    let spacing = letter_spacing_px.unwrap_or(0.0);
    let full_width =
        advances.iter().sum::<f64>() + advances.len().saturating_sub(1) as f64 * spacing;
    let box_width = f64::from(layer.visual.width_px?);
    let offset = match text_align {
        QiCutTextAlign::Left => 0.0,
        QiCutTextAlign::Center => (box_width - full_width) / 2.0,
        QiCutTextAlign::Right => box_width - full_width,
    };
    let steps = duration
        .saturating_mul(30)
        .div_ceil(1_000_000)
        .clamp(1, 1800);
    let mut result = Vec::new();
    let mut x = layer.visual.x_px + offset;
    for (index, (character, advance)) in text.chars().zip(advances).enumerate() {
        let base_x = x;
        x += advance + spacing;
        if character.is_ascii_whitespace() {
            continue;
        }
        let mut glyph = layer.clone();
        glyph.id = qicut_unique_id("layer", &format!("{}_glyph_{index}", layer.id), used_ids);
        glyph.name = format!("{} · {}", layer.name, index + 1);
        glyph.visual.x_px = base_x;
        glyph.visual.width_px = Some(advance.ceil().clamp(1.0, 16384.0) as u32);
        if let QiCutLayerContent::Text {
            text,
            text_align,
            letter_spacing_px,
            ..
        } = &mut glyph.content
        {
            *text = character.to_string();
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
        });
        for step in 0..=steps {
            let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
            let vars = qicut_variables(&plan.declarations, at_us as f64 / 1_000_000.0, index)?;
            let y = qicut_evaluate(&plan.y, &vars)?;
            let rotation = qicut_evaluate(&plan.rotation, &vars)?;
            let scale = qicut_evaluate(&plan.scale, &vars)?;
            let opacity = qicut_evaluate(&plan.opacity, &vars)?;
            if y.abs() > 65_536.0 || rotation.abs() > 36_000.0 || !(0.01..=32.0).contains(&scale) {
                return None;
            }
            let values = [
                QiCutValue::Vector2 {
                    x: base_x,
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
        }
        glyph.animations = tracks.into_iter().collect();
        result.push(glyph);
    }
    Some(result)
}

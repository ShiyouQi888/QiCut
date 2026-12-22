//! Ordered native effect-stack helpers for OpenFilm CSS filter animations.

use qicut_project::{QiCutAnimatedProperty, QiCutEffect};

pub(super) fn qicut_css_filter_merge_function_order(
    sequences: &[Vec<QiCutAnimatedProperty>],
) -> Result<Vec<QiCutAnimatedProperty>, String> {
    let mut properties = Vec::new();
    let mut edges = Vec::new();
    for sequence in sequences {
        for property in sequence {
            if !properties.contains(property) {
                properties.push(*property);
            }
        }
        for pair in sequence.windows(2) {
            let edge = (pair[0], pair[1]);
            if edge.0 == edge.1 {
                return Err("filter lists repeat a function in an unsupported order".to_owned());
            }
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }

    let mut ordered = Vec::with_capacity(properties.len());
    while ordered.len() < properties.len() {
        let next = properties.iter().copied().find(|candidate| {
            !ordered.contains(candidate)
                && edges
                    .iter()
                    .all(|(before, after)| after != candidate || ordered.contains(before))
        });
        let Some(next) = next else {
            return Err(
                "filter keyframes change the relative order of CSS filter functions".to_owned(),
            );
        };
        ordered.push(next);
    }
    Ok(ordered)
}

pub(super) fn qicut_css_filter_effect_order(effects: &[QiCutEffect]) -> Vec<QiCutAnimatedProperty> {
    let mut order = Vec::new();
    let mut drop_shadow_index = 0;
    for effect in effects {
        if let Some(property) = qicut_css_filter_effect_property(effect, drop_shadow_index) {
            order.push(property);
        }
        if matches!(effect, QiCutEffect::CssDropShadow { .. }) {
            drop_shadow_index = drop_shadow_index.saturating_add(1);
        }
    }
    order
}

pub(super) fn qicut_css_filter_effect_stack(
    effects: &[QiCutEffect],
    chain_order: &[QiCutAnimatedProperty],
) -> Result<Vec<QiCutEffect>, String> {
    let mut effect_properties = Vec::with_capacity(effects.len());
    let mut drop_shadow_index = 0;
    for effect in effects {
        effect_properties.push(qicut_css_filter_effect_property(effect, drop_shadow_index));
        if matches!(effect, QiCutEffect::CssDropShadow { .. }) {
            drop_shadow_index = drop_shadow_index.saturating_add(1);
        }
    }
    let mut chain = Vec::with_capacity(chain_order.len());
    for property in chain_order {
        let effect = effect_properties
            .iter()
            .position(|candidate| *candidate == Some(*property))
            .map(|index| effects[index].clone())
            .or_else(|| qicut_css_filter_identity_effect(*property))
            .ok_or_else(|| format!("{property:?} has no native CSS filter identity"))?;
        chain.push(effect);
    }
    let first_filter_index = effect_properties
        .iter()
        .position(Option::is_some)
        .unwrap_or(effects.len());
    let insert_index = effect_properties[..first_filter_index]
        .iter()
        .filter(|property| property.is_none())
        .count();
    let mut ordered_effects = effects
        .iter()
        .zip(&effect_properties)
        .filter(|(_, property)| property.is_none())
        .map(|(effect, _)| effect.clone())
        .collect::<Vec<_>>();
    ordered_effects.splice(insert_index..insert_index, chain);
    if ordered_effects.len() > 64 {
        return Err(
            "the native effect stack is full and cannot hold the animated filter chain".to_owned(),
        );
    }
    Ok(ordered_effects)
}

fn qicut_css_filter_effect_property(
    effect: &QiCutEffect,
    drop_shadow_index: usize,
) -> Option<QiCutAnimatedProperty> {
    Some(match effect {
        QiCutEffect::GaussianBlur { .. } => QiCutAnimatedProperty::FilterBlurPx,
        QiCutEffect::Hue { .. } => QiCutAnimatedProperty::FilterHueDeg,
        QiCutEffect::FilterBrightness { .. } => QiCutAnimatedProperty::FilterBrightness,
        QiCutEffect::FilterContrast { .. } => QiCutAnimatedProperty::FilterContrast,
        QiCutEffect::FilterSaturation { .. } => QiCutAnimatedProperty::FilterSaturation,
        QiCutEffect::FilterGrayscale { .. } => QiCutAnimatedProperty::FilterGrayscale,
        QiCutEffect::FilterSepia { .. } => QiCutAnimatedProperty::FilterSepia,
        QiCutEffect::FilterInvert { .. } => QiCutAnimatedProperty::FilterInvert,
        QiCutEffect::CssDropShadow { .. } => {
            QiCutAnimatedProperty::drop_shadow_at(drop_shadow_index)?
        }
        _ => return None,
    })
}

fn qicut_css_filter_identity_effect(property: QiCutAnimatedProperty) -> Option<QiCutEffect> {
    Some(match property {
        QiCutAnimatedProperty::FilterBlurPx => QiCutEffect::GaussianBlur { sigma_px: 0.0 },
        QiCutAnimatedProperty::FilterBrightness => QiCutEffect::FilterBrightness { factor: 1.0 },
        QiCutAnimatedProperty::FilterContrast => QiCutEffect::FilterContrast { factor: 1.0 },
        QiCutAnimatedProperty::FilterSaturation => QiCutEffect::FilterSaturation { factor: 1.0 },
        QiCutAnimatedProperty::FilterGrayscale => QiCutEffect::FilterGrayscale { amount: 0.0 },
        QiCutAnimatedProperty::FilterSepia => QiCutEffect::FilterSepia { amount: 0.0 },
        QiCutAnimatedProperty::FilterInvert => QiCutEffect::FilterInvert { amount: 0.0 },
        QiCutAnimatedProperty::FilterHueDeg => QiCutEffect::Hue { degrees: 0.0 },
        property if property.is_drop_shadow() => QiCutEffect::CssDropShadow {
            offset_x_px: 0.0,
            offset_y_px: 0.0,
            sigma_px: 0.0,
            spread_px: 0.0,
            inset: false,
            color: "000000".to_owned(),
            alpha: 0.0,
        },
        _ => return None,
    })
}

use super::qicut_openfilm_page_layout::{
    QiCutOpenFilmBaselineContext, qicut_page_margin, qicut_page_text_baseline,
};
use super::{
    QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES, QiCutAnimatedProperty, QiCutAnimationTrack,
    QiCutEasing, QiCutKeyframe, QiCutLayer, QiCutLayerContent, QiCutLayerVisual, QiCutOpenFilmNode,
    QiCutOpenFilmPageFontDatabase, QiCutRational, QiCutValue, qicut_page_computed_font_size_px,
    qicut_page_css_length, qicut_page_css_value, qicut_page_padding, qicut_page_resolve_layout_box,
    qicut_parse_static_css_transform_with_font_size, qicut_resolve_page_line_height,
};
use std::collections::BTreeSet;
#[derive(Clone)]
pub(super) struct QiCutStaticPagePseudoHostMotion {
    pub(super) visual: QiCutLayerVisual,
    pub(super) animation_tracks: Vec<QiCutAnimationTrack>,
    pub(super) layer_indexes: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutStaticPageInlinePseudoLayout {
    pub(super) box_px: (f64, f64, u32, u32),
    pub(super) host_width_delta_px: f64,
    pub(super) host_x_shift_px: f64,
    pub(super) host_text_inset_left_delta_px: f64,
}

pub(super) struct QiCutStaticPageInlinePseudoContext<'a> {
    pub(super) nodes: &'a [QiCutOpenFilmNode],
    pub(super) node_styles: &'a [Vec<(String, String)>],
    pub(super) declarations: &'a [(String, String)],
    pub(super) host_visual: &'a QiCutLayerVisual,
    pub(super) pseudo_is_before: bool,
    pub(super) viewport_dimensions: (u32, u32),
    pub(super) font_database: &'a QiCutOpenFilmPageFontDatabase,
}

pub(super) fn qicut_static_page_pseudo_host_motion(
    node_index: usize,
    nodes: &[QiCutOpenFilmNode],
    node_styles: &[Vec<(String, String)>],
    viewport_dimensions: (u32, u32),
    layers: &[QiCutLayer],
    layer_node_indexes: &[(usize, u8)],
) -> Option<QiCutStaticPagePseudoHostMotion> {
    let layer_indexes = layer_node_indexes
        .iter()
        .enumerate()
        .filter_map(|(layer_index, (host_node_index, paint_slot))| {
            (*host_node_index == node_index && *paint_slot == 0).then_some(layer_index)
        })
        .collect::<Vec<_>>();
    let text_layer_index = layer_indexes.iter().copied().find(|layer_index| {
        layers
            .get(*layer_index)
            .is_some_and(|layer| matches!(&layer.content, QiCutLayerContent::Text { .. }))
    });
    let primary_layer_index = text_layer_index.or_else(|| layer_indexes.first().copied())?;
    let primary_layer = layers.get(primary_layer_index)?;
    let width = primary_layer.visual.width_px?;
    let height = primary_layer.visual.height_px?;
    let supported_properties = |tracks: &[QiCutAnimationTrack]| {
        tracks.iter().all(|track| {
            matches!(
                track.property,
                QiCutAnimatedProperty::Position
                    | QiCutAnimatedProperty::Scale
                    | QiCutAnimatedProperty::RotationDeg
                    | QiCutAnimatedProperty::Opacity
            )
        })
    };
    let primary_tracks = primary_layer.animations.clone();
    if !supported_properties(&primary_tracks) {
        return None;
    }
    for layer_index in &layer_indexes {
        let layer = layers.get(*layer_index)?;
        if layer.visual.width_px != Some(width)
            || layer.visual.height_px != Some(height)
            || (layer.visual.x_px - primary_layer.visual.x_px).abs() > 0.01
            || (layer.visual.y_px - primary_layer.visual.y_px).abs() > 0.01
            || layer.animations != primary_tracks
        {
            return None;
        }
    }
    let host_styles = node_styles.get(node_index)?;
    if qicut_page_css_value(host_styles, "transform-origin").is_some_and(|value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "center" | "50%" | "50% 50%" | "center center"
        )
    }) || primary_layer.visual.anchor.x_offset_px.abs() > 0.01
        || primary_layer.visual.anchor.y_offset_px.abs() > 0.01
    {
        return None;
    }
    let has_non_rotation_static_transform = ["translate", "scale", "rotate"]
        .into_iter()
        .any(|property| qicut_page_css_value(host_styles, property).is_some());
    if has_non_rotation_static_transform {
        return None;
    }
    let transform = qicut_page_css_value(host_styles, "transform")
        .filter(|value| !value.trim().eq_ignore_ascii_case("none"));
    if transform.is_some() {
        let font_size =
            qicut_page_computed_font_size_px(node_index, nodes, node_styles, viewport_dimensions)
                .unwrap_or(16.0);
        let parsed = qicut_parse_static_css_transform_with_font_size(
            host_styles,
            viewport_dimensions,
            (width, height),
            font_size,
        )
        .ok()?;
        if parsed.translate_x_px.abs() > 0.01
            || parsed.translate_y_px.abs() > 0.01
            || (parsed.scale_x - 1.0).abs() > 0.000_1
            || (parsed.scale_y - 1.0).abs() > 0.000_1
        {
            return None;
        }
    }
    Some(QiCutStaticPagePseudoHostMotion {
        visual: primary_layer.visual.clone(),
        animation_tracks: primary_tracks,
        layer_indexes,
    })
}

pub(super) fn qicut_static_page_inline_pseudo_layout(
    node_index: usize,
    context: QiCutStaticPageInlinePseudoContext<'_>,
) -> Option<QiCutStaticPageInlinePseudoLayout> {
    let QiCutStaticPageInlinePseudoContext {
        nodes,
        node_styles,
        declarations,
        host_visual,
        pseudo_is_before,
        viewport_dimensions,
        font_database,
    } = context;
    let node = nodes.get(node_index)?;
    let host_styles = node_styles.get(node_index)?;
    let parent_index = node.parent?;
    let parent_styles = node_styles.get(parent_index)?;
    if qicut_page_css_value(host_styles, "display").is_some_and(|value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "block" | "inline-block"
        )
    }) || qicut_page_css_value(host_styles, "width").is_some()
        || !qicut_page_css_value(parent_styles, "display").is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "flex" | "inline-flex"
            )
        })
        || !qicut_page_css_value(parent_styles, "flex-direction").is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "column" | "column-reverse"
            )
        })
        || !qicut_page_css_value(parent_styles, "align-items")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("center"))
        || !qicut_page_css_value(declarations, "display")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("inline-block"))
        || qicut_page_css_value(declarations, "position")
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("static"))
        || qicut_page_css_value(declarations, "border").is_some()
        || qicut_page_css_value(declarations, "padding").is_some()
        || qicut_page_css_value(declarations, "box-shadow")
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
    {
        return None;
    }
    let text = node
        .replacement_text
        .as_deref()
        .or_else(|| {
            node.element
                .attrs
                .get("data-qicut-text")
                .map(String::as_str)
        })
        .or_else(|| (!node.text.trim().is_empty()).then_some(node.text.as_str()))?;
    if text.contains(['\n', '\r']) {
        return None;
    }
    let host_box = qicut_page_resolve_layout_box(
        node_index,
        nodes,
        node_styles,
        viewport_dimensions,
        Some(text),
        Some(font_database),
    )?;
    let font_size =
        qicut_page_computed_font_size_px(node_index, nodes, node_styles, viewport_dimensions)?;
    let width = qicut_page_css_value(declarations, "width").and_then(|value| {
        qicut_page_css_length(value, host_box.2, viewport_dimensions, font_size).ok()
    })?;
    let height = qicut_page_css_value(declarations, "height").and_then(|value| {
        qicut_page_css_length(value, host_box.3, viewport_dimensions, font_size).ok()
    })?;
    if !width.is_finite()
        || !height.is_finite()
        || !(1.0..=16_384.0).contains(&width)
        || !(1.0..=16_384.0).contains(&height)
    {
        return None;
    }
    let width = width.round() as u32;
    let height = height.round() as u32;
    let margins =
        qicut_page_margin(declarations, font_size, viewport_dimensions, host_box.2).ok()?;
    if margins[0].abs() > 0.01 || margins[2].abs() > 0.01 || margins[1] < 0.0 || margins[3] < 0.0 {
        return None;
    }
    let vertical_align_px = match qicut_page_css_value(declarations, "vertical-align") {
        Some(value) if value.trim().eq_ignore_ascii_case("baseline") => 0.0,
        Some(value) => {
            qicut_page_css_length(value, host_box.3, viewport_dimensions, font_size).ok()?
        }
        None => 0.0,
    };
    let padding = qicut_page_padding(
        host_styles,
        font_size,
        viewport_dimensions,
        viewport_dimensions.0,
    )
    .ok()?;
    let baseline_context = QiCutOpenFilmBaselineContext {
        nodes,
        styles: node_styles,
        viewport: viewport_dimensions,
        local_font_database: Some(font_database),
    };
    let baseline = qicut_page_text_baseline(
        node_index,
        Some(text),
        host_box.3,
        font_size,
        &baseline_context,
    );
    let inline_width = f64::from(width) + margins[1] + margins[3];
    let line_height =
        qicut_resolve_page_line_height(node_index, nodes, node_styles, host_styles, font_size)
            .ok()
            .flatten()
            .unwrap_or(font_size * 1.2);
    let host_text_width = f64::from(host_box.2) - padding[1] - padding[3];
    if inline_width <= 0.0 || host_text_width <= 0.0 || f64::from(height) > line_height + 0.01 {
        return None;
    }
    let host_x_shift_px = -inline_width / 2.0;
    let existing_before_width_px = (host_visual.text_insets_px[3] - padding[3]).max(0.0);
    let text_inset_left_delta_px = if pseudo_is_before { inline_width } else { 0.0 };
    let pseudo_local_x = if pseudo_is_before {
        padding[3] + margins[3]
    } else {
        padding[3] + existing_before_width_px + host_text_width + margins[3]
    };
    Some(QiCutStaticPageInlinePseudoLayout {
        box_px: (
            host_visual.x_px + host_x_shift_px + pseudo_local_x,
            host_box.1 + baseline - vertical_align_px - f64::from(height),
            width,
            height,
        ),
        host_width_delta_px: inline_width,
        host_x_shift_px,
        host_text_inset_left_delta_px: text_inset_left_delta_px,
    })
}

fn qicut_static_page_pseudo_motion_times(
    tracks: &[QiCutAnimationTrack],
    duration_us: u64,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
) -> Option<Vec<u64>> {
    if !frame_rate.is_valid() {
        return None;
    }
    let numerator = u128::from(frame_rate.numerator);
    let denominator = 1_000_000_u128.checked_mul(u128::from(frame_rate.denominator))?;
    let timeline_end_us = timeline_start_us.checked_add(duration_us)?;
    let first_frame = (u128::from(timeline_start_us).checked_mul(numerator)?).div_ceil(denominator);
    let end_frame = (u128::from(timeline_end_us).checked_mul(numerator)?).div_ceil(denominator);
    if end_frame.saturating_sub(first_frame)
        > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES as u128
    {
        return None;
    }
    let mut times = BTreeSet::from([0, duration_us]);
    for frame_index in first_frame..end_frame {
        let frame_us = frame_index
            .checked_mul(denominator)?
            .checked_add(numerator / 2)?
            .checked_div(numerator)?;
        let frame_us = u64::try_from(frame_us).ok()?;
        if frame_us >= timeline_start_us && frame_us <= timeline_end_us {
            times.insert(frame_us - timeline_start_us);
        }
        if times.len() > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
            return None;
        }
    }
    for track in tracks {
        for keyframe in &track.keyframes {
            times.insert(keyframe.at_us.min(duration_us));
            if times.len() > QICUT_OPENFILM_MAX_EXPANDED_ANIMATION_KEYFRAMES {
                return None;
            }
        }
    }
    Some(times.into_iter().collect())
}

fn qicut_static_page_pseudo_vector_sample(
    track: Option<&QiCutAnimationTrack>,
    time_us: u64,
    fallback: (f64, f64),
) -> Option<(f64, f64)> {
    let Some(track) = track else {
        return Some(fallback);
    };
    match track.sample(time_us)? {
        QiCutValue::Vector2 { x, y } if x.is_finite() && y.is_finite() => Some((x, y)),
        _ => None,
    }
}

fn qicut_static_page_pseudo_scalar_sample(
    track: Option<&QiCutAnimationTrack>,
    time_us: u64,
    fallback: f64,
) -> Option<f64> {
    let Some(track) = track else {
        return Some(fallback);
    };
    match track.sample(time_us)? {
        QiCutValue::Scalar { value } if value.is_finite() => Some(value),
        _ => None,
    }
}

pub(super) fn qicut_static_page_pseudo_compose_host_motion(
    host_visual: &QiCutLayerVisual,
    host_tracks: &[QiCutAnimationTrack],
    pseudo_visual: &mut QiCutLayerVisual,
    pseudo_tracks: &mut Vec<QiCutAnimationTrack>,
    duration_us: u64,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
) -> Option<bool> {
    let host_position = host_tracks
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position);
    let host_scale = host_tracks
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Scale);
    let host_rotation = host_tracks
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::RotationDeg);
    let host_opacity = host_tracks
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Opacity);
    let pseudo_opacity_index = pseudo_tracks
        .iter()
        .position(|track| track.property == QiCutAnimatedProperty::Opacity);
    let pseudo_opacity = pseudo_opacity_index.map(|index| pseudo_tracks[index].clone());
    let transfers_transform =
        host_position.is_some() || host_scale.is_some() || host_rotation.is_some();
    if transfers_transform
        && pseudo_tracks.iter().any(|track| {
            matches!(
                track.property,
                QiCutAnimatedProperty::Position
                    | QiCutAnimatedProperty::Scale
                    | QiCutAnimatedProperty::RotationDeg
            )
        })
    {
        return None;
    }
    let host_width = f64::from(host_visual.width_px?);
    let host_height = f64::from(host_visual.height_px?);
    let pseudo_width = f64::from(pseudo_visual.width_px?);
    let pseudo_height = f64::from(pseudo_visual.height_px?);
    let host_center_offset = (
        pseudo_visual.x_px + pseudo_width / 2.0 - host_visual.x_px - host_width / 2.0,
        pseudo_visual.y_px + pseudo_height / 2.0 - host_visual.y_px - host_height / 2.0,
    );
    if transfers_transform {
        // Parent and child layers share CSS's centered transform origin. Bake the parent's
        // moving center into the child position, then reuse its native scale/rotation tracks.
        let mut sampled_tracks = host_tracks.to_vec();
        if let Some(track) = &pseudo_opacity {
            sampled_tracks.push(track.clone());
        }
        let times = qicut_static_page_pseudo_motion_times(
            &sampled_tracks,
            duration_us,
            frame_rate,
            timeline_start_us,
        )?;
        let mut position_keyframes = Vec::with_capacity(times.len());
        for time_us in &times {
            let (parent_x, parent_y) = qicut_static_page_pseudo_vector_sample(
                host_position,
                *time_us,
                (host_visual.x_px, host_visual.y_px),
            )?;
            let (scale_x, scale_y) =
                qicut_static_page_pseudo_vector_sample(host_scale, *time_us, (1.0, 1.0))?;
            let rotation = qicut_static_page_pseudo_scalar_sample(
                host_rotation,
                *time_us,
                host_visual.rotation_deg,
            )?
            .to_radians();
            let local_x = host_center_offset.0 * scale_x;
            let local_y = host_center_offset.1 * scale_y;
            let x = parent_x + host_width / 2.0 + local_x * rotation.cos()
                - local_y * rotation.sin()
                - pseudo_width / 2.0;
            let y =
                parent_y + host_height / 2.0 + local_x * rotation.sin() + local_y * rotation.cos()
                    - pseudo_height / 2.0;
            if !x.is_finite() || !y.is_finite() || x.abs() > 65_536.0 || y.abs() > 65_536.0 {
                return None;
            }
            position_keyframes.push(QiCutKeyframe {
                at_us: *time_us,
                value: QiCutValue::Vector2 { x, y },
                easing: QiCutEasing::Hold,
                bezier: None,
            });
        }
        if position_keyframes.len() >= 2 {
            pseudo_tracks.push(QiCutAnimationTrack {
                property: QiCutAnimatedProperty::Position,
                keyframes: position_keyframes,
            });
        }
        if let Some(track) = host_scale {
            pseudo_tracks.push(track.clone());
        }
        if let Some(track) = host_rotation {
            pseudo_tracks.push(track.clone());
        }
        pseudo_visual.rotation_deg = host_visual.rotation_deg;
        pseudo_visual.anchor = host_visual.anchor;
    }
    if let Some(host_opacity) = host_opacity {
        let mut sampled_tracks = host_tracks.to_vec();
        if let Some(track) = &pseudo_opacity {
            sampled_tracks.push(track.clone());
        }
        let times = qicut_static_page_pseudo_motion_times(
            &sampled_tracks,
            duration_us,
            frame_rate,
            timeline_start_us,
        )?;
        let mut opacity_keyframes = Vec::with_capacity(times.len());
        for time_us in times {
            let host_value = qicut_static_page_pseudo_scalar_sample(
                Some(host_opacity),
                time_us,
                host_visual.opacity,
            )?;
            let pseudo_value = qicut_static_page_pseudo_scalar_sample(
                pseudo_opacity.as_ref(),
                time_us,
                pseudo_visual.opacity,
            )?;
            let value = host_value * pseudo_value;
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return None;
            }
            opacity_keyframes.push(QiCutKeyframe {
                at_us: time_us,
                value: QiCutValue::Scalar { value },
                easing: QiCutEasing::Hold,
                bezier: None,
            });
        }
        if opacity_keyframes.len() >= 2 {
            pseudo_tracks.retain(|track| track.property != QiCutAnimatedProperty::Opacity);
            pseudo_tracks.push(QiCutAnimationTrack {
                property: QiCutAnimatedProperty::Opacity,
                keyframes: opacity_keyframes,
            });
            pseudo_visual.opacity = 1.0;
        }
    } else if let Some(pseudo_opacity_index) = pseudo_opacity_index {
        let host_static_opacity = host_visual.opacity;
        for keyframe in &mut pseudo_tracks[pseudo_opacity_index].keyframes {
            if let QiCutValue::Scalar { value } = &mut keyframe.value {
                *value *= host_static_opacity;
            } else {
                return None;
            }
        }
        pseudo_visual.opacity = 1.0;
    } else {
        pseudo_visual.opacity *= host_visual.opacity;
    }
    Some(transfers_transform)
}

pub(super) fn qicut_static_page_pseudo_reflow_host_layers(
    layers: &mut [QiCutLayer],
    host_motion: &QiCutStaticPagePseudoHostMotion,
    width_delta_px: f64,
    x_shift_px: f64,
    text_inset_left_delta_px: f64,
    earlier_pseudo_layer_indexes: &[usize],
) {
    if width_delta_px <= 0.0 || x_shift_px.abs() <= f64::EPSILON {
        return;
    }
    for layer_index in &host_motion.layer_indexes {
        let Some(layer) = layers.get_mut(*layer_index) else {
            continue;
        };
        layer.visual.x_px += x_shift_px;
        layer.visual.width_px = layer.visual.width_px.map(|width| {
            (f64::from(width) + width_delta_px)
                .round()
                .clamp(1.0, 16_384.0) as u32
        });
        if matches!(&layer.content, QiCutLayerContent::Text { .. }) {
            layer.visual.text_insets_px[3] += text_inset_left_delta_px;
        }
        for track in &mut layer.animations {
            if track.property != QiCutAnimatedProperty::Position {
                continue;
            }
            for keyframe in &mut track.keyframes {
                if let QiCutValue::Vector2 { x, .. } = &mut keyframe.value {
                    *x += x_shift_px;
                }
            }
        }
    }
    for layer_index in earlier_pseudo_layer_indexes {
        let Some(layer) = layers.get_mut(*layer_index) else {
            continue;
        };
        layer.visual.x_px += x_shift_px;
        for track in &mut layer.animations {
            if track.property != QiCutAnimatedProperty::Position {
                continue;
            }
            for keyframe in &mut track.keyframes {
                if let QiCutValue::Vector2 { x, .. } = &mut keyframe.value {
                    *x += x_shift_px;
                }
            }
        }
    }
}

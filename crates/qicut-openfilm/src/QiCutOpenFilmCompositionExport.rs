//! Serialization of bounded static QiCut compositions to editable OpenFilm pages.

use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine, engine::general_purpose::STANDARD};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAssetKind, QiCutComposition, QiCutEffect, QiCutFontStyle,
    QiCutLayer, QiCutLayerContent, QiCutObjectFit, QiCutProject, QiCutShape, QiCutTextAlign,
    QiCutTextTransform, QiCutTextWhiteSpace, QiCutTransformProjection, QiCutVectorSvgTrimTemplate,
    qicut_validate_vector_svg, qicut_vector_svg_css_background_gradient_matches,
    qicut_vector_svg_stroke_trim_dash_length,
};

use super::qicut_openfilm_animation_export::{
    QICUT_OPENFILM_LOCAL_PERSPECTIVE_TRANSFORM_CSS, QICUT_OPENFILM_PAGE_3D_TRANSFORM_CSS,
    qicut_openfilm_gradient_stop_css_property,
    qicut_serialize_openfilm_css_property_animations_with_base,
    qicut_serialize_openfilm_svg_trim_animation,
};
use super::qicut_openfilm_export::{
    qicut_openfilm_append_custom_mask_css, qicut_openfilm_custom_mask_image_url,
    qicut_openfilm_number,
};
use super::qicut_openfilm_mask_export::{
    QiCutOpenFilmMaskCss, qicut_openfilm_mask_css, qicut_openfilm_mask_fade_css,
    qicut_openfilm_mask_stroke_css,
};
use super::qicut_openfilm_svg::{
    qicut_openfilm_svg_page_geometry_supported, qicut_openfilm_svg_prepare_page_markup,
};

const QICUT_OPENFILM_PAGE_MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum QiCutOpenFilmCompositionProjection {
    Flat,
    Perspective,
    Orthographic,
}

fn qicut_openfilm_composition_transform_animation_is_supported(
    property: QiCutAnimatedProperty,
) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::Position
            | QiCutAnimatedProperty::Scale
            | QiCutAnimatedProperty::RotationDeg
            | QiCutAnimatedProperty::DepthPx
            | QiCutAnimatedProperty::PerspectiveStrength
            | QiCutAnimatedProperty::RotationXDeg
            | QiCutAnimatedProperty::RotationYDeg
            | QiCutAnimatedProperty::Opacity
    )
}

fn qicut_openfilm_composition_layer_uses_3d_transform(layer: &QiCutLayer) -> bool {
    let transform = layer.visual.transform_3d;
    transform.translate_z_px.abs() > f64::EPSILON
        || transform.perspective_strength > f64::EPSILON
        || transform.rotate_x_deg.abs() > f64::EPSILON
        || transform.rotate_y_deg.abs() > f64::EPSILON
        || layer.animations.iter().any(|track| {
            !track.keyframes.is_empty()
                && track.property == QiCutAnimatedProperty::PerspectiveStrength
        })
        || layer.animations.iter().any(|track| {
            !track.keyframes.is_empty()
                && matches!(
                    track.property,
                    QiCutAnimatedProperty::DepthPx
                        | QiCutAnimatedProperty::RotationXDeg
                        | QiCutAnimatedProperty::RotationYDeg
                )
        })
}

/// Return the one camera mode that a static page can preserve for all of its 3D layers.
fn qicut_openfilm_composition_3d_projection(
    composition: &QiCutComposition,
) -> Option<QiCutOpenFilmCompositionProjection> {
    let mut projection = None;
    for layer in &composition.layers {
        if layer.visual.transform_3d.perspective_strength > f64::EPSILON
            || layer.animations.iter().any(|track| {
                !track.keyframes.is_empty()
                    && track.property == QiCutAnimatedProperty::PerspectiveStrength
            })
        {
            continue;
        }
        if !qicut_openfilm_composition_layer_uses_3d_transform(layer) {
            continue;
        }
        match projection {
            Some(existing) if existing != layer.visual.transform_3d.projection => return None,
            Some(_) => {}
            None => projection = Some(layer.visual.transform_3d.projection),
        }
    }
    Some(match projection {
        Some(QiCutTransformProjection::Perspective) => {
            QiCutOpenFilmCompositionProjection::Perspective
        }
        Some(QiCutTransformProjection::Orthographic) => {
            QiCutOpenFilmCompositionProjection::Orthographic
        }
        None => QiCutOpenFilmCompositionProjection::Flat,
    })
}

fn qicut_openfilm_composition_filter_animation_is_supported(
    property: QiCutAnimatedProperty,
) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::FilterBrightness
            | QiCutAnimatedProperty::FilterContrast
            | QiCutAnimatedProperty::FilterSaturation
            | QiCutAnimatedProperty::FilterHueDeg
            | QiCutAnimatedProperty::FilterGrayscale
            | QiCutAnimatedProperty::FilterSepia
            | QiCutAnimatedProperty::FilterInvert
            | QiCutAnimatedProperty::FilterBlurPx
            | QiCutAnimatedProperty::FilterGlowPx
    )
}

fn qicut_openfilm_composition_layer_animations_are_supported(
    layer: &QiCutLayer,
    duration_us: u64,
) -> bool {
    let has_custom_mask_animation = layer
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::CustomMaskCss);
    if has_custom_mask_animation
        && (layer.visual.mask.is_some()
            || layer.visual.mask_fade.is_some()
            || layer.visual.mask_stroke.is_some())
    {
        return false;
    }
    if layer.visual.transform_3d.projection == QiCutTransformProjection::Orthographic {
        let has_rotation_x = layer.visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON
            || layer
                .animations
                .iter()
                .any(|track| track.property == QiCutAnimatedProperty::RotationXDeg);
        let has_rotation_y = layer.visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON
            || layer
                .animations
                .iter()
                .any(|track| track.property == QiCutAnimatedProperty::RotationYDeg);
        let has_2d_rotation = layer.visual.rotation_deg.abs() > f64::EPSILON
            || layer
                .animations
                .iter()
                .any(|track| track.property == QiCutAnimatedProperty::RotationDeg);
        if layer.visual.transform_3d.translate_z_px.abs() > f64::EPSILON
            || layer
                .animations
                .iter()
                .any(|track| track.property == QiCutAnimatedProperty::DepthPx)
            || (has_rotation_x && has_rotation_y)
            || ((has_rotation_x || has_rotation_y) && has_2d_rotation)
        {
            return false;
        }
    }
    if layer.animations.is_empty() {
        return true;
    }

    let has_lut_effect = layer
        .visual
        .effects
        .iter()
        .any(|effect| matches!(effect, QiCutEffect::Lut3d { .. }));
    if has_lut_effect
        && layer.animations.iter().any(|track| {
            qicut_openfilm_composition_filter_animation_is_supported(track.property)
                && (matches!(
                    track.property,
                    QiCutAnimatedProperty::FilterBlurPx | QiCutAnimatedProperty::FilterGlowPx
                ) || !layer.visual.effects.iter().any(|effect| {
                    qicut_openfilm_page_filter_animation_property_for_effect(effect)
                        == Some(track.property)
                }))
        })
    {
        return false;
    }

    let css_properties_supported = layer.animations.iter().all(|track| {
        qicut_openfilm_composition_transform_animation_is_supported(track.property)
            || qicut_openfilm_composition_filter_animation_is_supported(track.property)
            || track.property == QiCutAnimatedProperty::CustomMaskCss
            || match &layer.content {
                QiCutLayerContent::Text {
                    text_gradient_fill: Some(_),
                    white_space,
                    ..
                } => {
                    track.property == QiCutAnimatedProperty::TextGradientPosition
                        || track.property == QiCutAnimatedProperty::TextGradientSize
                        || matches!(
                            track.property,
                            QiCutAnimatedProperty::TextGradientStopColorAt { .. }
                        )
                        || (track.property == QiCutAnimatedProperty::TextLetterSpacingPx
                            && !white_space.wraps()
                            && layer.text_animation.is_none())
                }
                QiCutLayerContent::Text { white_space, .. } => {
                    track.property == QiCutAnimatedProperty::TextColor
                        || (track.property == QiCutAnimatedProperty::TextLetterSpacingPx
                            && !white_space.wraps()
                            && layer.text_animation.is_none())
                }
                QiCutLayerContent::Shape { .. } => {
                    track.property == QiCutAnimatedProperty::ShapeColor
                }
                QiCutLayerContent::Asset { .. } => matches!(
                    track.property,
                    QiCutAnimatedProperty::BackgroundImagePosition
                        | QiCutAnimatedProperty::BackgroundImageSize
                ),
                QiCutLayerContent::Svg {
                    background_gradient: Some(_),
                    ..
                } => matches!(
                    track.property,
                    QiCutAnimatedProperty::BackgroundGradientPosition
                        | QiCutAnimatedProperty::BackgroundGradientSize
                        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                ),
                QiCutLayerContent::Svg {
                    background_gradient: None,
                    ..
                } => matches!(
                    track.property,
                    QiCutAnimatedProperty::BackgroundImagePosition
                        | QiCutAnimatedProperty::BackgroundImageSize
                ),
                _ => false,
            }
    });
    if css_properties_supported {
        if matches!(
            &layer.content,
            QiCutLayerContent::Svg {
                svg,
                background_gradient: Some(_),
            } if qicut_validate_vector_svg(svg).is_err()
        ) {
            return false;
        }
        let animation = qicut_serialize_openfilm_css_property_animations_with_base(
            &layer.animations,
            0,
            duration_us,
            layer.visual.x_px,
            layer.visual.y_px,
            layer.visual.transform_3d.projection,
            &qicut_openfilm_composition_animation_asset_paths(layer),
        );
        animation.shorthand.is_some() && animation.diagnostics.is_empty()
    } else if let QiCutLayerContent::Svg {
        svg,
        background_gradient: None,
    } = &layer.content
        && layer.animations.len() == 1
        && layer.animations[0].property == QiCutAnimatedProperty::StrokeTrimPercent
    {
        QiCutVectorSvgTrimTemplate::new(svg).is_ok_and(|trim| {
            trim.all_strokes_trimmed()
                && trim.shared_dash_length().is_some()
                && trim.current_trim_percent().is_some()
                && {
                    let animation = qicut_serialize_openfilm_svg_trim_animation(
                        &layer.animations[0],
                        0,
                        duration_us,
                    );
                    animation.shorthand.is_some() && animation.diagnostics.is_empty()
                }
        })
    } else {
        false
    }
}

fn qicut_openfilm_composition_animation_asset_paths(
    layer: &QiCutLayer,
) -> BTreeMap<String, String> {
    layer
        .animations
        .iter()
        .filter(|track| track.property == QiCutAnimatedProperty::CustomMaskCss)
        .flat_map(|track| &track.keyframes)
        .filter_map(|keyframe| match &keyframe.value {
            qicut_project::QiCutValue::CustomMaskCss { value: Some(mask) } => Some(mask),
            _ => None,
        })
        .flat_map(|mask| &mask.image_asset_ids)
        .map(|asset_id| (asset_id.clone(), asset_id.clone()))
        .collect()
}

fn qicut_openfilm_composition_crop_is_supported(crop: qicut_project::QiCutCrop) -> bool {
    [
        crop.top_percent,
        crop.right_percent,
        crop.bottom_percent,
        crop.left_percent,
    ]
    .into_iter()
    .all(|percent| percent.is_finite() && (-100.0..=100.0).contains(&percent))
}

fn qicut_openfilm_composition_crop_is_empty(crop: qicut_project::QiCutCrop) -> bool {
    [
        crop.top_percent,
        crop.right_percent,
        crop.bottom_percent,
        crop.left_percent,
    ]
    .into_iter()
    .all(|percent| percent.abs() <= f64::EPSILON)
}

fn qicut_openfilm_composition_corner_radii_are_supported(
    radii: qicut_project::QiCutCornerRadii,
) -> bool {
    let corners = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ];
    corners
        .iter()
        .flat_map(|radius| [radius.x_percent, radius.y_percent])
        .all(|percent| percent.is_finite() && (0.0..=100.0).contains(&percent))
        && radii.top_left.x_percent + radii.top_right.x_percent <= 100.0 + 1e-9
        && radii.bottom_left.x_percent + radii.bottom_right.x_percent <= 100.0 + 1e-9
        && radii.top_left.y_percent + radii.bottom_left.y_percent <= 100.0 + 1e-9
        && radii.top_right.y_percent + radii.bottom_right.y_percent <= 100.0 + 1e-9
}

fn qicut_openfilm_composition_layer_mask_css(
    layer: &QiCutLayer,
    box_dimensions: (f64, f64),
) -> Option<Option<QiCutOpenFilmMaskCss>> {
    let visual = &layer.visual;
    if visual.custom_mask_css.is_some() {
        return Some(None);
    }
    if visual.mask.is_none() && visual.mask_fade.is_none() && visual.mask_stroke.is_none() {
        return Some(None);
    }
    if matches!(
        &layer.content,
        QiCutLayerContent::Shape {
            shape: QiCutShape::Line,
            ..
        }
    ) {
        return None;
    }
    let (width, height) = box_dimensions;
    match visual.mask.as_ref() {
        Some(mask) => {
            let css = match visual.mask_stroke.as_ref() {
                Some(stroke) => qicut_openfilm_mask_stroke_css(
                    mask,
                    visual.mask_fade.as_ref(),
                    stroke,
                    width,
                    height,
                ),
                None => {
                    qicut_openfilm_mask_css(mask, visual.mask_fade.as_ref(), Some(box_dimensions))
                }
            }?;
            Some(Some(css))
        }
        None => {
            if visual.mask_stroke.is_some() {
                return None;
            }
            let fade = visual
                .mask_fade
                .as_ref()
                .and_then(qicut_openfilm_mask_fade_css)?;
            Some(Some(QiCutOpenFilmMaskCss {
                mask_image: fade.mask_image,
                mask_composite: fade.mask_composite.map(str::to_owned),
                filter: None,
            }))
        }
    }
}

fn qicut_openfilm_composition_layer_box_dimensions(
    layer: &QiCutLayer,
    composition: &QiCutComposition,
) -> Option<(f64, f64)> {
    let width = layer
        .visual
        .width_px
        .map_or(f64::from(composition.width), f64::from);
    let mut height = layer
        .visual
        .height_px
        .map_or(f64::from(composition.height), f64::from);
    if matches!(
        &layer.content,
        QiCutLayerContent::Shape {
            shape: QiCutShape::Line,
            ..
        }
    ) {
        height = (height * 0.02).max(2.0);
    }
    (width.is_finite()
        && height.is_finite()
        && width > 0.0
        && height > 0.0
        && width <= 16_384.0
        && height <= 16_384.0)
        .then_some((width, height))
}

fn qicut_openfilm_composition_ellipse_radius_is_redundant(
    radii: qicut_project::QiCutCornerRadii,
) -> bool {
    [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ]
    .into_iter()
    .all(|radius| {
        (radius.x_percent - 50.0).abs() <= f64::EPSILON
            && (radius.y_percent - 50.0).abs() <= f64::EPSILON
    })
}

fn qicut_openfilm_composition_mask_asset_ids(
    project: &QiCutProject,
    mask: &qicut_project::QiCutCustomMaskCss,
) -> Option<Vec<String>> {
    let asset_paths = mask
        .image_asset_ids
        .iter()
        .map(|asset_id| (asset_id.clone(), asset_id.clone()))
        .collect::<BTreeMap<_, _>>();
    qicut_openfilm_custom_mask_image_url(mask, &asset_paths)?;
    for asset_id in &mask.image_asset_ids {
        let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
        if asset.kind != QiCutAssetKind::Image {
            return None;
        }
    }
    Some(mask.image_asset_ids.clone())
}

/// Return the media assets that a composition can keep editable in a static OpenFilm page.
/// `None` means that the composition needs rendering or a more capable page converter.
pub(super) fn qicut_openfilm_static_composition_asset_ids(
    project: &QiCutProject,
    composition_id: &str,
) -> Option<Vec<String>> {
    let composition = project
        .compositions
        .iter()
        .find(|composition| composition.id == composition_id)?;
    if composition.width == 0
        || composition.height == 0
        || composition.width > 16_384
        || composition.height > 16_384
        || composition.duration_us == 0
        || composition.timeline_sequence_id.is_some()
    {
        return None;
    }
    qicut_openfilm_composition_3d_projection(composition)?;

    let mut asset_ids = Vec::new();
    for layer in &composition.layers {
        let visual = &layer.visual;
        let animations_supported = qicut_openfilm_composition_layer_animations_are_supported(
            layer,
            composition.duration_us,
        );
        if !animations_supported
            || layer.text_animation.is_some()
            || !visual.x_px.is_finite()
            || !visual.y_px.is_finite()
            || visual.x_px.abs() > 1_000_000.0
            || visual.y_px.abs() > 1_000_000.0
            || !visual.rotation_deg.is_finite()
            || visual.rotation_deg.abs() > 36_000.0
            || !visual.opacity.is_finite()
            || !(0.0..=1.0).contains(&visual.opacity)
            || !visual.object_position.x_percent.is_finite()
            || !visual.object_position.y_percent.is_finite()
            || !(0.0..=100.0).contains(&visual.object_position.x_percent)
            || !(0.0..=100.0).contains(&visual.object_position.y_percent)
            || !visual.anchor.x_offset_px.is_finite()
            || !visual.anchor.y_offset_px.is_finite()
            || visual.anchor.x_offset_px.abs() > 65_536.0
            || visual.anchor.y_offset_px.abs() > 65_536.0
            || visual
                .width_px
                .is_some_and(|value| value == 0 || value > 16_384)
            || visual
                .height_px
                .is_some_and(|value| value == 0 || value > 16_384)
            || visual
                .text_insets_px
                .iter()
                .any(|inset| !inset.is_finite() || !(0.0..=16_384.0).contains(inset))
            || !visual.transform_3d.translate_z_px.is_finite()
            || visual.transform_3d.translate_z_px.abs() > 65_536.0
            || !visual.transform_3d.rotate_x_deg.is_finite()
            || visual.transform_3d.rotate_x_deg.abs() > 36_000.0
            || !visual.transform_3d.rotate_y_deg.is_finite()
            || visual.transform_3d.rotate_y_deg.abs() > 36_000.0
            || !qicut_openfilm_composition_crop_is_supported(visual.crop)
            || qicut_openfilm_composition_layer_box_dimensions(layer, composition)
                .and_then(|dimensions| qicut_openfilm_composition_layer_mask_css(layer, dimensions))
                .is_none()
            || visual.border_radius_percent.is_some_and(|radii| {
                !qicut_openfilm_composition_corner_radii_are_supported(radii)
                    || (matches!(
                        &layer.content,
                        QiCutLayerContent::Shape {
                            shape: QiCutShape::Ellipse,
                            ..
                        }
                    ) && !qicut_openfilm_composition_ellipse_radius_is_redundant(radii))
            })
            || !qicut_openfilm_page_effects_supported(&visual.effects)
        {
            return None;
        }

        if let Some(mask) = visual.custom_mask_css.as_ref() {
            asset_ids.extend(qicut_openfilm_composition_mask_asset_ids(project, mask)?);
        }
        for track in layer
            .animations
            .iter()
            .filter(|track| track.property == QiCutAnimatedProperty::CustomMaskCss)
        {
            for keyframe in &track.keyframes {
                if let qicut_project::QiCutValue::CustomMaskCss { value: Some(mask) } =
                    &keyframe.value
                {
                    asset_ids.extend(qicut_openfilm_composition_mask_asset_ids(project, mask)?);
                }
            }
        }

        match &layer.content {
            QiCutLayerContent::Text {
                text,
                font_family,
                font_size_px,
                line_height_px,
                letter_spacing_px,
                paragraph_spacing_px,
                text_outline_width_px,
                text_outline_color,
                text_shadows,
                font_weight: _,
                font_style: _,
                color,
                text_fill_color,
                text_gradient_fill,
                text_align: _,
                white_space: _,
                text_transform: _,
            } if text.len() <= 16_384
                && !text.contains('\0')
                && !font_family.is_empty()
                && font_family.len() <= 256
                && !font_family.chars().any(char::is_control)
                && font_size_px.is_finite()
                && (1.0..=4096.0).contains(font_size_px)
                && line_height_px.is_none_or(|height| {
                    height.is_finite() && (0.0..=16_384.0).contains(&height)
                })
                && letter_spacing_px.is_none_or(|spacing| {
                    spacing.is_finite() && (-64.0..=64.0).contains(&spacing)
                })
                && paragraph_spacing_px.is_none_or(|spacing| {
                    spacing.is_finite() && (0.0..=16_384.0).contains(&spacing)
                })
                && text_outline_width_px
                    .is_none_or(|width| width.is_finite() && (0.0..=64.0).contains(&width))
                && text_outline_color
                    .as_deref()
                    .is_none_or(qicut_openfilm_page_color_is_supported)
                && text_shadows.len() <= 8
                && text_shadows.iter().all(|shadow| {
                    shadow.offset_x_px.is_finite()
                        && (-64.0..=64.0).contains(&shadow.offset_x_px)
                        && shadow.offset_y_px.is_finite()
                        && (-64.0..=64.0).contains(&shadow.offset_y_px)
                        && shadow.blur_radius_px.is_finite()
                        && (0.0..=64.0).contains(&shadow.blur_radius_px)
                        && qicut_openfilm_page_color_is_supported(&shadow.color)
                })
                && qicut_openfilm_page_color_is_supported(color)
                && text_fill_color
                    .as_deref()
                    .is_none_or(qicut_openfilm_page_color_is_supported)
                && text_gradient_fill
                    .as_deref()
                    .is_none_or(qicut_openfilm_page_gradient_fill_is_supported)
                && !(text_fill_color.is_some() && text_gradient_fill.is_some()) => {}
            QiCutLayerContent::Particles { field }
                if composition.layers.len() == 1
                    && layer.visual == Default::default()
                    && field.validate().is_ok() => {}
            QiCutLayerContent::Shape { fill, .. }
                if qicut_openfilm_page_color_is_supported(fill) => {}
            QiCutLayerContent::Asset { asset_id } => {
                let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
                if asset.kind != QiCutAssetKind::Image {
                    return None;
                }
                asset_ids.push(asset_id.clone());
            }
            QiCutLayerContent::Svg { svg, .. } => {
                qicut_validate_vector_svg(svg).ok()?;
                if visual.fit != QiCutObjectFit::Contain
                    || visual.object_position != Default::default()
                    || !qicut_openfilm_svg_page_geometry_supported(svg)
                {
                    return None;
                }
                if let QiCutLayerContent::Svg {
                    background_gradient: Some(fill),
                    ..
                } = &layer.content
                {
                    if !qicut_openfilm_page_gradient_fill_is_supported(fill) {
                        return None;
                    }
                    if !qicut_vector_svg_css_background_gradient_matches(svg, fill) {
                        return None;
                    }
                }
                if layer.animations.is_empty() {
                    continue;
                }
            }
            QiCutLayerContent::Composition { .. } | QiCutLayerContent::Particles { .. } => {
                return None;
            }
            _ => return None,
        }
    }
    asset_ids.sort();
    asset_ids.dedup();
    Some(asset_ids)
}

pub(super) fn qicut_openfilm_static_composition_page_estimated_bytes(
    project: &QiCutProject,
    composition_id: &str,
) -> Option<usize> {
    qicut_openfilm_static_composition_asset_ids(project, composition_id)?;
    let composition = project
        .compositions
        .iter()
        .find(|composition| composition.id == composition_id)?;
    let mut estimated_bytes = 512_usize;
    for layer in &composition.layers {
        let mut content_bytes = match &layer.content {
            QiCutLayerContent::Text {
                text,
                font_family,
                paragraph_spacing_px,
                text_gradient_fill,
                ..
            } => {
                let paragraphs_enabled = paragraph_spacing_px.is_some_and(|spacing| spacing > 0.0);
                let text_copies = if paragraphs_enabled { 10 } else { 5 };
                let paragraph_markup_bytes = if paragraphs_enabled {
                    text.bytes()
                        .filter(|byte| *byte == b'\n')
                        .count()
                        .saturating_add(1)
                        .saturating_mul(256)
                } else {
                    0
                };
                let mut bytes = text
                    .len()
                    .saturating_mul(text_copies)
                    .saturating_add(font_family.len().saturating_mul(2))
                    .saturating_add(paragraph_markup_bytes);
                if let Some(fill) = text_gradient_fill {
                    let animated_stop_indices = layer
                        .animations
                        .iter()
                        .filter_map(|track| match track.property {
                            QiCutAnimatedProperty::TextGradientStopColorAt { index } => Some(index),
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>();
                    bytes = bytes.saturating_add(
                        qicut_openfilm_page_gradient_image_with_stop_properties(
                            fill,
                            &animated_stop_indices,
                        )?
                        .len(),
                    );
                    for stop_index in &animated_stop_indices {
                        bytes = bytes
                            .saturating_add(
                                qicut_openfilm_gradient_stop_css_property(*stop_index)?.len(),
                            )
                            .saturating_add(fill.stops.get(usize::from(*stop_index))?.color.len())
                            .saturating_add(1);
                    }
                }
                bytes
            }
            QiCutLayerContent::Shape { fill, .. } => fill.len().saturating_mul(6),
            QiCutLayerContent::Asset { .. } => 512,
            QiCutLayerContent::Svg {
                svg,
                background_gradient,
            } => {
                let mut bytes = qicut_openfilm_svg_prepare_page_markup(svg, 0, "")
                    .ok()?
                    .len();
                if let Some(fill) = background_gradient {
                    let animated_stop_indices = layer
                        .animations
                        .iter()
                        .filter_map(|track| match track.property {
                            QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
                                Some(index)
                            }
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>();
                    bytes = bytes.saturating_add(
                        qicut_openfilm_page_gradient_image_with_stop_properties(
                            fill,
                            &animated_stop_indices,
                        )?
                        .len(),
                    );
                    for stop_index in &animated_stop_indices {
                        bytes = bytes
                            .saturating_add(
                                qicut_openfilm_gradient_stop_css_property(*stop_index)?.len(),
                            )
                            .saturating_add(fill.stops.get(usize::from(*stop_index))?.color.len())
                            .saturating_add(1);
                    }
                } else if let Some(track) = layer
                    .animations
                    .iter()
                    .find(|track| track.property == QiCutAnimatedProperty::StrokeTrimPercent)
                {
                    let animation = qicut_serialize_openfilm_svg_trim_animation(
                        track,
                        0,
                        composition.duration_us,
                    );
                    if !animation.diagnostics.is_empty() {
                        return None;
                    }
                    let shorthand = animation.shorthand.as_deref()?;
                    bytes = bytes
                        .saturating_add(shorthand.len())
                        .saturating_add(animation.keyframes.iter().map(String::len).sum::<usize>());
                    if let Some(dash_length) = qicut_vector_svg_stroke_trim_dash_length(svg) {
                        bytes = bytes.saturating_add(
                            qicut_openfilm_svg_trim_selector_css(0, dash_length).len(),
                        );
                    }
                } else if layer.animations.iter().any(|track| {
                    matches!(
                        track.property,
                        QiCutAnimatedProperty::BackgroundImagePosition
                            | QiCutAnimatedProperty::BackgroundImageSize
                    )
                }) {
                    bytes = bytes.saturating_add(svg.len().saturating_mul(2));
                }
                bytes
            }
            QiCutLayerContent::Particles { field } => serde_json::to_string(field)
                .ok()?
                .len()
                .saturating_mul(2)
                .saturating_add(2048),
            QiCutLayerContent::Composition { .. } => {
                return None;
            }
        };
        let css_animation_tracks = layer
            .animations
            .iter()
            .filter(|track| track.property != QiCutAnimatedProperty::StrokeTrimPercent)
            .cloned()
            .collect::<Vec<_>>();
        if !css_animation_tracks.is_empty() {
            let animation = qicut_serialize_openfilm_css_property_animations_with_base(
                &css_animation_tracks,
                0,
                composition.duration_us,
                layer.visual.x_px,
                layer.visual.y_px,
                layer.visual.transform_3d.projection,
                &qicut_openfilm_composition_animation_asset_paths(layer),
            );
            if !animation.diagnostics.is_empty() {
                return None;
            }
            content_bytes = content_bytes
                .saturating_add(animation.shorthand.as_deref()?.len())
                .saturating_add(animation.keyframes.iter().map(String::len).sum::<usize>());
        }
        let mask_bytes = layer.visual.custom_mask_css.as_ref().map_or(0, |mask| {
            mask.image.len()
                + mask.composite.as_ref().map_or(0, String::len)
                + mask.mode.as_ref().map_or(0, String::len)
                + mask.size.as_ref().map_or(0, String::len)
                + mask.position.as_ref().map_or(0, String::len)
                + mask.repeat.as_ref().map_or(0, String::len)
                + mask.origin.as_ref().map_or(0, String::len)
                + mask.clip.as_ref().map_or(0, String::len)
        });
        let geometry_mask_bytes =
            qicut_openfilm_composition_layer_box_dimensions(layer, composition)
                .and_then(|dimensions| {
                    qicut_openfilm_composition_layer_mask_css(layer, dimensions)
                })?
                .map_or(0, |mask| {
                    mask.mask_image.len()
                        + mask.mask_composite.as_ref().map_or(0, String::len)
                        + mask.filter.as_ref().map_or(0, String::len)
                });
        estimated_bytes = estimated_bytes
            .saturating_add(2_048)
            .saturating_add(content_bytes);
        estimated_bytes = estimated_bytes
            .saturating_add(mask_bytes)
            .saturating_add(geometry_mask_bytes);
        if estimated_bytes > QICUT_OPENFILM_PAGE_MAX_BYTES {
            return None;
        }
    }
    Some(estimated_bytes)
}

/// Serialize one supported static composition without executable page code.
pub(super) fn qicut_openfilm_static_composition_page(
    project: &QiCutProject,
    composition: &QiCutComposition,
    asset_paths: &std::collections::BTreeMap<String, String>,
    lut_paths: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    qicut_openfilm_static_composition_asset_ids(project, &composition.id)?;
    let page_projection = qicut_openfilm_composition_3d_projection(composition)?;
    let camera_style = match page_projection {
        QiCutOpenFilmCompositionProjection::Perspective => format!(
            "body{{perspective:{}px;perspective-origin:50% 50%}}",
            qicut_openfilm_page_number(f64::from(composition.width) * 1.38889)
        ),
        QiCutOpenFilmCompositionProjection::Orthographic
        | QiCutOpenFilmCompositionProjection::Flat => String::new(),
    };

    let mut page = format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width={}, height={}\">\n<style>html,body{{margin:0;padding:0;width:{}px;height:{}px;overflow:hidden;background:transparent}}{camera_style}</style>\n</head>\n<body>\n",
        composition.width, composition.height, composition.width, composition.height,
    );
    let mut animation_styles = Vec::new();
    for (index, layer) in composition.layers.iter().enumerate() {
        let visual = &layer.visual;
        let x_px = visual.x_px;
        let mut y_px = visual.y_px;
        let width_px = visual
            .width_px
            .map_or(f64::from(composition.width), f64::from);
        let mut height_px = visual
            .height_px
            .map_or(f64::from(composition.height), f64::from);
        if matches!(
            &layer.content,
            QiCutLayerContent::Shape {
                shape: QiCutShape::Line,
                ..
            }
        ) {
            let line_height = (height_px * 0.02).max(2.0);
            y_px += (height_px - line_height) / 2.0;
            height_px = line_height;
        }
        let layer_mask_css =
            qicut_openfilm_composition_layer_mask_css(layer, (width_px, height_px))?;

        let mut styles = vec![
            "position:absolute".to_owned(),
            format!("left:{}px", qicut_openfilm_page_number(x_px)),
            format!("top:{}px", qicut_openfilm_page_number(y_px)),
            format!("width:{}px", qicut_openfilm_page_number(width_px)),
            format!("height:{}px", qicut_openfilm_page_number(height_px)),
        ];
        let has_3d_transform = qicut_openfilm_composition_layer_uses_3d_transform(layer);
        if has_3d_transform
            || visual.anchor.x_offset_px.abs() > f64::EPSILON
            || visual.anchor.y_offset_px.abs() > f64::EPSILON
        {
            styles.push(format!(
                "transform-origin:{}px {}px",
                qicut_openfilm_page_number(width_px / 2.0 + visual.anchor.x_offset_px),
                qicut_openfilm_page_number(height_px / 2.0 + visual.anchor.y_offset_px),
            ));
        }
        if has_3d_transform {
            let has_local_perspective = visual.transform_3d.perspective_strength > f64::EPSILON
                || layer.animations.iter().any(|track| {
                    !track.keyframes.is_empty()
                        && track.property == QiCutAnimatedProperty::PerspectiveStrength
                });
            if has_local_perspective {
                if visual.transform_3d.perspective_strength > f64::EPSILON {
                    styles.push(format!(
                        "--fx-perspective-strength:{}",
                        qicut_openfilm_page_number(-visual.transform_3d.perspective_strength)
                    ));
                }
                if visual.transform_3d.translate_z_px.abs() > f64::EPSILON {
                    styles.push(format!(
                        "--fx-z:{}px",
                        qicut_openfilm_page_number(visual.transform_3d.translate_z_px)
                    ));
                }
                if visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON {
                    styles.push(format!(
                        "--fx-rx:{}deg",
                        qicut_openfilm_page_number(visual.transform_3d.rotate_x_deg)
                    ));
                }
                if visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON {
                    styles.push(format!(
                        "--fx-ry:{}deg",
                        qicut_openfilm_page_number(visual.transform_3d.rotate_y_deg)
                    ));
                }
                styles.push(format!(
                    "transform:{QICUT_OPENFILM_LOCAL_PERSPECTIVE_TRANSFORM_CSS}"
                ));
            } else {
                match visual.transform_3d.projection {
                    QiCutTransformProjection::Perspective => {
                        if visual.transform_3d.translate_z_px.abs() > f64::EPSILON {
                            styles.push(format!(
                                "--fx-z:{}px",
                                qicut_openfilm_page_number(visual.transform_3d.translate_z_px)
                            ));
                        }
                        if visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON {
                            styles.push(format!(
                                "--fx-rx:{}deg",
                                qicut_openfilm_page_number(visual.transform_3d.rotate_x_deg)
                            ));
                        }
                        if visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON {
                            styles.push(format!(
                                "--fx-ry:{}deg",
                                qicut_openfilm_page_number(visual.transform_3d.rotate_y_deg)
                            ));
                        }
                        styles.push(format!("transform:{QICUT_OPENFILM_PAGE_3D_TRANSFORM_CSS}"));
                    }
                    QiCutTransformProjection::Orthographic => {
                        if visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON {
                            styles.push(format!(
                                "rotate:x {}deg",
                                qicut_openfilm_page_number(visual.transform_3d.rotate_x_deg)
                            ));
                        } else if visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON {
                            styles.push(format!(
                                "rotate:y {}deg",
                                qicut_openfilm_page_number(visual.transform_3d.rotate_y_deg)
                            ));
                        }
                    }
                }
            }
        }
        if visual.opacity < 1.0 {
            styles.push(format!(
                "opacity:{}",
                qicut_openfilm_page_number(visual.opacity)
            ));
        }
        if !qicut_openfilm_composition_crop_is_empty(visual.crop) {
            styles.push(format!(
                "clip-path:inset({}% {}% {}% {}%)",
                qicut_openfilm_page_number(visual.crop.top_percent),
                qicut_openfilm_page_number(visual.crop.right_percent),
                qicut_openfilm_page_number(visual.crop.bottom_percent),
                qicut_openfilm_page_number(visual.crop.left_percent),
            ));
        }
        if let Some(radii) = visual.border_radius_percent {
            let x = [
                radii.top_left.x_percent,
                radii.top_right.x_percent,
                radii.bottom_right.x_percent,
                radii.bottom_left.x_percent,
            ];
            let y = [
                radii.top_left.y_percent,
                radii.top_right.y_percent,
                radii.bottom_right.y_percent,
                radii.bottom_left.y_percent,
            ];
            styles.push(format!(
                "border-radius:{}% {}% {}% {}% / {}% {}% {}% {}%",
                qicut_openfilm_page_number(x[0]),
                qicut_openfilm_page_number(x[1]),
                qicut_openfilm_page_number(x[2]),
                qicut_openfilm_page_number(x[3]),
                qicut_openfilm_page_number(y[0]),
                qicut_openfilm_page_number(y[1]),
                qicut_openfilm_page_number(y[2]),
                qicut_openfilm_page_number(y[3]),
            ));
            styles.push("overflow:hidden".to_owned());
        }
        if let Some(mask_css) = layer_mask_css.as_ref() {
            styles.push(format!("mask-image:{}", mask_css.mask_image));
            if let Some(composite) = mask_css.mask_composite.as_ref() {
                styles.push(format!("mask-composite:{composite}"));
            }
        }
        if visual.blend_mode != Default::default() {
            styles.push(format!("mix-blend-mode:{}", visual.blend_mode.as_css_str()));
        }
        if visual.rotation_deg.abs() > f64::EPSILON {
            styles.push(format!(
                "rotate:{}deg",
                qicut_openfilm_page_number(visual.rotation_deg)
            ));
        }
        let lut_chain = qicut_openfilm_page_lut_chain(&visual.effects, lut_paths)?;
        if !lut_chain.is_empty() {
            styles.push(format!("--of-lut:{lut_chain}"));
        }
        let css_effects = visual
            .effects
            .iter()
            .filter(|effect| !matches!(effect, QiCutEffect::Lut3d { .. }))
            .cloned()
            .collect::<Vec<_>>();
        let mut css_filter = qicut_openfilm_page_filter(&css_effects, &layer.animations)?;
        if let Some(mask_filter) = layer_mask_css
            .as_ref()
            .and_then(|mask| mask.filter.as_deref())
        {
            if !css_filter.is_empty() {
                css_filter.push(' ');
            }
            css_filter.push_str(mask_filter);
        }
        if !css_filter.is_empty() {
            styles.push(format!("filter:{css_filter}"));
        }
        if let Some(css_box_shadow) = qicut_openfilm_page_box_shadow(&visual.effects)? {
            styles.push(format!("box-shadow:{css_box_shadow}"));
        }
        let layer_css_animation_tracks = layer
            .animations
            .iter()
            .filter(|track| track.property != QiCutAnimatedProperty::StrokeTrimPercent)
            .cloned()
            .collect::<Vec<_>>();
        if !layer_css_animation_tracks.is_empty() {
            let animation = qicut_serialize_openfilm_css_property_animations_with_base(
                &layer_css_animation_tracks,
                index,
                composition.duration_us,
                x_px,
                y_px,
                visual.transform_3d.projection,
                asset_paths,
            );
            if !animation.diagnostics.is_empty() {
                return None;
            }
            styles.push(format!("animation:{}", animation.shorthand.as_deref()?));
            animation_styles.extend(animation.keyframes);
        }
        if let Some(custom_mask_css) = visual.custom_mask_css.as_ref() {
            let mut mask_declarations = Vec::new();
            qicut_openfilm_append_custom_mask_css(
                &mut mask_declarations,
                custom_mask_css,
                asset_paths,
            );
            styles.extend(mask_declarations);
        }
        if let QiCutLayerContent::Svg {
            svg,
            background_gradient,
        } = &layer.content
        {
            if let Some(fill) = background_gradient {
                let gradient_tracks = layer
                    .animations
                    .iter()
                    .filter(|track| {
                        matches!(
                            track.property,
                            QiCutAnimatedProperty::BackgroundGradientPosition
                                | QiCutAnimatedProperty::BackgroundGradientSize
                                | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                        )
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let animated_stop_indices = gradient_tracks
                    .iter()
                    .filter_map(|track| match track.property {
                        QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
                            Some(index)
                        }
                        _ => None,
                    })
                    .collect::<BTreeSet<_>>();
                styles.push(format!(
                    "background-image:{}",
                    qicut_openfilm_page_gradient_image_with_stop_properties(
                        fill,
                        &animated_stop_indices
                    )?
                ));
                for stop_index in &animated_stop_indices {
                    let stop = fill.stops.get(usize::from(*stop_index))?;
                    let property = qicut_openfilm_gradient_stop_css_property(*stop_index)?;
                    styles.push(format!("{property}:{}", stop.color));
                }
                styles.push(format!(
                    "background-size:{}% {}%",
                    qicut_openfilm_page_number(fill.size_width_percent),
                    qicut_openfilm_page_number(fill.size_height_percent)
                ));
                styles.push(format!(
                    "background-position:{}% {}%",
                    qicut_openfilm_page_number(fill.position_x_percent),
                    qicut_openfilm_page_number(fill.position_y_percent)
                ));
            } else if let Some(track) = layer
                .animations
                .iter()
                .find(|track| track.property == QiCutAnimatedProperty::StrokeTrimPercent)
            {
                let trim = QiCutVectorSvgTrimTemplate::new(svg).ok()?;
                let dash_length = trim.shared_dash_length()?;
                let trim_percent = trim.current_trim_percent()?;
                let animation = qicut_serialize_openfilm_svg_trim_animation(
                    track,
                    index,
                    composition.duration_us,
                );
                if !animation.diagnostics.is_empty() {
                    return None;
                }
                styles.push(format!(
                    "--fx-trim:{}",
                    qicut_openfilm_page_number(trim_percent)
                ));
                styles.push(format!("animation:{}", animation.shorthand.as_deref()?));
                animation_styles.push(qicut_openfilm_svg_trim_selector_css(index, dash_length));
                animation_styles.extend(animation.keyframes);
            }
        }
        if let Some(custom_mask_css) = visual.custom_mask_css.as_ref() {
            let mut mask_declarations = Vec::new();
            qicut_openfilm_append_custom_mask_css(
                &mut mask_declarations,
                custom_mask_css,
                asset_paths,
            );
            styles.extend(mask_declarations);
        }

        match &layer.content {
            QiCutLayerContent::Text {
                text,
                font_family,
                font_size_px,
                line_height_px,
                letter_spacing_px,
                paragraph_spacing_px,
                text_outline_width_px,
                text_outline_color,
                text_shadows,
                font_weight,
                font_style,
                color,
                text_fill_color,
                text_gradient_fill,
                text_align,
                white_space,
                text_transform,
            } => {
                if visual.text_insets_px != [0.0; 4] {
                    let [top, right, bottom, left] = visual.text_insets_px;
                    styles.push("box-sizing:border-box".to_owned());
                    styles.push(format!(
                        "padding:{}px {}px {}px {}px",
                        qicut_openfilm_page_number(top),
                        qicut_openfilm_page_number(right),
                        qicut_openfilm_page_number(bottom),
                        qicut_openfilm_page_number(left),
                    ));
                }
                styles.push(format!(
                    "font-family:'{}'",
                    qicut_openfilm_css_string(font_family)
                ));
                styles.push(format!(
                    "font-size:{}px",
                    qicut_openfilm_page_number(*font_size_px)
                ));
                if let Some(line_height_px) = line_height_px {
                    styles.push(format!(
                        "line-height:{}px",
                        qicut_openfilm_page_number(*line_height_px)
                    ));
                } else if paragraph_spacing_px.is_some_and(|spacing| spacing > 0.0) {
                    styles.push(format!(
                        "line-height:{}px",
                        qicut_openfilm_page_number(*font_size_px * 1.2)
                    ));
                }
                if let Some(letter_spacing_px) = letter_spacing_px {
                    styles.push(format!(
                        "letter-spacing:{}px",
                        qicut_openfilm_page_number(*letter_spacing_px)
                    ));
                }
                if let Some(text_outline_width_px) = text_outline_width_px
                    && *text_outline_width_px > 0.0
                {
                    styles.push(format!(
                        "-webkit-text-stroke:{}px {}",
                        qicut_openfilm_page_number(*text_outline_width_px),
                        text_outline_color.as_deref().unwrap_or(color)
                    ));
                    styles.push("paint-order:stroke fill".to_owned());
                }
                if !text_shadows.is_empty() {
                    let shadows = text_shadows
                        .iter()
                        .map(|shadow| {
                            format!(
                                "{}px {}px {}px {}",
                                qicut_openfilm_page_number(shadow.offset_x_px),
                                qicut_openfilm_page_number(shadow.offset_y_px),
                                qicut_openfilm_page_number(shadow.blur_radius_px),
                                shadow.color
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    styles.push(format!("text-shadow:{shadows}"));
                }
                styles.push(format!(
                    "font-weight:{}",
                    qicut_openfilm_page_number(*font_weight)
                ));
                let font_style = match font_style {
                    QiCutFontStyle::Normal => "normal",
                    QiCutFontStyle::Italic => "italic",
                    QiCutFontStyle::Oblique => "oblique",
                };
                styles.push(format!("font-style:{font_style}"));
                if let Some(gradient) = text_gradient_fill {
                    let animated_stop_indices = layer
                        .animations
                        .iter()
                        .filter_map(|track| match track.property {
                            QiCutAnimatedProperty::TextGradientStopColorAt { index } => Some(index),
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>();
                    let image = qicut_openfilm_page_gradient_image_with_stop_properties(
                        gradient,
                        &animated_stop_indices,
                    )?;
                    styles.push(format!("background-image:{image}"));
                    for stop_index in &animated_stop_indices {
                        let stop = gradient.stops.get(usize::from(*stop_index))?;
                        let property = qicut_openfilm_gradient_stop_css_property(*stop_index)?;
                        styles.push(format!("{property}:{}", stop.color));
                    }
                    if gradient.size_width_percent != 100.0 || gradient.size_height_percent != 100.0
                    {
                        styles.push(format!(
                            "background-size:{}% {}%",
                            qicut_openfilm_page_number(gradient.size_width_percent),
                            qicut_openfilm_page_number(gradient.size_height_percent)
                        ));
                    }
                    if gradient.position_x_percent != 0.0 || gradient.position_y_percent != 0.0 {
                        styles.push(format!(
                            "background-position:{}% {}%",
                            qicut_openfilm_page_number(gradient.position_x_percent),
                            qicut_openfilm_page_number(gradient.position_y_percent)
                        ));
                    }
                    styles.push("color:transparent".to_owned());
                    styles.push("-webkit-text-fill-color:transparent".to_owned());
                    styles.push("background-clip:text".to_owned());
                    styles.push("-webkit-background-clip:text".to_owned());
                } else {
                    styles.push(format!("color:{color}"));
                    if let Some(text_fill_color) = text_fill_color {
                        styles.push(format!("-webkit-text-fill-color:{text_fill_color}"));
                    }
                }
                let text_align = match text_align {
                    QiCutTextAlign::Left => "left",
                    QiCutTextAlign::Center => "center",
                    QiCutTextAlign::Right => "right",
                };
                styles.push(format!("text-align:{text_align}"));
                let text_transform = match text_transform {
                    QiCutTextTransform::None => "none",
                    QiCutTextTransform::Capitalize => "capitalize",
                    QiCutTextTransform::Uppercase => "uppercase",
                    QiCutTextTransform::Lowercase => "lowercase",
                };
                styles.push(format!("text-transform:{text_transform}"));
                styles.push(format!("white-space:{}", white_space.css_name()));
                let paragraph_spacing = paragraph_spacing_px.unwrap_or(0.0);
                let (paragraph_markup, paragraph_attributes) = if paragraph_spacing > 0.0 {
                    let line_height = line_height_px.unwrap_or(*font_size_px * 1.2);
                    (
                        qicut_openfilm_text_paragraph_markup(
                            text,
                            line_height,
                            paragraph_spacing,
                            *white_space,
                        ),
                        format!(
                            " data-qicut-text=\"{}\" data-qicut-paragraph-spacing-px=\"{}\"{}",
                            qicut_openfilm_page_escape_attribute(text),
                            qicut_openfilm_page_number(paragraph_spacing),
                            if line_height_px.is_none() {
                                " data-qicut-line-height-default=\"true\""
                            } else {
                                ""
                            }
                        ),
                    )
                } else {
                    (qicut_openfilm_page_escape_text(text), String::new())
                };
                page.push_str(&format!(
                    "<div id=\"qicut-layer-{index:04}\"{paragraph_attributes} style=\"{}\">{paragraph_markup}</div>\n",
                    qicut_openfilm_page_escape_attribute(&styles.join(";"))
                ));
            }
            QiCutLayerContent::Shape { shape, fill } => {
                styles.push(format!("background-color:{fill}"));
                if *shape == QiCutShape::Ellipse {
                    styles.push("border-radius:50%".to_owned());
                }
                page.push_str(&format!(
                    "<div id=\"qicut-layer-{index:04}\" style=\"{}\"></div>\n",
                    qicut_openfilm_page_escape_attribute(&styles.join(";"))
                ));
            }
            QiCutLayerContent::Asset { asset_id } => {
                let relative_path = asset_paths.get(asset_id)?;
                if !relative_path.starts_with("media/")
                    || relative_path.contains('\\')
                    || relative_path.contains(':')
                    || relative_path
                        .split('/')
                        .any(|part| part.is_empty() || matches!(part, "." | ".."))
                {
                    return None;
                }
                let background_size = match visual.fit {
                    qicut_project::QiCutObjectFit::Contain => "contain",
                    qicut_project::QiCutObjectFit::Cover => "cover",
                    qicut_project::QiCutObjectFit::Fill => "100% 100%",
                };
                styles.push(format!(
                    "background-image:url('{}')",
                    qicut_openfilm_css_string(relative_path)
                ));
                styles.push("background-repeat:no-repeat".to_owned());
                styles.push(format!("background-size:{background_size}"));
                styles.push(format!(
                    "background-position:{}% {}%",
                    qicut_openfilm_number(visual.object_position.x_percent),
                    qicut_openfilm_number(visual.object_position.y_percent)
                ));
                page.push_str(&format!(
                    "<div id=\"qicut-layer-{index:04}\" style=\"{}\"></div>\n",
                    qicut_openfilm_page_escape_attribute(&styles.join(";"))
                ));
            }
            QiCutLayerContent::Particles { field } => {
                let json = serde_json::to_string(field).ok()?;
                page.push_str(&format!(
                    "<canvas id=\"qicut-particles\" width=\"{}\" height=\"{}\"></canvas>\n",
                    field.width, field.height
                ));
                page.push_str(&format!(r#"<script>const qicutParticleField = {json};
window.film = {{ duration: {}, width: {}, height: {}, frame(t) {{
const f=qicutParticleField, c=document.getElementById("qicut-particles").getContext("2d");
c.clearRect(0,0,f.width,f.height); c.fillStyle=f.color;
const ramp=(v,s)=>s>0?Math.max(0,Math.min(1,v/s)):1;
const alpha=ramp(t,f.fade_in_seconds)*ramp((f.fade_end_seconds??{})-t,f.fade_out_seconds);
for(const p of f.particles) {{ const q=((p.y+t*p.fall_per_second)%1+1)%1; let x=p.x*f.width+Math.sin(t*f.sway_frequency+p.phase)*p.sway_px+q*(p.drift_x_px_per_cycle||0);
if(f.wrap_x) x=((x%f.width)+f.width)%f.width;
const baseY=f.vertical_range_px?f.vertical_range_px[0]+q*f.vertical_range_px[1]:q*(f.height+2*f.vertical_padding_px)-f.vertical_padding_px;
const wave=ws=>(ws||[]).reduce((a,w)=>a+w.amplitude_px*Math.sin(t*w.frequency+w.phase),0);
const y=baseY+wave(p.wander?.y); x+=wave(p.wander?.x);
let pulse=1; if(p.pulse) {{ const z=p.pulse, v=((t*z.frequency+z.phase)%1+1)%1; const k=v<z.rise?Math.sin(v/z.rise*Math.PI/2):v<z.end?Math.pow(Math.cos((v-z.rise)/(z.end-z.rise)*Math.PI/2),2):0; pulse=z.floor+(1-z.floor)*k; }}
c.globalAlpha=p.opacity*alpha*pulse; c.filter=p.blur_sigma_px>0?"blur("+p.blur_sigma_px+"px)":"none";
if(p.glow) {{ const g=c.createRadialGradient(x,y,0,x,y,p.glow.radius_px); g.addColorStop(0,p.glow.color); g.addColorStop(0.18,p.glow.color+"d9"); g.addColorStop(0.45,p.glow.color+"38"); g.addColorStop(1,p.glow.color+"00"); c.save(); c.globalCompositeOperation=p.glow.additive?"lighter":"source-over"; c.fillStyle=g; c.fillRect(x-p.glow.radius_px,y-p.glow.radius_px,2*p.glow.radius_px,2*p.glow.radius_px); c.restore(); }}
else if(p.streak) {{ c.save(); c.translate(x,y); c.rotate(p.streak.rotation_deg*Math.PI/180); const g=c.createLinearGradient(0,-p.streak.height_px/2,0,p.streak.height_px/2); g.addColorStop(0,"transparent"); g.addColorStop(1,f.color); c.fillStyle=g; c.fillRect(-p.streak.width_px/2,-p.streak.height_px/2,p.streak.width_px,p.streak.height_px); c.restore(); }} else {{ c.fillStyle=f.color; c.beginPath(); c.arc(x,y,p.radius_px,0,Math.PI*2); c.fill(); }} }}
c.globalAlpha=1; c.filter="none"; }} }};</script>
"#, composition.duration_us as f64 / 1_000_000.0, field.width, field.height, composition.duration_us as f64 / 1_000_000.0));
            }
            QiCutLayerContent::Svg {
                svg,
                background_gradient,
            } => {
                if background_gradient.is_some() {
                    page.push_str(&format!(
                        "<div id=\"qicut-page-layer-{index:04}\" style=\"{}\"></div>\n",
                        qicut_openfilm_page_escape_attribute(&styles.join(";"))
                    ));
                } else if layer.animations.iter().any(|track| {
                    matches!(
                        track.property,
                        QiCutAnimatedProperty::BackgroundImagePosition
                            | QiCutAnimatedProperty::BackgroundImageSize
                    )
                }) {
                    let image = STANDARD.encode(svg.as_bytes());
                    styles.push(format!(
                        "background-image:url('data:image/svg+xml;base64,{image}')"
                    ));
                    styles.push("background-repeat:no-repeat".to_owned());
                    let background_size = match visual.fit {
                        QiCutObjectFit::Contain => "contain",
                        QiCutObjectFit::Cover => "cover",
                        QiCutObjectFit::Fill => "100% 100%",
                    };
                    styles.push(format!("background-size:{background_size}"));
                    styles.push(format!(
                        "background-position:{}% {}%",
                        qicut_openfilm_number(visual.object_position.x_percent),
                        qicut_openfilm_number(visual.object_position.y_percent)
                    ));
                    page.push_str(&format!(
                        "<div id=\"qicut-page-layer-{index:04}\" style=\"{}\"></div>\n",
                        qicut_openfilm_page_escape_attribute(&styles.join(";"))
                    ));
                } else {
                    let markup =
                        qicut_openfilm_svg_prepare_page_markup(svg, index, &styles.join(";"))
                            .ok()?;
                    page.push_str(&markup);
                    page.push('\n');
                }
            }
            QiCutLayerContent::Composition { .. } => {
                return None;
            }
        }
        if page.len() > QICUT_OPENFILM_PAGE_MAX_BYTES {
            return None;
        }
    }
    if !animation_styles.is_empty() {
        page.push_str("<style>\n");
        let mut registered_properties = BTreeSet::new();
        for style in animation_styles {
            if style.starts_with("@property ") && !registered_properties.insert(style.clone()) {
                continue;
            }
            page.push_str(&style);
        }
        page.push_str("</style>\n");
    }
    page.push_str("</body>\n</html>\n");
    (page.len() <= QICUT_OPENFILM_PAGE_MAX_BYTES).then_some(page)
}

fn qicut_openfilm_svg_trim_selector_css(layer_index: usize, dash_length: f64) -> String {
    let dash_length = qicut_openfilm_page_number(dash_length);
    format!(
        "#qicut-page-layer-{layer_index:04} path,\n#qicut-page-layer-{layer_index:04} rect,\n#qicut-page-layer-{layer_index:04} circle,\n#qicut-page-layer-{layer_index:04} ellipse,\n#qicut-page-layer-{layer_index:04} line,\n#qicut-page-layer-{layer_index:04} polyline,\n#qicut-page-layer-{layer_index:04} polygon {{ stroke-dasharray:{dash_length}px; stroke-dashoffset:calc({dash_length}px * (1 - var(--fx-trim, 100) / 100)); }}\n"
    )
}

fn qicut_openfilm_page_color_is_supported(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    !color.is_empty() && color.len() <= 32 && color.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn qicut_openfilm_page_gradient_fill_is_supported(
    gradient: &qicut_project::QiCutTextGradientFill,
) -> bool {
    (0.0..=360.0).contains(&gradient.angle_deg)
        && gradient.angle_deg.is_finite()
        && (0.01..=10_000.0).contains(&gradient.size_width_percent)
        && gradient.size_width_percent.is_finite()
        && (0.01..=10_000.0).contains(&gradient.size_height_percent)
        && gradient.size_height_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.position_x_percent)
        && gradient.position_x_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.position_y_percent)
        && gradient.position_y_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.center_x_percent)
        && gradient.center_x_percent.is_finite()
        && (-10_000.0..=10_000.0).contains(&gradient.center_y_percent)
        && gradient.center_y_percent.is_finite()
        && gradient.radial_radius_x_percent.is_some() == gradient.radial_radius_y_percent.is_some()
        && (gradient.radial_radius_x_percent.is_none()
            || (gradient.kind == qicut_project::QiCutTextGradientKind::Radial
                && gradient.radial_shape == qicut_project::QiCutTextGradientRadialShape::Ellipse))
        && gradient
            .radial_radius_x_percent
            .is_none_or(|radius| radius.is_finite() && (0.01..=10_000.0).contains(&radius))
        && gradient
            .radial_radius_y_percent
            .is_none_or(|radius| radius.is_finite() && (0.01..=10_000.0).contains(&radius))
        && (2..=16).contains(&gradient.stops.len())
        && gradient.stops.iter().all(|stop| {
            stop.offset.is_finite()
                && (0.0..=1.0).contains(&stop.offset)
                && qicut_openfilm_page_gradient_color_is_supported(&stop.color)
        })
        && gradient
            .stops
            .windows(2)
            .all(|pair| pair[0].offset <= pair[1].offset)
        && (!gradient.repeating
            || gradient
                .stops
                .first()
                .zip(gradient.stops.last())
                .is_some_and(|(first, last)| last.offset > first.offset))
}

fn qicut_openfilm_page_gradient_image_with_stop_properties(
    gradient: &qicut_project::QiCutTextGradientFill,
    animated_stop_indices: &BTreeSet<u8>,
) -> Option<String> {
    if !qicut_openfilm_page_gradient_fill_is_supported(gradient) {
        return None;
    }
    let stops = gradient
        .stops
        .iter()
        .enumerate()
        .map(|(stop_index, stop)| {
            let (offset, unit) = if gradient.kind == qicut_project::QiCutTextGradientKind::Conic {
                (stop.offset * 360.0, "deg")
            } else {
                (stop.offset * 100.0, "%")
            };
            let color = if animated_stop_indices.contains(&(stop_index as u8)) {
                qicut_openfilm_gradient_stop_css_property(stop_index as u8).map_or_else(
                    || stop.color.clone(),
                    |property| format!("var({property}, {})", stop.color),
                )
            } else {
                stop.color.clone()
            };
            format!("{} {}{}", color, qicut_openfilm_page_number(offset), unit)
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(match gradient.kind {
        qicut_project::QiCutTextGradientKind::Linear => format!(
            "{}linear-gradient({}deg, {stops})",
            if gradient.repeating { "repeating-" } else { "" },
            qicut_openfilm_page_number(gradient.angle_deg)
        ),
        qicut_project::QiCutTextGradientKind::Radial => {
            let shape = match gradient.radial_shape {
                qicut_project::QiCutTextGradientRadialShape::Circle => "circle",
                qicut_project::QiCutTextGradientRadialShape::Ellipse => "ellipse",
            };
            let radii = gradient
                .radial_radius_x_percent
                .zip(gradient.radial_radius_y_percent)
                .map(|(radius_x, radius_y)| {
                    format!(
                        " {}% {}%",
                        qicut_openfilm_page_number(radius_x),
                        qicut_openfilm_page_number(radius_y)
                    )
                })
                .unwrap_or_default();
            format!(
                "{}radial-gradient({shape}{radii} at {}% {}%, {stops})",
                if gradient.repeating { "repeating-" } else { "" },
                qicut_openfilm_page_number(gradient.center_x_percent),
                qicut_openfilm_page_number(gradient.center_y_percent),
            )
        }
        qicut_project::QiCutTextGradientKind::Conic => format!(
            "{}(from {}deg at {}% {}%, {stops})",
            if gradient.repeating {
                "repeating-conic-gradient"
            } else {
                "conic-gradient"
            },
            qicut_openfilm_page_number(gradient.angle_deg),
            qicut_openfilm_page_number(gradient.center_x_percent),
            qicut_openfilm_page_number(gradient.center_y_percent),
        ),
    })
}

fn qicut_openfilm_page_gradient_color_is_supported(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    matches!(
        color.to_ascii_lowercase().as_str(),
        "black"
            | "white"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "cyan"
            | "aqua"
            | "magenta"
            | "fuchsia"
            | "transparent"
            | "lime"
            | "gray"
            | "grey"
            | "silver"
            | "navy"
            | "orange"
            | "purple"
    )
}

fn qicut_openfilm_page_effects_supported(effects: &[QiCutEffect]) -> bool {
    let mut has_css_filter = false;
    for effect in effects {
        if matches!(effect, QiCutEffect::Lut3d { .. }) {
            if has_css_filter {
                return false;
            }
            continue;
        }
        if !matches!(
            effect,
            QiCutEffect::GaussianBlur { .. }
                | QiCutEffect::CssGlow { .. }
                | QiCutEffect::CssDropShadow { .. }
                | QiCutEffect::Hue { .. }
                | QiCutEffect::FilterBrightness { .. }
                | QiCutEffect::FilterContrast { .. }
                | QiCutEffect::FilterSaturation { .. }
                | QiCutEffect::FilterGrayscale { .. }
                | QiCutEffect::FilterSepia { .. }
                | QiCutEffect::FilterInvert { .. }
        ) {
            return false;
        }
        has_css_filter = true;
    }
    true
}

fn qicut_openfilm_page_lut_chain(
    effects: &[QiCutEffect],
    lut_paths: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            QiCutEffect::Lut3d { lut_id } => Some(lut_id),
            _ => None,
        })
        .map(|lut_id| {
            let path = lut_paths.get(lut_id)?;
            qicut_openfilm_page_lut_path_is_safe(path).then(|| format!("url(\"{path}\")"))
        })
        .collect::<Option<Vec<_>>>()
        .map(|urls| urls.join(" "))
}

fn qicut_openfilm_page_lut_path_is_safe(path: &str) -> bool {
    path.ends_with(".cube")
        && path.split('/').all(|component| {
            !component.is_empty()
                && !matches!(component, "." | "..")
                && component
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        })
}

fn qicut_openfilm_page_filter_animation_property_for_effect(
    effect: &QiCutEffect,
) -> Option<QiCutAnimatedProperty> {
    Some(match effect {
        QiCutEffect::GaussianBlur { .. } => QiCutAnimatedProperty::FilterBlurPx,
        QiCutEffect::CssGlow { .. } => QiCutAnimatedProperty::FilterGlowPx,
        QiCutEffect::Hue { .. } => QiCutAnimatedProperty::FilterHueDeg,
        QiCutEffect::FilterBrightness { .. } => QiCutAnimatedProperty::FilterBrightness,
        QiCutEffect::FilterContrast { .. } => QiCutAnimatedProperty::FilterContrast,
        QiCutEffect::FilterSaturation { .. } => QiCutAnimatedProperty::FilterSaturation,
        QiCutEffect::FilterGrayscale { .. } => QiCutAnimatedProperty::FilterGrayscale,
        QiCutEffect::FilterSepia { .. } => QiCutAnimatedProperty::FilterSepia,
        QiCutEffect::FilterInvert { .. } => QiCutAnimatedProperty::FilterInvert,
        _ => return None,
    })
}

fn qicut_openfilm_page_filter_animation_function(
    property: QiCutAnimatedProperty,
    fallback: &str,
) -> Option<String> {
    Some(match property {
        QiCutAnimatedProperty::FilterBrightness => {
            format!("brightness(var(--fx-brightness, {fallback}))")
        }
        QiCutAnimatedProperty::FilterContrast => {
            format!("contrast(var(--fx-contrast, {fallback}))")
        }
        QiCutAnimatedProperty::FilterSaturation => {
            format!("saturate(var(--fx-saturate, {fallback}))")
        }
        QiCutAnimatedProperty::FilterHueDeg => {
            format!("hue-rotate(var(--fx-hue, {fallback}))")
        }
        QiCutAnimatedProperty::FilterGrayscale => {
            format!("grayscale(var(--fx-grayscale, {fallback}))")
        }
        QiCutAnimatedProperty::FilterSepia => {
            format!("sepia(var(--fx-sepia, {fallback}))")
        }
        QiCutAnimatedProperty::FilterInvert => {
            format!("invert(var(--fx-invert, {fallback}))")
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            format!("blur(var(--fx-blur, {fallback}))")
        }
        QiCutAnimatedProperty::FilterGlowPx => {
            format!("drop-shadow(0px 0px var(--fx-glow, {fallback}) rgba(255, 255, 255, 0.85))")
        }
        _ => return None,
    })
}

fn qicut_openfilm_page_filter(
    effects: &[QiCutEffect],
    animations: &[qicut_project::QiCutAnimationTrack],
) -> Option<String> {
    let has_box_shadow = effects.iter().any(|effect| {
        matches!(effect, QiCutEffect::CssDropShadow { spread_px, inset, .. } if *inset || spread_px.abs() > f64::EPSILON)
    });
    let has_animation = |property| animations.iter().any(|track| track.property == property);
    let effect_has_animation = |property| {
        effects.iter().any(|effect| {
            qicut_openfilm_page_filter_animation_property_for_effect(effect) == Some(property)
        })
    };
    let mut filters = Vec::new();

    for (property, fallback) in [
        (QiCutAnimatedProperty::FilterBlurPx, "0px"),
        (QiCutAnimatedProperty::FilterGlowPx, "0px"),
    ] {
        if has_animation(property) {
            let effect_fallback = effects.iter().find_map(|effect| match (property, effect) {
                (QiCutAnimatedProperty::FilterBlurPx, QiCutEffect::GaussianBlur { sigma_px })
                | (QiCutAnimatedProperty::FilterGlowPx, QiCutEffect::CssGlow { sigma_px }) => {
                    Some(format!("{}px", qicut_openfilm_page_number(*sigma_px)))
                }
                _ => None,
            });
            filters.push(qicut_openfilm_page_filter_animation_function(
                property,
                effect_fallback.as_deref().unwrap_or(fallback),
            )?);
        }
    }

    for track in animations.iter().filter(|track| {
        qicut_openfilm_composition_filter_animation_is_supported(track.property)
            && !matches!(
                track.property,
                QiCutAnimatedProperty::FilterBlurPx | QiCutAnimatedProperty::FilterGlowPx
            )
            && !effect_has_animation(track.property)
    }) {
        let fallback = match track.property {
            QiCutAnimatedProperty::FilterBrightness
            | QiCutAnimatedProperty::FilterContrast
            | QiCutAnimatedProperty::FilterSaturation => "100%",
            QiCutAnimatedProperty::FilterHueDeg => "0deg",
            _ => "0%",
        };
        filters.push(qicut_openfilm_page_filter_animation_function(
            track.property,
            fallback,
        )?);
    }

    for effect in effects {
        if has_box_shadow && matches!(effect, QiCutEffect::CssDropShadow { .. }) {
            continue;
        }
        let property = qicut_openfilm_page_filter_animation_property_for_effect(effect);
        if let Some(property) = property
            && has_animation(property)
        {
            if matches!(
                property,
                QiCutAnimatedProperty::FilterBlurPx | QiCutAnimatedProperty::FilterGlowPx
            ) {
                continue;
            }
            let fallback = match effect {
                QiCutEffect::Hue { degrees } => {
                    format!("{}deg", qicut_openfilm_page_number(*degrees))
                }
                QiCutEffect::FilterBrightness { factor }
                | QiCutEffect::FilterContrast { factor }
                | QiCutEffect::FilterSaturation { factor } => {
                    format!("{}%", qicut_openfilm_page_number(*factor * 100.0))
                }
                QiCutEffect::FilterGrayscale { amount }
                | QiCutEffect::FilterSepia { amount }
                | QiCutEffect::FilterInvert { amount } => {
                    format!("{}%", qicut_openfilm_page_number(*amount * 100.0))
                }
                _ => continue,
            };
            filters.push(qicut_openfilm_page_filter_animation_function(
                property, &fallback,
            )?);
            continue;
        }

        filters.push(match effect {
            QiCutEffect::GaussianBlur { sigma_px } => {
                format!("blur({}px)", qicut_openfilm_page_number(*sigma_px))
            }
            QiCutEffect::CssGlow { sigma_px } => format!(
                "drop-shadow(0px 0px {}px rgba(255, 255, 255, 0.85))",
                qicut_openfilm_page_number(*sigma_px)
            ),
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px: _,
                inset: _,
                color,
                alpha,
            } => {
                let red = u8::from_str_radix(color.get(0..2)?, 16).ok()?;
                let green = u8::from_str_radix(color.get(2..4)?, 16).ok()?;
                let blue = u8::from_str_radix(color.get(4..6)?, 16).ok()?;
                format!(
                    "drop-shadow({}px {}px {}px rgba({red}, {green}, {blue}, {}))",
                    qicut_openfilm_page_number(*offset_x_px),
                    qicut_openfilm_page_number(*offset_y_px),
                    qicut_openfilm_page_number(*sigma_px),
                    qicut_openfilm_page_number(*alpha)
                )
            }
            QiCutEffect::Hue { degrees } => {
                format!("hue-rotate({}deg)", qicut_openfilm_page_number(*degrees))
            }
            QiCutEffect::FilterBrightness { factor } => {
                format!("brightness({})", qicut_openfilm_page_number(*factor))
            }
            QiCutEffect::FilterContrast { factor } => {
                format!("contrast({})", qicut_openfilm_page_number(*factor))
            }
            QiCutEffect::FilterSaturation { factor } => {
                format!("saturate({})", qicut_openfilm_page_number(*factor))
            }
            QiCutEffect::FilterGrayscale { amount } => {
                format!("grayscale({})", qicut_openfilm_page_number(*amount))
            }
            QiCutEffect::FilterSepia { amount } => {
                format!("sepia({})", qicut_openfilm_page_number(*amount))
            }
            QiCutEffect::FilterInvert { amount } => {
                format!("invert({})", qicut_openfilm_page_number(*amount))
            }
            _ => return None,
        });
    }
    Some(filters.join(" "))
}

fn qicut_openfilm_page_box_shadow(effects: &[QiCutEffect]) -> Option<Option<String>> {
    let has_box_shadow = effects.iter().any(|effect| {
        matches!(effect, QiCutEffect::CssDropShadow { spread_px, inset, .. } if *inset || spread_px.abs() > f64::EPSILON)
    });
    if !has_box_shadow {
        return Some(None);
    }
    let mut shadows = Vec::new();
    for effect in effects {
        let QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            inset,
            color,
            alpha,
        } = effect
        else {
            continue;
        };
        let red = u8::from_str_radix(color.get(0..2)?, 16).ok()?;
        let green = u8::from_str_radix(color.get(2..4)?, 16).ok()?;
        let blue = u8::from_str_radix(color.get(4..6)?, 16).ok()?;
        let inset_prefix = if *inset { "inset " } else { "" };
        shadows.push(format!(
            "{inset_prefix}{}px {}px {}px {}px rgba({red}, {green}, {blue}, {})",
            qicut_openfilm_page_number(*offset_x_px),
            qicut_openfilm_page_number(*offset_y_px),
            qicut_openfilm_page_number(*sigma_px * 2.0),
            qicut_openfilm_page_number(*spread_px),
            qicut_openfilm_page_number(*alpha)
        ));
    }
    Some(Some(shadows.join(", ")))
}

fn qicut_openfilm_page_number(value: f64) -> String {
    let mut output = format!("{value:.6}");
    while output.contains('.') && output.ends_with('0') {
        output.pop();
    }
    if output.ends_with('.') {
        output.pop();
    }
    output
}

fn qicut_openfilm_css_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        if character == '\\' || character == '\'' {
            output.push('\\');
        }
        output.push(character);
    }
    output
}

fn qicut_openfilm_page_escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
}

fn qicut_openfilm_page_escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn qicut_openfilm_text_paragraph_markup(
    text: &str,
    line_height_px: f64,
    paragraph_spacing_px: f64,
    white_space: QiCutTextWhiteSpace,
) -> String {
    let lines = text.split('\n').collect::<Vec<_>>();
    let mut paragraphs = Vec::<Vec<&str>>::new();
    let mut current = Vec::<&str>::new();
    let mut index = 0_usize;
    while index < lines.len() {
        current.push(lines[index]);
        index += 1;
        if index >= lines.len() || !current.iter().any(|line| !line.trim().is_empty()) {
            continue;
        }
        let blank_start = index;
        while index < lines.len() && lines[index].trim().is_empty() {
            index += 1;
        }
        let blank_count = index - blank_start;
        if blank_count > 0 {
            if index < lines.len() {
                paragraphs.push(std::mem::take(&mut current));
                current.resize(blank_count.saturating_sub(1), "");
            } else {
                current.resize(current.len().saturating_add(blank_count), "");
            }
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }

    let paragraph_margin_px = line_height_px + paragraph_spacing_px;
    let last_paragraph = paragraphs.len().saturating_sub(1);
    paragraphs
        .into_iter()
        .enumerate()
        .map(|(index, paragraph)| {
            let margin = if index == last_paragraph {
                "0".to_owned()
            } else {
                format!("0 0 {}px", qicut_openfilm_page_number(paragraph_margin_px))
            };
            let body = qicut_openfilm_page_escape_text(&paragraph.join("\n"));
            format!("<p style=\"all:unset;display:block;margin:{margin};font:inherit;color:inherit;letter-spacing:inherit;text-align:inherit;text-transform:inherit;text-shadow:inherit;-webkit-text-stroke:inherit;-webkit-text-fill-color:inherit;white-space:{}\">{body}</p>", white_space.css_name())
        })
        .collect()
}

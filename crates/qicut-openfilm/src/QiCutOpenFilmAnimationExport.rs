//! Bounded serialization of native clip keyframes to OpenFilm CSS animations.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutClip, QiCutCustomMaskCss, QiCutEasing,
    QiCutEffect, QiCutMask, QiCutMaskShape, QiCutRational, QiCutTransformProjection, QiCutValue,
    qicut_animated_property_value_is_valid,
};

use super::qicut_openfilm_export::qicut_openfilm_custom_mask_image_url;
use super::qicut_openfilm_mask_export::{
    qicut_openfilm_mask_css, qicut_openfilm_mask_stroke_layer_css,
};

pub(super) const QICUT_OPENFILM_PAGE_3D_TRANSFORM_CSS: &str =
    "translateZ(var(--fx-z, 0px)) rotateX(var(--fx-rx, 0deg)) rotateY(var(--fx-ry, 0deg))";
pub(super) const QICUT_OPENFILM_LOCAL_PERSPECTIVE_TRANSFORM_CSS: &str = "matrix3d(1,0,0,0,0,1,0,0,0,0,1,var(--fx-perspective-strength,0),0,0,0,1) rotateX(var(--fx-rx,0deg)) rotateY(var(--fx-ry,0deg)) translateZ(var(--fx-z,0px))";

pub(super) fn qicut_openfilm_page_3d_transform_css_is_supported(value: &str) -> bool {
    let compact = value
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>();
    compact.eq_ignore_ascii_case(
        "translatez(var(--fx-z,0px))rotatex(var(--fx-rx,0deg))rotatey(var(--fx-ry,0deg))",
    ) || compact.eq_ignore_ascii_case(
        "matrix3d(1,0,0,0,0,1,0,0,0,0,1,var(--fx-perspective-strength,0),0,0,0,1)rotatex(var(--fx-rx,0deg))rotatey(var(--fx-ry,0deg))translatez(var(--fx-z,0px))",
    )
}

const QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT: usize = 2_048;
const QICUT_OPENFILM_CSS_PROPERTY_TRACK_LIMIT: usize = 18;

#[derive(Clone, Debug, Default)]
pub struct QiCutOpenFilmAnimationCss {
    pub shorthand: Option<String>,
    pub keyframes: Vec<String>,
    pub diagnostics: Vec<String>,
    pub mask_animation: bool,
}

struct QiCutOpenFilmAnimationPoint {
    local_time_us: u64,
    value: QiCutValue,
    easing: QiCutEasing,
    bezier: Option<qicut_project::QiCutBezierCurve>,
}

/// Serialize independently addressable QiCut property tracks into CSS animation entries.
/// Each property gets its own keyframe block so easing and sample times remain independent.
pub fn qicut_serialize_openfilm_clip_animations(
    clip: &QiCutClip,
    clip_index: usize,
    box_dimensions: Option<(f64, f64)>,
    frame_rate: QiCutRational,
    asset_paths: &BTreeMap<String, String>,
) -> QiCutOpenFilmAnimationCss {
    if clip.animations.is_empty() {
        return QiCutOpenFilmAnimationCss::default();
    }
    let Some(duration_us) = clip.timeline_duration_us() else {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "Clip '{}' has invalid timing; its native keyframes were not exported.",
                clip.id
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    };
    if duration_us == 0 {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "Clip '{}' has zero timeline duration; its native keyframes were not exported.",
                clip.id
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }
    let animation_end_us = match clip.animation_offset_us.checked_add(duration_us) {
        Some(value) => value,
        None => {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "Clip '{}' animation time overflows; its native keyframes were not exported.",
                    clip.id
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        }
    };

    let mut animations = Vec::new();
    let mut keyframes = Vec::new();
    let mut diagnostics = Vec::new();
    let mut seen_properties = Vec::new();
    let mut mask_tracks = Vec::new();
    let has_indexed_drop_shadow = clip.animations.iter().any(|track| {
        matches!(
            track.property,
            QiCutAnimatedProperty::FilterDropShadowAt { .. }
        )
    });
    let mut drop_shadow_tracks = Vec::new();
    let mut total_keyframes = 0_usize;
    let mut mask_animation = false;
    let has_orthographic_x_rotation = clip
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationXDeg);
    let has_orthographic_y_rotation = clip
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationYDeg);
    let has_orthographic_2d_rotation = clip
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationDeg);
    let orthographic_rotation_collision = clip.visual.transform_3d.projection
        == QiCutTransformProjection::Orthographic
        && !clip
            .animations
            .iter()
            .any(|track| track.property == QiCutAnimatedProperty::PerspectiveStrength)
        && ((has_orthographic_x_rotation && has_orthographic_y_rotation)
            || ((has_orthographic_x_rotation || has_orthographic_y_rotation)
                && (has_orthographic_2d_rotation
                    || clip.visual.rotation_deg.abs() > f64::EPSILON)));
    if orthographic_rotation_collision {
        diagnostics.push(format!(
            "Clip '{}' combines multiple orthographic rotation axes or 2D and 3D rotation. OpenFilm's single CSS rotate property cannot represent that combination, so its animated rotation tracks are omitted.",
            clip.id
        ));
    }
    let has_custom_mask_animation = clip
        .animations
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::CustomMaskCss);
    let has_geometric_mask_animation = clip
        .animations
        .iter()
        .any(|track| qicut_openfilm_is_mask_animation_property(track.property));
    let conflicting_mask_animations = has_custom_mask_animation && has_geometric_mask_animation;
    if conflicting_mask_animations {
        diagnostics.push(format!(
            "Clip '{}' animates both a custom CSS mask and geometric mask properties; OpenFilm writes both through mask-image, so all mask animation tracks are omitted.",
            clip.id
        ));
    }
    for track in &clip.animations {
        if seen_properties.contains(&track.property) {
            diagnostics.push(format!(
                "Clip '{}' has duplicate {:?} animation tracks; later tracks are omitted from OpenFilm export.",
                clip.id, track.property
            ));
            continue;
        }
        seen_properties.push(track.property);
        if orthographic_rotation_collision
            && matches!(
                track.property,
                QiCutAnimatedProperty::RotationDeg
                    | QiCutAnimatedProperty::RotationXDeg
                    | QiCutAnimatedProperty::RotationYDeg
            )
        {
            continue;
        }
        if clip.visual.transform_3d.projection == QiCutTransformProjection::Orthographic
            && track.property == QiCutAnimatedProperty::DepthPx
        {
            diagnostics.push(format!(
                "Clip '{}' has an orthographic depth animation; it has no visible effect without perspective and is omitted from OpenFilm export.",
                clip.id
            ));
            continue;
        }
        if qicut_openfilm_is_mask_animation_property(track.property) {
            if !conflicting_mask_animations {
                mask_tracks.push(track);
            }
            continue;
        }
        if has_indexed_drop_shadow && track.property.is_drop_shadow() {
            drop_shadow_tracks.push(track);
            continue;
        }
        if track.property == QiCutAnimatedProperty::CustomMaskCss {
            if conflicting_mask_animations {
                continue;
            }
            if clip.visual.mask.is_some()
                || clip.visual.mask_fade.is_some()
                || clip.visual.mask_stroke.is_some()
            {
                diagnostics.push(format!(
                    "Clip '{}' custom CSS mask animation cannot be combined with geometric mask, fade, or stroke tracks in OpenFilm; the custom mask animation is omitted.",
                    clip.id
                ));
                continue;
            }
        }
        let Some(property_name) = qicut_openfilm_animation_property_name(track.property) else {
            diagnostics.push(format!(
                "Clip '{}' has a {:?} animation with no supported OpenFilm CSS mapping; the track is omitted.",
                clip.id, track.property
            ));
            continue;
        };
        let Some(points) =
            qicut_openfilm_animation_window(track, clip.animation_offset_us, animation_end_us)
        else {
            diagnostics.push(format!(
                "Clip '{}' {:?} animation exceeds the {}-keyframe export bound or has invalid values; the track is omitted.",
                clip.id, track.property, QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT
            ));
            continue;
        };
        if total_keyframes.saturating_add(points.len()) > QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT {
            diagnostics.push(format!(
                "Clip '{}' native animations exceed the {}-keyframe per-clip export bound; {:?} and subsequent tracks are omitted.",
                clip.id, QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT, track.property
            ));
            continue;
        }

        let name = format!("qicut_clip_{clip_index:04}_{property_name}");
        if track.property == QiCutAnimatedProperty::PerspectiveStrength {
            keyframes.push(
                "@property --fx-perspective-strength { syntax: '<number>'; inherits: false; initial-value: 0; }\n"
                    .to_owned(),
            );
        }
        let mut definition = format!("@keyframes {name} {{\n");
        let mut valid = true;
        for point in &points {
            let declaration = if track.property == QiCutAnimatedProperty::CustomMaskCss {
                qicut_openfilm_custom_mask_css_declaration_with_assets(&point.value, asset_paths)
            } else {
                qicut_openfilm_animation_declaration(
                    track.property,
                    &point.value,
                    clip.visual.x_px,
                    clip.visual.y_px,
                    clip.visual.transform_3d.projection,
                    clip.animations.iter().any(|animation| {
                        animation.property == QiCutAnimatedProperty::PerspectiveStrength
                    }),
                )
            };
            let Some(declaration) = declaration else {
                valid = false;
                break;
            };
            let percent = point.local_time_us as f64 / duration_us as f64 * 100.0;
            definition.push_str("  ");
            definition.push_str(&qicut_openfilm_animation_number(percent));
            definition.push_str("% { ");
            definition.push_str(&declaration);
            if point.local_time_us < duration_us {
                definition.push_str(" animation-timing-function: ");
                definition.push_str(&qicut_openfilm_animation_easing(point.easing, point.bezier));
                definition.push(';');
            }
            definition.push_str(" }\n");
        }
        if !valid {
            diagnostics.push(format!(
                "Clip '{}' {:?} animation contains a value that cannot be serialized as CSS; the track is omitted.",
                clip.id, track.property
            ));
            continue;
        }
        definition.push_str("}\n");
        total_keyframes = total_keyframes.saturating_add(points.len());
        keyframes.push(definition);
        animations.push(format!(
            "{name} {}s linear both",
            qicut_openfilm_animation_number(duration_us as f64 / 1_000_000.0)
        ));
        if track.property == QiCutAnimatedProperty::CustomMaskCss {
            mask_animation = true;
        }
        if !clip.animation_offset_us.is_multiple_of(1_000)
            || points
                .iter()
                .any(|point| !point.local_time_us.is_multiple_of(1_000))
        {
            diagnostics.push(format!(
                "Clip '{}' {:?} keyframe times have sub-millisecond precision; OpenFilm imports animation times to milliseconds.",
                clip.id, track.property
            ));
        }
    }
    if !drop_shadow_tracks.is_empty() {
        match qicut_serialize_openfilm_drop_shadow_animation(
            clip,
            &drop_shadow_tracks,
            clip_index,
            animation_end_us,
            duration_us,
            QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT.saturating_sub(total_keyframes),
        ) {
            Ok((definition, name, keyframe_count, submillisecond_times)) => {
                total_keyframes = total_keyframes.saturating_add(keyframe_count);
                keyframes.push(definition);
                animations.push(format!(
                    "{name} {}s linear both",
                    qicut_openfilm_animation_number(duration_us as f64 / 1_000_000.0)
                ));
                if submillisecond_times {
                    diagnostics.push(format!(
                        "Clip '{}' drop-shadow keyframe times have sub-millisecond precision; OpenFilm imports animation times to milliseconds.",
                        clip.id
                    ));
                }
            }
            Err(message) => diagnostics.push(format!(
                "Clip '{}' indexed drop-shadow animations could not be exported together: {message}; all drop-shadow animation tracks are omitted.",
                clip.id
            )),
        }
    }
    if !mask_tracks.is_empty() {
        let serialized = qicut_serialize_openfilm_mask_animation(
            clip,
            &mask_tracks,
            clip_index,
            box_dimensions,
            frame_rate,
            QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT.saturating_sub(total_keyframes),
        );
        diagnostics.extend(serialized.diagnostics);
        if let Some(block) = serialized.keyframes {
            keyframes.push(block);
            if let Some(shorthand) = serialized.shorthand {
                animations.push(shorthand);
                mask_animation = true;
            } else {
                diagnostics.push(format!(
                    "Clip '{}' produced mask keyframes without an OpenFilm animation entry; the mask animation is omitted.",
                    clip.id
                ));
                keyframes.pop();
            }
        }
    }
    QiCutOpenFilmAnimationCss {
        shorthand: (!animations.is_empty()).then(|| animations.join(", ")),
        keyframes,
        diagnostics,
        mask_animation,
    }
}

/// Serialize an SVG composition layer's native stroke-trim track as OpenFilm CSS.
pub(super) fn qicut_serialize_openfilm_svg_trim_animation(
    track: &QiCutAnimationTrack,
    layer_index: usize,
    duration_us: u64,
) -> QiCutOpenFilmAnimationCss {
    if duration_us == 0 || track.keyframes.is_empty() {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![
                "SVG stroke trim needs a positive duration and keyframes.".to_owned(),
            ],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }
    let Some(points) = qicut_openfilm_animation_window(track, 0, duration_us) else {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "SVG layer {layer_index} stroke trim exceeds the {QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT}-keyframe export bound or has invalid values."
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    };
    if points.iter().any(|point| {
        !matches!(point.value, QiCutValue::Scalar { value } if (0.0..=100.0).contains(&value))
    }) {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "SVG layer {layer_index} has a stroke-trim value outside 0–100 percent."
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }
    let name = format!("qicut_layer_{layer_index:04}_trim");
    let mut definition = format!("@keyframes {name} {{\n");
    for point in &points {
        let Some(declaration) = qicut_openfilm_animation_declaration(
            QiCutAnimatedProperty::StrokeTrimPercent,
            &point.value,
            0.0,
            0.0,
            QiCutTransformProjection::Perspective,
            false,
        ) else {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "SVG layer {layer_index} stroke trim contains an unrepresentable value."
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        };
        let percent = point.local_time_us as f64 / duration_us as f64 * 100.0;
        definition.push_str("  ");
        definition.push_str(&qicut_openfilm_animation_number(percent));
        definition.push_str("% { ");
        definition.push_str(&declaration);
        if point.local_time_us < duration_us {
            definition.push_str(" animation-timing-function: ");
            definition.push_str(&qicut_openfilm_animation_easing(point.easing, point.bezier));
            definition.push(';');
        }
        definition.push_str(" }\n");
    }
    definition.push_str("}\n");
    let mut diagnostics = Vec::new();
    if points
        .iter()
        .any(|point| !point.local_time_us.is_multiple_of(1_000))
    {
        diagnostics.push(format!(
            "SVG layer {layer_index} stroke-trim keyframes have sub-millisecond precision; OpenFilm imports animation times to milliseconds."
        ));
    }
    QiCutOpenFilmAnimationCss {
        shorthand: Some(format!(
            "{name} {}s linear both",
            qicut_openfilm_animation_number(duration_us as f64 / 1_000_000.0)
        )),
        keyframes: vec![definition],
        diagnostics,
        mask_animation: false,
    }
}

/// Return the reserved CSS property used for one animated gradient color stop.
pub(super) fn qicut_openfilm_gradient_stop_css_property(index: u8) -> Option<String> {
    (index <= 15).then(|| format!("--qicut-gradient-stop-{index:02}"))
}

/// Serialize editable CSS property animation tracks relative to a layer's static position.
pub(super) fn qicut_serialize_openfilm_css_property_animations_with_base(
    tracks: &[QiCutAnimationTrack],
    layer_index: usize,
    duration_us: u64,
    base_x_px: f64,
    base_y_px: f64,
    projection: QiCutTransformProjection,
    asset_paths: &BTreeMap<String, String>,
) -> QiCutOpenFilmAnimationCss {
    if tracks.is_empty() {
        return QiCutOpenFilmAnimationCss::default();
    }
    let supported_tracks = tracks
        .iter()
        .filter(|track| {
            matches!(
                track.property,
                QiCutAnimatedProperty::Position
                    | QiCutAnimatedProperty::Scale
                    | QiCutAnimatedProperty::RotationDeg
                    | QiCutAnimatedProperty::DepthPx
                    | QiCutAnimatedProperty::PerspectiveStrength
                    | QiCutAnimatedProperty::RotationXDeg
                    | QiCutAnimatedProperty::RotationYDeg
                    | QiCutAnimatedProperty::Opacity
                    | QiCutAnimatedProperty::FilterBrightness
                    | QiCutAnimatedProperty::FilterContrast
                    | QiCutAnimatedProperty::FilterSaturation
                    | QiCutAnimatedProperty::FilterHueDeg
                    | QiCutAnimatedProperty::FilterGrayscale
                    | QiCutAnimatedProperty::FilterSepia
                    | QiCutAnimatedProperty::FilterInvert
                    | QiCutAnimatedProperty::FilterBlurPx
                    | QiCutAnimatedProperty::FilterGlowPx
                    | QiCutAnimatedProperty::BackgroundGradientPosition
                    | QiCutAnimatedProperty::BackgroundGradientSize
                    | QiCutAnimatedProperty::BackgroundImagePosition
                    | QiCutAnimatedProperty::BackgroundImageSize
                    | QiCutAnimatedProperty::TextGradientPosition
                    | QiCutAnimatedProperty::TextGradientSize
                    | QiCutAnimatedProperty::TextLetterSpacingPx
                    | QiCutAnimatedProperty::TextColor
                    | QiCutAnimatedProperty::ShapeColor
                    | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
                    | QiCutAnimatedProperty::TextGradientStopColorAt { .. }
                    | QiCutAnimatedProperty::CustomMaskCss
            )
        })
        .collect::<Vec<_>>();
    let unsupported_track_count = tracks.len().saturating_sub(supported_tracks.len());
    if duration_us == 0 || supported_tracks.len() > QICUT_OPENFILM_CSS_PROPERTY_TRACK_LIMIT {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "CSS layer {layer_index} has an invalid duration or more than {QICUT_OPENFILM_CSS_PROPERTY_TRACK_LIMIT} supported animation tracks."
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }

    let mut keyframes = Vec::with_capacity(supported_tracks.len());
    let mut animations = Vec::with_capacity(supported_tracks.len());
    let mut diagnostics = (unsupported_track_count > 0)
        .then(|| {
            format!(
                "CSS layer {layer_index} has {unsupported_track_count} animated properties outside the editable CSS subset."
            )
        })
        .into_iter()
        .collect::<Vec<_>>();
    let has_rotation_x = supported_tracks
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationXDeg);
    let has_rotation_y = supported_tracks
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationYDeg);
    let has_rotation_2d = supported_tracks
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::RotationDeg);
    let has_local_perspective = supported_tracks
        .iter()
        .any(|track| track.property == QiCutAnimatedProperty::PerspectiveStrength);
    let orthographic_rotation_collision = projection == QiCutTransformProjection::Orthographic
        && ((has_rotation_x && has_rotation_y)
            || ((has_rotation_x || has_rotation_y) && has_rotation_2d));
    if orthographic_rotation_collision {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "CSS layer {layer_index} combines multiple orthographic rotation axes or 2D and 3D rotation. OpenFilm's single CSS rotate property cannot represent that combination."
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }
    if projection == QiCutTransformProjection::Orthographic
        && supported_tracks
            .iter()
            .any(|track| track.property == QiCutAnimatedProperty::DepthPx)
    {
        return QiCutOpenFilmAnimationCss {
            diagnostics: vec![format!(
                "CSS layer {layer_index} has an orthographic depth animation, which has no visible effect without perspective."
            )],
            ..QiCutOpenFilmAnimationCss::default()
        };
    }
    let mut total_keyframes = 0_usize;
    let mut seen_properties = Vec::with_capacity(supported_tracks.len());
    for track in supported_tracks {
        if seen_properties.contains(&track.property) {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "CSS layer {layer_index} has duplicate {:?} animation tracks.",
                    track.property
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        }
        seen_properties.push(track.property);
        let Some(points) = qicut_openfilm_animation_window(track, 0, duration_us) else {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "CSS layer {layer_index} {:?} animation exceeds the {QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT}-keyframe export bound or has invalid values.",
                    track.property
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        };
        if points
            .iter()
            .any(|point| !qicut_animated_property_value_is_valid(track.property, &point.value))
        {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "CSS layer {layer_index} {:?} animation contains an invalid value.",
                    track.property
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        }
        total_keyframes = total_keyframes.saturating_add(points.len());
        if total_keyframes > QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT {
            return QiCutOpenFilmAnimationCss {
                diagnostics: vec![format!(
                    "CSS layer {layer_index} animation exceeds the {QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT}-keyframe export bound."
                )],
                ..QiCutOpenFilmAnimationCss::default()
            };
        }
        let property_name = match track.property {
            QiCutAnimatedProperty::Position => "position".to_owned(),
            QiCutAnimatedProperty::Scale => "scale".to_owned(),
            QiCutAnimatedProperty::RotationDeg => "rotation".to_owned(),
            QiCutAnimatedProperty::DepthPx => "depth".to_owned(),
            QiCutAnimatedProperty::RotationXDeg => "rotation_x".to_owned(),
            QiCutAnimatedProperty::RotationYDeg => "rotation_y".to_owned(),
            QiCutAnimatedProperty::Opacity => "opacity".to_owned(),
            QiCutAnimatedProperty::FilterBrightness => "filter_brightness".to_owned(),
            QiCutAnimatedProperty::FilterContrast => "filter_contrast".to_owned(),
            QiCutAnimatedProperty::FilterSaturation => "filter_saturation".to_owned(),
            QiCutAnimatedProperty::FilterHueDeg => "filter_hue".to_owned(),
            QiCutAnimatedProperty::FilterGrayscale => "filter_grayscale".to_owned(),
            QiCutAnimatedProperty::FilterSepia => "filter_sepia".to_owned(),
            QiCutAnimatedProperty::FilterInvert => "filter_invert".to_owned(),
            QiCutAnimatedProperty::FilterBlurPx => "filter_blur".to_owned(),
            QiCutAnimatedProperty::FilterGlowPx => "filter_glow".to_owned(),
            QiCutAnimatedProperty::BackgroundGradientPosition => "background_position".to_owned(),
            QiCutAnimatedProperty::BackgroundGradientSize => "background_size".to_owned(),
            QiCutAnimatedProperty::BackgroundImagePosition => {
                "background_image_position".to_owned()
            }
            QiCutAnimatedProperty::BackgroundImageSize => "background_image_size".to_owned(),
            QiCutAnimatedProperty::TextGradientPosition => "text_gradient_position".to_owned(),
            QiCutAnimatedProperty::TextGradientSize => "text_gradient_size".to_owned(),
            QiCutAnimatedProperty::TextLetterSpacingPx => "text_letter_spacing_px".to_owned(),
            QiCutAnimatedProperty::TextColor => "text_color".to_owned(),
            QiCutAnimatedProperty::ShapeColor => "shape_color".to_owned(),
            QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
                if qicut_openfilm_gradient_stop_css_property(index).is_none() {
                    return QiCutOpenFilmAnimationCss {
                        diagnostics: vec![format!(
                            "CSS layer {layer_index} addresses gradient stop index {index} outside 0..=15."
                        )],
                        ..QiCutOpenFilmAnimationCss::default()
                    };
                }
                format!("background_gradient_stop_color_{}", index)
            }
            QiCutAnimatedProperty::TextGradientStopColorAt { index } => {
                if qicut_openfilm_gradient_stop_css_property(index).is_none() {
                    return QiCutOpenFilmAnimationCss {
                        diagnostics: vec![format!(
                            "CSS layer {layer_index} addresses text gradient stop index {index} outside 0..=15."
                        )],
                        ..QiCutOpenFilmAnimationCss::default()
                    };
                }
                format!("text_gradient_stop_color_{}", index)
            }
            QiCutAnimatedProperty::CustomMaskCss => "custom_mask".to_owned(),
            _ => unreachable!("CSS track property was validated above"),
        };
        let name = format!("qicut_layer_{layer_index:04}_{property_name}");
        if let QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } = track.property {
            let Some(variable) = qicut_openfilm_gradient_stop_css_property(index) else {
                return QiCutOpenFilmAnimationCss {
                    diagnostics: vec![format!(
                        "CSS layer {layer_index} addresses gradient stop index {index} outside 0..=15."
                    )],
                    ..QiCutOpenFilmAnimationCss::default()
                };
            };
            keyframes.push(format!(
                "@property {variable} {{ syntax: '<color>'; inherits: false; initial-value: transparent; }}\n"
            ));
        }
        if let QiCutAnimatedProperty::TextGradientStopColorAt { index } = track.property {
            let Some(variable) = qicut_openfilm_gradient_stop_css_property(index) else {
                return QiCutOpenFilmAnimationCss {
                    diagnostics: vec![format!(
                        "CSS layer {layer_index} addresses text gradient stop index {index} outside 0..=15."
                    )],
                    ..QiCutOpenFilmAnimationCss::default()
                };
            };
            keyframes.push(format!(
                "@property {variable} {{ syntax: '<color>'; inherits: false; initial-value: transparent; }}\n"
            ));
        }
        if let Some((property, syntax, initial_value)) =
            qicut_openfilm_filter_property_registration(track.property)
        {
            keyframes.push(format!(
                "@property {property} {{ syntax: '{syntax}'; inherits: false; initial-value: {initial_value}; }}\n"
            ));
        }
        let transform_registration = match track.property {
            QiCutAnimatedProperty::DepthPx => Some(("--fx-z", "<length>", "0px")),
            QiCutAnimatedProperty::RotationXDeg => Some(("--fx-rx", "<angle>", "0deg")),
            QiCutAnimatedProperty::RotationYDeg => Some(("--fx-ry", "<angle>", "0deg")),
            QiCutAnimatedProperty::PerspectiveStrength => {
                Some(("--fx-perspective-strength", "<number>", "0"))
            }
            _ => None,
        };
        if let Some((property, syntax, initial_value)) = transform_registration {
            keyframes.push(format!(
                "@property {property} {{ syntax: '{syntax}'; inherits: false; initial-value: {initial_value}; }}\n"
            ));
        }
        let mut definition = format!("@keyframes {name} {{\n");
        for point in &points {
            let declaration = if track.property == QiCutAnimatedProperty::CustomMaskCss {
                qicut_openfilm_custom_mask_css_declaration_with_assets(&point.value, asset_paths)
            } else {
                qicut_openfilm_animation_declaration(
                    track.property,
                    &point.value,
                    base_x_px,
                    base_y_px,
                    projection,
                    has_local_perspective,
                )
            };
            let Some(declaration) = declaration else {
                return QiCutOpenFilmAnimationCss {
                    diagnostics: vec![format!(
                        "CSS layer {layer_index} {:?} keyframe value cannot be serialized as CSS.",
                        track.property
                    )],
                    ..QiCutOpenFilmAnimationCss::default()
                };
            };
            let percent = point.local_time_us as f64 / duration_us as f64 * 100.0;
            definition.push_str("  ");
            definition.push_str(&qicut_openfilm_animation_number(percent));
            definition.push_str("% { ");
            definition.push_str(&declaration);
            if point.local_time_us < duration_us {
                definition.push_str(" animation-timing-function: ");
                definition.push_str(&qicut_openfilm_animation_easing(point.easing, point.bezier));
                definition.push(';');
            }
            definition.push_str(" }\n");
        }
        definition.push_str("}\n");
        if points
            .iter()
            .any(|point| !point.local_time_us.is_multiple_of(1_000))
        {
            diagnostics.push(format!(
                "CSS layer {layer_index} {:?} keyframe times have sub-millisecond precision; OpenFilm imports animation times to milliseconds.",
                track.property
            ));
        }
        keyframes.push(definition);
        animations.push(format!(
            "{name} {}s linear both",
            qicut_openfilm_animation_number(duration_us as f64 / 1_000_000.0)
        ));
    }
    QiCutOpenFilmAnimationCss {
        shorthand: (!animations.is_empty()).then(|| animations.join(", ")),
        keyframes,
        diagnostics,
        mask_animation: false,
    }
}

fn qicut_serialize_openfilm_drop_shadow_animation(
    clip: &QiCutClip,
    tracks: &[&QiCutAnimationTrack],
    clip_index: usize,
    animation_end_us: u64,
    duration_us: u64,
    keyframe_budget: usize,
) -> Result<(String, String, usize, bool), String> {
    if tracks.is_empty() {
        return Err("no shadow tracks were provided".to_owned());
    }
    if clip.visual.effects.iter().any(|effect| {
        !matches!(
            effect,
            QiCutEffect::CssDropShadow { .. }
                | QiCutEffect::CssGlow { .. }
                | QiCutEffect::Lut3d { .. }
        )
    }) {
        return Err(
            "the clip also has non-shadow CSS filters, which share the same CSS filter property"
                .to_owned(),
        );
    }

    let mut static_shadows = Vec::new();
    for effect in &clip.visual.effects {
        let shadow = match effect {
            QiCutEffect::CssGlow { sigma_px } => QiCutValue::DropShadow {
                offset_x_px: 0.0,
                offset_y_px: 0.0,
                sigma_px: *sigma_px,
                spread_px: 0.0,
                red: 255.0,
                green: 255.0,
                blue: 255.0,
                alpha: 0.85,
                inset: false,
            },
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                inset,
                color,
                alpha,
            } => {
                let parse_channel = |start| {
                    u8::from_str_radix(color.get(start..start + 2)?, 16)
                        .ok()
                        .map(f64::from)
                };
                QiCutValue::DropShadow {
                    offset_x_px: *offset_x_px,
                    offset_y_px: *offset_y_px,
                    sigma_px: *sigma_px,
                    spread_px: *spread_px,
                    red: parse_channel(0)
                        .ok_or_else(|| "a static shadow has an invalid color".to_owned())?,
                    green: parse_channel(2)
                        .ok_or_else(|| "a static shadow has an invalid color".to_owned())?,
                    blue: parse_channel(4)
                        .ok_or_else(|| "a static shadow has an invalid color".to_owned())?,
                    alpha: *alpha,
                    inset: *inset,
                }
            }
            QiCutEffect::Lut3d { .. } => continue,
            _ => return Err("the clip has an unsupported CSS filter effect".to_owned()),
        };
        static_shadows.push(shadow);
    }

    let mut points_by_index = Vec::with_capacity(tracks.len());
    let mut shadow_count = static_shadows.len();
    let mut keyframe_count = 0_usize;
    for track in tracks {
        let index = track
            .property
            .drop_shadow_index()
            .ok_or_else(|| "a non-shadow property entered the shadow group".to_owned())?;
        shadow_count = shadow_count.max(index + 1);
        let points =
            qicut_openfilm_animation_window(track, clip.animation_offset_us, animation_end_us)
                .ok_or_else(|| {
                    format!(
                        "{:?} has invalid values or exceeds the keyframe bound",
                        track.property
                    )
                })?;
        keyframe_count = keyframe_count.saturating_add(points.len());
        points_by_index.push((index, points));
    }
    if keyframe_count > keyframe_budget {
        return Err(format!(
            "the combined animation has {keyframe_count} keyframes but only {keyframe_budget} remain in the export budget"
        ));
    }
    let reference = &points_by_index[0].1;
    for (_, points) in points_by_index.iter().skip(1) {
        if points.len() != reference.len()
            || points.iter().zip(reference).any(|(point, reference)| {
                point.local_time_us != reference.local_time_us
                    || point.easing != reference.easing
                    || point.bezier != reference.bezier
            })
        {
            return Err("animated shadows have different keyframe times or easing".to_owned());
        }
    }

    let uses_box_shadow = static_shadows.iter().any(|shadow| {
        matches!(shadow, QiCutValue::DropShadow { spread_px, inset, .. } if *inset || spread_px.abs() > f64::EPSILON)
    }) || points_by_index.iter().any(|(_, points)| {
        points.iter().any(|point| {
            matches!(&point.value, QiCutValue::DropShadow { spread_px, inset, .. } if *inset || spread_px.abs() > f64::EPSILON)
        })
    });
    let css_property = if uses_box_shadow {
        "box-shadow"
    } else {
        "filter"
    };
    let name = format!(
        "qicut_clip_{clip_index:04}_{}_shadows",
        css_property.replace('-', "_")
    );
    let mut definition = format!("@keyframes {name} {{\n");
    for (point_index, point) in reference.iter().enumerate() {
        let mut shadows = static_shadows.clone();
        shadows.resize_with(shadow_count, qicut_openfilm_identity_drop_shadow);
        for (shadow_index, points) in &points_by_index {
            let QiCutValue::DropShadow { .. } = points[point_index].value else {
                return Err(format!("shadow {shadow_index} contains a non-shadow value"));
            };
            shadows[*shadow_index] = points[point_index].value.clone();
        }
        let mut shadow_functions = Vec::with_capacity(shadows.len());
        for shadow in &shadows {
            let value = if uses_box_shadow {
                qicut_openfilm_css_box_shadow(shadow)
            } else {
                qicut_openfilm_css_drop_shadow(shadow)
            }
            .ok_or_else(|| "an animated shadow contains a non-finite value".to_owned())?;
            shadow_functions.push(value);
        }
        let percent = point.local_time_us as f64 / duration_us as f64 * 100.0;
        definition.push_str("  ");
        definition.push_str(&qicut_openfilm_animation_number(percent));
        definition.push_str("% { ");
        definition.push_str(css_property);
        definition.push_str(": ");
        definition.push_str(&shadow_functions.join(if uses_box_shadow { ", " } else { " " }));
        definition.push(';');
        if point.local_time_us < duration_us {
            definition.push_str(" animation-timing-function: ");
            definition.push_str(&qicut_openfilm_animation_easing(point.easing, point.bezier));
            definition.push(';');
        }
        definition.push_str(" }\n");
    }
    definition.push_str("}\n");
    let submillisecond_times = !clip.animation_offset_us.is_multiple_of(1_000)
        || reference
            .iter()
            .any(|point| !point.local_time_us.is_multiple_of(1_000));
    Ok((definition, name, keyframe_count, submillisecond_times))
}

fn qicut_openfilm_identity_drop_shadow() -> QiCutValue {
    QiCutValue::DropShadow {
        offset_x_px: 0.0,
        offset_y_px: 0.0,
        sigma_px: 0.0,
        spread_px: 0.0,
        red: 0.0,
        green: 0.0,
        blue: 0.0,
        alpha: 0.0,
        inset: false,
    }
}

fn qicut_openfilm_css_drop_shadow(value: &QiCutValue) -> Option<String> {
    let QiCutValue::DropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px,
        red,
        green,
        blue,
        alpha,
        inset,
        ..
    } = value
    else {
        return None;
    };
    let channels = [
        *offset_x_px,
        *offset_y_px,
        *sigma_px,
        *spread_px,
        *red,
        *green,
        *blue,
        *alpha,
    ];
    if *inset || !channels.into_iter().all(f64::is_finite) {
        return None;
    }
    Some(format!(
        "drop-shadow({}px {}px {}px rgba({}, {}, {}, {}))",
        qicut_openfilm_animation_number(*offset_x_px),
        qicut_openfilm_animation_number(*offset_y_px),
        qicut_openfilm_animation_number(*sigma_px),
        qicut_openfilm_animation_number(*red),
        qicut_openfilm_animation_number(*green),
        qicut_openfilm_animation_number(*blue),
        qicut_openfilm_animation_number(*alpha)
    ))
}

fn qicut_openfilm_css_box_shadow(value: &QiCutValue) -> Option<String> {
    let QiCutValue::DropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        spread_px,
        red,
        green,
        blue,
        alpha,
        inset,
        ..
    } = value
    else {
        return None;
    };
    let channels = [
        *offset_x_px,
        *offset_y_px,
        *sigma_px,
        *spread_px,
        *red,
        *green,
        *blue,
        *alpha,
    ];
    if !channels.into_iter().all(f64::is_finite) {
        return None;
    }
    let inset_prefix = if *inset { "inset " } else { "" };
    Some(format!(
        "{inset_prefix}{}px {}px {}px {}px rgba({}, {}, {}, {})",
        qicut_openfilm_animation_number(*offset_x_px),
        qicut_openfilm_animation_number(*offset_y_px),
        qicut_openfilm_animation_number(*sigma_px * 2.0),
        qicut_openfilm_animation_number(*spread_px),
        qicut_openfilm_animation_number(*red),
        qicut_openfilm_animation_number(*green),
        qicut_openfilm_animation_number(*blue),
        qicut_openfilm_animation_number(*alpha)
    ))
}

#[derive(Default)]
struct QiCutOpenFilmMaskAnimationCss {
    shorthand: Option<String>,
    keyframes: Option<String>,
    diagnostics: Vec<String>,
}

fn qicut_openfilm_is_mask_animation_property(property: QiCutAnimatedProperty) -> bool {
    matches!(
        property,
        QiCutAnimatedProperty::MaskPosition
            | QiCutAnimatedProperty::MaskSize
            | QiCutAnimatedProperty::MaskRotationDeg
            | QiCutAnimatedProperty::MaskFeatherPercent
            | QiCutAnimatedProperty::MaskRadiusPercent
            | QiCutAnimatedProperty::MaskCornerRadiiPercent
    )
}

fn qicut_serialize_openfilm_mask_animation(
    clip: &QiCutClip,
    tracks: &[&QiCutAnimationTrack],
    clip_index: usize,
    box_dimensions: Option<(f64, f64)>,
    frame_rate: QiCutRational,
    remaining_keyframe_budget: usize,
) -> QiCutOpenFilmMaskAnimationCss {
    let mut diagnostics = Vec::new();
    let Some(base_mask) = clip.visual.mask else {
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics: vec![format!(
                "Clip '{}' has mask keyframes without a static geometric mask; the tracks are omitted from OpenFilm export.",
                clip.id
            )],
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };
    let mut supported_tracks = Vec::new();
    for track in tracks {
        let supported_for_shape = match track.property {
            QiCutAnimatedProperty::MaskPosition | QiCutAnimatedProperty::MaskSize => true,
            QiCutAnimatedProperty::MaskRotationDeg => base_mask.shape != QiCutMaskShape::Ellipse,
            QiCutAnimatedProperty::MaskFeatherPercent => !matches!(
                base_mask.shape,
                QiCutMaskShape::Star | QiCutMaskShape::Heart
            ),
            QiCutAnimatedProperty::MaskRadiusPercent => base_mask.shape == QiCutMaskShape::Rect,
            QiCutAnimatedProperty::MaskCornerRadiiPercent => false,
            _ => false,
        };
        if !supported_for_shape {
            diagnostics.push(format!(
                "Clip '{}' has a {:?} mask animation that OpenFilm does not support for this mask shape; the track is omitted.",
                clip.id, track.property
            ));
            continue;
        }
        if track.keyframes.is_empty() {
            diagnostics.push(format!(
                "Clip '{}' has an empty {:?} mask animation; the track is omitted.",
                clip.id, track.property
            ));
            continue;
        }
        supported_tracks.push(*track);
    }
    if supported_tracks.is_empty() {
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }

    if !frame_rate.is_valid() {
        diagnostics.push(format!(
            "Clip '{}' has mask keyframes but the sequence frame rate is invalid; the tracks are omitted from OpenFilm export.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }
    let Some(duration_us) = clip.timeline_duration_us() else {
        diagnostics.push(format!(
            "Clip '{}' has invalid timing; its mask keyframes were not exported.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };
    if duration_us < 1_000 {
        diagnostics.push(format!(
            "Clip '{}' is shorter than OpenFilm's 1 ms mask animation precision; its mask keyframes were not exported.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }
    let Some(clip_end_us) = clip.animation_offset_us.checked_add(duration_us) else {
        diagnostics.push(format!(
            "Clip '{}' animation time overflows; its mask keyframes were not exported.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };
    let last_keyframe_us = supported_tracks
        .iter()
        .flat_map(|track| track.keyframes.iter().map(|frame| frame.at_us))
        .max()
        .unwrap_or(clip.animation_offset_us);
    let animation_duration_us = if last_keyframe_us <= clip.animation_offset_us {
        1_000
    } else {
        last_keyframe_us
            .min(clip_end_us)
            .saturating_sub(clip.animation_offset_us)
            .max(1_000)
    };
    if animation_duration_us > duration_us {
        diagnostics.push(format!(
            "Clip '{}' cannot fit its mask animation into the clip duration at OpenFilm's 1 ms precision; the tracks are omitted.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }
    let Some(animation_end_us) = clip.animation_offset_us.checked_add(animation_duration_us) else {
        diagnostics.push(format!(
            "Clip '{}' mask animation time overflows; the tracks are omitted from OpenFilm export.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };

    let mut point_sets = Vec::with_capacity(supported_tracks.len());
    for track in &supported_tracks {
        let Some(points) =
            qicut_openfilm_animation_window(track, clip.animation_offset_us, animation_end_us)
        else {
            diagnostics.push(format!(
                "Clip '{}' {:?} mask animation exceeds the {}-keyframe export bound or has invalid values; the track is omitted.",
                clip.id, track.property, QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT
            ));
            continue;
        };
        if points.iter().any(|point| {
            !qicut_openfilm_mask_value_applies(base_mask, track.property, &point.value)
        }) {
            diagnostics.push(format!(
                "Clip '{}' {:?} mask animation contains a value that cannot be serialized for its static mask; the track is omitted.",
                clip.id, track.property
            ));
            continue;
        }
        point_sets.push((*track, points));
    }
    if point_sets.is_empty() {
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }

    let Some(metadata_keyframe_count) =
        point_sets.iter().try_fold(0_usize, |total, (_, points)| {
            total.checked_add(points.len())
        })
    else {
        diagnostics.push(format!(
            "Clip '{}' mask animation keyframe count overflowed; the tracks are omitted.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };
    let sample_budget = remaining_keyframe_budget.saturating_sub(metadata_keyframe_count);
    let Some(sample_offsets) = qicut_openfilm_mask_animation_sample_offsets(
        animation_duration_us,
        frame_rate,
        sample_budget,
    ) else {
        diagnostics.push(format!(
            "Clip '{}' mask animation exceeds the remaining {}-keyframe export budget at the sequence frame rate; the tracks are omitted.",
            clip.id, remaining_keyframe_budget
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    };

    if qicut_openfilm_mask_animation_stack(clip, &base_mask, box_dimensions).is_none() {
        diagnostics.push(format!(
            "Clip '{}' mask keyframes require a static OpenFilm-compatible mask and resolvable rendered dimensions; the tracks are omitted.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }

    let name = format!("qicut_clip_{clip_index:04}_mask");
    let metadata = point_sets
        .iter()
        .filter_map(|(track, points)| {
            qicut_openfilm_mask_keyframe_metadata(track.property, points, animation_duration_us)
        })
        .collect::<Vec<_>>()
        .join("; ");
    if metadata.is_empty() {
        diagnostics.push(format!(
            "Clip '{}' has mask keyframes without a supported OpenFilm mask property; the tracks are omitted.",
            clip.id
        ));
        return QiCutOpenFilmMaskAnimationCss {
            diagnostics,
            ..QiCutOpenFilmMaskAnimationCss::default()
        };
    }

    let mut block = format!("@keyframes {name} {{\n  /* mask-keys {metadata} */\n");
    for local_time_us in &sample_offsets {
        let Some(sample_time_us) = clip.animation_offset_us.checked_add(*local_time_us) else {
            diagnostics.push(format!(
                "Clip '{}' mask keyframe time overflows; the tracks are omitted from OpenFilm export.",
                clip.id
            ));
            return QiCutOpenFilmMaskAnimationCss {
                diagnostics,
                ..QiCutOpenFilmMaskAnimationCss::default()
            };
        };
        let mut mask = base_mask;
        for (track, _) in &point_sets {
            let Some(value) = track.sample(sample_time_us) else {
                diagnostics.push(format!(
                    "Clip '{}' {:?} mask animation could not be sampled; the tracks are omitted.",
                    clip.id, track.property
                ));
                return QiCutOpenFilmMaskAnimationCss {
                    diagnostics,
                    ..QiCutOpenFilmMaskAnimationCss::default()
                };
            };
            if !qicut_openfilm_mask_value_applies(mask, track.property, &value) {
                diagnostics.push(format!(
                    "Clip '{}' {:?} mask animation could not be represented at a rendered frame; the tracks are omitted.",
                    clip.id, track.property
                ));
                return QiCutOpenFilmMaskAnimationCss {
                    diagnostics,
                    ..QiCutOpenFilmMaskAnimationCss::default()
                };
            }
            qicut_apply_openfilm_mask_animation_value(&mut mask, track.property, &value);
        }
        let Some(css) = qicut_openfilm_mask_animation_stack(clip, &mask, box_dimensions) else {
            diagnostics.push(format!(
                "Clip '{}' mask animation cannot be rendered as an OpenFilm mask stack at every frame; the tracks are omitted.",
                clip.id
            ));
            return QiCutOpenFilmMaskAnimationCss {
                diagnostics,
                ..QiCutOpenFilmMaskAnimationCss::default()
            };
        };
        let percent = *local_time_us as f64 / animation_duration_us as f64 * 100.0;
        block.push_str("  ");
        block.push_str(&qicut_openfilm_animation_number(percent));
        block.push_str("% { mask-image: ");
        block.push_str(&css.mask_image);
        block.push_str("; mask-composite: ");
        block.push_str(css.mask_composite.as_deref().unwrap_or("add"));
        block.push_str("; }\n");
    }
    block.push_str("}\n");

    let sub_millisecond = !clip.animation_offset_us.is_multiple_of(1_000)
        || !animation_duration_us.is_multiple_of(1_000)
        || point_sets.iter().any(|(track, _)| {
            track
                .keyframes
                .iter()
                .filter(|frame| {
                    (clip.animation_offset_us..=animation_end_us).contains(&frame.at_us)
                })
                .any(|frame| !frame.at_us.is_multiple_of(1_000))
        });
    if sub_millisecond {
        diagnostics.push(format!(
            "Clip '{}' mask keyframe times have sub-millisecond precision; OpenFilm Studio keyframe metadata uses millisecond precision.",
            clip.id
        ));
    }
    QiCutOpenFilmMaskAnimationCss {
        shorthand: Some(format!(
            "{name} {}s linear both",
            qicut_openfilm_animation_number(animation_duration_us as f64 / 1_000_000.0)
        )),
        keyframes: Some(block),
        diagnostics,
    }
}

fn qicut_openfilm_mask_animation_stack(
    clip: &QiCutClip,
    mask: &QiCutMask,
    box_dimensions: Option<(f64, f64)>,
) -> Option<super::qicut_openfilm_mask_export::QiCutOpenFilmMaskCss> {
    if let (Some(stroke), Some((box_width, box_height))) =
        (clip.visual.mask_stroke.as_ref(), box_dimensions)
        && let Some(css) = qicut_openfilm_mask_stroke_layer_css(
            mask,
            clip.visual.mask_fade.as_ref(),
            stroke,
            box_width,
            box_height,
        )
    {
        return Some(css);
    }
    qicut_openfilm_mask_css(mask, clip.visual.mask_fade.as_ref(), box_dimensions)
}

fn qicut_openfilm_mask_animation_sample_offsets(
    duration_us: u64,
    frame_rate: QiCutRational,
    remaining_keyframe_budget: usize,
) -> Option<Vec<u64>> {
    if duration_us == 0 || !frame_rate.is_valid() || remaining_keyframe_budget == 0 {
        return None;
    }
    let frame_duration_numerator =
        1_000_000_u128.checked_mul(u128::from(frame_rate.denominator))?;
    let frame_count_denominator = frame_duration_numerator;
    let rounded_frame_count = (u128::from(duration_us)
        .checked_mul(u128::from(frame_rate.numerator))?
        .checked_add(frame_count_denominator / 2)?)
        / frame_count_denominator;
    let frame_count = rounded_frame_count.max(1);
    let maximum_samples = u128::try_from(remaining_keyframe_budget).ok()?;
    let last_frame_timestamp = frame_count
        .checked_mul(frame_duration_numerator)?
        .checked_add(u128::from(frame_rate.numerator) / 2)?
        / u128::from(frame_rate.numerator);
    let expected_sample_count = frame_count.checked_add(1)?.checked_add(
        if last_frame_timestamp < u128::from(duration_us) {
            1
        } else {
            0
        },
    )?;
    if expected_sample_count > maximum_samples {
        return None;
    }
    let mut offsets = Vec::with_capacity(usize::try_from(expected_sample_count).ok()?);
    for frame_index in 0..=frame_count {
        let timestamp = frame_index
            .checked_mul(frame_duration_numerator)?
            .checked_add(u128::from(frame_rate.numerator) / 2)?
            / u128::from(frame_rate.numerator);
        let offset = u64::try_from(timestamp.min(u128::from(duration_us))).ok()?;
        if offsets.last().copied() != Some(offset) {
            offsets.push(offset);
        }
    }
    if offsets.last().copied() != Some(duration_us) {
        offsets.push(duration_us);
    }
    (offsets.len() <= remaining_keyframe_budget).then_some(offsets)
}

fn qicut_openfilm_mask_keyframe_metadata(
    property: QiCutAnimatedProperty,
    points: &[QiCutOpenFilmAnimationPoint],
    animation_duration_us: u64,
) -> Option<String> {
    let name = match property {
        QiCutAnimatedProperty::MaskPosition => "pos",
        QiCutAnimatedProperty::MaskSize => "size",
        QiCutAnimatedProperty::MaskRotationDeg => "rotate",
        QiCutAnimatedProperty::MaskFeatherPercent => "feather",
        QiCutAnimatedProperty::MaskRadiusPercent => "radius",
        _ => return None,
    };
    let values = points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let time = qicut_openfilm_animation_number(point.local_time_us as f64 / 1_000_000.0);
            let value = match &point.value {
                QiCutValue::Vector2 { x, y } => format!(
                    "{},{}",
                    qicut_openfilm_animation_number(*x),
                    qicut_openfilm_animation_number(*y)
                ),
                QiCutValue::Scalar { value } => qicut_openfilm_animation_number(*value),
                _ => return None,
            };
            let mut encoded = format!("{time}={value}");
            if point.local_time_us < animation_duration_us && index + 1 < points.len() {
                let easing = qicut_openfilm_animation_easing(point.easing, point.bezier);
                encoded.push('/');
                encoded.extend(
                    easing
                        .chars()
                        .filter(|character| !character.is_whitespace()),
                );
            }
            Some(encoded)
        })
        .collect::<Option<Vec<_>>>()?;
    (!values.is_empty()).then(|| format!("{name} {}", values.join(" ")))
}

fn qicut_openfilm_mask_value_applies(
    mask: QiCutMask,
    property: QiCutAnimatedProperty,
    value: &QiCutValue,
) -> bool {
    match (property, value) {
        (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            (-500.0..=600.0).contains(x) && (-500.0..=600.0).contains(y)
        }
        (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
            (0.5..=1000.0).contains(x) && (0.5..=1000.0).contains(y)
        }
        (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
            mask.shape != QiCutMaskShape::Ellipse && (-180.0..=180.0).contains(value)
        }
        (QiCutAnimatedProperty::MaskFeatherPercent, QiCutValue::Scalar { value }) => {
            !matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
                && (0.0..=100.0).contains(value)
        }
        (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value }) => {
            mask.shape == QiCutMaskShape::Rect && (0.0..=100.0).contains(value)
        }
        _ => false,
    }
}

fn qicut_apply_openfilm_mask_animation_value(
    mask: &mut QiCutMask,
    property: QiCutAnimatedProperty,
    value: &QiCutValue,
) {
    match (property, value) {
        (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            mask.x_percent = *x;
            mask.y_percent = *y;
        }
        (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
            mask.width_percent = *x;
            mask.height_percent = *y;
        }
        (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
            mask.rotation_deg = *value;
        }
        (QiCutAnimatedProperty::MaskFeatherPercent, QiCutValue::Scalar { value }) => {
            mask.feather_percent = *value;
        }
        (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value }) => {
            mask.radius_percent = *value;
        }
        _ => {}
    }
}

fn qicut_openfilm_animation_property_name(property: QiCutAnimatedProperty) -> Option<&'static str> {
    Some(match property {
        QiCutAnimatedProperty::Position => "position",
        QiCutAnimatedProperty::Scale => "scale",
        QiCutAnimatedProperty::Anchor => "anchor",
        QiCutAnimatedProperty::AnchorX => "anchor_x",
        QiCutAnimatedProperty::AnchorY => "anchor_y",
        QiCutAnimatedProperty::StrokeTrimPercent => "trim",
        QiCutAnimatedProperty::RotationDeg => "rotation",
        QiCutAnimatedProperty::DepthPx => "depth",
        QiCutAnimatedProperty::PerspectiveStrength => "perspective_strength",
        QiCutAnimatedProperty::RotationXDeg => "rotation_x",
        QiCutAnimatedProperty::RotationYDeg => "rotation_y",
        QiCutAnimatedProperty::Opacity => "opacity",
        QiCutAnimatedProperty::BorderRadiusPercent => "border_radius",
        QiCutAnimatedProperty::CustomMaskCss => "custom_mask",
        QiCutAnimatedProperty::FilterBrightness => "filter_brightness",
        QiCutAnimatedProperty::FilterContrast => "filter_contrast",
        QiCutAnimatedProperty::FilterSaturation => "filter_saturation",
        QiCutAnimatedProperty::FilterHueDeg => "filter_hue",
        QiCutAnimatedProperty::FilterGrayscale => "filter_grayscale",
        QiCutAnimatedProperty::FilterSepia => "filter_sepia",
        QiCutAnimatedProperty::FilterInvert => "filter_invert",
        QiCutAnimatedProperty::FilterBlurPx => "filter_blur",
        QiCutAnimatedProperty::FilterGlowPx => "filter_glow",
        QiCutAnimatedProperty::FilterDropShadow => "filter_drop_shadow",
        QiCutAnimatedProperty::FilterDropShadowAt { .. } => return None,
        QiCutAnimatedProperty::FaceRetouch { parameter } => return Some(parameter.catalog_id()),
        QiCutAnimatedProperty::FaceRetouchColor { pigment } => return Some(pigment.catalog_id()),
        QiCutAnimatedProperty::AudioGain
        | QiCutAnimatedProperty::AudioPan
        | QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize
        | QiCutAnimatedProperty::MaskRotationDeg
        | QiCutAnimatedProperty::MaskFeatherPercent
        | QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
        | QiCutAnimatedProperty::TextGradientStopColorAt { .. }
        | QiCutAnimatedProperty::BackgroundGradientPosition
        | QiCutAnimatedProperty::BackgroundGradientSize
        | QiCutAnimatedProperty::BackgroundImagePosition
        | QiCutAnimatedProperty::BackgroundImageSize
        | QiCutAnimatedProperty::TextGradientPosition
        | QiCutAnimatedProperty::TextGradientSize
        | QiCutAnimatedProperty::TextLetterSpacingPx
        | QiCutAnimatedProperty::TextColor
        | QiCutAnimatedProperty::ShapeColor
        | QiCutAnimatedProperty::Text => return None,
    })
}

fn qicut_openfilm_filter_property_registration(
    property: QiCutAnimatedProperty,
) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match property {
        QiCutAnimatedProperty::FilterBrightness => ("--fx-brightness", "<percentage>", "100%"),
        QiCutAnimatedProperty::FilterContrast => ("--fx-contrast", "<percentage>", "100%"),
        QiCutAnimatedProperty::FilterSaturation => ("--fx-saturate", "<percentage>", "100%"),
        QiCutAnimatedProperty::FilterHueDeg => ("--fx-hue", "<angle>", "0deg"),
        QiCutAnimatedProperty::FilterGrayscale => ("--fx-grayscale", "<percentage>", "0%"),
        QiCutAnimatedProperty::FilterSepia => ("--fx-sepia", "<percentage>", "0%"),
        QiCutAnimatedProperty::FilterInvert => ("--fx-invert", "<percentage>", "0%"),
        QiCutAnimatedProperty::FilterBlurPx => ("--fx-blur", "<length>", "0px"),
        QiCutAnimatedProperty::FilterGlowPx => ("--fx-glow", "<length>", "0px"),
        _ => return None,
    })
}

fn qicut_openfilm_animation_window(
    track: &QiCutAnimationTrack,
    offset_us: u64,
    end_us: u64,
) -> Option<Vec<QiCutOpenFilmAnimationPoint>> {
    if track.keyframes.len() > QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT {
        return None;
    }
    let mut times = BTreeSet::from([offset_us, end_us]);
    for frame in &track.keyframes {
        if (offset_us..=end_us).contains(&frame.at_us) {
            times.insert(frame.at_us);
        }
    }
    if times.len() > QICUT_OPENFILM_ANIMATION_KEYFRAME_LIMIT {
        return None;
    }
    let mut points = Vec::with_capacity(times.len());
    for time_us in times {
        let value = track.sample(time_us)?;
        let easing = qicut_openfilm_easing_at(track, time_us);
        if easing.0 == QiCutEasing::Bezier
            && easing.1.is_some_and(|bezier| {
                !bezier.x1.is_finite()
                    || !bezier.y1.is_finite()
                    || !bezier.x2.is_finite()
                    || !bezier.y2.is_finite()
                    || !(0.0..=1.0).contains(&bezier.x1)
                    || !(0.0..=1.0).contains(&bezier.y1)
                    || !(0.0..=1.0).contains(&bezier.x2)
                    || !(0.0..=1.0).contains(&bezier.y2)
            })
        {
            return None;
        }
        points.push(QiCutOpenFilmAnimationPoint {
            local_time_us: time_us.checked_sub(offset_us)?,
            value,
            easing: easing.0,
            bezier: easing.1,
        });
    }
    Some(points)
}

fn qicut_openfilm_easing_at(
    track: &QiCutAnimationTrack,
    time_us: u64,
) -> (QiCutEasing, Option<qicut_project::QiCutBezierCurve>) {
    let index = track
        .keyframes
        .partition_point(|frame| frame.at_us <= time_us);
    index
        .checked_sub(1)
        .and_then(|index| track.keyframes.get(index))
        .map_or((QiCutEasing::Hold, None), |frame| {
            (frame.easing, frame.bezier)
        })
}

fn qicut_openfilm_animation_declaration(
    property: QiCutAnimatedProperty,
    value: &QiCutValue,
    base_x_px: f64,
    base_y_px: f64,
    projection: QiCutTransformProjection,
    has_local_perspective: bool,
) -> Option<String> {
    let value_is_finite = match value {
        QiCutValue::Vector2 { x, y } => x.is_finite() && y.is_finite(),
        QiCutValue::Scalar { value } => value.is_finite(),
        QiCutValue::CornerRadii { value } => [
            value.top_left.x_percent,
            value.top_left.y_percent,
            value.top_right.x_percent,
            value.top_right.y_percent,
            value.bottom_right.x_percent,
            value.bottom_right.y_percent,
            value.bottom_left.x_percent,
            value.bottom_left.y_percent,
        ]
        .into_iter()
        .all(f64::is_finite),
        QiCutValue::DropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            red,
            green,
            blue,
            alpha,
            ..
        } => [
            *offset_x_px,
            *offset_y_px,
            *sigma_px,
            *spread_px,
            *red,
            *green,
            *blue,
            *alpha,
        ]
        .into_iter()
        .all(f64::is_finite),
        QiCutValue::Color { .. } => qicut_animated_property_value_is_valid(property, value),
        QiCutValue::Text { .. } => false,
        QiCutValue::CustomMaskCss { value } => value
            .as_ref()
            .is_none_or(qicut_openfilm_custom_mask_css_is_valid),
    };
    if !value_is_finite || !base_x_px.is_finite() || !base_y_px.is_finite() {
        return None;
    }
    let scalar = match value {
        QiCutValue::Scalar { value } => Some(*value),
        _ => None,
    };
    let vector = match value {
        QiCutValue::Vector2 { x, y } => Some((*x, *y)),
        _ => None,
    };
    Some(match property {
        QiCutAnimatedProperty::Position => {
            let (x, y) = vector?;
            format!(
                "translate: {}px {}px;",
                qicut_openfilm_animation_number(x - base_x_px),
                qicut_openfilm_animation_number(y - base_y_px)
            )
        }
        QiCutAnimatedProperty::Scale => {
            let (x, y) = vector?;
            format!(
                "scale: {} {};",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::Anchor => {
            let (x, y) = vector?;
            format!(
                "--fx-ax: {}px; --fx-ay: {}px;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::AnchorX => {
            format!("--fx-ax: {}px;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::AnchorY => {
            format!("--fx-ay: {}px;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::StrokeTrimPercent => {
            format!("--fx-trim: {};", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::RotationDeg => {
            format!("rotate: {}deg;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::DepthPx => {
            format!("--fx-z: {}px;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::PerspectiveStrength => format!(
            "--fx-perspective-strength: {};",
            qicut_openfilm_animation_number(-scalar?)
        ),
        QiCutAnimatedProperty::RotationXDeg => {
            let degrees = qicut_openfilm_animation_number(scalar?);
            if projection == QiCutTransformProjection::Orthographic && !has_local_perspective {
                format!("rotate: x {degrees}deg;")
            } else {
                format!("--fx-rx: {degrees}deg;")
            }
        }
        QiCutAnimatedProperty::RotationYDeg => {
            let degrees = qicut_openfilm_animation_number(scalar?);
            if projection == QiCutTransformProjection::Orthographic && !has_local_perspective {
                format!("rotate: y {degrees}deg;")
            } else {
                format!("--fx-ry: {degrees}deg;")
            }
        }
        QiCutAnimatedProperty::Opacity => {
            format!("opacity: {};", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::BorderRadiusPercent => {
            let QiCutValue::CornerRadii { value } = value else {
                return None;
            };
            format!(
                "border-radius: {}% {}% {}% {}% / {}% {}% {}% {}%;",
                qicut_openfilm_animation_number(value.top_left.x_percent),
                qicut_openfilm_animation_number(value.top_right.x_percent),
                qicut_openfilm_animation_number(value.bottom_right.x_percent),
                qicut_openfilm_animation_number(value.bottom_left.x_percent),
                qicut_openfilm_animation_number(value.top_left.y_percent),
                qicut_openfilm_animation_number(value.top_right.y_percent),
                qicut_openfilm_animation_number(value.bottom_right.y_percent),
                qicut_openfilm_animation_number(value.bottom_left.y_percent)
            )
        }
        QiCutAnimatedProperty::FilterBrightness => format!(
            "--fx-brightness: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FilterContrast => format!(
            "--fx-contrast: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FilterSaturation => format!(
            "--fx-saturate: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FilterHueDeg => {
            format!("--fx-hue: {}deg;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::FilterGrayscale => format!(
            "--fx-grayscale: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FilterSepia => format!(
            "--fx-sepia: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FilterInvert => format!(
            "--fx-invert: {}%;",
            qicut_openfilm_animation_number(scalar? * 100.0)
        ),
        QiCutAnimatedProperty::FaceRetouch { parameter } => format!(
            "{}: {};",
            parameter.openfilm_css_property(),
            qicut_openfilm_animation_number(scalar?)
        ),
        QiCutAnimatedProperty::FaceRetouchColor { pigment } => {
            let QiCutValue::Color { value } = value else {
                return None;
            };
            format!("{}: {};", pigment.openfilm_css_property(), value)
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            format!("--fx-blur: {}px;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::FilterGlowPx => {
            format!("--fx-glow: {}px;", qicut_openfilm_animation_number(scalar?))
        }
        QiCutAnimatedProperty::FilterDropShadow => {
            let QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px: _,
                red,
                green,
                blue,
                alpha,
                ..
            } = value
            else {
                return None;
            };
            format!(
                "filter: drop-shadow({}px {}px {}px rgba({}, {}, {}, {}));",
                qicut_openfilm_animation_number(*offset_x_px),
                qicut_openfilm_animation_number(*offset_y_px),
                qicut_openfilm_animation_number(*sigma_px),
                qicut_openfilm_animation_number(*red),
                qicut_openfilm_animation_number(*green),
                qicut_openfilm_animation_number(*blue),
                qicut_openfilm_animation_number(*alpha)
            )
        }
        QiCutAnimatedProperty::FilterDropShadowAt { .. } => return None,
        QiCutAnimatedProperty::CustomMaskCss => qicut_openfilm_custom_mask_css_declaration(value)?,
        QiCutAnimatedProperty::BackgroundGradientPosition => {
            let (x, y) = vector?;
            format!(
                "background-position: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::BackgroundImagePosition => {
            let (x, y) = vector?;
            format!(
                "background-position: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::BackgroundImageSize => {
            let (x, y) = vector?;
            format!(
                "background-size: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::BackgroundGradientSize => {
            let (x, y) = vector?;
            format!(
                "background-size: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::TextGradientPosition => {
            let (x, y) = vector?;
            format!(
                "background-position: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::TextGradientSize => {
            let (x, y) = vector?;
            format!(
                "background-size: {}% {}%;",
                qicut_openfilm_animation_number(x),
                qicut_openfilm_animation_number(y)
            )
        }
        QiCutAnimatedProperty::TextLetterSpacingPx => {
            let QiCutValue::Scalar { value } = value else {
                return None;
            };
            format!(
                "letter-spacing: {}px;",
                qicut_openfilm_animation_number(*value)
            )
        }
        QiCutAnimatedProperty::TextColor => {
            let QiCutValue::Color { value } = value else {
                return None;
            };
            format!("color: {value};")
        }
        QiCutAnimatedProperty::ShapeColor => {
            let QiCutValue::Color { value } = value else {
                return None;
            };
            format!("background-color: {value};")
        }
        QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
            let QiCutValue::Color { value } = value else {
                return None;
            };
            format!(
                "{}: {value};",
                qicut_openfilm_gradient_stop_css_property(index)?
            )
        }
        QiCutAnimatedProperty::TextGradientStopColorAt { index } => {
            let QiCutValue::Color { value } = value else {
                return None;
            };
            format!(
                "{}: {value};",
                qicut_openfilm_gradient_stop_css_property(index)?
            )
        }
        QiCutAnimatedProperty::AudioGain
        | QiCutAnimatedProperty::AudioPan
        | QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize
        | QiCutAnimatedProperty::MaskRotationDeg
        | QiCutAnimatedProperty::MaskFeatherPercent
        | QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::Text => return None,
    })
}

fn qicut_openfilm_custom_mask_css_declaration(value: &QiCutValue) -> Option<String> {
    let QiCutValue::CustomMaskCss { value } = value else {
        return None;
    };
    let mask = value.as_ref();
    if mask.is_some_and(|mask| !mask.image_asset_ids.is_empty()) {
        return None;
    }
    let css_value = |property: &str, value: Option<&str>, default: &str| {
        format!("{property}: {}", value.unwrap_or(default))
    };
    let mut declarations = vec![format!(
        "mask-image: {}",
        mask.map_or("none", |mask| mask.image.as_str())
    )];
    declarations.extend([
        css_value(
            "mask-composite",
            mask.and_then(|mask| mask.composite.as_deref()),
            "add",
        ),
        css_value(
            "mask-mode",
            mask.and_then(|mask| mask.mode.as_deref()),
            "match-source",
        ),
        css_value(
            "mask-size",
            mask.and_then(|mask| mask.size.as_deref()),
            "auto",
        ),
        css_value(
            "mask-position",
            mask.and_then(|mask| mask.position.as_deref()),
            "0% 0%",
        ),
        css_value(
            "mask-repeat",
            mask.and_then(|mask| mask.repeat.as_deref()),
            "repeat",
        ),
        css_value(
            "mask-origin",
            mask.and_then(|mask| mask.origin.as_deref()),
            "border-box",
        ),
        css_value(
            "mask-clip",
            mask.and_then(|mask| mask.clip.as_deref()),
            "border-box",
        ),
    ]);
    Some(format!("{};", declarations.join("; ")))
}

fn qicut_openfilm_custom_mask_css_declaration_with_assets(
    value: &QiCutValue,
    asset_paths: &BTreeMap<String, String>,
) -> Option<String> {
    let QiCutValue::CustomMaskCss { value } = value else {
        return None;
    };
    let Some(mask) = value.as_ref() else {
        return Some("mask-image: none;".to_owned());
    };
    let image = qicut_openfilm_custom_mask_image_url(mask, asset_paths)?;
    let mut declarations = vec![format!("mask-image: {image}")];
    for (property, value) in [
        ("mask-composite", mask.composite.as_deref()),
        ("mask-mode", mask.mode.as_deref()),
        ("mask-size", mask.size.as_deref()),
        ("mask-position", mask.position.as_deref()),
        ("mask-repeat", mask.repeat.as_deref()),
        ("mask-origin", mask.origin.as_deref()),
        ("mask-clip", mask.clip.as_deref()),
    ] {
        if let Some(value) = value {
            declarations.push(format!("{property}: {value}"));
        }
    }
    Some(format!("{};", declarations.join("; ")))
}

fn qicut_openfilm_custom_mask_css_is_valid(mask: &QiCutCustomMaskCss) -> bool {
    let valid_value = |value: &str, maximum: usize| {
        !value.trim().is_empty()
            && value.len() <= maximum
            && value
                .chars()
                .all(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
    };
    valid_value(&mask.image, 8_192)
        && mask
            .composite
            .as_ref()
            .is_none_or(|value| valid_value(value, 512))
        && [
            mask.mode.as_deref(),
            mask.size.as_deref(),
            mask.position.as_deref(),
            mask.repeat.as_deref(),
            mask.origin.as_deref(),
            mask.clip.as_deref(),
        ]
        .into_iter()
        .flatten()
        .all(|value| valid_value(value, 256))
}

fn qicut_openfilm_animation_easing(
    easing: QiCutEasing,
    bezier: Option<qicut_project::QiCutBezierCurve>,
) -> String {
    match easing {
        QiCutEasing::Hold => "step-end".to_owned(),
        QiCutEasing::Linear => "linear".to_owned(),
        QiCutEasing::Bezier => {
            let bezier = bezier.unwrap_or_default();
            format!(
                "cubic-bezier({}, {}, {}, {})",
                qicut_openfilm_animation_number(bezier.x1),
                qicut_openfilm_animation_number(bezier.y1),
                qicut_openfilm_animation_number(bezier.x2),
                qicut_openfilm_animation_number(bezier.y2)
            )
        }
    }
}

fn qicut_openfilm_animation_number(value: f64) -> String {
    let mut number = format!("{value:.6}");
    while number.contains('.') && number.ends_with('0') {
        number.pop();
    }
    if number.ends_with('.') {
        number.pop();
    }
    if number == "-0" {
        "0".to_owned()
    } else {
        number
    }
}

use super::*;

pub(super) struct QiCutCompositionLayerDrag {
    composition_id: String,
    layer_id: String,
    expected_revision: u64,
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    start_stage_x: f64,
    start_stage_y: f64,
    at_us: u64,
    original_x: f64,
    original_y: f64,
    preview_x: f64,
    preview_y: f64,
    visual: qicut_project::QiCutLayerVisual,
    position_keyframes: Vec<QiCutKeyframe>,
    keyframe_mode: bool,
}

#[derive(Clone, Copy)]
enum QiCutCompositionLayerTransformKind {
    Scale {
        local_x: f64,
        local_y: f64,
        horizontal: bool,
        vertical: bool,
    },
    Rotation,
    MaskPosition,
    MaskSize {
        local_x: f64,
        local_y: f64,
        horizontal: bool,
        vertical: bool,
    },
    MaskRotation,
}

pub(super) struct QiCutCompositionLayerTransformDrag {
    kind: QiCutCompositionLayerTransformKind,
    composition_id: String,
    layer_id: String,
    expected_revision: u64,
    at_us: u64,
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    center_x: f64,
    center_y: f64,
    rotation_deg: f64,
    start_local_x: f64,
    start_local_y: f64,
    grab_offset_x: f64,
    grab_offset_y: f64,
    last_angle_rad: f64,
    base_width: u32,
    base_height: u32,
    content_width: f64,
    content_height: f64,
    visual: qicut_project::QiCutLayerVisual,
    mask: Option<qicut_project::QiCutMask>,
    keyframes: Vec<QiCutKeyframe>,
    original_value: QiCutValue,
    preview_value: QiCutValue,
    keyframe_mode: bool,
}

pub(super) struct QiCutClipTransformDrag {
    kind: QiCutCompositionLayerTransformKind,
    clip_id: String,
    expected_revision: u64,
    at_us: u64,
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    geometry: QiCutCompositionLayerScreenGeometry,
    start_local_x: f64,
    start_local_y: f64,
    grab_offset_x: f64,
    grab_offset_y: f64,
    last_angle_rad: f64,
    base_width: u32,
    base_height: u32,
    visual: qicut_project::QiCutClipVisual,
    mask: Option<qicut_project::QiCutMask>,
    keyframes: Vec<QiCutKeyframe>,
    original_value: QiCutValue,
    preview_value: QiCutValue,
    keyframe_mode: bool,
}

pub(super) struct QiCutClipPositionDrag {
    clip_id: String,
    expected_revision: u64,
    at_us: u64,
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    start_stage_x: f64,
    start_stage_y: f64,
    visual: qicut_project::QiCutClipVisual,
    keyframes: Vec<QiCutKeyframe>,
    original_x: f64,
    original_y: f64,
    preview_x: f64,
    preview_y: f64,
    keyframe_mode: bool,
}

pub(super) struct QiCutClipCropDrag {
    edge: QiCutDesktopCropEdge,
    clip_id: String,
    expected_revision: u64,
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    geometry: QiCutCompositionLayerScreenGeometry,
    start_local_x: f64,
    start_local_y: f64,
    original_crop: qicut_project::QiCutCrop,
    preview_crop: qicut_project::QiCutCrop,
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutCompositionLayerScreenGeometry {
    pub(crate) bounds_x: f64,
    pub(crate) bounds_y: f64,
    pub(crate) content_width: f64,
    pub(crate) content_height: f64,
    pub(crate) center_x: f64,
    pub(crate) center_y: f64,
    pub(crate) rotation_deg: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutCompositionLayerOverlay {
    pub(crate) stage_width: u32,
    pub(crate) stage_height: u32,
    pub(crate) viewport: QiCutCompositionLayerViewport,
    pub(crate) geometry: QiCutCompositionLayerScreenGeometry,
    pub(crate) mask: Option<qicut_project::QiCutMask>,
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutClipCropOverlay {
    pub(crate) stage_width: u32,
    pub(crate) stage_height: u32,
    pub(crate) viewport: QiCutCompositionLayerViewport,
    pub(crate) geometry: QiCutCompositionLayerScreenGeometry,
    pub(crate) crop: qicut_project::QiCutCrop,
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutClipCropOverlayScreenPoints {
    pub(crate) clip_boundary: [(i32, i32); 4],
    pub(crate) crop_boundary: [(i32, i32); 4],
    pub(crate) edge_handles: [(i32, i32); 4],
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutCompositionLayerViewport {
    pub(crate) canvas_width: u32,
    pub(crate) canvas_height: u32,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
    projective: Option<QiCutProjectiveTransform>,
}

#[derive(Clone, Copy)]
struct QiCutProjectiveTransform {
    matrix: [f64; 9],
    inverse: [f64; 9],
}

#[derive(Clone, Copy)]
struct QiCutPerspectiveTransformInput {
    stage_width: u32,
    stage_height: u32,
    pivot_x: f64,
    pivot_y: f64,
    camera_distance: f64,
    depth: f64,
    rotation_x_deg: f64,
    rotation_y_deg: f64,
}

impl QiCutCompositionLayerViewport {
    fn stage_to_canvas(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (x, y) = self.projective.map_or(Some((x, y)), |projective| {
            projective.transform(projective.matrix, x, y)
        })?;
        Some((
            self.a.mul_add(x, self.b.mul_add(y, self.tx)),
            self.c.mul_add(x, self.d.mul_add(y, self.ty)),
        ))
    }

    fn canvas_to_stage(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let determinant = self.a.mul_add(self.d, -(self.b * self.c));
        if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
            return None;
        }
        let translated_x = x - self.tx;
        let translated_y = y - self.ty;
        let (x, y) = (
            self.d.mul_add(translated_x, -(self.b * translated_y)) / determinant,
            self.a.mul_add(translated_y, -(self.c * translated_x)) / determinant,
        );
        self.projective.map_or(Some((x, y)), |projective| {
            projective.transform(projective.inverse, x, y)
        })
    }
}

impl QiCutProjectiveTransform {
    fn from_clip_transform(input: QiCutPerspectiveTransformInput) -> Option<Self> {
        let QiCutPerspectiveTransformInput {
            stage_width,
            stage_height,
            pivot_x,
            pivot_y,
            camera_distance,
            depth,
            rotation_x_deg,
            rotation_y_deg,
        } = input;
        let (sin_x, cos_x) = rotation_x_deg.to_radians().sin_cos();
        let (sin_y, cos_y) = rotation_y_deg.to_radians().sin_cos();
        let camera_x = f64::from(stage_width) / 2.0;
        let camera_y = f64::from(stage_height) / 2.0;
        let sin_x_sin_y = sin_x * sin_y;
        let denominator_x = cos_x * sin_y;
        let denominator_y = -sin_x;
        let denominator_offset =
            camera_distance - depth + sin_x * pivot_y - cos_x * sin_y * pivot_x;
        let matrix = [
            camera_x * denominator_x + camera_distance * cos_y,
            camera_x * denominator_y,
            camera_x * denominator_offset + camera_distance * ((1.0 - cos_y) * pivot_x - camera_x),
            camera_y * denominator_x + camera_distance * sin_x_sin_y,
            camera_y * denominator_y + camera_distance * cos_x,
            camera_y * denominator_offset
                + camera_distance
                    * ((1.0 - sin_x_sin_y) * pivot_x + (1.0 - cos_x) * pivot_y - camera_y),
            denominator_x,
            denominator_y,
            denominator_offset,
        ];
        if !matrix.into_iter().all(f64::is_finite) {
            return None;
        }
        let [a, b, c, d, e, f, g, h, i] = matrix;
        let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
            return None;
        }
        let inverse = [
            (e * i - f * h) / determinant,
            (c * h - b * i) / determinant,
            (b * f - c * e) / determinant,
            (f * g - d * i) / determinant,
            (a * i - c * g) / determinant,
            (c * d - a * f) / determinant,
            (d * h - e * g) / determinant,
            (b * g - a * h) / determinant,
            (a * e - b * d) / determinant,
        ];
        inverse
            .into_iter()
            .all(f64::is_finite)
            .then_some(Self { matrix, inverse })
    }

    fn transform(self, matrix: [f64; 9], x: f64, y: f64) -> Option<(f64, f64)> {
        let denominator = matrix[6].mul_add(x, matrix[7].mul_add(y, matrix[8]));
        if !denominator.is_finite() || denominator.abs() <= f64::EPSILON {
            return None;
        }
        let transformed_x = matrix[0].mul_add(x, matrix[1].mul_add(y, matrix[2])) / denominator;
        let transformed_y = matrix[3].mul_add(x, matrix[4].mul_add(y, matrix[5])) / denominator;
        (transformed_x.is_finite() && transformed_y.is_finite())
            .then_some((transformed_x, transformed_y))
    }
}

struct QiCutCompositionLayerInteraction {
    composition_id: String,
    expected_revision: u64,
    stage_width: u32,
    stage_height: u32,
    viewport: QiCutCompositionLayerViewport,
    layer: qicut_project::QiCutLayer,
    at_us: u64,
}

struct QiCutClipInteraction {
    clip: QiCutClip,
    expected_revision: u64,
    at_us: u64,
    viewport: QiCutCompositionLayerViewport,
    geometry: QiCutCompositionLayerScreenGeometry,
    mask: Option<qicut_project::QiCutMask>,
    base_width: f64,
    base_height: f64,
    position_x: f64,
    position_y: f64,
    scale_x: f64,
    scale_y: f64,
    anchor_x: f64,
    anchor_y: f64,
}

pub(crate) struct QiCutCompositionLayerOverlayScreenPoints {
    pub(crate) boundary: [(i32, i32); 4],
    pub(crate) scale_handles: [(i32, i32); 8],
    pub(crate) rotation_handle: (i32, i32),
    pub(crate) mask: Option<QiCutCompositionLayerMaskOverlayScreenPoints>,
}

#[derive(Clone, Copy)]
pub(crate) struct QiCutCompositionLayerMaskOverlayScreenPoints {
    pub(crate) boundary: [(i32, i32); 4],
    pub(crate) resize_handles: [(i32, i32); 8],
    pub(crate) resize_enabled: [bool; 8],
    pub(crate) move_handle: (i32, i32),
    pub(crate) rotation_handle: Option<(i32, i32)>,
}

fn qicut_composition_clip_allows_direct_layer_edit(
    clip: &QiCutClip,
    sequence: &QiCutSequence,
) -> bool {
    let output_dimensions_match_sequence = match (clip.visual.width_px, clip.visual.height_px) {
        (None, None) => true,
        (Some(width), Some(height)) => width == sequence.width && height == sequence.height,
        _ => false,
    };
    output_dimensions_match_sequence
        && clip.visual.transform_3d.translate_z_px.abs() <= f64::EPSILON
        && clip.visual.transform_3d.rotate_x_deg.abs() <= f64::EPSILON
        && clip.visual.transform_3d.rotate_y_deg.abs() <= f64::EPSILON
        && !clip.animations.iter().any(|track| {
            !track.keyframes.is_empty()
                && matches!(
                    track.property,
                    QiCutAnimatedProperty::DepthPx
                        | QiCutAnimatedProperty::RotationXDeg
                        | QiCutAnimatedProperty::RotationYDeg
                )
        })
}

fn qicut_composition_layer_viewport(
    clip: &QiCutClip,
    composition: &qicut_project::QiCutComposition,
    sequence: &QiCutSequence,
    animation_time_us: u64,
) -> Option<QiCutCompositionLayerViewport> {
    // Keep fit, shadow expansion, transform envelopes, and anchors aligned with the shared render graph.
    if composition.width == 0
        || composition.height == 0
        || sequence.width == 0
        || sequence.height == 0
    {
        return None;
    }
    let canvas_width = f64::from(sequence.width);
    let canvas_height = f64::from(sequence.height);
    let composition_width = f64::from(composition.width);
    let composition_height = f64::from(composition.height);
    let (fit_scale_x, fit_scale_y, fit_offset_x, fit_offset_y) = match clip.visual.fit {
        qicut_project::QiCutObjectFit::Contain => {
            let scale = (canvas_width / composition_width).min(canvas_height / composition_height);
            (
                scale,
                scale,
                (canvas_width - composition_width * scale) * clip.visual.object_position.x_percent
                    / 100.0,
                (canvas_height - composition_height * scale)
                    * clip.visual.object_position.y_percent
                    / 100.0,
            )
        }
        qicut_project::QiCutObjectFit::Cover => {
            let scale = (canvas_width / composition_width).max(canvas_height / composition_height);
            (
                scale,
                scale,
                (canvas_width - composition_width * scale) * clip.visual.object_position.x_percent
                    / 100.0,
                (canvas_height - composition_height * scale)
                    * clip.visual.object_position.y_percent
                    / 100.0,
            )
        }
        qicut_project::QiCutObjectFit::Fill => (
            canvas_width / composition_width,
            canvas_height / composition_height,
            0.0,
            0.0,
        ),
    };
    if !fit_scale_x.is_finite()
        || !fit_scale_y.is_finite()
        || fit_scale_x <= 0.0
        || fit_scale_y <= 0.0
    {
        return None;
    }

    let sample_vector = |property, fallback_x, fallback_y| {
        clip.animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(animation_time_us))
            .and_then(|value| match value {
                QiCutValue::Vector2 { x, y } => Some((x, y)),
                _ => None,
            })
            .unwrap_or((fallback_x, fallback_y))
    };
    let sample_scalar = |property, fallback| {
        clip.animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(animation_time_us))
            .and_then(|value| match value {
                QiCutValue::Scalar { value } => Some(value),
                _ => None,
            })
            .unwrap_or(fallback)
    };
    let (position_x, position_y) = sample_vector(
        QiCutAnimatedProperty::Position,
        clip.visual.x_px,
        clip.visual.y_px,
    );
    let (scale_x, scale_y) = sample_vector(QiCutAnimatedProperty::Scale, 1.0, 1.0);
    let (vector_anchor_x, vector_anchor_y) = sample_vector(
        QiCutAnimatedProperty::Anchor,
        clip.visual.anchor.x_offset_px,
        clip.visual.anchor.y_offset_px,
    );
    let anchor_x = sample_scalar(QiCutAnimatedProperty::AnchorX, vector_anchor_x);
    let anchor_y = sample_scalar(QiCutAnimatedProperty::AnchorY, vector_anchor_y);
    let rotation_deg = sample_scalar(QiCutAnimatedProperty::RotationDeg, clip.visual.rotation_deg);
    if ![
        position_x,
        position_y,
        scale_x,
        scale_y,
        anchor_x,
        anchor_y,
        rotation_deg,
    ]
    .into_iter()
    .all(f64::is_finite)
        || scale_x <= 0.0
        || scale_y <= 0.0
    {
        return None;
    }

    let scale_track = clip.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::Scale && !track.keyframes.is_empty()
    });
    let rotation_track = clip.animations.iter().any(|track| {
        track.property == QiCutAnimatedProperty::RotationDeg && !track.keyframes.is_empty()
    });
    let max_scale_x = scale_track
        .and_then(|track| qicut_composition_scale_track_max(track, true))
        .unwrap_or(1.0);
    let max_scale_y = scale_track
        .and_then(|track| qicut_composition_scale_track_max(track, false))
        .unwrap_or(1.0);
    let shadow_padding = qicut_composition_clip_shadow_padding(clip)?;
    let render_width = sequence.width.checked_add(shadow_padding.checked_mul(2)?)?;
    let render_height = sequence
        .height
        .checked_add(shadow_padding.checked_mul(2)?)?;
    if render_width > 16_384 || render_height > 16_384 {
        return None;
    }

    let has_animated_transform = scale_track.is_some() || rotation_track;
    let has_rotation = rotation_track || rotation_deg.rem_euclid(360.0) != 0.0;
    let (transform_width, transform_height) = if has_animated_transform {
        let scaled_width = f64::from(render_width) * max_scale_x;
        let scaled_height = f64::from(render_height) * max_scale_y;
        if has_rotation {
            let diagonal = scaled_width.hypot(scaled_height).ceil();
            (diagonal, diagonal)
        } else {
            (scaled_width.ceil(), scaled_height.ceil())
        }
    } else if has_rotation {
        let angle = rotation_deg.to_radians();
        (
            (f64::from(render_width) * angle.cos().abs()
                + f64::from(render_height) * angle.sin().abs())
            .ceil(),
            (f64::from(render_width) * angle.sin().abs()
                + f64::from(render_height) * angle.cos().abs())
            .ceil(),
        )
    } else {
        (f64::from(render_width), f64::from(render_height))
    };
    if !transform_width.is_finite()
        || !transform_height.is_finite()
        || transform_width < 1.0
        || transform_height < 1.0
        || transform_width > 16_384.0
        || transform_height > 16_384.0
    {
        return None;
    }

    let angle = rotation_deg.to_radians();
    let (sin, cos) = angle.sin_cos();
    let transform_center_x = transform_width / 2.0;
    let transform_center_y = transform_height / 2.0;
    let scaled_padding_x = (transform_width - f64::from(render_width) * scale_x) / 2.0;
    let scaled_padding_y = (transform_height - f64::from(render_height) * scale_y) / 2.0;
    let shadow_padding = f64::from(shadow_padding);
    let anchor_shift_x = (1.0 - scale_x * cos) * anchor_x + scale_y * sin * anchor_y;
    let anchor_shift_y = -scale_x * sin * anchor_x + (1.0 - scale_y * cos) * anchor_y;
    let rotation_offset_x = -(transform_width - f64::from(render_width)) / 2.0;
    let rotation_offset_y = -(transform_height - f64::from(render_height)) / 2.0;
    let scaled_origin_x = scaled_padding_x + scale_x * (shadow_padding + fit_offset_x);
    let scaled_origin_y = scaled_padding_y + scale_y * (shadow_padding + fit_offset_y);
    let translate_x = position_x - shadow_padding
        + rotation_offset_x
        + anchor_shift_x
        + transform_center_x
        + cos * (scaled_origin_x - transform_center_x)
        - sin * (scaled_origin_y - transform_center_y);
    let translate_y = position_y - shadow_padding
        + rotation_offset_y
        + anchor_shift_y
        + transform_center_y
        + sin * (scaled_origin_x - transform_center_x)
        + cos * (scaled_origin_y - transform_center_y);
    let viewport = QiCutCompositionLayerViewport {
        canvas_width: sequence.width,
        canvas_height: sequence.height,
        a: cos * scale_x * fit_scale_x,
        b: -sin * scale_y * fit_scale_y,
        c: sin * scale_x * fit_scale_x,
        d: cos * scale_y * fit_scale_y,
        tx: translate_x,
        ty: translate_y,
        projective: None,
    };
    [
        viewport.a,
        viewport.b,
        viewport.c,
        viewport.d,
        viewport.tx,
        viewport.ty,
    ]
    .into_iter()
    .all(f64::is_finite)
    .then_some(viewport)
}

fn qicut_composition_scale_track_max(
    track: &qicut_project::QiCutAnimationTrack,
    horizontal: bool,
) -> Option<f64> {
    track
        .keyframes
        .iter()
        .filter_map(|keyframe| match keyframe.value {
            QiCutValue::Vector2 { x, .. } if horizontal => Some(x),
            QiCutValue::Vector2 { y, .. } if !horizontal => Some(y),
            _ => None,
        })
        .reduce(f64::max)
}

fn qicut_composition_clip_shadow_padding(clip: &QiCutClip) -> Option<u32> {
    let glow_track = clip.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::FilterGlowPx && !track.keyframes.is_empty()
    });
    let drop_shadow_track = clip.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::FilterDropShadow && !track.keyframes.is_empty()
    });
    let animated_glow_max = glow_track
        .into_iter()
        .flat_map(|track| &track.keyframes)
        .filter_map(|keyframe| match keyframe.value {
            QiCutValue::Scalar { value } => Some(value),
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    let animated_drop_shadow_padding = drop_shadow_track
        .into_iter()
        .flat_map(|track| &track.keyframes)
        .filter_map(|keyframe| match keyframe.value {
            QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                ..
            } => Some(offset_x_px.abs().max(offset_y_px.abs()) + sigma_px * 4.0),
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    let mut has_static_glow = false;
    let static_padding = clip
        .visual
        .effects
        .iter()
        .filter_map(|effect| match effect {
            qicut_project::QiCutEffect::CssGlow { sigma_px } => {
                has_static_glow = true;
                Some(sigma_px.max(animated_glow_max) * 4.0)
            }
            qicut_project::QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                ..
            } if drop_shadow_track.is_none() => {
                Some(offset_x_px.abs().max(offset_y_px.abs()) + spread_px.abs() + sigma_px * 4.0)
            }
            _ => None,
        })
        .sum::<f64>();
    let unbound_animated_glow = if has_static_glow {
        0.0
    } else {
        animated_glow_max * 4.0
    };
    let padding = static_padding + unbound_animated_glow + animated_drop_shadow_padding;
    (padding.is_finite() && (0.0..=16_384.0).contains(&padding)).then_some(padding.ceil() as u32)
}

fn qicut_composition_layer_screen_to_stage(
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    screen_x: i32,
    screen_y: i32,
) -> Option<(f64, f64)> {
    if viewport.canvas_width == 0 || viewport.canvas_height == 0 {
        return None;
    }
    let image_width = f64::from(image_rect.2.saturating_sub(image_rect.0).max(1));
    let image_height = f64::from(image_rect.3.saturating_sub(image_rect.1).max(1));
    let canvas_x = f64::from(screen_x.saturating_sub(image_rect.0))
        * f64::from(viewport.canvas_width)
        / image_width;
    let canvas_y = f64::from(screen_y.saturating_sub(image_rect.1))
        * f64::from(viewport.canvas_height)
        / image_height;
    viewport.canvas_to_stage(canvas_x, canvas_y)
}

fn qicut_composition_layer_stage_to_screen(
    image_rect: (i32, i32, i32, i32),
    viewport: QiCutCompositionLayerViewport,
    stage_x: f64,
    stage_y: f64,
) -> Option<(i32, i32)> {
    if viewport.canvas_width == 0 || viewport.canvas_height == 0 {
        return None;
    }
    let (canvas_x, canvas_y) = viewport.stage_to_canvas(stage_x, stage_y)?;
    let screen_x = f64::from(image_rect.0)
        + canvas_x * f64::from(image_rect.2.saturating_sub(image_rect.0).max(1))
            / f64::from(viewport.canvas_width);
    let screen_y = f64::from(image_rect.1)
        + canvas_y * f64::from(image_rect.3.saturating_sub(image_rect.1).max(1))
            / f64::from(viewport.canvas_height);
    (screen_x.is_finite() && screen_y.is_finite())
        .then_some((screen_x.round() as i32, screen_y.round() as i32))
}

fn qicut_composition_clip_local_time(
    clip: &QiCutClip,
    playhead_us: u64,
    composition_duration_us: u64,
) -> Option<u64> {
    let timeline_duration_us = clip.timeline_duration_us()?;
    let elapsed_us = playhead_us
        .checked_sub(clip.start_us)
        .filter(|elapsed_us| *elapsed_us <= timeline_duration_us)?;
    let denominator = u128::from(clip.playback_rate.denominator);
    if denominator == 0 {
        return None;
    }
    let source_elapsed_us = (u128::from(elapsed_us)
        .saturating_mul(u128::from(clip.playback_rate.numerator))
        / denominator)
        .min(u128::from(u64::MAX)) as u64;
    let local_time_us = clip.source_in_us.checked_add(source_elapsed_us)?;
    (local_time_us <= composition_duration_us).then_some(local_time_us)
}

fn qicut_composition_clip_animation_time(clip: &QiCutClip, playhead_us: u64) -> Option<u64> {
    // Clip transform tracks use timeline-local time, independent of the clip's source playback rate.
    let timeline_duration_us = clip.timeline_duration_us()?;
    let elapsed_us = playhead_us
        .checked_sub(clip.start_us)
        .filter(|elapsed_us| *elapsed_us <= timeline_duration_us)?;
    clip.animation_offset_us.checked_add(elapsed_us)
}

fn qicut_composition_layer_screen_geometry(
    layer: &qicut_project::QiCutLayer,
    stage_width: u32,
    stage_height: u32,
    at_us: u64,
) -> Option<QiCutCompositionLayerScreenGeometry> {
    qicut_composition_layer_screen_geometry_with_override(
        layer,
        stage_width,
        stage_height,
        at_us,
        None,
        None,
    )
}

fn qicut_composition_layer_screen_geometry_with_override(
    layer: &qicut_project::QiCutLayer,
    stage_width: u32,
    stage_height: u32,
    at_us: u64,
    scale_override: Option<(f64, f64)>,
    rotation_override: Option<f64>,
) -> Option<QiCutCompositionLayerScreenGeometry> {
    // Hit testing uses the layer's 2D bounds; 3D perspective is an approximation here.
    let sample_vector = |property, fallback_x, fallback_y| {
        layer
            .animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us))
            .and_then(|value| match value {
                QiCutValue::Vector2 { x, y } => Some((x, y)),
                _ => None,
            })
            .unwrap_or((fallback_x, fallback_y))
    };
    let sample_scalar = |property, fallback| {
        layer
            .animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us))
            .and_then(|value| match value {
                QiCutValue::Scalar { value } => Some(value),
                _ => None,
            })
            .unwrap_or(fallback)
    };
    let (x_px, y_px) = sample_vector(
        QiCutAnimatedProperty::Position,
        layer.visual.x_px,
        layer.visual.y_px,
    );
    let (scale_x, scale_y) =
        scale_override.unwrap_or_else(|| sample_vector(QiCutAnimatedProperty::Scale, 1.0, 1.0));
    let (vector_anchor_x, vector_anchor_y) = sample_vector(
        QiCutAnimatedProperty::Anchor,
        layer.visual.anchor.x_offset_px,
        layer.visual.anchor.y_offset_px,
    );
    let anchor_x = sample_scalar(QiCutAnimatedProperty::AnchorX, vector_anchor_x);
    let anchor_y = sample_scalar(QiCutAnimatedProperty::AnchorY, vector_anchor_y);
    let rotation_deg = rotation_override.unwrap_or_else(|| {
        sample_scalar(
            QiCutAnimatedProperty::RotationDeg,
            layer.visual.rotation_deg,
        )
    });
    let width = f64::from(layer.visual.width_px.unwrap_or(stage_width).max(1));
    let height = f64::from(layer.visual.height_px.unwrap_or(stage_height).max(1));
    let scale_track = layer.animations.iter().find(|track| {
        track.property == QiCutAnimatedProperty::Scale && !track.keyframes.is_empty()
    });
    let max_scale = |component_x| {
        scale_track
            .into_iter()
            .flat_map(|track| &track.keyframes)
            .filter_map(|keyframe| match (&keyframe.value, component_x) {
                (QiCutValue::Vector2 { x, .. }, true) => Some(*x),
                (QiCutValue::Vector2 { y, .. }, false) => Some(*y),
                _ => None,
            })
            .reduce(f64::max)
            .unwrap_or(1.0)
    };
    let max_width = width * max_scale(true).max(scale_x);
    let max_height = height * max_scale(false).max(scale_y);
    let rotation_track = layer.animations.iter().any(|track| {
        track.property == QiCutAnimatedProperty::RotationDeg && !track.keyframes.is_empty()
    });
    let has_rotation = rotation_track || rotation_deg.rem_euclid(360.0) != 0.0;
    let (bounds_width, bounds_height) = if has_rotation {
        let diagonal = max_width.hypot(max_height).ceil();
        (diagonal, diagonal)
    } else {
        (max_width.ceil(), max_height.ceil())
    };
    let angle = rotation_deg.to_radians();
    let anchor_shift_x =
        (1.0 - scale_x * angle.cos()) * anchor_x + scale_y * angle.sin() * anchor_y;
    let anchor_shift_y =
        -scale_x * angle.sin() * anchor_x + (1.0 - scale_y * angle.cos()) * anchor_y;
    let bounds_x = x_px - (bounds_width - width) / 2.0 + anchor_shift_x;
    let bounds_y = y_px - (bounds_height - height) / 2.0 + anchor_shift_y;
    let center_x = bounds_x + bounds_width / 2.0;
    let center_y = bounds_y + bounds_height / 2.0;
    Some(QiCutCompositionLayerScreenGeometry {
        bounds_x,
        bounds_y,
        content_width: width * scale_x,
        content_height: height * scale_y,
        center_x,
        center_y,
        rotation_deg,
    })
}

fn qicut_selected_composition_layer_interaction(
    state: &QiCutDesktopState,
) -> Option<QiCutCompositionLayerInteraction> {
    if state.busy
        || state.canvas_panel_open
        || state.review_panel_open
        || !matches!(
            state.inspector_mode,
            QiCutDesktopInspectorMode::Animation | QiCutDesktopInspectorMode::Mask
        )
        || !state.composition_layer_animation_target
    {
        return None;
    }
    let project = state.project.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let clip = sequence
        .tracks
        .iter()
        .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)?;
    let composition_id = match &clip.source {
        QiCutClipSource::Composition { composition_id } => composition_id,
        QiCutClipSource::Asset { .. } => return None,
    };
    let composition = project
        .compositions
        .iter()
        .find(|composition| &composition.id == composition_id)?;
    if !qicut_composition_clip_allows_direct_layer_edit(clip, sequence) {
        return None;
    }
    let animation_time_us = qicut_composition_clip_animation_time(clip, state.playhead_us)?;
    let at_us =
        qicut_composition_clip_local_time(clip, state.playhead_us, composition.duration_us)?;
    let viewport =
        qicut_composition_layer_viewport(clip, composition, sequence, animation_time_us)?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    let layer = composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| composition.layers.first())?;
    Some(QiCutCompositionLayerInteraction {
        composition_id: composition.id.clone(),
        expected_revision: project.revision,
        stage_width: composition.width,
        stage_height: composition.height,
        viewport,
        layer: layer.clone(),
        at_us,
    })
}

fn qicut_selected_clip_interaction(state: &QiCutDesktopState) -> Option<QiCutClipInteraction> {
    if state.busy
        || state.canvas_panel_open
        || state.review_panel_open
        || !matches!(
            state.inspector_mode,
            QiCutDesktopInspectorMode::Animation
                | QiCutDesktopInspectorMode::Crop
                | QiCutDesktopInspectorMode::Mask
        )
    {
        return None;
    }
    let project = state.project.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let clip = sequence
        .tracks
        .iter()
        .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)?;
    if !clip.enabled
        || (state.composition_layer_animation_target
            && matches!(&clip.source, QiCutClipSource::Composition { .. }))
    {
        return None;
    }
    let elapsed_us = state
        .playhead_us
        .checked_sub(clip.start_us)
        .filter(|elapsed_us| {
            clip.timeline_duration_us()
                .is_some_and(|duration| *elapsed_us < duration)
        })?;
    let at_us = clip.animation_offset_us.checked_add(elapsed_us)?;
    let mask = qicut_mask_at(clip.visual.mask, &clip.animations, at_us);
    let sample_vector = |property, fallback_x, fallback_y| {
        clip.animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us))
            .and_then(|value| match value {
                QiCutValue::Vector2 { x, y } => Some((x, y)),
                _ => None,
            })
            .unwrap_or((fallback_x, fallback_y))
    };
    let sample_scalar = |property, fallback| {
        clip.animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us))
            .and_then(|value| match value {
                QiCutValue::Scalar { value } => Some(value),
                _ => None,
            })
            .unwrap_or(fallback)
    };
    let (position_x, position_y) = sample_vector(
        QiCutAnimatedProperty::Position,
        clip.visual.x_px,
        clip.visual.y_px,
    );
    let (scale_x, scale_y) = sample_vector(QiCutAnimatedProperty::Scale, 1.0, 1.0);
    let (vector_anchor_x, vector_anchor_y) = sample_vector(
        QiCutAnimatedProperty::Anchor,
        clip.visual.anchor.x_offset_px,
        clip.visual.anchor.y_offset_px,
    );
    let anchor_x = sample_scalar(QiCutAnimatedProperty::AnchorX, vector_anchor_x);
    let anchor_y = sample_scalar(QiCutAnimatedProperty::AnchorY, vector_anchor_y);
    let rotation_deg = sample_scalar(QiCutAnimatedProperty::RotationDeg, clip.visual.rotation_deg);
    let depth_px = sample_scalar(
        QiCutAnimatedProperty::DepthPx,
        clip.visual.transform_3d.translate_z_px,
    );
    let rotation_x_deg = sample_scalar(
        QiCutAnimatedProperty::RotationXDeg,
        clip.visual.transform_3d.rotate_x_deg,
    );
    let rotation_y_deg = sample_scalar(
        QiCutAnimatedProperty::RotationYDeg,
        clip.visual.transform_3d.rotate_y_deg,
    );
    if ![
        position_x,
        position_y,
        scale_x,
        scale_y,
        anchor_x,
        anchor_y,
        rotation_deg,
        depth_px,
        rotation_x_deg,
        rotation_y_deg,
    ]
    .into_iter()
    .all(f64::is_finite)
        || scale_x <= 0.0
        || scale_y <= 0.0
    {
        return None;
    }
    let source_dimensions = match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| &asset.id == asset_id)
            .and_then(|asset| asset.media_dimensions),
        QiCutClipSource::Composition { composition_id } => project
            .compositions
            .iter()
            .find(|composition| &composition.id == composition_id)
            .map(|composition| qicut_project::QiCutAssetDimensions {
                width: composition.width,
                height: composition.height,
            }),
    };
    let (width, height) = match (clip.visual.width_px, clip.visual.height_px) {
        (Some(width), Some(height)) => (f64::from(width), f64::from(height)),
        (Some(width), None) => {
            let source_dimensions = source_dimensions?;
            (
                f64::from(width),
                (f64::from(width) * f64::from(source_dimensions.height)
                    / f64::from(source_dimensions.width))
                .ceil()
                .clamp(1.0, 16_384.0),
            )
        }
        (None, Some(height)) => {
            let source_dimensions = source_dimensions?;
            (
                (f64::from(height) * f64::from(source_dimensions.width)
                    / f64::from(source_dimensions.height))
                .ceil()
                .clamp(1.0, 16_384.0),
                f64::from(height),
            )
        }
        (None, None) => (f64::from(sequence.width), f64::from(sequence.height)),
    };
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let angle = rotation_deg.to_radians();
    let anchor_shift_x =
        (1.0 - scale_x * angle.cos()) * anchor_x + scale_y * angle.sin() * anchor_y;
    let anchor_shift_y =
        -scale_x * angle.sin() * anchor_x + (1.0 - scale_y * angle.cos()) * anchor_y;
    let center_x = position_x + width / 2.0 + anchor_shift_x;
    let center_y = position_y + height / 2.0 + anchor_shift_y;
    let camera_distance = f64::from(sequence.width) * 1.38889;
    let projective = if depth_px != 0.0 || rotation_x_deg != 0.0 || rotation_y_deg != 0.0 {
        let projective =
            QiCutProjectiveTransform::from_clip_transform(QiCutPerspectiveTransformInput {
                stage_width: sequence.width,
                stage_height: sequence.height,
                pivot_x: position_x + width / 2.0 + anchor_x,
                pivot_y: position_y + height / 2.0 + anchor_y,
                camera_distance,
                depth: depth_px,
                rotation_x_deg,
                rotation_y_deg,
            })?;
        let minimum_camera_plane = [
            (0.0, 0.0),
            (f64::from(sequence.width), 0.0),
            (0.0, f64::from(sequence.height)),
            (f64::from(sequence.width), f64::from(sequence.height)),
        ]
        .into_iter()
        .map(|(x, y)| {
            projective.matrix[6].mul_add(x, projective.matrix[7].mul_add(y, projective.matrix[8]))
        })
        .fold(f64::INFINITY, f64::min);
        if minimum_camera_plane <= camera_distance * 0.1 {
            return None;
        }
        Some(projective)
    } else {
        None
    };
    let geometry = QiCutCompositionLayerScreenGeometry {
        bounds_x: center_x - width * scale_x / 2.0,
        bounds_y: center_y - height * scale_y / 2.0,
        content_width: width * scale_x,
        content_height: height * scale_y,
        center_x,
        center_y,
        rotation_deg,
    };
    Some(QiCutClipInteraction {
        clip: clip.clone(),
        expected_revision: project.revision,
        at_us,
        viewport: QiCutCompositionLayerViewport {
            canvas_width: sequence.width,
            canvas_height: sequence.height,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
            projective,
        },
        geometry,
        mask,
        base_width: width,
        base_height: height,
        position_x,
        position_y,
        scale_x,
        scale_y,
        anchor_x,
        anchor_y,
    })
}

fn qicut_clip_screen_geometry_with_override(
    interaction: &QiCutClipInteraction,
    position_override: Option<(f64, f64)>,
    scale_override: Option<(f64, f64)>,
    rotation_override: Option<f64>,
) -> QiCutCompositionLayerScreenGeometry {
    let (position_x, position_y) =
        position_override.unwrap_or((interaction.position_x, interaction.position_y));
    let (scale_x, scale_y) = scale_override.unwrap_or((interaction.scale_x, interaction.scale_y));
    let rotation_deg = rotation_override.unwrap_or(interaction.geometry.rotation_deg);
    let angle = rotation_deg.to_radians();
    let anchor_shift_x = (1.0 - scale_x * angle.cos()) * interaction.anchor_x
        + scale_y * angle.sin() * interaction.anchor_y;
    let anchor_shift_y = -scale_x * angle.sin() * interaction.anchor_x
        + (1.0 - scale_y * angle.cos()) * interaction.anchor_y;
    let center_x = position_x + interaction.base_width / 2.0 + anchor_shift_x;
    let center_y = position_y + interaction.base_height / 2.0 + anchor_shift_y;
    let content_width = interaction.base_width * scale_x;
    let content_height = interaction.base_height * scale_y;
    QiCutCompositionLayerScreenGeometry {
        bounds_x: center_x - content_width / 2.0,
        bounds_y: center_y - content_height / 2.0,
        content_width,
        content_height,
        center_x,
        center_y,
        rotation_deg,
    }
}

fn qicut_composition_layer_overlay_for_interaction(
    interaction: &QiCutCompositionLayerInteraction,
) -> Option<QiCutCompositionLayerOverlay> {
    Some(QiCutCompositionLayerOverlay {
        stage_width: interaction.stage_width,
        stage_height: interaction.stage_height,
        viewport: interaction.viewport,
        geometry: qicut_composition_layer_screen_geometry(
            &interaction.layer,
            interaction.stage_width,
            interaction.stage_height,
            interaction.at_us,
        )?,
        mask: qicut_composition_layer_mask_at(&interaction.layer, interaction.at_us),
    })
}

fn qicut_composition_layer_mask_at(
    layer: &qicut_project::QiCutLayer,
    at_us: u64,
) -> Option<qicut_project::QiCutMask> {
    qicut_mask_at(layer.visual.mask, &layer.animations, at_us)
}

fn qicut_mask_at(
    base_mask: Option<qicut_project::QiCutMask>,
    animations: &[qicut_project::QiCutAnimationTrack],
    at_us: u64,
) -> Option<qicut_project::QiCutMask> {
    let mut mask = base_mask?;
    for property in [
        QiCutAnimatedProperty::MaskPosition,
        QiCutAnimatedProperty::MaskSize,
        QiCutAnimatedProperty::MaskRotationDeg,
    ] {
        let value = animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us));
        if let Some(value) = value {
            mask = qicut_composition_layer_mask_with_value(mask, property, value)?;
        }
    }
    Some(mask)
}

fn qicut_composition_layer_mask_with_value(
    mut mask: qicut_project::QiCutMask,
    property: QiCutAnimatedProperty,
    value: QiCutValue,
) -> Option<qicut_project::QiCutMask> {
    match (property, value) {
        (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            mask.x_percent = x;
            mask.y_percent = y;
        }
        (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
            mask.width_percent = x;
            mask.height_percent = y;
        }
        (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
            mask.rotation_deg = value;
        }
        _ => return None,
    }
    Some(mask)
}

fn qicut_mask_center_in_geometry(
    geometry: QiCutCompositionLayerScreenGeometry,
    mask: qicut_project::QiCutMask,
) -> (f64, f64) {
    let local_x = (mask.x_percent - 50.0) * geometry.content_width / 100.0;
    let local_y = (mask.y_percent - 50.0) * geometry.content_height / 100.0;
    let angle = geometry.rotation_deg.to_radians();
    (
        geometry.center_x + local_x * angle.cos() - local_y * angle.sin(),
        geometry.center_y + local_x * angle.sin() + local_y * angle.cos(),
    )
}

fn qicut_composition_layer_transform_property(
    kind: QiCutCompositionLayerTransformKind,
) -> QiCutAnimatedProperty {
    match kind {
        QiCutCompositionLayerTransformKind::Scale { .. } => QiCutAnimatedProperty::Scale,
        QiCutCompositionLayerTransformKind::Rotation => QiCutAnimatedProperty::RotationDeg,
        QiCutCompositionLayerTransformKind::MaskPosition => QiCutAnimatedProperty::MaskPosition,
        QiCutCompositionLayerTransformKind::MaskSize { .. } => QiCutAnimatedProperty::MaskSize,
        QiCutCompositionLayerTransformKind::MaskRotation => QiCutAnimatedProperty::MaskRotationDeg,
    }
}

pub(crate) fn qicut_composition_layer_overlay_screen_points(
    image_rect: (i32, i32, i32, i32),
    overlay: QiCutCompositionLayerOverlay,
) -> Option<QiCutCompositionLayerOverlayScreenPoints> {
    if overlay.stage_width == 0 || overlay.stage_height == 0 {
        return None;
    }
    let geometry = overlay.geometry;
    let half_width = geometry.content_width / 2.0;
    let half_height = geometry.content_height / 2.0;
    let angle = geometry.rotation_deg.to_radians();
    let project = |local_x: f64, local_y: f64| {
        let stage_x = geometry.center_x + local_x * angle.cos() - local_y * angle.sin();
        let stage_y = geometry.center_y + local_x * angle.sin() + local_y * angle.cos();
        qicut_composition_layer_stage_to_screen(image_rect, overlay.viewport, stage_x, stage_y)
    };
    let local_handles = [
        project(-half_width, -half_height)?,
        project(0.0, -half_height)?,
        project(half_width, -half_height)?,
        project(half_width, 0.0)?,
        project(half_width, half_height)?,
        project(0.0, half_height)?,
        project(-half_width, half_height)?,
        project(-half_width, 0.0)?,
    ];
    let top_midpoint = local_handles[1];
    let rotation_handle = (top_midpoint.0, top_midpoint.1.saturating_sub(24));
    let mask = overlay.mask.and_then(|mask| {
        let mask_center_x = (mask.x_percent - 50.0) * geometry.content_width / 100.0;
        let mask_center_y = (mask.y_percent - 50.0) * geometry.content_height / 100.0;
        let (mask_width, mask_height, resize_enabled) = match mask.shape {
            qicut_project::QiCutMaskShape::Linear => (geometry.content_width, 0.0, [false; 8]),
            qicut_project::QiCutMaskShape::Mirror => (
                geometry.content_width,
                geometry.content_width.min(geometry.content_height) * mask.height_percent / 100.0,
                [false, true, false, false, false, true, false, false],
            ),
            _ => (
                geometry.content_width * mask.width_percent / 100.0,
                geometry.content_height * mask.height_percent / 100.0,
                [true; 8],
            ),
        };
        let mask_angle = angle + mask.rotation_deg.to_radians();
        let project_mask = |local_x: f64, local_y: f64| {
            let mask_offset_x = mask_center_x * angle.cos() - mask_center_y * angle.sin();
            let mask_offset_y = mask_center_x * angle.sin() + mask_center_y * angle.cos();
            let stage_x = geometry.center_x + mask_offset_x + local_x * mask_angle.cos()
                - local_y * mask_angle.sin();
            let stage_y = geometry.center_y
                + mask_offset_y
                + local_x * mask_angle.sin()
                + local_y * mask_angle.cos();
            qicut_composition_layer_stage_to_screen(image_rect, overlay.viewport, stage_x, stage_y)
        };
        let half_mask_width = mask_width / 2.0;
        let half_mask_height = mask_height / 2.0;
        let resize_handles = [
            project_mask(-half_mask_width, -half_mask_height)?,
            project_mask(0.0, -half_mask_height)?,
            project_mask(half_mask_width, -half_mask_height)?,
            project_mask(half_mask_width, 0.0)?,
            project_mask(half_mask_width, half_mask_height)?,
            project_mask(0.0, half_mask_height)?,
            project_mask(-half_mask_width, half_mask_height)?,
            project_mask(-half_mask_width, 0.0)?,
        ];
        let (move_handle, top_midpoint, top_normal) = (
            project_mask(0.0, 0.0)?,
            project_mask(0.0, -half_mask_height)?,
            project_mask(0.0, -half_mask_height - 1.0)?,
        );
        let normal_x = f64::from(top_normal.0 - top_midpoint.0);
        let normal_y = f64::from(top_normal.1 - top_midpoint.1);
        let normal_length = normal_x.hypot(normal_y).max(1.0);
        let mask_rotation_handle =
            (mask.shape != qicut_project::QiCutMaskShape::Ellipse).then(|| {
                (
                    (f64::from(top_midpoint.0) + normal_x * 24.0 / normal_length).round() as i32,
                    (f64::from(top_midpoint.1) + normal_y * 24.0 / normal_length).round() as i32,
                )
            });
        Some(QiCutCompositionLayerMaskOverlayScreenPoints {
            boundary: [
                resize_handles[0],
                resize_handles[2],
                resize_handles[4],
                resize_handles[6],
            ],
            resize_handles,
            resize_enabled,
            move_handle,
            rotation_handle: mask_rotation_handle,
        })
    });
    Some(QiCutCompositionLayerOverlayScreenPoints {
        boundary: [
            local_handles[0],
            local_handles[2],
            local_handles[4],
            local_handles[6],
        ],
        scale_handles: local_handles,
        rotation_handle,
        mask,
    })
}

pub(crate) fn qicut_clip_crop_overlay_screen_points(
    image_rect: (i32, i32, i32, i32),
    overlay: QiCutClipCropOverlay,
) -> Option<QiCutClipCropOverlayScreenPoints> {
    if overlay.stage_width == 0 || overlay.stage_height == 0 {
        return None;
    }
    let geometry = overlay.geometry;
    let half_width = geometry.content_width / 2.0;
    let half_height = geometry.content_height / 2.0;
    let angle = geometry.rotation_deg.to_radians();
    let project = |local_x: f64, local_y: f64| {
        let stage_x = geometry.center_x + local_x * angle.cos() - local_y * angle.sin();
        let stage_y = geometry.center_y + local_x * angle.sin() + local_y * angle.cos();
        qicut_composition_layer_stage_to_screen(image_rect, overlay.viewport, stage_x, stage_y)
    };
    let clip_boundary = [
        project(-half_width, -half_height)?,
        project(half_width, -half_height)?,
        project(half_width, half_height)?,
        project(-half_width, half_height)?,
    ];
    let left = -half_width + geometry.content_width * overlay.crop.left_percent / 100.0;
    let right = half_width - geometry.content_width * overlay.crop.right_percent / 100.0;
    let top = -half_height + geometry.content_height * overlay.crop.top_percent / 100.0;
    let bottom = half_height - geometry.content_height * overlay.crop.bottom_percent / 100.0;
    let crop_boundary = [
        project(left, top)?,
        project(right, top)?,
        project(right, bottom)?,
        project(left, bottom)?,
    ];
    let edge_handles = [
        project(0.0, top)?,
        project(right, 0.0)?,
        project(0.0, bottom)?,
        project(left, 0.0)?,
    ];
    Some(QiCutClipCropOverlayScreenPoints {
        clip_boundary,
        crop_boundary,
        edge_handles,
    })
}

fn qicut_mask_handle_transform_kind(
    mask_points: &QiCutCompositionLayerMaskOverlayScreenPoints,
    overlay: QiCutCompositionLayerOverlay,
    screen_x: i32,
    screen_y: i32,
) -> Option<QiCutCompositionLayerTransformKind> {
    let mask = overlay.mask?;
    let distance_squared = |(handle_x, handle_y): (i32, i32)| {
        let dx = i64::from(screen_x) - i64::from(handle_x);
        let dy = i64::from(screen_y) - i64::from(handle_y);
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    };
    if mask_points
        .rotation_handle
        .is_some_and(|point| distance_squared(point) <= 100)
    {
        return Some(QiCutCompositionLayerTransformKind::MaskRotation);
    }
    let (mask_width, mask_height) = match mask.shape {
        qicut_project::QiCutMaskShape::Linear => (overlay.geometry.content_width, 0.0),
        qicut_project::QiCutMaskShape::Mirror => (
            overlay.geometry.content_width,
            overlay
                .geometry
                .content_width
                .min(overlay.geometry.content_height)
                * mask.height_percent
                / 100.0,
        ),
        _ => (
            overlay.geometry.content_width * mask.width_percent / 100.0,
            overlay.geometry.content_height * mask.height_percent / 100.0,
        ),
    };
    let half_width = mask_width / 2.0;
    let half_height = mask_height / 2.0;
    let handles = [
        (-half_width, -half_height, true, true),
        (0.0, -half_height, false, true),
        (half_width, -half_height, true, true),
        (half_width, 0.0, true, false),
        (half_width, half_height, true, true),
        (0.0, half_height, false, true),
        (-half_width, half_height, true, true),
        (-half_width, 0.0, true, false),
    ];
    if let Some((index, _)) =
        mask_points
            .resize_handles
            .iter()
            .enumerate()
            .find(|(index, point)| {
                mask_points.resize_enabled[*index] && distance_squared(**point) <= 64
            })
    {
        let (local_x, local_y, horizontal, vertical) = handles[index];
        return Some(QiCutCompositionLayerTransformKind::MaskSize {
            local_x,
            local_y,
            horizontal,
            vertical,
        });
    }
    (distance_squared(mask_points.move_handle) <= 100)
        .then_some(QiCutCompositionLayerTransformKind::MaskPosition)
}

pub(crate) fn qicut_selected_clip_mask_overlay(
    state: &QiCutDesktopState,
) -> Option<QiCutCompositionLayerOverlay> {
    if state.inspector_mode == QiCutDesktopInspectorMode::Crop {
        return None;
    }
    let interaction = qicut_selected_clip_interaction(state)?;
    let mask = interaction.mask?;
    let mut position = (interaction.position_x, interaction.position_y);
    if let Some(drag) = state.clip_position_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        position.0 += drag.preview_x - drag.original_x;
        position.1 += drag.preview_y - drag.original_y;
    }
    let mut scale = (interaction.scale_x, interaction.scale_y);
    let mut rotation = interaction.geometry.rotation_deg;
    if let Some(drag) = state.clip_transform_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        match (drag.kind, &drag.preview_value) {
            (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
                scale = (*x, *y)
            }
            (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
                rotation = *value;
            }
            _ => {}
        }
    }
    let mut overlay = QiCutCompositionLayerOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: qicut_clip_screen_geometry_with_override(
            &interaction,
            Some(position),
            Some(scale),
            Some(rotation),
        ),
        mask: Some(mask),
    };
    if let Some(drag) = state.clip_transform_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        let property = qicut_composition_layer_transform_property(drag.kind);
        if matches!(
            drag.kind,
            QiCutCompositionLayerTransformKind::MaskPosition
                | QiCutCompositionLayerTransformKind::MaskSize { .. }
                | QiCutCompositionLayerTransformKind::MaskRotation
        ) {
            overlay.mask =
                qicut_composition_layer_mask_with_value(mask, property, drag.preview_value.clone());
        }
    }
    Some(overlay)
}

pub(crate) fn qicut_selected_clip_transform_overlay(
    state: &QiCutDesktopState,
) -> Option<QiCutCompositionLayerOverlay> {
    let interaction = qicut_selected_clip_interaction(state)?;
    if matches!(interaction.clip.source, QiCutClipSource::Composition { .. })
        || state.composition_layer_animation_target
        || state.inspector_mode != QiCutDesktopInspectorMode::Animation
    {
        return None;
    }
    let mut position = (interaction.position_x, interaction.position_y);
    if let Some(drag) = state.clip_position_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        position.0 += drag.preview_x - drag.original_x;
        position.1 += drag.preview_y - drag.original_y;
    }
    let mut scale = (interaction.scale_x, interaction.scale_y);
    let mut rotation = interaction.geometry.rotation_deg;
    if let Some(drag) = state.clip_transform_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        match (drag.kind, &drag.preview_value) {
            (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
                scale = (*x, *y)
            }
            (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
                rotation = *value;
            }
            _ => {}
        }
    }
    Some(QiCutCompositionLayerOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: qicut_clip_screen_geometry_with_override(
            &interaction,
            Some(position),
            Some(scale),
            Some(rotation),
        ),
        mask: None,
    })
}

pub(crate) fn qicut_selected_clip_crop_overlay(
    state: &QiCutDesktopState,
) -> Option<QiCutClipCropOverlay> {
    if state.inspector_mode != QiCutDesktopInspectorMode::Crop
        || state.composition_layer_animation_target
    {
        return None;
    }
    let interaction = qicut_selected_clip_interaction(state)?;
    let mut position = (interaction.position_x, interaction.position_y);
    if let Some(drag) = state.clip_position_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        position.0 += drag.preview_x - drag.original_x;
        position.1 += drag.preview_y - drag.original_y;
    }
    let mut scale = (interaction.scale_x, interaction.scale_y);
    let mut rotation = interaction.geometry.rotation_deg;
    if let Some(drag) = state.clip_transform_drag.as_ref()
        && drag.clip_id == interaction.clip.id
    {
        match (drag.kind, &drag.preview_value) {
            (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
                scale = (*x, *y)
            }
            (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
                rotation = *value;
            }
            _ => {}
        }
    }
    let crop = state
        .clip_crop_drag
        .as_ref()
        .filter(|drag| drag.clip_id == interaction.clip.id)
        .map_or(interaction.clip.visual.crop, |drag| drag.preview_crop);
    Some(QiCutClipCropOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: qicut_clip_screen_geometry_with_override(
            &interaction,
            Some(position),
            Some(scale),
            Some(rotation),
        ),
        crop,
    })
}

pub(crate) fn qicut_begin_selected_clip_crop_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
) -> Result<bool, String> {
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return Ok(false);
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.inspector_mode != QiCutDesktopInspectorMode::Crop
        || state.composition_layer_animation_target
    {
        return Ok(false);
    }
    let Some(interaction) = qicut_selected_clip_interaction(&state) else {
        return Ok(false);
    };
    let overlay = QiCutClipCropOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        crop: interaction.clip.visual.crop,
    };
    let Some(points) = qicut_clip_crop_overlay_screen_points(image_rect, overlay) else {
        return Ok(false);
    };
    let edge = points
        .edge_handles
        .iter()
        .enumerate()
        .find_map(|(index, (handle_x, handle_y))| {
            let dx = i64::from(screen_x) - i64::from(*handle_x);
            let dy = i64::from(screen_y) - i64::from(*handle_y);
            (dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= 144).then_some(
                [
                    QiCutDesktopCropEdge::Top,
                    QiCutDesktopCropEdge::Right,
                    QiCutDesktopCropEdge::Bottom,
                    QiCutDesktopCropEdge::Left,
                ][index],
            )
        });
    let Some(edge) = edge else {
        return Ok(false);
    };
    let Some((stage_x, stage_y)) = qicut_composition_layer_screen_to_stage(
        image_rect,
        interaction.viewport,
        screen_x,
        screen_y,
    ) else {
        return Ok(false);
    };
    let angle = -interaction.geometry.rotation_deg.to_radians();
    let world_x = stage_x - interaction.geometry.center_x;
    let world_y = stage_y - interaction.geometry.center_y;
    let start_local_x = world_x * angle.cos() - world_y * angle.sin();
    let start_local_y = world_x * angle.sin() + world_y * angle.cos();
    let crop = interaction.clip.visual.crop;
    state.clip_crop_drag = Some(QiCutClipCropDrag {
        edge,
        clip_id: interaction.clip.id,
        expected_revision: interaction.expected_revision,
        image_rect,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        start_local_x,
        start_local_y,
        original_crop: crop,
        preview_crop: crop,
    });
    Ok(true)
}

pub(crate) fn qicut_begin_selected_clip_mask_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
    auto_keyframe: bool,
) -> Result<bool, String> {
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return Ok(false);
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let Some(interaction) = qicut_selected_clip_interaction(&state) else {
        return Ok(false);
    };
    let Some(mask) = interaction.mask else {
        return Ok(false);
    };
    let overlay = QiCutCompositionLayerOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        mask: Some(mask),
    };
    let Some(screen_points) = qicut_composition_layer_overlay_screen_points(image_rect, overlay)
    else {
        return Ok(false);
    };
    let Some(mask_points) = screen_points.mask.as_ref() else {
        return Ok(false);
    };
    let Some(kind) = qicut_mask_handle_transform_kind(mask_points, overlay, screen_x, screen_y)
    else {
        return Ok(false);
    };
    let clip = &interaction.clip;
    let property = qicut_composition_layer_transform_property(kind);
    let original_value = match kind {
        QiCutCompositionLayerTransformKind::MaskPosition => QiCutValue::Vector2 {
            x: mask.x_percent,
            y: mask.y_percent,
        },
        QiCutCompositionLayerTransformKind::MaskSize { .. } => QiCutValue::Vector2 {
            x: mask.width_percent,
            y: mask.height_percent,
        },
        QiCutCompositionLayerTransformKind::MaskRotation => QiCutValue::Scalar {
            value: mask.rotation_deg,
        },
        _ => return Ok(false),
    };
    let keyframes = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let keyframe_mode = auto_keyframe || !keyframes.is_empty();
    let Some((pointer_stage_x, pointer_stage_y)) =
        qicut_composition_layer_screen_to_stage(image_rect, overlay.viewport, screen_x, screen_y)
    else {
        return Ok(false);
    };
    let mask_center = qicut_mask_center_in_geometry(interaction.geometry, mask);
    let (pivot_x, pivot_y, local_rotation_deg) = match kind {
        QiCutCompositionLayerTransformKind::MaskSize { .. } => (
            mask_center.0,
            mask_center.1,
            interaction.geometry.rotation_deg + mask.rotation_deg,
        ),
        QiCutCompositionLayerTransformKind::MaskRotation => (
            mask_center.0,
            mask_center.1,
            interaction.geometry.rotation_deg,
        ),
        _ => (
            interaction.geometry.center_x,
            interaction.geometry.center_y,
            interaction.geometry.rotation_deg,
        ),
    };
    let world_x = pointer_stage_x - pivot_x;
    let world_y = pointer_stage_y - pivot_y;
    let inverse_angle = -local_rotation_deg.to_radians();
    let pointer_local_x = world_x * inverse_angle.cos() - world_y * inverse_angle.sin();
    let pointer_local_y = world_x * inverse_angle.sin() + world_y * inverse_angle.cos();
    let (start_local_x, start_local_y, grab_offset_x, grab_offset_y) = match kind {
        QiCutCompositionLayerTransformKind::MaskSize {
            local_x, local_y, ..
        } => (
            local_x,
            local_y,
            pointer_local_x - local_x,
            pointer_local_y - local_y,
        ),
        _ => (pointer_local_x, pointer_local_y, 0.0, 0.0),
    };
    state.clip_transform_drag = Some(QiCutClipTransformDrag {
        kind,
        clip_id: clip.id.clone(),
        expected_revision: interaction.expected_revision,
        at_us: interaction.at_us,
        image_rect,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        start_local_x,
        start_local_y,
        grab_offset_x,
        grab_offset_y,
        last_angle_rad: world_y.atan2(world_x),
        base_width: interaction.base_width.round().clamp(1.0, 16_384.0) as u32,
        base_height: interaction.base_height.round().clamp(1.0, 16_384.0) as u32,
        visual: clip.visual.clone(),
        mask: Some(mask),
        keyframes,
        original_value: original_value.clone(),
        preview_value: original_value,
        keyframe_mode,
    });
    Ok(true)
}

pub(crate) fn qicut_begin_selected_clip_position_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
    auto_keyframe: bool,
) -> Result<bool, String> {
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return Ok(false);
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.inspector_mode != QiCutDesktopInspectorMode::Animation
        || state.composition_layer_animation_target
    {
        return Ok(false);
    }
    let Some(interaction) = qicut_selected_clip_interaction(&state) else {
        return Ok(false);
    };
    if matches!(interaction.clip.source, QiCutClipSource::Composition { .. }) {
        return Ok(false);
    }
    let overlay = QiCutCompositionLayerOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        mask: None,
    };
    let Some(points) = qicut_composition_layer_overlay_screen_points(image_rect, overlay) else {
        return Ok(false);
    };
    if !qicut_point_in_quad((screen_x, screen_y), points.boundary) {
        return Ok(false);
    }
    let Some((start_stage_x, start_stage_y)) = qicut_composition_layer_screen_to_stage(
        image_rect,
        interaction.viewport,
        screen_x,
        screen_y,
    ) else {
        return Ok(false);
    };
    let clip = &interaction.clip;
    let keyframes = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let (original_x, original_y) = clip
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position)
        .and_then(|track| track.sample(interaction.at_us))
        .and_then(|value| match value {
            QiCutValue::Vector2 { x, y } => Some((x, y)),
            _ => None,
        })
        .unwrap_or((clip.visual.x_px, clip.visual.y_px));
    let keyframe_mode = auto_keyframe || !keyframes.is_empty();
    state.clip_position_drag = Some(QiCutClipPositionDrag {
        clip_id: clip.id.clone(),
        expected_revision: interaction.expected_revision,
        at_us: interaction.at_us,
        image_rect,
        viewport: interaction.viewport,
        start_stage_x,
        start_stage_y,
        visual: clip.visual.clone(),
        keyframes,
        original_x,
        original_y,
        preview_x: original_x,
        preview_y: original_y,
        keyframe_mode,
    });
    Ok(true)
}

pub(crate) fn qicut_begin_selected_clip_transform_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
    auto_keyframe: bool,
) -> Result<bool, String> {
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return Ok(false);
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.inspector_mode != QiCutDesktopInspectorMode::Animation
        || state.composition_layer_animation_target
    {
        return Ok(false);
    }
    let Some(interaction) = qicut_selected_clip_interaction(&state) else {
        return Ok(false);
    };
    if matches!(interaction.clip.source, QiCutClipSource::Composition { .. }) {
        return Ok(false);
    }
    let overlay = QiCutCompositionLayerOverlay {
        stage_width: interaction.viewport.canvas_width,
        stage_height: interaction.viewport.canvas_height,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        mask: None,
    };
    let Some(screen_points) = qicut_composition_layer_overlay_screen_points(image_rect, overlay)
    else {
        return Ok(false);
    };
    let distance_squared = |(handle_x, handle_y): (i32, i32)| {
        let dx = i64::from(screen_x) - i64::from(handle_x);
        let dy = i64::from(screen_y) - i64::from(handle_y);
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    };
    let kind = if distance_squared(screen_points.rotation_handle) <= 100 {
        Some(QiCutCompositionLayerTransformKind::Rotation)
    } else {
        let half_width = interaction.geometry.content_width / 2.0;
        let half_height = interaction.geometry.content_height / 2.0;
        let handles = [
            (-half_width, -half_height, true, true),
            (0.0, -half_height, false, true),
            (half_width, -half_height, true, true),
            (half_width, 0.0, true, false),
            (half_width, half_height, true, true),
            (0.0, half_height, false, true),
            (-half_width, half_height, true, true),
            (-half_width, 0.0, true, false),
        ];
        screen_points
            .scale_handles
            .iter()
            .enumerate()
            .find(|(_, point)| distance_squared(**point) <= 64)
            .map(|(index, _)| {
                let (local_x, local_y, horizontal, vertical) = handles[index];
                QiCutCompositionLayerTransformKind::Scale {
                    local_x,
                    local_y,
                    horizontal,
                    vertical,
                }
            })
    };
    let Some(
        kind @ (QiCutCompositionLayerTransformKind::Scale { .. }
        | QiCutCompositionLayerTransformKind::Rotation),
    ) = kind
    else {
        return Ok(false);
    };
    let (property, original_value) = match kind {
        QiCutCompositionLayerTransformKind::Scale { .. } => (
            QiCutAnimatedProperty::Scale,
            QiCutValue::Vector2 {
                x: interaction.scale_x,
                y: interaction.scale_y,
            },
        ),
        QiCutCompositionLayerTransformKind::Rotation => (
            QiCutAnimatedProperty::RotationDeg,
            QiCutValue::Scalar {
                value: interaction.geometry.rotation_deg,
            },
        ),
        _ => unreachable!(),
    };
    let keyframes = interaction
        .clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let keyframe_mode = auto_keyframe || !keyframes.is_empty();
    let Some((pointer_stage_x, pointer_stage_y)) = qicut_composition_layer_screen_to_stage(
        image_rect,
        interaction.viewport,
        screen_x,
        screen_y,
    ) else {
        return Ok(false);
    };
    let world_x = pointer_stage_x - interaction.geometry.center_x;
    let world_y = pointer_stage_y - interaction.geometry.center_y;
    let angle = -interaction.geometry.rotation_deg.to_radians();
    let pointer_local_x = world_x * angle.cos() - world_y * angle.sin();
    let pointer_local_y = world_x * angle.sin() + world_y * angle.cos();
    let (start_local_x, start_local_y, grab_offset_x, grab_offset_y) = match kind {
        QiCutCompositionLayerTransformKind::Scale {
            local_x, local_y, ..
        } => (
            local_x,
            local_y,
            pointer_local_x - local_x,
            pointer_local_y - local_y,
        ),
        QiCutCompositionLayerTransformKind::Rotation => {
            (pointer_local_x, pointer_local_y, 0.0, 0.0)
        }
        _ => unreachable!(),
    };
    state.clip_transform_drag = Some(QiCutClipTransformDrag {
        kind,
        clip_id: interaction.clip.id.clone(),
        expected_revision: interaction.expected_revision,
        at_us: interaction.at_us,
        image_rect,
        viewport: interaction.viewport,
        geometry: interaction.geometry,
        start_local_x,
        start_local_y,
        grab_offset_x,
        grab_offset_y,
        last_angle_rad: world_y.atan2(world_x),
        base_width: interaction.base_width.round().clamp(1.0, 16_384.0) as u32,
        base_height: interaction.base_height.round().clamp(1.0, 16_384.0) as u32,
        visual: interaction.clip.visual.clone(),
        mask: interaction.mask,
        keyframes,
        original_value: original_value.clone(),
        preview_value: original_value,
        keyframe_mode,
    });
    Ok(true)
}

fn qicut_point_in_quad(point: (i32, i32), boundary: [(i32, i32); 4]) -> bool {
    let (x, y) = (f64::from(point.0), f64::from(point.1));
    let mut inside = false;
    let mut previous = boundary.len() - 1;
    for current in 0..boundary.len() {
        let (current_x, current_y) = (
            f64::from(boundary[current].0),
            f64::from(boundary[current].1),
        );
        let (previous_x, previous_y) = (
            f64::from(boundary[previous].0),
            f64::from(boundary[previous].1),
        );
        if (current_y > y) != (previous_y > y)
            && x < (previous_x - current_x) * (y - current_y) / (previous_y - current_y) + current_x
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

pub(crate) fn qicut_clip_position_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.clip_position_drag.is_some())
}

pub(crate) fn qicut_update_clip_position_drag(screen_x: i32, screen_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.clip_position_drag.as_mut() else {
        return;
    };
    let Some((stage_x, stage_y)) =
        qicut_composition_layer_screen_to_stage(drag.image_rect, drag.viewport, screen_x, screen_y)
    else {
        return;
    };
    drag.preview_x = (drag.original_x + stage_x - drag.start_stage_x).clamp(-65_536.0, 65_536.0);
    drag.preview_y = (drag.original_y + stage_y - drag.start_stage_y).clamp(-65_536.0, 65_536.0);
    state.status = format!(
        "Moving selected QiCut clip to {:.1}, {:.1}px",
        drag.preview_x, drag.preview_y
    );
}

pub(crate) fn qicut_finish_clip_position_drag() -> Result<bool, String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(drag) = state.clip_position_drag.take() else {
        return Ok(false);
    };
    let moved = (drag.preview_x - drag.original_x).abs() > f64::EPSILON
        || (drag.preview_y - drag.original_y).abs() > f64::EPSILON;
    drop(state);
    if !moved {
        return Ok(false);
    }
    let status = format!(
        "Moved QiCut clip to {:.1}, {:.1}px",
        drag.preview_x, drag.preview_y
    );
    if drag.keyframe_mode {
        let mut keyframes = drag.keyframes;
        let value = QiCutValue::Vector2 {
            x: drag.preview_x,
            y: drag.preview_y,
        };
        if let Some(existing) = keyframes
            .iter_mut()
            .find(|keyframe| keyframe.at_us == drag.at_us)
        {
            existing.value = value;
        } else {
            let insertion = keyframes.partition_point(|keyframe| keyframe.at_us < drag.at_us);
            keyframes.insert(
                insertion,
                QiCutKeyframe {
                    at_us: drag.at_us,
                    value,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                },
            );
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetClipKeyframes {
                clip_id: drag.clip_id,
                property: QiCutAnimatedProperty::Position,
                keyframes,
            },
            status,
            drag.expected_revision,
        )?;
    } else {
        let visual = qicut_project::QiCutClipVisual {
            x_px: drag.preview_x,
            y_px: drag.preview_y,
            ..drag.visual
        };
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetClipVisual {
                clip_id: drag.clip_id,
                visual,
            },
            status,
            drag.expected_revision,
        )?;
    }
    Ok(true)
}

pub(crate) fn qicut_cancel_clip_position_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.clip_position_drag = None;
    }
}

pub(crate) fn qicut_clip_crop_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.clip_crop_drag.is_some())
}

pub(crate) fn qicut_update_clip_crop_drag(screen_x: i32, screen_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.clip_crop_drag.as_mut() else {
        return;
    };
    let Some((stage_x, stage_y)) =
        qicut_composition_layer_screen_to_stage(drag.image_rect, drag.viewport, screen_x, screen_y)
    else {
        return;
    };
    let angle = -drag.geometry.rotation_deg.to_radians();
    let world_x = stage_x - drag.geometry.center_x;
    let world_y = stage_y - drag.geometry.center_y;
    let local_x = world_x * angle.cos() - world_y * angle.sin();
    let local_y = world_x * angle.sin() + world_y * angle.cos();
    let delta_x_percent =
        (local_x - drag.start_local_x) * 100.0 / drag.geometry.content_width.max(1.0);
    let delta_y_percent =
        (local_y - drag.start_local_y) * 100.0 / drag.geometry.content_height.max(1.0);
    let mut crop = drag.original_crop;
    match drag.edge {
        QiCutDesktopCropEdge::Top => {
            crop.top_percent = (crop.top_percent + delta_y_percent).clamp(-100.0, 100.0);
        }
        QiCutDesktopCropEdge::Right => {
            crop.right_percent = (crop.right_percent - delta_x_percent).clamp(-100.0, 100.0);
        }
        QiCutDesktopCropEdge::Bottom => {
            crop.bottom_percent = (crop.bottom_percent - delta_y_percent).clamp(-100.0, 100.0);
        }
        QiCutDesktopCropEdge::Left => {
            crop.left_percent = (crop.left_percent + delta_x_percent).clamp(-100.0, 100.0);
        }
    }
    drag.preview_crop = crop;
    let value = match drag.edge {
        QiCutDesktopCropEdge::Top => crop.top_percent,
        QiCutDesktopCropEdge::Right => crop.right_percent,
        QiCutDesktopCropEdge::Bottom => crop.bottom_percent,
        QiCutDesktopCropEdge::Left => crop.left_percent,
    };
    state.status = format!("Adjusting QiCut clip {:?} crop to {value:.1}%", drag.edge);
}

pub(crate) fn qicut_finish_clip_crop_drag() -> Result<bool, String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(drag) = state.clip_crop_drag.take() else {
        return Ok(false);
    };
    if drag.preview_crop == drag.original_crop {
        return Ok(false);
    }
    let status = format!("Adjusted QiCut clip {:?} crop", drag.edge);
    drop(state);
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetClipCrop {
            clip_id: drag.clip_id,
            crop: drag.preview_crop,
        },
        status,
        drag.expected_revision,
    )?;
    Ok(true)
}

pub(crate) fn qicut_cancel_clip_crop_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.clip_crop_drag = None;
    }
}

pub(crate) fn qicut_clip_transform_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.clip_transform_drag.is_some())
}

pub(crate) fn qicut_update_clip_transform_drag(screen_x: i32, screen_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.clip_transform_drag.as_mut() else {
        return;
    };
    let Some((stage_x, stage_y)) =
        qicut_composition_layer_screen_to_stage(drag.image_rect, drag.viewport, screen_x, screen_y)
    else {
        return;
    };
    let world_x = stage_x - drag.geometry.center_x;
    let world_y = stage_y - drag.geometry.center_y;
    match drag.kind {
        QiCutCompositionLayerTransformKind::Scale {
            horizontal,
            vertical,
            ..
        } => {
            let angle = -drag.geometry.rotation_deg.to_radians();
            let local_x = world_x * angle.cos() - world_y * angle.sin();
            let local_y = world_x * angle.sin() + world_y * angle.cos();
            if let QiCutValue::Vector2 { x, y } = &drag.original_value {
                let scale_x = if drag.start_local_x.abs() > f64::EPSILON {
                    ((local_x - drag.grab_offset_x) / drag.start_local_x).abs()
                } else {
                    1.0
                };
                let scale_y = if drag.start_local_y.abs() > f64::EPSILON {
                    ((local_y - drag.grab_offset_y) / drag.start_local_y).abs()
                } else {
                    1.0
                };
                let maximum_x = (16_384.0 / f64::from(drag.base_width)).min(32.0).max(*x);
                let maximum_y = (16_384.0 / f64::from(drag.base_height)).min(32.0).max(*y);
                drag.preview_value = QiCutValue::Vector2 {
                    x: if horizontal {
                        (*x * scale_x).clamp(0.01, maximum_x)
                    } else {
                        *x
                    },
                    y: if vertical {
                        (*y * scale_y).clamp(0.01, maximum_y)
                    } else {
                        *y
                    },
                };
            }
        }
        QiCutCompositionLayerTransformKind::Rotation => {
            let angle = world_y.atan2(world_x);
            let delta = (angle - drag.last_angle_rad + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            if let QiCutValue::Scalar { value } = &drag.preview_value {
                drag.preview_value = QiCutValue::Scalar {
                    value: (*value + delta.to_degrees()).clamp(-36_000.0, 36_000.0),
                };
            }
            drag.last_angle_rad = angle;
        }
        QiCutCompositionLayerTransformKind::MaskPosition => {
            let angle = -drag.geometry.rotation_deg.to_radians();
            let local_x = world_x * angle.cos() - world_y * angle.sin();
            let local_y = world_x * angle.sin() + world_y * angle.cos();
            if let QiCutValue::Vector2 { x, y } = &drag.original_value {
                drag.preview_value = QiCutValue::Vector2 {
                    x: (*x
                        + (local_x - drag.start_local_x) * 100.0
                            / drag.geometry.content_width.max(1.0))
                    .clamp(-500.0, 600.0),
                    y: (*y
                        + (local_y - drag.start_local_y) * 100.0
                            / drag.geometry.content_height.max(1.0))
                    .clamp(-500.0, 600.0),
                };
            }
        }
        QiCutCompositionLayerTransformKind::MaskSize {
            horizontal,
            vertical,
            ..
        } => {
            let Some(mask) = drag.mask else { return };
            let pivot = qicut_mask_center_in_geometry(drag.geometry, mask);
            let world_x = stage_x - pivot.0;
            let world_y = stage_y - pivot.1;
            let angle = -(drag.geometry.rotation_deg + mask.rotation_deg).to_radians();
            let local_x = world_x * angle.cos() - world_y * angle.sin();
            let local_y = world_x * angle.sin() + world_y * angle.cos();
            if let QiCutValue::Vector2 { x, y } = &drag.original_value {
                let minimum = if matches!(
                    mask.shape,
                    qicut_project::QiCutMaskShape::Ellipse
                        | qicut_project::QiCutMaskShape::Rect
                        | qicut_project::QiCutMaskShape::Diamond
                        | qicut_project::QiCutMaskShape::Star
                        | qicut_project::QiCutMaskShape::Heart
                ) {
                    0.5
                } else {
                    0.0
                };
                let scale_x = if drag.start_local_x.abs() > f64::EPSILON {
                    ((local_x - drag.grab_offset_x) / drag.start_local_x).abs()
                } else {
                    1.0
                };
                let scale_y = if drag.start_local_y.abs() > f64::EPSILON {
                    ((local_y - drag.grab_offset_y) / drag.start_local_y).abs()
                } else {
                    1.0
                };
                drag.preview_value = QiCutValue::Vector2 {
                    x: if horizontal {
                        (*x * scale_x).clamp(minimum, 1000.0)
                    } else {
                        *x
                    },
                    y: if vertical {
                        (*y * scale_y).clamp(minimum, 1000.0)
                    } else {
                        *y
                    },
                };
            }
        }
        QiCutCompositionLayerTransformKind::MaskRotation => {
            let Some(mask) = drag.mask else { return };
            let pivot = qicut_mask_center_in_geometry(drag.geometry, mask);
            let angle = (stage_y - pivot.1).atan2(stage_x - pivot.0);
            let delta = (angle - drag.last_angle_rad + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            if let QiCutValue::Scalar { value } = &drag.preview_value {
                drag.preview_value = QiCutValue::Scalar {
                    value: (*value + delta.to_degrees()).clamp(-180.0, 180.0),
                };
            }
            drag.last_angle_rad = angle;
        }
    }
    state.status = match (&drag.kind, &drag.preview_value) {
        (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
            format!(
                "Resizing QiCut clip to {:.1} × {:.1}px",
                f64::from(drag.base_width) * x,
                f64::from(drag.base_height) * y
            )
        }
        (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
            format!("Rotating QiCut clip to {value:.1}°")
        }
        (QiCutCompositionLayerTransformKind::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            format!("Moving QiCut clip mask to {x:.1}%, {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskSize { .. }, QiCutValue::Vector2 { x, y }) => {
            format!("Resizing QiCut clip mask to {x:.1}% × {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskRotation, QiCutValue::Scalar { value }) => {
            format!("Rotating QiCut clip mask to {value:.1}°")
        }
        _ => "Transforming selected QiCut clip".to_owned(),
    };
}

pub(crate) fn qicut_finish_clip_transform_drag() -> Result<bool, String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(drag) = state.clip_transform_drag.take() else {
        return Ok(false);
    };
    drop(state);
    qicut_apply_clip_transform_drag(drag)
}

pub(crate) fn qicut_cancel_clip_transform_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.clip_transform_drag = None;
    }
}

pub(crate) fn qicut_begin_selected_composition_layer_transform_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
    auto_keyframe: bool,
) -> Result<bool, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let Some(interaction) = qicut_selected_composition_layer_interaction(&state) else {
        return Ok(false);
    };
    let Some(overlay) = qicut_composition_layer_overlay_for_interaction(&interaction) else {
        return Ok(false);
    };
    let Some(screen_points) = qicut_composition_layer_overlay_screen_points(image_rect, overlay)
    else {
        return Ok(false);
    };
    let distance_squared = |(handle_x, handle_y): (i32, i32)| {
        let dx = i64::from(screen_x) - i64::from(handle_x);
        let dy = i64::from(screen_y) - i64::from(handle_y);
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    };
    let mask_kind = screen_points.mask.as_ref().and_then(|mask_points| {
        qicut_mask_handle_transform_kind(mask_points, overlay, screen_x, screen_y)
    });
    let kind = mask_kind.or_else(|| {
        if distance_squared(screen_points.rotation_handle) <= 100 {
            return Some(QiCutCompositionLayerTransformKind::Rotation);
        }
        let half_width = overlay.geometry.content_width / 2.0;
        let half_height = overlay.geometry.content_height / 2.0;
        let handles = [
            (-half_width, -half_height, true, true),
            (0.0, -half_height, false, true),
            (half_width, -half_height, true, true),
            (half_width, 0.0, true, false),
            (half_width, half_height, true, true),
            (0.0, half_height, false, true),
            (-half_width, half_height, true, true),
            (-half_width, 0.0, true, false),
        ];
        screen_points
            .scale_handles
            .iter()
            .enumerate()
            .find(|(_, point)| distance_squared(**point) <= 64)
            .map(|(index, _)| {
                let (local_x, local_y, horizontal, vertical) = handles[index];
                QiCutCompositionLayerTransformKind::Scale {
                    local_x,
                    local_y,
                    horizontal,
                    vertical,
                }
            })
    });
    let Some(kind) = kind else {
        return Ok(false);
    };
    let layer = &interaction.layer;
    let (property, original_value) = match kind {
        QiCutCompositionLayerTransformKind::Scale { .. } => {
            let scale = layer
                .animations
                .iter()
                .find(|track| track.property == QiCutAnimatedProperty::Scale)
                .and_then(|track| track.sample(interaction.at_us))
                .and_then(|value| match value {
                    QiCutValue::Vector2 { x, y } => Some((x, y)),
                    _ => None,
                })
                .unwrap_or((1.0, 1.0));
            (
                QiCutAnimatedProperty::Scale,
                QiCutValue::Vector2 {
                    x: scale.0,
                    y: scale.1,
                },
            )
        }
        QiCutCompositionLayerTransformKind::Rotation => {
            let value = layer
                .animations
                .iter()
                .find(|track| track.property == QiCutAnimatedProperty::RotationDeg)
                .and_then(|track| track.sample(interaction.at_us))
                .and_then(|value| match value {
                    QiCutValue::Scalar { value } => Some(value),
                    _ => None,
                })
                .unwrap_or(layer.visual.rotation_deg);
            (
                QiCutAnimatedProperty::RotationDeg,
                QiCutValue::Scalar { value },
            )
        }
        QiCutCompositionLayerTransformKind::MaskPosition => {
            let Some(mask) = overlay.mask else {
                return Ok(false);
            };
            (
                QiCutAnimatedProperty::MaskPosition,
                QiCutValue::Vector2 {
                    x: mask.x_percent,
                    y: mask.y_percent,
                },
            )
        }
        QiCutCompositionLayerTransformKind::MaskSize { .. } => {
            let Some(mask) = overlay.mask else {
                return Ok(false);
            };
            (
                QiCutAnimatedProperty::MaskSize,
                QiCutValue::Vector2 {
                    x: mask.width_percent,
                    y: mask.height_percent,
                },
            )
        }
        QiCutCompositionLayerTransformKind::MaskRotation => {
            let Some(mask) = overlay.mask else {
                return Ok(false);
            };
            (
                QiCutAnimatedProperty::MaskRotationDeg,
                QiCutValue::Scalar {
                    value: mask.rotation_deg,
                },
            )
        }
    };
    let keyframes = layer
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let keyframe_mode = auto_keyframe || !keyframes.is_empty();
    let Some((pointer_stage_x, pointer_stage_y)) =
        qicut_composition_layer_screen_to_stage(image_rect, overlay.viewport, screen_x, screen_y)
    else {
        return Ok(false);
    };
    let mask = overlay.mask;
    let mask_center = mask.map(|mask| {
        let local_x = (mask.x_percent - 50.0) * overlay.geometry.content_width / 100.0;
        let local_y = (mask.y_percent - 50.0) * overlay.geometry.content_height / 100.0;
        let angle = overlay.geometry.rotation_deg.to_radians();
        (
            overlay.geometry.center_x + local_x * angle.cos() - local_y * angle.sin(),
            overlay.geometry.center_y + local_x * angle.sin() + local_y * angle.cos(),
        )
    });
    let (pivot_x, pivot_y, local_rotation_deg) = match kind {
        QiCutCompositionLayerTransformKind::MaskSize { .. } => {
            let Some((center_x, center_y)) = mask_center else {
                return Ok(false);
            };
            let Some(mask) = mask else {
                return Ok(false);
            };
            (
                center_x,
                center_y,
                overlay.geometry.rotation_deg + mask.rotation_deg,
            )
        }
        QiCutCompositionLayerTransformKind::MaskRotation => {
            let Some((center_x, center_y)) = mask_center else {
                return Ok(false);
            };
            (center_x, center_y, overlay.geometry.rotation_deg)
        }
        _ => (
            overlay.geometry.center_x,
            overlay.geometry.center_y,
            overlay.geometry.rotation_deg,
        ),
    };
    let world_x = pointer_stage_x - pivot_x;
    let world_y = pointer_stage_y - pivot_y;
    let angle = -local_rotation_deg.to_radians();
    let pointer_local_x = world_x * angle.cos() - world_y * angle.sin();
    let pointer_local_y = world_x * angle.sin() + world_y * angle.cos();
    let (start_local_x, start_local_y, grab_offset_x, grab_offset_y) = match kind {
        QiCutCompositionLayerTransformKind::Scale {
            local_x, local_y, ..
        }
        | QiCutCompositionLayerTransformKind::MaskSize {
            local_x, local_y, ..
        } => (
            local_x,
            local_y,
            pointer_local_x - local_x,
            pointer_local_y - local_y,
        ),
        QiCutCompositionLayerTransformKind::Rotation => {
            (pointer_local_x, pointer_local_y, 0.0, 0.0)
        }
        QiCutCompositionLayerTransformKind::MaskPosition
        | QiCutCompositionLayerTransformKind::MaskRotation => {
            (pointer_local_x, pointer_local_y, 0.0, 0.0)
        }
    };
    let last_angle_rad = world_y.atan2(world_x);
    let (base_width, base_height) = (
        layer
            .visual
            .width_px
            .unwrap_or(interaction.stage_width)
            .max(1),
        layer
            .visual
            .height_px
            .unwrap_or(interaction.stage_height)
            .max(1),
    );
    let preview_value = original_value.clone();
    state.composition_layer_transform_drag = Some(QiCutCompositionLayerTransformDrag {
        kind,
        composition_id: interaction.composition_id,
        layer_id: layer.id.clone(),
        expected_revision: interaction.expected_revision,
        at_us: interaction.at_us,
        image_rect,
        viewport: overlay.viewport,
        center_x: pivot_x,
        center_y: pivot_y,
        rotation_deg: local_rotation_deg,
        start_local_x,
        start_local_y,
        grab_offset_x,
        grab_offset_y,
        last_angle_rad,
        base_width,
        base_height,
        content_width: overlay.geometry.content_width,
        content_height: overlay.geometry.content_height,
        visual: layer.visual.clone(),
        mask,
        keyframes,
        original_value,
        preview_value,
        keyframe_mode,
    });
    Ok(true)
}

pub(crate) fn qicut_hit_test_selected_composition_layer(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
) -> Option<usize> {
    let state = qicut_lock_state()?;
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return None;
    }
    let interaction = qicut_selected_composition_layer_interaction(&state)?;
    let (stage_x, stage_y) = qicut_composition_layer_screen_to_stage(
        image_rect,
        interaction.viewport,
        screen_x,
        screen_y,
    )?;
    state
        .project
        .as_ref()?
        .compositions
        .iter()
        .find(|composition| composition.id == interaction.composition_id)?
        .layers
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, layer)| {
            let geometry = qicut_composition_layer_screen_geometry(
                layer,
                interaction.stage_width,
                interaction.stage_height,
                interaction.at_us,
            )?;
            let local_x = stage_x - geometry.center_x;
            let local_y = stage_y - geometry.center_y;
            let angle = -geometry.rotation_deg.to_radians();
            let unrotated_x = local_x * angle.cos() - local_y * angle.sin();
            let unrotated_y = local_x * angle.sin() + local_y * angle.cos();
            (unrotated_x.abs() <= geometry.content_width / 2.0
                && unrotated_y.abs() <= geometry.content_height / 2.0)
                .then_some(index)
        })
}

pub(crate) fn qicut_selected_composition_layer_index() -> Option<usize> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let composition = qicut_selected_composition_in_project(project, clip_id)?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    composition
        .layers
        .iter()
        .position(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| (!composition.layers.is_empty()).then_some(0))
}

pub(crate) fn qicut_selected_composition_layer_overlay(
    state: &QiCutDesktopState,
) -> Option<QiCutCompositionLayerOverlay> {
    let interaction = qicut_selected_composition_layer_interaction(state)?;
    qicut_composition_layer_overlay_for_interaction(&interaction)
}

pub(crate) fn qicut_begin_selected_composition_layer_drag(
    image_rect: (i32, i32, i32, i32),
    screen_x: i32,
    screen_y: i32,
    auto_keyframe: bool,
) -> Result<bool, String> {
    if !(image_rect.0..image_rect.2).contains(&screen_x)
        || !(image_rect.1..image_rect.3).contains(&screen_y)
    {
        return Ok(false);
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy
        || state.canvas_panel_open
        || state.review_panel_open
        || state.inspector_mode != QiCutDesktopInspectorMode::Animation
        || !state.composition_layer_animation_target
    {
        return Ok(false);
    }
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before moving a composition layer".to_owned())?;
    let selected_clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a composition clip before moving a layer".to_owned())?;
    let selected_clip = sequence
        .tracks
        .iter()
        .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == selected_clip_id)
        .ok_or_else(|| "Selected composition clip is not in the active sequence".to_owned())?;
    let composition_id = match &selected_clip.source {
        QiCutClipSource::Composition { composition_id } => composition_id.clone(),
        QiCutClipSource::Asset { .. } => return Ok(false),
    };
    let composition = project
        .compositions
        .iter()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| "Selected composition no longer exists".to_owned())?;
    if !qicut_composition_clip_allows_direct_layer_edit(selected_clip, sequence) {
        return Err(
            "Direct layer editing requires a sequence-sized outer output without 3D transforms"
                .to_owned(),
        );
    }
    let animation_time_us = qicut_composition_clip_animation_time(selected_clip, state.playhead_us)
        .ok_or_else(|| "Move the playhead inside the selected composition clip first".to_owned())?;
    let viewport =
        qicut_composition_layer_viewport(selected_clip, composition, sequence, animation_time_us)
            .ok_or_else(|| {
            "The selected composition does not have a usable sequence viewport".to_owned()
        })?;
    let clip_duration_us = selected_clip
        .timeline_duration_us()
        .ok_or_else(|| "Selected composition clip has an invalid timeline range".to_owned())?;
    let elapsed_us = state
        .playhead_us
        .checked_sub(selected_clip.start_us)
        .filter(|elapsed_us| *elapsed_us <= clip_duration_us)
        .ok_or_else(|| "Move the playhead inside the selected composition clip first".to_owned())?;
    let denominator = u128::from(selected_clip.playback_rate.denominator);
    if denominator == 0 {
        return Err("Selected composition clip has an invalid playback rate".to_owned());
    }
    let source_elapsed_us = (u128::from(elapsed_us)
        .saturating_mul(u128::from(selected_clip.playback_rate.numerator))
        / denominator)
        .min(u128::from(u64::MAX)) as u64;
    let at_us = selected_clip
        .source_in_us
        .checked_add(source_elapsed_us)
        .ok_or_else(|| "Composition animation time overflows".to_owned())?;
    if at_us > composition.duration_us {
        return Err("The playhead is beyond the selected composition's duration".to_owned());
    }
    let selected_layer_id = state.selected_composition_layer_id.as_deref();
    let layer = composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_layer_id)
        .or_else(|| composition.layers.first())
        .ok_or_else(|| "Selected composition has no layers".to_owned())?;
    let position_keyframes = layer
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let keyframe_mode = auto_keyframe || !position_keyframes.is_empty();
    let (original_x, original_y) = if keyframe_mode && !position_keyframes.is_empty() {
        match layer
            .animations
            .iter()
            .find(|track| track.property == QiCutAnimatedProperty::Position)
            .and_then(|track| track.sample(at_us))
        {
            Some(QiCutValue::Vector2 { x, y }) => (x, y),
            Some(_) => {
                return Err("The selected layer's position track has an invalid value".to_owned());
            }
            None => (layer.visual.x_px, layer.visual.y_px),
        }
    } else {
        (layer.visual.x_px, layer.visual.y_px)
    };
    let Some((start_stage_x, start_stage_y)) =
        qicut_composition_layer_screen_to_stage(image_rect, viewport, screen_x, screen_y)
    else {
        return Ok(false);
    };
    state.composition_layer_drag = Some(QiCutCompositionLayerDrag {
        composition_id,
        layer_id: layer.id.clone(),
        expected_revision: project.revision,
        image_rect,
        viewport,
        start_stage_x,
        start_stage_y,
        at_us,
        original_x,
        original_y,
        preview_x: original_x,
        preview_y: original_y,
        visual: layer.visual.clone(),
        position_keyframes,
        keyframe_mode,
    });
    Ok(true)
}

pub(crate) fn qicut_composition_layer_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| {
        state.composition_layer_drag.is_some() || state.composition_layer_transform_drag.is_some()
    })
}

pub(crate) fn qicut_composition_layer_drag_bounds(
    state: &QiCutDesktopState,
) -> Option<QiCutCompositionLayerOverlay> {
    if let Some(drag) = state.composition_layer_drag.as_ref() {
        let interaction = qicut_selected_composition_layer_interaction(state)?;
        if interaction.composition_id != drag.composition_id
            || interaction.layer.id != drag.layer_id
        {
            return None;
        }
        let selected_layer_id = state.selected_composition_layer_id.as_deref();
        if selected_layer_id.is_some_and(|layer_id| layer_id != drag.layer_id) {
            return None;
        }
        let mut overlay = QiCutCompositionLayerOverlay {
            stage_width: interaction.stage_width,
            stage_height: interaction.stage_height,
            viewport: drag.viewport,
            geometry: qicut_composition_layer_screen_geometry(
                &interaction.layer,
                interaction.stage_width,
                interaction.stage_height,
                drag.at_us,
            )?,
            mask: qicut_composition_layer_mask_at(&interaction.layer, drag.at_us),
        };
        let delta_x = drag.preview_x - drag.original_x;
        let delta_y = drag.preview_y - drag.original_y;
        overlay.geometry.bounds_x += delta_x;
        overlay.geometry.bounds_y += delta_y;
        overlay.geometry.center_x += delta_x;
        overlay.geometry.center_y += delta_y;
        return Some(overlay);
    }
    let drag = state.composition_layer_transform_drag.as_ref()?;
    let interaction = qicut_selected_composition_layer_interaction(state)?;
    if interaction.composition_id != drag.composition_id || interaction.layer.id != drag.layer_id {
        return None;
    }
    let (scale_override, rotation_override) = match (&drag.kind, &drag.preview_value) {
        (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
            (Some((*x, *y)), None)
        }
        (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
            (None, Some(*value))
        }
        (QiCutCompositionLayerTransformKind::MaskPosition, _)
        | (QiCutCompositionLayerTransformKind::MaskSize { .. }, _)
        | (QiCutCompositionLayerTransformKind::MaskRotation, _) => (None, None),
        _ => return None,
    };
    let mut overlay = QiCutCompositionLayerOverlay {
        stage_width: interaction.stage_width,
        stage_height: interaction.stage_height,
        viewport: drag.viewport,
        geometry: qicut_composition_layer_screen_geometry_with_override(
            &interaction.layer,
            interaction.stage_width,
            interaction.stage_height,
            drag.at_us,
            scale_override,
            rotation_override,
        )?,
        mask: qicut_composition_layer_mask_at(&interaction.layer, drag.at_us),
    };
    if matches!(
        drag.kind,
        QiCutCompositionLayerTransformKind::MaskPosition
            | QiCutCompositionLayerTransformKind::MaskSize { .. }
            | QiCutCompositionLayerTransformKind::MaskRotation
    ) {
        let property = qicut_composition_layer_transform_property(drag.kind);
        overlay.mask = overlay.mask.and_then(|mask| {
            qicut_composition_layer_mask_with_value(mask, property, drag.preview_value.clone())
        });
    }
    Some(overlay)
}

pub(crate) fn qicut_nudge_selected_composition_layer(
    dx_px: f64,
    dy_px: f64,
    auto_keyframe: bool,
) -> Result<(), String> {
    let (_, layer, _, _, at_us) = qicut_selected_composition_layer_animation_context()?;
    let position_track = layer
        .animations
        .iter()
        .find(|track| track.property == QiCutAnimatedProperty::Position);
    let has_position_keyframes = position_track.is_some_and(|track| !track.keyframes.is_empty());
    let (x, y) = match position_track.and_then(|track| track.sample(at_us)) {
        Some(QiCutValue::Vector2 { x, y }) => (x, y),
        Some(_) => {
            return Err("The selected layer's position track has an invalid value".to_owned());
        }
        None => (layer.visual.x_px, layer.visual.y_px),
    };
    let next_x = (x + dx_px).clamp(-65_536.0, 65_536.0);
    let next_y = (y + dy_px).clamp(-65_536.0, 65_536.0);
    let value = format!("{next_x:.3}, {next_y:.3}");
    if auto_keyframe || has_position_keyframes {
        qicut_set_selected_clip_keyframe(
            QiCutAnimatedProperty::Position,
            &value,
            QiCutEasing::Linear,
        )
    } else {
        qicut_set_selected_clip_static_transform(QiCutAnimatedProperty::Position, &value)
    }
}

pub(crate) fn qicut_update_composition_layer_drag(screen_x: i32, screen_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    if let Some(drag) = state.composition_layer_transform_drag.as_mut() {
        let Some((stage_x, stage_y)) = qicut_composition_layer_screen_to_stage(
            drag.image_rect,
            drag.viewport,
            screen_x,
            screen_y,
        ) else {
            return;
        };
        let world_x = stage_x - drag.center_x;
        let world_y = stage_y - drag.center_y;
        match drag.kind {
            QiCutCompositionLayerTransformKind::Scale {
                horizontal,
                vertical,
                ..
            }
            | QiCutCompositionLayerTransformKind::MaskSize {
                horizontal,
                vertical,
                ..
            } => {
                let angle = -drag.rotation_deg.to_radians();
                let local_x = world_x * angle.cos() - world_y * angle.sin();
                let local_y = world_x * angle.sin() + world_y * angle.cos();
                if let QiCutValue::Vector2 { x, y } = &drag.original_value {
                    let mask_size = matches!(
                        drag.kind,
                        QiCutCompositionLayerTransformKind::MaskSize { .. }
                    );
                    let minimum = if mask_size
                        && drag.mask.is_some_and(|mask| {
                            matches!(
                                mask.shape,
                                qicut_project::QiCutMaskShape::Ellipse
                                    | qicut_project::QiCutMaskShape::Rect
                                    | qicut_project::QiCutMaskShape::Diamond
                                    | qicut_project::QiCutMaskShape::Star
                                    | qicut_project::QiCutMaskShape::Heart
                            )
                        }) {
                        0.5
                    } else if mask_size {
                        0.0
                    } else {
                        0.01
                    };
                    let maximum_x = if mask_size {
                        1000.0
                    } else {
                        (16_384.0 / f64::from(drag.base_width)).min(32.0)
                    };
                    let maximum_y = if mask_size {
                        1000.0
                    } else {
                        (16_384.0 / f64::from(drag.base_height)).min(32.0)
                    };
                    let scale_x = if drag.start_local_x.abs() > f64::EPSILON {
                        ((local_x - drag.grab_offset_x) / drag.start_local_x).abs()
                    } else {
                        1.0
                    };
                    let scale_y = if drag.start_local_y.abs() > f64::EPSILON {
                        ((local_y - drag.grab_offset_y) / drag.start_local_y).abs()
                    } else {
                        1.0
                    };
                    drag.preview_value = QiCutValue::Vector2 {
                        x: if horizontal {
                            (*x * scale_x).clamp(minimum, maximum_x)
                        } else {
                            *x
                        },
                        y: if vertical {
                            (*y * scale_y).clamp(minimum, maximum_y)
                        } else {
                            *y
                        },
                    };
                }
            }
            QiCutCompositionLayerTransformKind::MaskPosition => {
                let angle = -drag.rotation_deg.to_radians();
                let local_x = world_x * angle.cos() - world_y * angle.sin();
                let local_y = world_x * angle.sin() + world_y * angle.cos();
                if let QiCutValue::Vector2 { x, y } = &drag.original_value {
                    drag.preview_value = QiCutValue::Vector2 {
                        x: (*x
                            + (local_x - drag.start_local_x) * 100.0 / drag.content_width.max(1.0))
                        .clamp(-500.0, 600.0),
                        y: (*y
                            + (local_y - drag.start_local_y) * 100.0
                                / drag.content_height.max(1.0))
                        .clamp(-500.0, 600.0),
                    };
                }
            }
            QiCutCompositionLayerTransformKind::Rotation
            | QiCutCompositionLayerTransformKind::MaskRotation => {
                let angle = world_y.atan2(world_x);
                let delta = (angle - drag.last_angle_rad + std::f64::consts::PI)
                    .rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                if let QiCutValue::Scalar { value } = &drag.preview_value {
                    drag.preview_value = QiCutValue::Scalar {
                        value: if matches!(
                            drag.kind,
                            QiCutCompositionLayerTransformKind::MaskRotation
                        ) {
                            (*value + delta.to_degrees()).clamp(-180.0, 180.0)
                        } else {
                            (*value + delta.to_degrees()).clamp(-36_000.0, 36_000.0)
                        },
                    };
                }
                drag.last_angle_rad = angle;
            }
        }
        state.status = match (&drag.kind, &drag.preview_value) {
            (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
                format!(
                    "Resizing selected QiCut layer to {:.1} × {:.1}px",
                    f64::from(drag.base_width) * x,
                    f64::from(drag.base_height) * y
                )
            }
            (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
                format!("Rotating selected QiCut layer to {value:.1}°")
            }
            (QiCutCompositionLayerTransformKind::MaskPosition, QiCutValue::Vector2 { x, y }) => {
                format!("Moving QiCut layer mask to {x:.1}%, {y:.1}%")
            }
            (QiCutCompositionLayerTransformKind::MaskSize { .. }, QiCutValue::Vector2 { x, y }) => {
                format!("Resizing QiCut layer mask to {x:.1}% × {y:.1}%")
            }
            (QiCutCompositionLayerTransformKind::MaskRotation, QiCutValue::Scalar { value }) => {
                format!("Rotating QiCut layer mask to {value:.1}°")
            }
            _ => "Transforming selected QiCut layer".to_owned(),
        };
        return;
    }
    let Some(drag) = state.composition_layer_drag.as_mut() else {
        return;
    };
    let Some((stage_x, stage_y)) =
        qicut_composition_layer_screen_to_stage(drag.image_rect, drag.viewport, screen_x, screen_y)
    else {
        return;
    };
    let delta_x = stage_x - drag.start_stage_x;
    let delta_y = stage_y - drag.start_stage_y;
    drag.preview_x = (drag.original_x + delta_x).clamp(-65_536.0, 65_536.0);
    drag.preview_y = (drag.original_y + delta_y).clamp(-65_536.0, 65_536.0);
    state.status = format!(
        "Moving selected QiCut layer to {:.1}, {:.1}px",
        drag.preview_x, drag.preview_y
    );
}

pub(crate) fn qicut_finish_composition_layer_drag() -> Result<bool, String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    if let Some(drag) = state.composition_layer_transform_drag.take() {
        drop(state);
        return qicut_apply_composition_layer_transform_drag(drag);
    }
    let Some(drag) = state.composition_layer_drag.take() else {
        return Ok(false);
    };
    let moved = (drag.preview_x - drag.original_x).abs() > f64::EPSILON
        || (drag.preview_y - drag.original_y).abs() > f64::EPSILON;
    drop(state);
    if !moved {
        return Ok(false);
    }
    let status = format!(
        "Moved QiCut composition layer to {:.1}, {:.1}px",
        drag.preview_x, drag.preview_y
    );
    if drag.keyframe_mode {
        let mut keyframes = drag.position_keyframes;
        if let Some(existing) = keyframes
            .iter_mut()
            .find(|keyframe| keyframe.at_us == drag.at_us)
        {
            existing.value = QiCutValue::Vector2 {
                x: drag.preview_x,
                y: drag.preview_y,
            };
        } else {
            let insertion = keyframes.partition_point(|keyframe| keyframe.at_us < drag.at_us);
            keyframes.insert(
                insertion,
                QiCutKeyframe {
                    at_us: drag.at_us,
                    value: QiCutValue::Vector2 {
                        x: drag.preview_x,
                        y: drag.preview_y,
                    },
                    easing: QiCutEasing::Linear,
                    bezier: None,
                },
            );
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetKeyframes {
                composition_id: drag.composition_id,
                layer_id: drag.layer_id,
                property: QiCutAnimatedProperty::Position,
                keyframes,
            },
            status,
            drag.expected_revision,
        )?;
    } else {
        let visual = qicut_project::QiCutLayerVisual {
            x_px: drag.preview_x,
            y_px: drag.preview_y,
            ..drag.visual
        };
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetLayerVisual {
                layer_id: drag.layer_id,
                visual,
            },
            status,
            drag.expected_revision,
        )?;
    }
    Ok(true)
}

fn qicut_apply_composition_layer_transform_drag(
    drag: QiCutCompositionLayerTransformDrag,
) -> Result<bool, String> {
    if drag.preview_value == drag.original_value {
        return Ok(false);
    }
    let property = qicut_composition_layer_transform_property(drag.kind);
    let status = match (&drag.kind, &drag.preview_value) {
        (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
            format!(
                "Scaled QiCut composition layer to {:.1} × {:.1}px",
                f64::from(drag.base_width) * x,
                f64::from(drag.base_height) * y
            )
        }
        (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
            format!("Rotated QiCut composition layer to {value:.1}°")
        }
        (QiCutCompositionLayerTransformKind::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            format!("Moved QiCut layer mask to {x:.1}%, {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskSize { .. }, QiCutValue::Vector2 { x, y }) => {
            format!("Resized QiCut layer mask to {x:.1}% × {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskRotation, QiCutValue::Scalar { value }) => {
            format!("Rotated QiCut layer mask to {value:.1}°")
        }
        _ => return Err("The selected layer transform has an incompatible value".to_owned()),
    };
    if drag.keyframe_mode {
        let mut keyframes = drag.keyframes;
        if let Some(existing) = keyframes
            .iter_mut()
            .find(|keyframe| keyframe.at_us == drag.at_us)
        {
            existing.value = drag.preview_value;
        } else {
            let insertion = keyframes.partition_point(|keyframe| keyframe.at_us < drag.at_us);
            keyframes.insert(
                insertion,
                QiCutKeyframe {
                    at_us: drag.at_us,
                    value: drag.preview_value,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                },
            );
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetKeyframes {
                composition_id: drag.composition_id,
                layer_id: drag.layer_id,
                property,
                keyframes,
            },
            status,
            drag.expected_revision,
        )?;
    } else {
        let mut visual = drag.visual;
        match drag.preview_value {
            QiCutValue::Vector2 { x, y } if property == QiCutAnimatedProperty::Scale => {
                let width = (f64::from(drag.base_width) * x).round();
                let height = (f64::from(drag.base_height) * y).round();
                if !(1.0..=16_384.0).contains(&width) || !(1.0..=16_384.0).contains(&height) {
                    return Err("Layer dimensions must be between 1 and 16384 pixels".to_owned());
                }
                visual.width_px = Some(width as u32);
                visual.height_px = Some(height as u32);
            }
            QiCutValue::Scalar { value } if property == QiCutAnimatedProperty::RotationDeg => {
                visual.rotation_deg = value;
            }
            value
                if matches!(
                    property,
                    QiCutAnimatedProperty::MaskPosition
                        | QiCutAnimatedProperty::MaskSize
                        | QiCutAnimatedProperty::MaskRotationDeg
                ) =>
            {
                let Some(mask) = visual.mask else {
                    return Err("The selected composition layer no longer has a mask".to_owned());
                };
                let Some(mask) = qicut_composition_layer_mask_with_value(mask, property, value)
                else {
                    return Err(
                        "The selected layer mask transform has an incompatible value".to_owned(),
                    );
                };
                visual.mask = Some(mask);
            }
            _ => return Err("The selected layer transform has an incompatible value".to_owned()),
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetLayerVisual {
                layer_id: drag.layer_id,
                visual,
            },
            status,
            drag.expected_revision,
        )?;
    }
    Ok(true)
}

fn qicut_apply_clip_transform_drag(drag: QiCutClipTransformDrag) -> Result<bool, String> {
    if drag.preview_value == drag.original_value {
        return Ok(false);
    }
    let property = qicut_composition_layer_transform_property(drag.kind);
    let status = match (&drag.kind, &drag.preview_value) {
        (QiCutCompositionLayerTransformKind::Scale { .. }, QiCutValue::Vector2 { x, y }) => {
            format!(
                "Resized QiCut clip to {:.1} × {:.1}px",
                f64::from(drag.base_width) * x,
                f64::from(drag.base_height) * y
            )
        }
        (QiCutCompositionLayerTransformKind::Rotation, QiCutValue::Scalar { value }) => {
            format!("Rotated QiCut clip to {value:.1}°")
        }
        (QiCutCompositionLayerTransformKind::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            format!("Moved QiCut clip mask to {x:.1}%, {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskSize { .. }, QiCutValue::Vector2 { x, y }) => {
            format!("Resized QiCut clip mask to {x:.1}% × {y:.1}%")
        }
        (QiCutCompositionLayerTransformKind::MaskRotation, QiCutValue::Scalar { value }) => {
            format!("Rotated QiCut clip mask to {value:.1}°")
        }
        _ => return Err("The selected clip transform has an incompatible value".to_owned()),
    };
    if drag.keyframe_mode {
        let mut keyframes = drag.keyframes;
        if let Some(existing) = keyframes
            .iter_mut()
            .find(|keyframe| keyframe.at_us == drag.at_us)
        {
            existing.value = drag.preview_value;
        } else {
            let insertion = keyframes.partition_point(|keyframe| keyframe.at_us < drag.at_us);
            keyframes.insert(
                insertion,
                QiCutKeyframe {
                    at_us: drag.at_us,
                    value: drag.preview_value,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                },
            );
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetClipKeyframes {
                clip_id: drag.clip_id,
                property,
                keyframes,
            },
            status,
            drag.expected_revision,
        )?;
    } else {
        let mut visual = drag.visual;
        match drag.preview_value {
            QiCutValue::Vector2 { x, y } if property == QiCutAnimatedProperty::Scale => {
                let width = (f64::from(drag.base_width) * x).round();
                let height = (f64::from(drag.base_height) * y).round();
                if !(1.0..=16_384.0).contains(&width) || !(1.0..=16_384.0).contains(&height) {
                    return Err("Clip dimensions must be between 1 and 16384 pixels".to_owned());
                }
                visual.width_px = Some(width as u32);
                visual.height_px = Some(height as u32);
            }
            QiCutValue::Scalar { value } if property == QiCutAnimatedProperty::RotationDeg => {
                visual.rotation_deg = value;
            }
            value
                if matches!(
                    property,
                    QiCutAnimatedProperty::MaskPosition
                        | QiCutAnimatedProperty::MaskSize
                        | QiCutAnimatedProperty::MaskRotationDeg
                ) =>
            {
                let fallback_mask = drag
                    .mask
                    .ok_or_else(|| "The selected clip no longer has a mask".to_owned())?;
                let mask = visual.mask.unwrap_or(fallback_mask);
                let Some(mask) = qicut_composition_layer_mask_with_value(mask, property, value)
                else {
                    return Err(
                        "The selected clip mask transform has an incompatible value".to_owned()
                    );
                };
                visual.mask = Some(mask);
            }
            _ => return Err("The selected clip transform has an incompatible value".to_owned()),
        }
        qicut_apply_command_at_revision(
            QiCutEditCommand::SetClipVisual {
                clip_id: drag.clip_id,
                visual,
            },
            status,
            drag.expected_revision,
        )?;
    }
    Ok(true)
}

pub(crate) fn qicut_cancel_composition_layer_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.composition_layer_drag = None;
        state.composition_layer_transform_drag = None;
    }
}

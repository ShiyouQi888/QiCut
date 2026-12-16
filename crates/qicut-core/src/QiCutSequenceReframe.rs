//! OpenFilm-compatible sequence canvas reframing for QiCut.
//!
//! A frame change is one domain edit: picture clips keep their share of the fitted
//! source rectangle and their center's share of the canvas, while sound clips remain
//! untouched. This module is deliberately independent of desktop and MCP adapters.

use std::collections::HashMap;

use qicut_project::{
    QiCutAnimatedProperty, QiCutAssetDimensions, QiCutAssetKind, QiCutClip, QiCutClipSource,
    QiCutKeyframe, QiCutObjectFit, QiCutProject, QiCutValue,
};

#[derive(Clone, Copy)]
struct QiCutCanvasSize {
    width: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct QiCutPictureRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct QiCutPictureSource {
    dimensions: QiCutCanvasSize,
    dimensions_known: bool,
    is_composition: bool,
}

impl From<QiCutAssetDimensions> for QiCutCanvasSize {
    fn from(value: QiCutAssetDimensions) -> Self {
        Self {
            width: f64::from(value.width),
            height: f64::from(value.height),
        }
    }
}

/// Resize one sequence and fit every visible clip as one reversible project edit.
pub(crate) fn qicut_reframe_sequence(
    project: &mut QiCutProject,
    sequence_id: &str,
    width: u32,
    height: u32,
) -> Result<(), String> {
    if !(1..=16_384).contains(&width) || !(1..=16_384).contains(&height) {
        return Err("Canvas width and height must be between 1 and 16384 pixels".to_owned());
    }

    let sources = project
        .assets
        .iter()
        .map(|asset| {
            let dimensions = asset.media_dimensions.or_else(|| {
                asset.media_probe.as_ref().and_then(|probe| {
                    probe.video_streams.iter().find_map(|stream| {
                        let (width, height) = (stream.width?, stream.height?);
                        (width > 0 && height > 0).then_some(QiCutAssetDimensions { width, height })
                    })
                })
            });
            (asset.id.as_str(), (asset.kind, dimensions))
        })
        .collect::<HashMap<_, _>>();
    let compositions = project
        .compositions
        .iter()
        .map(|composition| (composition.id.as_str(), composition))
        .collect::<HashMap<_, _>>();
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence {sequence_id} was not found"))?;

    let from = QiCutCanvasSize {
        width: f64::from(sequence.width),
        height: f64::from(sequence.height),
    };
    let to = QiCutCanvasSize {
        width: f64::from(width),
        height: f64::from(height),
    };
    if sequence.width == width && sequence.height == height {
        return Ok(());
    }

    for track in &mut sequence.tracks {
        for clip in &mut track.clips {
            let source = match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let (kind, dimensions) =
                        sources.get(asset_id.as_str()).copied().ok_or_else(|| {
                            format!("Clip {} refers to missing asset {asset_id}", clip.id)
                        })?;
                    if kind == QiCutAssetKind::Audio {
                        continue;
                    }
                    QiCutPictureSource {
                        dimensions: dimensions.map(Into::into).unwrap_or(from),
                        dimensions_known: dimensions.is_some(),
                        is_composition: false,
                    }
                }
                QiCutClipSource::Composition { composition_id } => {
                    let composition =
                        compositions.get(composition_id.as_str()).ok_or_else(|| {
                            format!(
                                "Clip {} refers to missing composition {composition_id}",
                                clip.id
                            )
                        })?;
                    QiCutPictureSource {
                        dimensions: QiCutCanvasSize {
                            width: f64::from(composition.width),
                            height: f64::from(composition.height),
                        },
                        dimensions_known: true,
                        is_composition: true,
                    }
                }
            };

            qicut_fit_clip_to_canvas(clip, source, from, to)?;
        }
    }

    sequence.width = width;
    sequence.height = height;
    Ok(())
}

fn qicut_fit_clip_to_canvas(
    clip: &mut QiCutClip,
    source: QiCutPictureSource,
    from: QiCutCanvasSize,
    to: QiCutCanvasSize,
) -> Result<(), String> {
    let has_box = clip.visual.width_px.is_some() || clip.visual.height_px.is_some();
    let is_free_contain = !has_box && clip.visual.fit == QiCutObjectFit::Contain;
    // A free cover/fill clip always occupies the canvas. Its frame changes with the
    // sequence, so writing a box would turn a responsive clip into a fixed one.
    if !has_box && !is_free_contain {
        return Ok(());
    }
    // OpenFilm leaves a free contain clip responsive until its source geometry is known.
    if is_free_contain && !source.dimensions_known {
        return Ok(());
    }

    let box_size = qicut_clip_box_size(clip, source.dimensions, from);
    let original_x = clip.visual.x_px;
    let original_y = clip.visual.y_px;
    let at = if source.is_composition || is_free_contain {
        qicut_contained_picture_rect(
            source.dimensions,
            QiCutPictureRect {
                x: original_x,
                y: original_y,
                width: box_size.width,
                height: box_size.height,
            },
            clip.visual.object_position.x_percent,
            clip.visual.object_position.y_percent,
        )
    } else {
        QiCutPictureRect {
            x: original_x,
            y: original_y,
            width: box_size.width,
            height: box_size.height,
        }
    };
    if !(at.width.is_finite() && at.height.is_finite() && at.width > 0.0 && at.height > 0.0) {
        return Err(format!("Clip {} has invalid canvas geometry", clip.id));
    }

    let source_ratio = source.dimensions.width / source.dimensions.height;
    let mut ratio = at.width / at.height;
    if (ratio / source_ratio - 1.0).abs() < 0.01 {
        ratio = source_ratio;
    }
    let fitted_from = qicut_fitted_size(ratio, from);
    let fitted_to = qicut_fitted_size(ratio, to);
    let share = at.width / fitted_from.width;
    let target_width = fitted_to.width * share;
    let target_height = fitted_to.height * share;
    let center_x =
        to.width / 2.0 + ((at.x + at.width / 2.0 - from.width / 2.0) / from.width) * to.width;
    let center_y =
        to.height / 2.0 + ((at.y + at.height / 2.0 - from.height / 2.0) / from.height) * to.height;
    let left = qicut_snap_canvas_edge(center_x - target_width / 2.0, 0.0);
    let top = qicut_snap_canvas_edge(center_y - target_height / 2.0, 0.0);
    let right = qicut_snap_canvas_edge(center_x + target_width / 2.0, to.width);
    let bottom = qicut_snap_canvas_edge(center_y + target_height / 2.0, to.height);
    let fitted_width = (right - left).round();
    let fitted_height = (bottom - top).round();
    if !(1.0..=16_384.0).contains(&fitted_width)
        || !(1.0..=16_384.0).contains(&fitted_height)
        || !left.is_finite()
        || !top.is_finite()
        || left.abs() > 65_536.0
        || top.abs() > 65_536.0
    {
        return Err(format!(
            "Reframing clip {} would exceed QiCut's supported transform bounds",
            clip.id
        ));
    }

    let new_x = left;
    let new_y = top;
    let scale_x = fitted_width / box_size.width;
    let scale_y = fitted_height / box_size.height;
    let old_visual_x = clip.visual.x_px;
    let old_visual_y = clip.visual.y_px;
    let old_anchor_x = clip.visual.anchor.x_offset_px;
    let old_anchor_y = clip.visual.anchor.y_offset_px;

    clip.visual.x_px = new_x;
    clip.visual.y_px = new_y;
    if !has_box
        && fitted_width == to.width
        && fitted_height == to.height
        && left == 0.0
        && top == 0.0
    {
        clip.visual.width_px = None;
        clip.visual.height_px = None;
    } else {
        match (clip.visual.width_px, clip.visual.height_px) {
            (Some(_), Some(_)) => {
                clip.visual.width_px = Some(fitted_width as u32);
                clip.visual.height_px = Some(fitted_height as u32);
            }
            (Some(_), None) => clip.visual.width_px = Some(fitted_width as u32),
            (None, Some(_)) => clip.visual.height_px = Some(fitted_height as u32),
            (None, None) => {
                clip.visual.width_px = Some(fitted_width as u32);
                clip.visual.height_px = Some(fitted_height as u32);
            }
        }
    }
    clip.visual.anchor.x_offset_px *= scale_x;
    clip.visual.anchor.y_offset_px *= scale_y;

    for animation in &mut clip.animations {
        qicut_reframe_keyframes(
            animation.property,
            &mut animation.keyframes,
            old_visual_x,
            old_visual_y,
            new_x,
            new_y,
            old_anchor_x,
            old_anchor_y,
            scale_x,
            scale_y,
            from,
            to,
        );
    }
    for slot in &mut clip.motion_presets {
        for property in &mut slot.properties {
            qicut_reframe_keyframes(
                property.property,
                &mut property.previous_keyframes,
                old_visual_x,
                old_visual_y,
                new_x,
                new_y,
                old_anchor_x,
                old_anchor_y,
                scale_x,
                scale_y,
                from,
                to,
            );
        }
    }
    Ok(())
}

fn qicut_clip_box_size(
    clip: &QiCutClip,
    source: QiCutCanvasSize,
    canvas: QiCutCanvasSize,
) -> QiCutCanvasSize {
    match (clip.visual.width_px, clip.visual.height_px) {
        (Some(width), Some(height)) => QiCutCanvasSize {
            width: f64::from(width),
            height: f64::from(height),
        },
        (Some(width), None) => QiCutCanvasSize {
            width: f64::from(width),
            height: f64::from(width) * source.height / source.width,
        },
        (None, Some(height)) => QiCutCanvasSize {
            width: f64::from(height) * source.width / source.height,
            height: f64::from(height),
        },
        (None, None) => canvas,
    }
}

fn qicut_contained_picture_rect(
    source: QiCutCanvasSize,
    bounds: QiCutPictureRect,
    position_x_percent: f64,
    position_y_percent: f64,
) -> QiCutPictureRect {
    let scale = (bounds.width / source.width).min(bounds.height / source.height);
    let width = source.width * scale;
    let height = source.height * scale;
    QiCutPictureRect {
        x: bounds.x + (bounds.width - width) * position_x_percent / 100.0,
        y: bounds.y + (bounds.height - height) * position_y_percent / 100.0,
        width,
        height,
    }
}

fn qicut_fitted_size(ratio: f64, canvas: QiCutCanvasSize) -> QiCutCanvasSize {
    if canvas.width / canvas.height > ratio {
        QiCutCanvasSize {
            width: canvas.height * ratio,
            height: canvas.height,
        }
    } else {
        QiCutCanvasSize {
            width: canvas.width,
            height: canvas.width / ratio,
        }
    }
}

fn qicut_snap_canvas_edge(value: f64, edge: f64) -> f64 {
    if (value - edge).abs() <= 2.0 {
        edge
    } else {
        value.round()
    }
}

#[allow(clippy::too_many_arguments)]
fn qicut_reframe_keyframes(
    property: QiCutAnimatedProperty,
    keyframes: &mut [QiCutKeyframe],
    old_x: f64,
    old_y: f64,
    new_x: f64,
    new_y: f64,
    old_anchor_x: f64,
    old_anchor_y: f64,
    scale_x: f64,
    scale_y: f64,
    from: QiCutCanvasSize,
    to: QiCutCanvasSize,
) {
    for keyframe in keyframes {
        if let QiCutValue::Scalar { value } = &mut keyframe.value {
            match property {
                QiCutAnimatedProperty::AnchorX => {
                    *value = old_anchor_x + (*value - old_anchor_x) * scale_x;
                }
                QiCutAnimatedProperty::AnchorY => {
                    *value = old_anchor_y + (*value - old_anchor_y) * scale_y;
                }
                _ => {}
            }
            continue;
        }
        let QiCutValue::Vector2 { x, y } = &mut keyframe.value else {
            continue;
        };
        match property {
            QiCutAnimatedProperty::Position => {
                *x = new_x + (*x - old_x) * to.width / from.width;
                *y = new_y + (*y - old_y) * to.height / from.height;
            }
            QiCutAnimatedProperty::Anchor => {
                *x = old_anchor_x + (*x - old_anchor_x) * scale_x;
                *y = old_anchor_y + (*y - old_anchor_y) * scale_y;
            }
            _ => {}
        }
    }
}

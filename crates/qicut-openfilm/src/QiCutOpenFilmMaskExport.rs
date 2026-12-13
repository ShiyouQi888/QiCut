//! Bounded serialization of native fades, masks, and strokes to OpenFilm CSS.

use base64::{Engine, engine::general_purpose::STANDARD};
use qicut_project::{
    QICUT_MASK_POLYGON_VERTEX_LIMIT, QiCutMask, QiCutMaskFade, QiCutMaskFeatherBasis,
    QiCutMaskShape, QiCutMaskStroke, QiCutMaskStrokePosition, qicut_mask_polygon_is_valid,
};

pub(super) struct QiCutOpenFilmMaskFadeCss {
    pub mask_image: String,
    pub mask_composite: Option<&'static str>,
    layers: Vec<String>,
}

pub(super) struct QiCutOpenFilmMaskCss {
    pub mask_image: String,
    pub mask_composite: Option<String>,
    pub filter: Option<String>,
}

struct QiCutOpenFilmMaskLayer {
    image: String,
    operation: &'static str,
}

/// Serialize OpenFilm's static mask stack for every shape understood by the QiCut importer.
pub(super) fn qicut_openfilm_mask_css(
    mask: &QiCutMask,
    fade: Option<&QiCutMaskFade>,
    box_dimensions: Option<(f64, f64)>,
) -> Option<QiCutOpenFilmMaskCss> {
    if !qicut_openfilm_mask_is_supported(mask) {
        return None;
    }
    let units = qicut_openfilm_mask_css_units(mask, box_dimensions)?;
    let layers = qicut_openfilm_mask_layers(mask, fade, units)?;
    Some(qicut_openfilm_mask_css_from_layers(layers, None))
}

/// Serialize supported edge fades to the exact two-stop/four-stop linear gradients recognized by QiCut.
pub(super) fn qicut_openfilm_mask_fade_css(
    fade: &QiCutMaskFade,
) -> Option<QiCutOpenFilmMaskFadeCss> {
    if !(fade.top || fade.right || fade.bottom || fade.left)
        || !fade.size_percent.is_finite()
        || !(0.5..=50.0).contains(&fade.size_percent)
    {
        return None;
    }

    let mut layers = Vec::with_capacity(2);
    if fade.left || fade.right {
        layers.push(qicut_openfilm_mask_fade_gradient(
            "right",
            fade.left,
            fade.right,
            fade.size_percent,
        ));
    }
    if fade.top || fade.bottom {
        layers.push(qicut_openfilm_mask_fade_gradient(
            "bottom",
            fade.top,
            fade.bottom,
            fade.size_percent,
        ));
    }
    Some(QiCutOpenFilmMaskFadeCss {
        mask_image: layers.join(", "),
        mask_composite: (layers.len() > 1).then_some("intersect"),
        layers,
    })
}

/// Serialize the exact OpenFilm SVG filter and auxiliary layer for a bounded static mask.
/// Dimensions are the rendered media box; OpenFilm defines stroke width against its shorter side.
pub(super) fn qicut_openfilm_mask_stroke_css(
    mask: &QiCutMask,
    fade: Option<&QiCutMaskFade>,
    stroke: &QiCutMaskStroke,
    box_width: f64,
    box_height: f64,
) -> Option<QiCutOpenFilmMaskCss> {
    let (units, color, inner, outer) =
        qicut_openfilm_mask_stroke_geometry(mask, stroke, box_width, box_height)?;
    let mut layers = qicut_openfilm_mask_fade_layers(fade)?;
    if stroke.width_percent > 0.0 {
        if outer > 0.0 {
            layers.push(QiCutOpenFilmMaskLayer {
                image: qicut_openfilm_stroke_mask_layer(mask, stroke, units, &color),
                operation: "add",
            });
        }
        layers.extend(qicut_openfilm_mask_shape_layers(mask, units)?);
        let filter = qicut_openfilm_stroke_filter(mask, stroke, units, &color, inner, outer);
        Some(qicut_openfilm_mask_css_from_layers(layers, Some(filter)))
    } else {
        layers.extend(qicut_openfilm_mask_shape_layers(mask, units)?);
        Some(qicut_openfilm_mask_css_from_layers(layers, None))
    }
}

/// Serialize the OpenFilm mask stack written by each mask-animation keyframe.
/// Its auxiliary outline follows animated geometry while the SVG stroke filter stays static.
pub(super) fn qicut_openfilm_mask_stroke_layer_css(
    mask: &QiCutMask,
    fade: Option<&QiCutMaskFade>,
    stroke: &QiCutMaskStroke,
    box_width: f64,
    box_height: f64,
) -> Option<QiCutOpenFilmMaskCss> {
    let (units, color, _, outer) =
        qicut_openfilm_mask_stroke_geometry(mask, stroke, box_width, box_height)?;
    let mut layers = qicut_openfilm_mask_fade_layers(fade)?;
    if stroke.width_percent > 0.0 && outer > 0.0 {
        layers.push(QiCutOpenFilmMaskLayer {
            image: qicut_openfilm_stroke_mask_layer(mask, stroke, units, &color),
            operation: "add",
        });
    }
    layers.extend(qicut_openfilm_mask_shape_layers(mask, units)?);
    Some(qicut_openfilm_mask_css_from_layers(layers, None))
}

fn qicut_openfilm_mask_stroke_geometry(
    mask: &QiCutMask,
    stroke: &QiCutMaskStroke,
    box_width: f64,
    box_height: f64,
) -> Option<(QiCutOpenFilmMaskUnits, String, f64, f64)> {
    if !qicut_openfilm_mask_is_supported(mask)
        || !box_width.is_finite()
        || !box_height.is_finite()
        || !(0.0..=1_000_000.0).contains(&box_width)
        || !(0.0..=1_000_000.0).contains(&box_height)
        || box_width <= 0.0
        || box_height <= 0.0
        || !stroke.width_percent.is_finite()
        || !(0.0..=100_000.0).contains(&stroke.width_percent)
    {
        return None;
    }
    let color = qicut_openfilm_stroke_color(&stroke.color)?;
    let units = qicut_openfilm_mask_units(box_width, box_height)?;
    let (inner, outer) = qicut_openfilm_stroke_reach(stroke);
    Some((units, color, inner, outer))
}

fn qicut_openfilm_mask_css_from_layers(
    layers: Vec<QiCutOpenFilmMaskLayer>,
    filter: Option<String>,
) -> QiCutOpenFilmMaskCss {
    let mask_image = layers
        .iter()
        .map(|layer| layer.image.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mask_composite = if layers.len() < 2 {
        None
    } else if layers.iter().all(|layer| layer.operation == "intersect") {
        Some("intersect".to_owned())
    } else {
        Some(
            layers
                .iter()
                .map(|layer| layer.operation)
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    QiCutOpenFilmMaskCss {
        mask_image,
        mask_composite,
        filter,
    }
}

fn qicut_openfilm_mask_fade_layers(
    fade: Option<&QiCutMaskFade>,
) -> Option<Vec<QiCutOpenFilmMaskLayer>> {
    let Some(fade) = fade else {
        return Some(Vec::new());
    };
    let fade = qicut_openfilm_mask_fade_css(fade)?;
    Some(
        fade.layers
            .into_iter()
            .map(|image| QiCutOpenFilmMaskLayer {
                image,
                operation: "intersect",
            })
            .collect(),
    )
}

fn qicut_openfilm_mask_layers(
    mask: &QiCutMask,
    fade: Option<&QiCutMaskFade>,
    units: QiCutOpenFilmMaskUnits,
) -> Option<Vec<QiCutOpenFilmMaskLayer>> {
    let mut layers = qicut_openfilm_mask_fade_layers(fade)?;
    layers.extend(qicut_openfilm_mask_shape_layers(mask, units)?);
    Some(layers)
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmMaskUnits {
    width: f64,
    height: f64,
}

fn qicut_openfilm_mask_is_supported(mask: &QiCutMask) -> bool {
    if !mask.x_percent.is_finite()
        || !mask.y_percent.is_finite()
        || !(-500.0..=600.0).contains(&mask.x_percent)
        || !(-500.0..=600.0).contains(&mask.y_percent)
        || !mask.width_percent.is_finite()
        || !mask.height_percent.is_finite()
        || !mask.rotation_deg.is_finite()
        || !(-180.0..=180.0).contains(&mask.rotation_deg)
        || !mask.feather_percent.is_finite()
        || !(0.0..=100.0).contains(&mask.feather_percent)
        || !mask.radius_percent.is_finite()
        || !(0.0..=100.0).contains(&mask.radius_percent)
        || (mask.feather_basis == QiCutMaskFeatherBasis::Width
            && mask.shape != QiCutMaskShape::Linear)
        || !qicut_openfilm_mask_corner_radii_are_supported(mask)
    {
        return false;
    }
    let box_sized = (0.5..=1000.0).contains(&mask.width_percent)
        && (0.5..=1000.0).contains(&mask.height_percent);
    let unbounded_shape = (0.0..=1000.0).contains(&mask.width_percent)
        && (0.0..=1000.0).contains(&mask.height_percent);
    match mask.shape {
        QiCutMaskShape::Linear => unbounded_shape && mask.radius_percent == 0.0,
        QiCutMaskShape::Mirror => {
            unbounded_shape
                && (0.5..=1000.0).contains(&mask.height_percent)
                && mask.radius_percent == 0.0
        }
        QiCutMaskShape::Ellipse => {
            box_sized && mask.rotation_deg == 0.0 && mask.radius_percent == 0.0
        }
        QiCutMaskShape::Rect => box_sized,
        QiCutMaskShape::Star | QiCutMaskShape::Heart => {
            box_sized && mask.feather_percent == 0.0 && mask.radius_percent == 0.0
        }
        QiCutMaskShape::Polygon => {
            box_sized
                && mask.feather_percent == 0.0
                && mask.radius_percent == 0.0
                && qicut_openfilm_mask_polygon_points(
                    mask,
                    QiCutOpenFilmMaskUnits {
                        width: 100.0,
                        height: 100.0,
                    },
                )
                .is_some()
        }
        QiCutMaskShape::Diamond => false,
    }
}

fn qicut_openfilm_mask_corner_radii_are_supported(mask: &QiCutMask) -> bool {
    let Some(radii) = mask.corner_radii_percent else {
        return true;
    };
    if mask.shape != QiCutMaskShape::Rect || mask.radius_percent != 0.0 {
        return false;
    }
    let corners = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ];
    corners
        .iter()
        .flat_map(|corner| [corner.x_percent, corner.y_percent])
        .all(|percent| percent.is_finite() && (0.0..=100.0).contains(&percent))
        && radii.top_left.x_percent + radii.top_right.x_percent <= 100.0 + 1e-9
        && radii.bottom_left.x_percent + radii.bottom_right.x_percent <= 100.0 + 1e-9
        && radii.top_left.y_percent + radii.bottom_left.y_percent <= 100.0 + 1e-9
        && radii.top_right.y_percent + radii.bottom_right.y_percent <= 100.0 + 1e-9
        && corners
            .iter()
            .any(|corner| corner.x_percent > 0.0 || corner.y_percent > 0.0)
}

fn qicut_openfilm_mask_css_units(
    mask: &QiCutMask,
    box_dimensions: Option<(f64, f64)>,
) -> Option<QiCutOpenFilmMaskUnits> {
    if let Some((width, height)) = box_dimensions {
        return qicut_openfilm_mask_units(width, height);
    }
    let can_use_axis_normalized_box = mask.rotation_deg.abs() <= f64::EPSILON
        && mask.feather_percent.abs() <= f64::EPSILON
        && mask.radius_percent.abs() <= f64::EPSILON
        && matches!(
            mask.shape,
            QiCutMaskShape::Ellipse
                | QiCutMaskShape::Rect
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
        );
    can_use_axis_normalized_box.then_some(QiCutOpenFilmMaskUnits {
        width: 100.0,
        height: 100.0,
    })
}

fn qicut_openfilm_mask_units(width: f64, height: f64) -> Option<QiCutOpenFilmMaskUnits> {
    if !width.is_finite()
        || !height.is_finite()
        || !(0.0..=1_000_000.0).contains(&width)
        || !(0.0..=1_000_000.0).contains(&height)
        || width <= 0.0
        || height <= 0.0
    {
        return None;
    }
    let scale = 100.0 / width.min(height);
    let units = QiCutOpenFilmMaskUnits {
        width: width * scale,
        height: height * scale,
    };
    (units.width.is_finite()
        && units.height.is_finite()
        && units.width <= 100_000.0
        && units.height <= 100_000.0)
        .then_some(units)
}

fn qicut_openfilm_mask_polygon_points(
    mask: &QiCutMask,
    units: QiCutOpenFilmMaskUnits,
) -> Option<Vec<(f64, f64)>> {
    let count = usize::from(mask.polygon_vertex_count);
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&count)
        || !qicut_mask_polygon_is_valid(mask)
        || !mask.width_percent.is_finite()
        || !mask.height_percent.is_finite()
        || !mask.rotation_deg.is_finite()
        || !mask.x_percent.is_finite()
        || !mask.y_percent.is_finite()
    {
        return None;
    }
    let angle = mask.rotation_deg.to_radians();
    let (sin, cos) = (angle.sin(), angle.cos());
    let center_x = mask.x_percent * units.width / 100.0;
    let center_y = mask.y_percent * units.height / 100.0;
    mask.polygon_vertices[..count]
        .iter()
        .map(|point| {
            if !point.x_percent.is_finite()
                || !point.y_percent.is_finite()
                || !(0.0..=100.0).contains(&point.x_percent)
                || !(0.0..=100.0).contains(&point.y_percent)
            {
                return None;
            }
            let local_x =
                (point.x_percent / 100.0 - 0.5) * mask.width_percent * units.width / 100.0;
            let local_y =
                (point.y_percent / 100.0 - 0.5) * mask.height_percent * units.height / 100.0;
            let x = center_x + local_x * cos - local_y * sin;
            let y = center_y + local_x * sin + local_y * cos;
            (x.is_finite() && y.is_finite() && x.abs() <= 1_000_000.0 && y.abs() <= 1_000_000.0)
                .then_some((x, y))
        })
        .collect()
}

fn qicut_openfilm_mask_shape_layers(
    mask: &QiCutMask,
    units: QiCutOpenFilmMaskUnits,
) -> Option<Vec<QiCutOpenFilmMaskLayer>> {
    if !qicut_openfilm_mask_is_supported(mask) {
        return None;
    }
    let x = mask.x_percent / 100.0 * units.width;
    let y = mask.y_percent / 100.0 * units.height;
    let layer = |image| QiCutOpenFilmMaskLayer {
        image,
        operation: "intersect",
    };
    let mut layers = match mask.shape {
        QiCutMaskShape::Linear => {
            let degrees = qicut_openfilm_degrees_360(mask.rotation_deg);
            let length = qicut_openfilm_mask_line_length(units, degrees);
            let center = qicut_openfilm_mask_along(units, degrees, x, y);
            let feather = match mask.feather_basis {
                QiCutMaskFeatherBasis::ShortSide => mask.feather_percent,
                QiCutMaskFeatherBasis::Width => units.width * mask.feather_percent / 100.0,
            };
            let colors = if mask.invert {
                ["transparent", "black"]
            } else {
                ["black", "transparent"]
            };
            vec![layer(format!(
                "linear-gradient({}deg, {} {}%, {} {}%)",
                qicut_openfilm_mask_number(degrees),
                colors[0],
                qicut_openfilm_mask_number((center - feather / 2.0) / length * 100.0),
                colors[1],
                qicut_openfilm_mask_number((center + feather / 2.0) / length * 100.0),
            ))]
        }
        QiCutMaskShape::Mirror => vec![layer(qicut_openfilm_mask_band_gradient(
            units,
            mask.rotation_deg,
            x,
            y,
            mask.height_percent / 2.0,
            mask.feather_percent.min(mask.height_percent),
            mask.invert,
        ))],
        QiCutMaskShape::Ellipse => {
            let rx = mask.width_percent / 2.0;
            let ry = mask.height_percent / 2.0;
            let mean_radius = ((rx / 100.0 * units.width) + (ry / 100.0 * units.height)) / 2.0;
            let feather = if mean_radius > 0.0 {
                (mask.feather_percent.min(2.0 * mean_radius) / 2.0 / mean_radius) * 100.0
            } else {
                0.0
            };
            let colors = if mask.invert {
                ["transparent", "black"]
            } else {
                ["black", "transparent"]
            };
            vec![layer(format!(
                "radial-gradient(ellipse {}% {}% at {}% {}%, {} {}%, {} {}%)",
                qicut_openfilm_mask_number(rx),
                qicut_openfilm_mask_number(ry),
                qicut_openfilm_mask_number(mask.x_percent),
                qicut_openfilm_mask_number(mask.y_percent),
                colors[0],
                qicut_openfilm_mask_number(100.0 - feather),
                colors[1],
                qicut_openfilm_mask_number(100.0 + feather),
            ))]
        }
        QiCutMaskShape::Rect => qicut_openfilm_rect_mask_layers(mask, units, x, y, &layer),
        QiCutMaskShape::Star | QiCutMaskShape::Heart => {
            let path = qicut_openfilm_mask_path(mask.shape)?;
            let svg = qicut_openfilm_mask_svg(
                units,
                &format!(
                    "<path transform='translate({} {}) rotate({}) scale({} {})' d='{path}'/>",
                    qicut_openfilm_mask_number(x),
                    qicut_openfilm_mask_number(y),
                    qicut_openfilm_mask_number(mask.rotation_deg),
                    qicut_openfilm_mask_number(mask.width_percent / 200.0 * units.width),
                    qicut_openfilm_mask_number(mask.height_percent / 200.0 * units.height),
                ),
            );
            vec![layer(qicut_openfilm_svg_mask_url(&svg))]
        }
        QiCutMaskShape::Polygon => {
            let points = qicut_openfilm_mask_polygon_points(mask, units)?
                .iter()
                .map(|(point_x, point_y)| {
                    format!(
                        "{} {}",
                        qicut_openfilm_mask_number(*point_x),
                        qicut_openfilm_mask_number(*point_y)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let svg = qicut_openfilm_mask_svg(
                units,
                &format!("<polygon points='{points}' fill='black'/>"),
            );
            vec![layer(qicut_openfilm_svg_mask_url(&svg))]
        }
        QiCutMaskShape::Diamond => return None,
    };
    if mask.invert
        && matches!(
            mask.shape,
            QiCutMaskShape::Rect
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
                | QiCutMaskShape::Polygon
        )
    {
        layers.insert(
            0,
            QiCutOpenFilmMaskLayer {
                image: "linear-gradient(#000, #000)".to_owned(),
                operation: "exclude",
            },
        );
    }
    Some(layers)
}

fn qicut_openfilm_rect_mask_layers(
    mask: &QiCutMask,
    units: QiCutOpenFilmMaskUnits,
    x: f64,
    y: f64,
    layer: &impl Fn(String) -> QiCutOpenFilmMaskLayer,
) -> Vec<QiCutOpenFilmMaskLayer> {
    let width = mask.width_percent / 100.0 * units.width;
    let height = mask.height_percent / 100.0 * units.height;
    if let Some(corners) = mask.corner_radii_percent {
        let feather = mask.feather_percent.min(width).min(height);
        let (filter, filter_reference) = if feather > 0.0 {
            (
                format!(
                    "<filter id='f' x='-1' y='-1' width='3' height='3'><feGaussianBlur stdDeviation='{}'/></filter>",
                    qicut_openfilm_mask_number(feather / 3.0)
                ),
                " filter='url(#f)'",
            )
        } else {
            (String::new(), "")
        };
        let path = qicut_openfilm_rounded_rect_path(corners);
        let corner_metadata = [
            corners.top_left.x_percent,
            corners.top_left.y_percent,
            corners.top_right.x_percent,
            corners.top_right.y_percent,
            corners.bottom_right.x_percent,
            corners.bottom_right.y_percent,
            corners.bottom_left.x_percent,
            corners.bottom_left.y_percent,
        ]
        .into_iter()
        .map(qicut_openfilm_mask_number)
        .collect::<Vec<_>>()
        .join(" ");
        let body = format!(
            "{filter}<path transform='translate({} {}) rotate({}) scale({} {})' d='{path}' fill='black' data-qicut-corners='{corner_metadata}' data-qicut-feather='{}'{filter_reference}/>",
            qicut_openfilm_mask_number(x),
            qicut_openfilm_mask_number(y),
            qicut_openfilm_mask_number(mask.rotation_deg),
            qicut_openfilm_mask_number(width / 2.0),
            qicut_openfilm_mask_number(height / 2.0),
            qicut_openfilm_mask_number(mask.feather_percent),
        );
        return vec![layer(qicut_openfilm_svg_mask_url(
            &qicut_openfilm_mask_svg(units, &body),
        ))];
    }
    if mask.radius_percent > 0.0 {
        let radius = mask.radius_percent.min(width / 2.0).min(height / 2.0);
        let feather = mask.feather_percent.min(width).min(height);
        let (filter, filter_reference) = if feather > 0.0 {
            (
                format!(
                    "<filter id='f' x='-1' y='-1' width='3' height='3'><feGaussianBlur stdDeviation='{}'/></filter>",
                    qicut_openfilm_mask_number(feather / 3.0)
                ),
                " filter='url(#f)'",
            )
        } else {
            (String::new(), "")
        };
        let body = format!(
            "{filter}<rect transform='translate({} {}) rotate({})' x='{}' y='{}' width='{}' height='{}' rx='{}'{filter_reference}/>",
            qicut_openfilm_mask_number(x),
            qicut_openfilm_mask_number(y),
            qicut_openfilm_mask_number(mask.rotation_deg),
            qicut_openfilm_mask_number(-width / 2.0),
            qicut_openfilm_mask_number(-height / 2.0),
            qicut_openfilm_mask_number(width),
            qicut_openfilm_mask_number(height),
            qicut_openfilm_mask_number(radius),
        );
        return vec![layer(qicut_openfilm_svg_mask_url(
            &qicut_openfilm_mask_svg(units, &body),
        ))];
    }
    let feather = mask.feather_percent.min(width).min(height);
    vec![
        layer(qicut_openfilm_mask_band_gradient(
            units,
            mask.rotation_deg + 90.0,
            x,
            y,
            width / 2.0,
            feather,
            false,
        )),
        layer(qicut_openfilm_mask_band_gradient(
            units,
            mask.rotation_deg + 180.0,
            x,
            y,
            height / 2.0,
            feather,
            false,
        )),
    ]
}

pub(super) fn qicut_openfilm_rounded_rect_path(corners: qicut_project::QiCutCornerRadii) -> String {
    let tl_x = corners.top_left.x_percent / 50.0;
    let tl_y = corners.top_left.y_percent / 50.0;
    let tr_x = corners.top_right.x_percent / 50.0;
    let tr_y = corners.top_right.y_percent / 50.0;
    let br_x = corners.bottom_right.x_percent / 50.0;
    let br_y = corners.bottom_right.y_percent / 50.0;
    let bl_x = corners.bottom_left.x_percent / 50.0;
    let bl_y = corners.bottom_left.y_percent / 50.0;
    let number = qicut_openfilm_mask_svg_number;
    let arc = |radius_x: f64, radius_y: f64, x: f64, y: f64| {
        if radius_x <= f64::EPSILON || radius_y <= f64::EPSILON {
            format!("L{} {}", number(x), number(y))
        } else {
            format!(
                "A{} {} 0 0 1 {} {}",
                number(radius_x),
                number(radius_y),
                number(x),
                number(y)
            )
        }
    };
    [
        format!("M{} {}", number(-1.0 + tl_x), number(-1.0)),
        format!("H{}", number(1.0 - tr_x)),
        arc(tr_x, tr_y, 1.0, -1.0 + tr_y),
        format!("V{}", number(1.0 - br_y)),
        arc(br_x, br_y, 1.0 - br_x, 1.0),
        format!("H{}", number(-1.0 + bl_x)),
        arc(bl_x, bl_y, -1.0, 1.0 - bl_y),
        format!("V{}", number(-1.0 + tl_y)),
        arc(tl_x, tl_y, -1.0 + tl_x, -1.0),
        "Z".to_owned(),
    ]
    .join("")
}

fn qicut_openfilm_mask_band_gradient(
    units: QiCutOpenFilmMaskUnits,
    degrees: f64,
    x: f64,
    y: f64,
    half_width: f64,
    feather: f64,
    invert: bool,
) -> String {
    let degrees = qicut_openfilm_degrees_360(degrees);
    let length = qicut_openfilm_mask_line_length(units, degrees);
    let center = qicut_openfilm_mask_along(units, degrees, x, y);
    let (colors, stops) = if invert {
        (
            ["black", "transparent", "transparent", "black"],
            [
                center - half_width - feather / 2.0,
                center - half_width + feather / 2.0,
                center + half_width - feather / 2.0,
                center + half_width + feather / 2.0,
            ],
        )
    } else {
        (
            ["transparent", "black", "black", "transparent"],
            [
                center - half_width - feather / 2.0,
                center - half_width + feather / 2.0,
                center + half_width - feather / 2.0,
                center + half_width + feather / 2.0,
            ],
        )
    };
    format!(
        "linear-gradient({}deg, {} {}%, {} {}%, {} {}%, {} {}%)",
        qicut_openfilm_mask_number(degrees),
        colors[0],
        qicut_openfilm_mask_number(stops[0] / length * 100.0),
        colors[1],
        qicut_openfilm_mask_number(stops[1] / length * 100.0),
        colors[2],
        qicut_openfilm_mask_number(stops[2] / length * 100.0),
        colors[3],
        qicut_openfilm_mask_number(stops[3] / length * 100.0),
    )
}

fn qicut_openfilm_mask_line_length(units: QiCutOpenFilmMaskUnits, degrees: f64) -> f64 {
    let radians = degrees.to_radians();
    (units.width * radians.sin()).abs() + (units.height * radians.cos()).abs()
}

fn qicut_openfilm_mask_along(units: QiCutOpenFilmMaskUnits, degrees: f64, x: f64, y: f64) -> f64 {
    let radians = degrees.to_radians();
    let dx = radians.sin();
    let dy = -radians.cos();
    (x - units.width / 2.0) * dx
        + (y - units.height / 2.0) * dy
        + qicut_openfilm_mask_line_length(units, degrees) / 2.0
}

fn qicut_openfilm_degrees_360(degrees: f64) -> f64 {
    let wrapped = degrees.rem_euclid(360.0);
    if (360.0 - wrapped).abs() <= f64::EPSILON {
        0.0
    } else {
        wrapped
    }
}

fn qicut_openfilm_mask_path(shape: QiCutMaskShape) -> Option<String> {
    match shape {
        QiCutMaskShape::Star => {
            let points = (0..10)
                .map(|index| {
                    let angle = (-90.0 + f64::from(index) * 36.0).to_radians();
                    let radius = if index % 2 == 0 { 1.0 } else { 0.382 };
                    format!(
                        "{} {}",
                        qicut_openfilm_mask_svg_number(radius * angle.cos()),
                        qicut_openfilm_mask_svg_number(radius * angle.sin())
                    )
                })
                .collect::<Vec<_>>();
            Some(format!("M{}Z", points.join("L")))
        }
        QiCutMaskShape::Heart => Some(
            "M0 1C-.55 .62 -1 .22 -1 -.32C-1 -.72 -.72 -1 -.45 -1C-.22 -1 -.06 -.86 0 -.68C.06 -.86 .22 -1 .45 -1C.72 -1 1 -.72 1 -.32C1 .22 .55 .62 0 1Z".to_owned(),
        ),
        _ => None,
    }
}

fn qicut_openfilm_mask_svg_number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{rounded:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn qicut_openfilm_stroke_mask_layer(
    mask: &QiCutMask,
    stroke: &QiCutMaskStroke,
    units: QiCutOpenFilmMaskUnits,
    color: &str,
) -> String {
    let (inner, outer) = qicut_openfilm_stroke_reach(stroke);
    let svg = qicut_openfilm_stroke_svg(mask, stroke, units, color, inner, outer, true);
    qicut_openfilm_svg_mask_url(&svg)
}

fn qicut_openfilm_stroke_filter(
    mask: &QiCutMask,
    stroke: &QiCutMaskStroke,
    units: QiCutOpenFilmMaskUnits,
    color: &str,
    inner: f64,
    outer: f64,
) -> String {
    let image = STANDARD.encode(qicut_openfilm_stroke_svg(
        mask, stroke, units, color, inner, outer, false,
    ));
    let filter = format!(
        "<svg xmlns='http://www.w3.org/2000/svg'><filter id='openfilm-mask-stroke' x='0' y='0' width='1' height='1' primitiveUnits='objectBoundingBox' color-interpolation-filters='sRGB'><feImage href='data:image/svg+xml;base64,{image}' x='0' y='0' width='1' height='1' preserveAspectRatio='none'/><feComposite in2='SourceGraphic'/></filter></svg>"
    );
    format!(
        "url(\"{}#openfilm-mask-stroke\")",
        qicut_openfilm_percent_encode_svg(&filter)
    )
}

fn qicut_openfilm_stroke_svg(
    mask: &QiCutMask,
    stroke: &QiCutMaskStroke,
    units: QiCutOpenFilmMaskUnits,
    color: &str,
    inner: f64,
    outer: f64,
    outer_only: bool,
) -> String {
    let opaque_color = format!("{}FF", &color[..7]);
    let (inner_side, outer_side) = if mask.invert {
        (" mask='url(#o)'", " clip-path='url(#i)'")
    } else {
        (" clip-path='url(#i)'", " mask='url(#o)'")
    };
    let mut definitions = qicut_openfilm_stroke_shape(mask, units);
    let mut parts = String::new();
    if !outer_only && inner > 0.0 {
        parts.push_str(&format!(
            "<use href='#s' fill='none' stroke='{color}' stroke-width='{}'{inner_side}/>",
            qicut_openfilm_mask_number(inner * 2.0)
        ));
    }
    if outer > 0.0 {
        if outer_only {
            parts.push_str(&format!(
                "<use href='#s' fill='none' stroke='{color}' stroke-width='{}'/>",
                qicut_openfilm_mask_number(outer * 2.0)
            ));
        } else {
            let paint = if inner > 0.0 { &opaque_color } else { color };
            let blend = if inner > 0.0 {
                " style='mix-blend-mode:plus-lighter'"
            } else {
                ""
            };
            parts.push_str(&format!(
                "<use href='#s' fill='none' stroke='{paint}' stroke-width='{}'{outer_side}{blend}/>",
                qicut_openfilm_mask_number(outer * 2.0)
            ));
        }
    }
    if parts.contains("#i") {
        definitions.push_str("<clipPath id='i'><use href='#s'/></clipPath>");
    }
    if parts.contains("#o") {
        definitions.push_str(&format!(
            "<mask id='o' maskUnits='userSpaceOnUse' x='{}' y='{}' width='{}' height='{}'><rect x='{}' y='{}' width='{}' height='{}' fill='#fff'/><use href='#s'/></mask>",
            qicut_openfilm_mask_number(-units.width),
            qicut_openfilm_mask_number(-units.height),
            qicut_openfilm_mask_number(units.width * 3.0),
            qicut_openfilm_mask_number(units.height * 3.0),
            qicut_openfilm_mask_number(-units.width),
            qicut_openfilm_mask_number(-units.height),
            qicut_openfilm_mask_number(units.width * 3.0),
            qicut_openfilm_mask_number(units.height * 3.0),
        ));
    }
    qicut_openfilm_mask_svg(units, &format!("<defs>{definitions}</defs>{parts}")).replace(
        " preserveAspectRatio='none'>",
        &format!(
            " preserveAspectRatio='none' data-stroke='{} {} {}'>",
            qicut_openfilm_stroke_position(stroke.position),
            qicut_openfilm_mask_number(stroke.width_percent),
            color
        ),
    )
}

fn qicut_openfilm_stroke_shape(mask: &QiCutMask, units: QiCutOpenFilmMaskUnits) -> String {
    let x = mask.x_percent / 100.0 * units.width;
    let y = mask.y_percent / 100.0 * units.height;
    match mask.shape {
        QiCutMaskShape::Linear | QiCutMaskShape::Mirror => {
            let radians = mask.rotation_deg.to_radians();
            let dx = radians.sin();
            let dy = -radians.cos();
            let ex = -dy;
            let ey = dx;
            let far = 10.0 * (units.width + units.height);
            let (start, end) = if mask.shape == QiCutMaskShape::Linear {
                (-far, 0.0)
            } else {
                (-mask.height_percent / 2.0, mask.height_percent / 2.0)
            };
            let point = |along: f64, across: f64| {
                format!(
                    "{},{}",
                    qicut_openfilm_mask_number(x + dx * along + ex * across),
                    qicut_openfilm_mask_number(y + dy * along + ey * across),
                )
            };
            format!(
                "<polygon id='s' points='{} {} {} {}'/>",
                point(start, -far),
                point(end, -far),
                point(end, far),
                point(start, far),
            )
        }
        QiCutMaskShape::Ellipse => format!(
            "<ellipse id='s' cx='{}' cy='{}' rx='{}' ry='{}'/>",
            qicut_openfilm_mask_number(x),
            qicut_openfilm_mask_number(y),
            qicut_openfilm_mask_number(mask.width_percent / 200.0 * units.width),
            qicut_openfilm_mask_number(mask.height_percent / 200.0 * units.height),
        ),
        QiCutMaskShape::Rect => {
            let width = mask.width_percent / 100.0 * units.width;
            let height = mask.height_percent / 100.0 * units.height;
            if let Some(corners) = mask.corner_radii_percent {
                let path = qicut_openfilm_rounded_rect_path(corners);
                return format!(
                    "<path id='s' transform='translate({} {}) rotate({}) scale({} {})' d='{path}'/>",
                    qicut_openfilm_mask_number(x),
                    qicut_openfilm_mask_number(y),
                    qicut_openfilm_mask_number(mask.rotation_deg),
                    qicut_openfilm_mask_number(width / 2.0),
                    qicut_openfilm_mask_number(height / 2.0),
                );
            }
            let radius = mask.radius_percent.min(width / 2.0).min(height / 2.0);
            let radius_attribute = if radius > 0.0 {
                format!(" rx='{}'", qicut_openfilm_mask_number(radius))
            } else {
                String::new()
            };
            format!(
                "<rect id='s' transform='translate({} {}) rotate({})' x='{}' y='{}' width='{}' height='{}'{radius_attribute}/>",
                qicut_openfilm_mask_number(x),
                qicut_openfilm_mask_number(y),
                qicut_openfilm_mask_number(mask.rotation_deg),
                qicut_openfilm_mask_number(-width / 2.0),
                qicut_openfilm_mask_number(-height / 2.0),
                qicut_openfilm_mask_number(width),
                qicut_openfilm_mask_number(height),
            )
        }
        QiCutMaskShape::Star | QiCutMaskShape::Heart => {
            let path = qicut_openfilm_mask_path(mask.shape).unwrap_or_default();
            let angle = mask.rotation_deg.to_radians();
            let d = qicut_openfilm_transform_mask_path(
                &path,
                mask.width_percent / 200.0 * units.width,
                mask.height_percent / 200.0 * units.height,
                angle.cos(),
                angle.sin(),
                x,
                y,
            )
            .unwrap_or_default();
            format!("<path id='s' d='{d}'/>")
        }
        QiCutMaskShape::Polygon => {
            let points = qicut_openfilm_mask_polygon_points(mask, units)
                .unwrap_or_default()
                .iter()
                .map(|(x, y)| {
                    format!(
                        "{} {}",
                        qicut_openfilm_mask_number(*x),
                        qicut_openfilm_mask_number(*y)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!("<polygon id='s' points='{points}'/>")
        }
        QiCutMaskShape::Diamond => String::new(),
    }
}

fn qicut_openfilm_transform_mask_path(
    path: &str,
    scale_x: f64,
    scale_y: f64,
    cosine: f64,
    sine: f64,
    center_x: f64,
    center_y: f64,
) -> Option<String> {
    let bytes = path.as_bytes();
    let mut index = 0;
    let mut output = String::new();
    let mut pair = Vec::with_capacity(2);
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() || byte == b',' {
            index += 1;
            continue;
        }
        if byte.is_ascii_alphabetic() {
            if !pair.is_empty() {
                return None;
            }
            output.push(char::from(byte));
            index += 1;
            continue;
        }
        let start = index;
        if matches!(bytes[index], b'-' | b'+') {
            index += 1;
        }
        let mut digits = 0;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
            digits += 1;
        }
        if bytes.get(index) == Some(&b'.') {
            index += 1;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return None;
        }
        let value = path.get(start..index)?.parse::<f64>().ok()?;
        if !value.is_finite() {
            return None;
        }
        pair.push(value);
        if pair.len() == 2 {
            if output
                .bytes()
                .last()
                .is_some_and(|last| last.is_ascii_digit())
            {
                output.push(' ');
            }
            let local_x = pair[0] * scale_x;
            let local_y = pair[1] * scale_y;
            output.push_str(&qicut_openfilm_mask_number(
                center_x + local_x * cosine - local_y * sine,
            ));
            output.push(' ');
            output.push_str(&qicut_openfilm_mask_number(
                center_y + local_x * sine + local_y * cosine,
            ));
            pair.clear();
        }
    }
    pair.is_empty().then_some(output)
}

fn qicut_openfilm_mask_svg(units: QiCutOpenFilmMaskUnits, body: &str) -> String {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}' preserveAspectRatio='none'>{body}</svg>",
        qicut_openfilm_mask_number(units.width),
        qicut_openfilm_mask_number(units.height),
    )
}

fn qicut_openfilm_svg_mask_url(svg: &str) -> String {
    format!(
        "url(\"data:image/svg+xml,{}\")",
        qicut_openfilm_percent_encode_svg(svg)
    )
}

fn qicut_openfilm_percent_encode_svg(svg: &str) -> String {
    let mut encoded = String::with_capacity(svg.len().saturating_mul(2));
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'();,/?:@&=+$".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

fn qicut_openfilm_stroke_reach(stroke: &QiCutMaskStroke) -> (f64, f64) {
    match stroke.position {
        QiCutMaskStrokePosition::Inside => (stroke.width_percent, 0.0),
        QiCutMaskStrokePosition::Center => (stroke.width_percent / 2.0, stroke.width_percent / 2.0),
        QiCutMaskStrokePosition::Outside => (0.0, stroke.width_percent),
    }
}

fn qicut_openfilm_stroke_position(position: QiCutMaskStrokePosition) -> &'static str {
    match position {
        QiCutMaskStrokePosition::Inside => "inside",
        QiCutMaskStrokePosition::Center => "center",
        QiCutMaskStrokePosition::Outside => "outside",
    }
}

fn qicut_openfilm_stroke_color(value: &str) -> Option<String> {
    let hex = value.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut color = format!("#{hex}").to_ascii_uppercase();
    if color.len() == 7 {
        color.push_str("FF");
    }
    Some(color)
}

fn qicut_openfilm_mask_fade_gradient(
    both_edge_direction: &str,
    leading_edge: bool,
    trailing_edge: bool,
    size_percent: f64,
) -> String {
    let direction = if both_edge_direction == "right" && !leading_edge && trailing_edge {
        "left"
    } else if both_edge_direction == "right" {
        "right"
    } else if !leading_edge && trailing_edge {
        "top"
    } else {
        "bottom"
    };
    if leading_edge && trailing_edge {
        format!(
            "linear-gradient(to {direction}, transparent 0%, black {}%, black {}%, transparent 100%)",
            qicut_openfilm_mask_number(size_percent),
            qicut_openfilm_mask_number(100.0 - size_percent)
        )
    } else {
        format!(
            "linear-gradient(to {direction}, transparent 0%, black {}%)",
            qicut_openfilm_mask_number(size_percent)
        )
    }
}

/// Serialize mask geometry that has an exact CSS basic-shape equivalent in QiCut's importer.
pub(super) fn qicut_openfilm_mask_clip_path(mask: &QiCutMask) -> Option<String> {
    if mask.shape == QiCutMaskShape::Polygon {
        if !mask.x_percent.is_finite()
            || !mask.y_percent.is_finite()
            || !mask.width_percent.is_finite()
            || !mask.height_percent.is_finite()
            || !mask.rotation_deg.is_finite()
            || mask.rotation_deg.abs() > f64::EPSILON
            || !mask.feather_percent.is_finite()
            || mask.feather_percent.abs() > f64::EPSILON
            || !mask.radius_percent.is_finite()
            || mask.radius_percent.abs() > f64::EPSILON
            || !(-500.0..=600.0).contains(&mask.x_percent)
            || !(-500.0..=600.0).contains(&mask.y_percent)
            || !(0.5..=1000.0).contains(&mask.width_percent)
            || !(0.5..=1000.0).contains(&mask.height_percent)
            || mask.invert
            || mask.corner_radii_percent.is_some()
        {
            return None;
        }
        let points = mask
            .polygon_vertices
            .get(..usize::from(mask.polygon_vertex_count))?;
        if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&points.len())
            || points.iter().any(|point| {
                !point.x_percent.is_finite()
                    || !point.y_percent.is_finite()
                    || !(0.0..=100.0).contains(&point.x_percent)
                    || !(0.0..=100.0).contains(&point.y_percent)
            })
        {
            return None;
        }
        let points = points
            .iter()
            .map(|point| {
                let x = mask.x_percent + (point.x_percent / 100.0 - 0.5) * mask.width_percent;
                let y = mask.y_percent + (point.y_percent / 100.0 - 0.5) * mask.height_percent;
                format!(
                    "{}% {}%",
                    qicut_openfilm_mask_number(x),
                    qicut_openfilm_mask_number(y)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Some(format!("polygon({points})"));
    }
    if !mask.x_percent.is_finite()
        || !mask.y_percent.is_finite()
        || !mask.width_percent.is_finite()
        || !mask.height_percent.is_finite()
        || !mask.rotation_deg.is_finite()
        || !mask.feather_percent.is_finite()
        || !mask.radius_percent.is_finite()
        || !(-500.0..=600.0).contains(&mask.x_percent)
        || !(-500.0..=600.0).contains(&mask.y_percent)
        || !(0.5..=1000.0).contains(&mask.width_percent)
        || !(0.5..=1000.0).contains(&mask.height_percent)
        || mask.rotation_deg.abs() > f64::EPSILON
        || mask.feather_percent.abs() > f64::EPSILON
        || mask.invert
        || mask.corner_radii_percent.is_some()
    {
        return None;
    }

    match mask.shape {
        QiCutMaskShape::Ellipse if mask.radius_percent.abs() <= f64::EPSILON => Some(format!(
            "ellipse({}% {}% at {}% {}%)",
            qicut_openfilm_mask_number(mask.width_percent / 2.0),
            qicut_openfilm_mask_number(mask.height_percent / 2.0),
            qicut_openfilm_mask_number(mask.x_percent),
            qicut_openfilm_mask_number(mask.y_percent)
        )),
        QiCutMaskShape::Rect if mask.radius_percent.abs() <= f64::EPSILON => {
            let top = mask.y_percent - mask.height_percent / 2.0;
            let right = 100.0 - mask.x_percent - mask.width_percent / 2.0;
            let bottom = 100.0 - mask.y_percent - mask.height_percent / 2.0;
            let left = mask.x_percent - mask.width_percent / 2.0;
            if [top, right, bottom, left]
                .into_iter()
                .any(|inset| !inset.is_finite() || !(0.0..=100.0).contains(&inset))
            {
                return None;
            }
            Some(format!(
                "inset({}% {}% {}% {}%)",
                qicut_openfilm_mask_number(top),
                qicut_openfilm_mask_number(right),
                qicut_openfilm_mask_number(bottom),
                qicut_openfilm_mask_number(left)
            ))
        }
        QiCutMaskShape::Linear
        | QiCutMaskShape::Mirror
        | QiCutMaskShape::Diamond
        | QiCutMaskShape::Star
        | QiCutMaskShape::Heart
        | QiCutMaskShape::Polygon
        | QiCutMaskShape::Rect
        | QiCutMaskShape::Ellipse => None,
    }
}

pub(super) fn qicut_openfilm_mask_number(value: f64) -> String {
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

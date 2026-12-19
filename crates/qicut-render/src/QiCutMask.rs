use qicut_project::{
    QiCutMask, QiCutMaskFade, QiCutMaskFeatherBasis, QiCutMaskShape, QiCutMaskStroke,
    QiCutMaskStrokePosition,
};

const HEART_SEGMENTS: usize = 8;

#[derive(Clone, Debug)]
pub(super) struct QiCutMaskExpressions {
    pub x_percent: String,
    pub y_percent: String,
    pub width_percent: String,
    pub height_percent: String,
    pub rotation_deg: String,
    pub feather_percent: String,
    pub radius_percent: String,
    pub corner_radii_percent: Option<QiCutCornerRadiiExpressions>,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCornerRadiiExpressions {
    pub top_left: QiCutCornerRadiusExpressions,
    pub top_right: QiCutCornerRadiusExpressions,
    pub bottom_right: QiCutCornerRadiusExpressions,
    pub bottom_left: QiCutCornerRadiusExpressions,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCornerRadiusExpressions {
    pub x_percent: String,
    pub y_percent: String,
}

pub(super) fn qicut_mask_filter(
    mask: &QiCutMask,
    width: u32,
    height: u32,
    padding: u32,
    expressions: &QiCutMaskExpressions,
) -> String {
    let geometry = qicut_mask_geometry(mask, width, height, padding, expressions);
    let feather = qicut_mask_feather(mask, &geometry, expressions);
    let soft = format!(
        "clip(0.5+({})/max(({feather}),0.001),0,1)",
        geometry.signed_distance
    );
    let hard = format!("clip(0.5+({}),0,1)", geometry.signed_distance);
    let radius_present = expressions.corner_radii_percent.as_ref().map_or_else(
        || expressions.radius_percent.clone(),
        |corners| {
            let active = [
                &corners.top_left,
                &corners.top_right,
                &corners.bottom_right,
                &corners.bottom_left,
            ]
            .into_iter()
            .fold("0".to_owned(), |active, corner| {
                format!(
                    "max(({active}),({}*{}))",
                    corner.x_percent, corner.y_percent
                )
            });
            format!("gt(({active}),0)")
        },
    );
    let coverage = if mask.shape == QiCutMaskShape::Rect {
        format!(
            "if(gt(({feather}),0),if(gt(({}),0),clip(1/(1+exp(-({})*5.106/max(({feather}),0.001))),0,1),{soft}),{hard})",
            radius_present, geometry.signed_distance,
        )
    } else {
        format!("if(gt(({feather}),0),{soft},{hard})")
    };
    let coverage = if mask.invert {
        format!("(1-({coverage}))")
    } else {
        coverage
    };
    // Collapse clip-path/mask edges to truly transparent coverage; ellipse geometry has a numeric radius floor.
    let has_nonzero_area = match mask.shape {
        QiCutMaskShape::Linear => "1".to_owned(),
        QiCutMaskShape::Mirror => format!("gt(({}),0)", geometry.mask_height),
        QiCutMaskShape::Ellipse
        | QiCutMaskShape::Rect
        | QiCutMaskShape::Diamond
        | QiCutMaskShape::Star
        | QiCutMaskShape::Heart
        | QiCutMaskShape::Polygon => format!(
            "gt(({}),0)*gt(({}),0)",
            geometry.mask_width, geometry.mask_height
        ),
    };
    let empty_mask_coverage = if mask.invert { "1" } else { "0" };
    let coverage = if mask.shape == QiCutMaskShape::Linear {
        coverage
    } else {
        format!("if({has_nonzero_area},({coverage}),{empty_mask_coverage})")
    };
    qicut_mask_geq_filter(&coverage)
}

pub(super) fn qicut_mask_stroke_filter(
    mask: &QiCutMask,
    stroke: &QiCutMaskStroke,
    width: u32,
    height: u32,
    padding: u32,
    expressions: &QiCutMaskExpressions,
) -> Option<String> {
    let geometry = qicut_mask_geometry(mask, width, height, padding, expressions);
    let stroke_width = geometry.short_side * stroke.width_percent / 100.0;
    if stroke_width <= 0.0 {
        return None;
    }
    let (red, green, blue, alpha) = qicut_mask_stroke_color(&stroke.color)?;
    let (inner, outer) = match stroke.position {
        QiCutMaskStrokePosition::Inside => (0.0, stroke_width),
        QiCutMaskStrokePosition::Center => (-stroke_width / 2.0, stroke_width / 2.0),
        QiCutMaskStrokePosition::Outside => (-stroke_width, 0.0),
    };
    let distance = if mask.invert {
        format!("(-({}))", geometry.signed_distance)
    } else {
        geometry.signed_distance
    };
    let inner = qicut_number(inner);
    let outer = qicut_number(outer);
    let coverage =
        format!("(clip((({distance})-({inner})+0.5),0,1)*clip(({outer})+0.5-({distance}),0,1))");
    let stroke_alpha = format!("(({coverage})*{})", qicut_number(f64::from(alpha) / 255.0));
    let source_alpha = "(alpha(X,Y)/255)";
    let output_alpha = format!("(({stroke_alpha})+{source_alpha}*(1-({stroke_alpha})))");
    let channel = |color: u8, source: &str| {
        format!(
            "(({color}*({stroke_alpha})+{source}*{source_alpha}*(1-({stroke_alpha})))/max({output_alpha},0.000001))"
        )
    };
    Some(format!(
        "geq=r='{}':g='{}':b='{}':a='{}'",
        qicut_mask_escape_filter_expression(&channel(red, "r(X,Y)")),
        qicut_mask_escape_filter_expression(&channel(green, "g(X,Y)")),
        qicut_mask_escape_filter_expression(&channel(blue, "b(X,Y)")),
        qicut_mask_escape_filter_expression(&format!("({output_alpha})*255")),
    ))
}

struct QiCutMaskGeometry {
    signed_distance: String,
    short_side: f64,
    frame_width: f64,
    mask_width: String,
    mask_height: String,
}

fn qicut_mask_geometry(
    mask: &QiCutMask,
    width: u32,
    height: u32,
    padding: u32,
    expressions: &QiCutMaskExpressions,
) -> QiCutMaskGeometry {
    let width_value = f64::from(width);
    let height_value = f64::from(height);
    let padding = f64::from(padding);
    let center_x = format!(
        "({}+{}*({})/100)",
        qicut_number(padding),
        qicut_number(width_value),
        expressions.x_percent
    );
    let center_y = format!(
        "({}+{}*({})/100)",
        qicut_number(padding),
        qicut_number(height_value),
        expressions.y_percent
    );
    let mask_width = format!(
        "({}*({})/100)",
        qicut_number(width_value),
        expressions.width_percent
    );
    let mask_height = format!(
        "({}*({})/100)",
        qicut_number(height_value),
        expressions.height_percent
    );
    let short_side = width_value.min(height_value);
    let angle = format!("(({})*PI/180)", expressions.rotation_deg);
    let sin = format!("sin({angle})");
    let cos = format!("cos({angle})");
    let dx = format!("((X+0.5)-({center_x}))");
    let dy = format!("((Y+0.5)-({center_y}))");
    let along = format!("(({dx})*({sin})-({dy})*({cos}))");
    let local_x = format!("(({dx})*({cos})+({dy})*({sin}))");
    let local_y = format!("(-({dx})*({sin})+({dy})*({cos}))");
    let signed_distance = match mask.shape {
        QiCutMaskShape::Linear => format!("(-{along})"),
        QiCutMaskShape::Mirror => format!(
            "({}*({})/200-abs({along}))",
            qicut_number(short_side),
            expressions.height_percent,
        ),
        QiCutMaskShape::Ellipse => {
            let radius_x = format!("max(({mask_width})/2,0.25)");
            let radius_y = format!("max(({mask_height})/2,0.25)");
            let scale = format!("(({radius_x})+({radius_y}))/2");
            format!(
                "((1-sqrt(pow(({local_x})/({radius_x}),2)+pow(({local_y})/({radius_y}),2)))*({scale}))"
            )
        }
        QiCutMaskShape::Rect => {
            if let Some(corners) = expressions.corner_radii_percent.as_ref() {
                qicut_rounded_rect_corner_signed_distance(
                    corners,
                    &mask_width,
                    &mask_height,
                    &local_x,
                    &local_y,
                )
            } else {
                let radius = format!(
                    "min(min({}*({})/100,({mask_width})/2),({mask_height})/2)",
                    qicut_number(short_side),
                    expressions.radius_percent,
                );
                let qx = format!("(abs({local_x})-(({mask_width})/2-({radius})))");
                let qy = format!("(abs({local_y})-(({mask_height})/2-({radius})))");
                format!(
                    "(-(sqrt(pow(max({qx},0),2)+pow(max({qy},0),2))+min(max({qx},{qy}),0)-({radius})))"
                )
            }
        }
        QiCutMaskShape::Diamond
        | QiCutMaskShape::Star
        | QiCutMaskShape::Heart
        | QiCutMaskShape::Polygon => {
            let normalized = match mask.shape {
                QiCutMaskShape::Diamond => diamond_vertices(),
                QiCutMaskShape::Star => star_vertices(),
                QiCutMaskShape::Heart => heart_vertices(),
                QiCutMaskShape::Polygon => mask
                    .polygon_vertices
                    .iter()
                    .take(usize::from(mask.polygon_vertex_count).min(mask.polygon_vertices.len()))
                    .map(|point| {
                        (
                            (point.x_percent - 50.0) / 50.0,
                            (point.y_percent - 50.0) / 50.0,
                        )
                    })
                    .collect(),
                _ => unreachable!("polygon mask arm only handles polygon masks"),
            };
            polygon_signed_distance_expr(
                &normalized,
                &center_x,
                &center_y,
                &format!("({mask_width})/2"),
                &format!("({mask_height})/2"),
                &sin,
                &cos,
            )
        }
    };
    QiCutMaskGeometry {
        signed_distance,
        short_side,
        frame_width: width_value,
        mask_width,
        mask_height,
    }
}

fn qicut_rounded_rect_corner_signed_distance(
    corners: &QiCutCornerRadiiExpressions,
    mask_width: &str,
    mask_height: &str,
    local_x: &str,
    local_y: &str,
) -> String {
    let x_radius = |percent: &str| format!("(({mask_width})*({percent})/100)");
    let y_radius = |percent: &str| format!("(({mask_height})*({percent})/100)");
    let tl_x = x_radius(&corners.top_left.x_percent);
    let tr_x = x_radius(&corners.top_right.x_percent);
    let br_x = x_radius(&corners.bottom_right.x_percent);
    let bl_x = x_radius(&corners.bottom_left.x_percent);
    let tl_y = y_radius(&corners.top_left.y_percent);
    let tr_y = y_radius(&corners.top_right.y_percent);
    let br_y = y_radius(&corners.bottom_right.y_percent);
    let bl_y = y_radius(&corners.bottom_left.y_percent);
    let radius_x = format!(
        "if(lt({local_x},0),if(lt({local_y},0),{tl_x},{bl_x}),if(lt({local_y},0),{tr_x},{br_x}))"
    );
    let radius_y = format!(
        "if(lt({local_x},0),if(lt({local_y},0),{tl_y},{bl_y}),if(lt({local_y},0),{tr_y},{br_y}))"
    );
    let qx = format!("(abs({local_x})-(({mask_width})/2-({radius_x})))");
    let qy = format!("(abs({local_y})-(({mask_height})/2-({radius_y})))");
    let normalized_x = format!("(({qx})/max(({radius_x}),0.001))");
    let normalized_y = format!("(({qy})/max(({radius_y}),0.001))");
    let normalized_distance = format!(
        "(sqrt(pow(max({normalized_x},0),2)+pow(max({normalized_y},0),2))+min(max({normalized_x},{normalized_y}),0)-1)"
    );
    let ellipse_norm = format!("sqrt(pow({normalized_x},2)+pow({normalized_y},2))");
    let gradient = format!(
        "sqrt(pow(({qx})/max(pow(({radius_x}),2),0.000001),2)+pow(({qy})/max(pow(({radius_y}),2),0.000001),2))"
    );
    let corner_distance = format!(
        "(-({normalized_distance})*if(gt({normalized_x},0)*gt({normalized_y},0),({ellipse_norm})/max(({gradient}),0.001),if(gt({normalized_x},{normalized_y}),({radius_x}),if(gt({normalized_y},{normalized_x}),({radius_y}),min(({radius_x}),({radius_y}))))))"
    );
    let rectangular_distance = format!(
        "(-(sqrt(pow(max(abs({local_x})-({mask_width})/2,0),2)+pow(max(abs({local_y})-({mask_height})/2,0),2))+min(max(abs({local_x})-({mask_width})/2,abs({local_y})-({mask_height})/2),0)))"
    );
    format!("if(gt(({radius_x}),0)*gt(({radius_y}),0),{corner_distance},{rectangular_distance})")
}

fn qicut_mask_feather(
    mask: &QiCutMask,
    geometry: &QiCutMaskGeometry,
    expressions: &QiCutMaskExpressions,
) -> String {
    let feather_measure = match mask.feather_basis {
        QiCutMaskFeatherBasis::ShortSide => qicut_number(geometry.short_side),
        QiCutMaskFeatherBasis::Width => qicut_number(geometry.frame_width),
    };
    let base = format!("({feather_measure})*({})/100", expressions.feather_percent);
    match mask.shape {
        QiCutMaskShape::Mirror => format!(
            "min(({base}),{}*({})/100)",
            qicut_number(geometry.short_side),
            expressions.height_percent
        ),
        QiCutMaskShape::Ellipse => format!(
            "min(({base}),(({0})+({1}))/2)",
            geometry.mask_width, geometry.mask_height
        ),
        QiCutMaskShape::Rect => format!(
            "min(min(({base}),({})),({}))",
            geometry.mask_width, geometry.mask_height
        ),
        _ => base,
    }
}

fn qicut_mask_stroke_color(color: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = color.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
        if hex.len() == 8 {
            u8::from_str_radix(&hex[6..8], 16).ok()?
        } else {
            255
        },
    ))
}

pub(super) fn qicut_mask_fade_filter(
    fade: &QiCutMaskFade,
    width: u32,
    height: u32,
    padding: u32,
) -> Option<String> {
    let width = f64::from(width.max(1));
    let height = f64::from(height.max(1));
    let padding = f64::from(padding);
    let fade_width = qicut_number((width * fade.size_percent / 100.0).max(0.001));
    let fade_height = qicut_number((height * fade.size_percent / 100.0).max(0.001));
    let left = qicut_number(padding);
    let top = qicut_number(padding);
    let right = qicut_number(padding + width);
    let bottom = qicut_number(padding + height);
    let mut coverage = Vec::with_capacity(4);
    if fade.left {
        coverage.push(format!("clip(((X+0.5-{left})/{fade_width}),0,1)"));
    }
    if fade.right {
        coverage.push(format!("clip(({right}-(X+0.5))/{fade_width},0,1)"));
    }
    if fade.top {
        coverage.push(format!("clip(((Y+0.5-{top})/{fade_height}),0,1)"));
    }
    if fade.bottom {
        coverage.push(format!("clip(({bottom}-(Y+0.5))/{fade_height},0,1)"));
    }
    if coverage.is_empty() {
        return None;
    }
    let coverage = coverage
        .into_iter()
        .map(|edge| format!("({edge})"))
        .collect::<Vec<_>>()
        .join("*");
    Some(qicut_mask_geq_filter(&coverage))
}

fn qicut_mask_geq_filter(coverage: &str) -> String {
    format!(
        "geq=r='{}':g='{}':b='{}':a='{}*({})'",
        qicut_mask_escape_filter_expression("r(X,Y)"),
        qicut_mask_escape_filter_expression("g(X,Y)"),
        qicut_mask_escape_filter_expression("b(X,Y)"),
        qicut_mask_escape_filter_expression("alpha(X,Y)"),
        qicut_mask_escape_filter_expression(coverage),
    )
}

fn qicut_mask_escape_filter_expression(expression: &str) -> String {
    expression.replace(',', "\\,")
}

fn polygon_signed_distance_expr(
    normalized: &[(f64, f64)],
    center_x: &str,
    center_y: &str,
    radius_x: &str,
    radius_y: &str,
    sin: &str,
    cos: &str,
) -> String {
    let points = normalized
        .iter()
        .map(|(x, y)| {
            let x = qicut_number(*x);
            let y = qicut_number(*y);
            (
                format!("({center_x}+({x})*({radius_x})*({cos})-({y})*({radius_y})*({sin}))"),
                format!("({center_y}+({x})*({radius_x})*({sin})+({y})*({radius_y})*({cos}))"),
            )
        })
        .collect::<Vec<_>>();
    let mut crossings = Vec::with_capacity(points.len());
    let mut distances = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let (x1, y1) = (&points[index].0, &points[index].1);
        let (x2, y2) = (
            &points[(index + 1) % points.len()].0,
            &points[(index + 1) % points.len()].1,
        );
        let denominator = format!("({y2}-{y1})");
        let safe_denominator = format!("if(eq({denominator},0),1,{denominator})");
        let intersection_x = format!("({x1}+((Y+0.5-({y1}))*(({x2})-({x1}))/{safe_denominator}))");
        crossings.push(format!(
            "if(eq(gt(({y1}),Y+0.5),gt(({y2}),Y+0.5)),0,if(lt(X+0.5,{intersection_x}),1,0))"
        ));
        let segment_x = format!("(({x2})-({x1}))");
        let segment_y = format!("(({y2})-({y1}))");
        let length_squared = format!("(pow({segment_x},2)+pow({segment_y},2))");
        let projection = format!(
            "clip((((X+0.5-({x1}))*{segment_x}+(Y+0.5-({y1}))*{segment_y})/max({length_squared},0.000001)),0,1)"
        );
        distances.push(format!(
            "sqrt(pow(X+0.5-(({x1})+{projection}*{segment_x}),2)+pow(Y+0.5-(({y1})+{projection}*{segment_y}),2))"
        ));
    }
    let parity = crossings.join("+");
    let distance = distances
        .into_iter()
        .reduce(|left, right| format!("min({left},{right})"))
        .unwrap_or_else(|| "0".to_owned());
    format!("if(mod({parity},2),{distance},-({distance}))")
}

fn star_vertices() -> Vec<(f64, f64)> {
    (0..10)
        .map(|index| {
            let angle = (-90.0 + f64::from(index) * 36.0).to_radians();
            let radius = if index % 2 == 0 { 1.0 } else { 0.382 };
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

fn diamond_vertices() -> Vec<(f64, f64)> {
    vec![(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)]
}

fn heart_vertices() -> Vec<(f64, f64)> {
    let segments = [
        ([0.0, 1.0], [-0.55, 0.62], [-1.0, 0.22], [-1.0, -0.32]),
        ([-1.0, -0.32], [-1.0, -0.72], [-0.72, -1.0], [-0.45, -1.0]),
        ([-0.45, -1.0], [-0.22, -1.0], [-0.06, -0.86], [0.0, -0.68]),
        ([0.0, -0.68], [0.06, -0.86], [0.22, -1.0], [0.45, -1.0]),
        ([0.45, -1.0], [0.72, -1.0], [1.0, -0.72], [1.0, -0.32]),
        ([1.0, -0.32], [1.0, 0.22], [0.55, 0.62], [0.0, 1.0]),
    ];
    let mut points = Vec::with_capacity(segments.len() * HEART_SEGMENTS);
    for (start, control1, control2, end) in segments {
        for step in 0..HEART_SEGMENTS {
            let t = step as f64 / HEART_SEGMENTS as f64;
            let inverse = 1.0 - t;
            let x = inverse.powi(3) * start[0]
                + 3.0 * inverse.powi(2) * t * control1[0]
                + 3.0 * inverse * t.powi(2) * control2[0]
                + t.powi(3) * end[0];
            let y = inverse.powi(3) * start[1]
                + 3.0 * inverse.powi(2) * t * control1[1]
                + 3.0 * inverse * t.powi(2) * control2[1]
                + t.powi(3) * end[1];
            points.push((x, y));
        }
    }
    points
}

fn qicut_number(value: f64) -> String {
    format!("{value:.6}")
}

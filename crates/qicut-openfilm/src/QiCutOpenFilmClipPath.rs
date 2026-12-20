//! Bounded conversion of static CSS clip-path basic shapes into native QiCut crop and mask data.

use qicut_project::{
    QICUT_MASK_POLYGON_VERTEX_LIMIT, QiCutCornerRadii, QiCutCornerRadius, QiCutCrop, QiCutMask,
    QiCutMaskPoint, QiCutMaskShape, qicut_mask_polygon_is_valid,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum QiCutOpenFilmClipPath {
    None,
    Crop(QiCutCrop),
    RoundedCrop(QiCutCrop, QiCutMask),
    Mask(QiCutMask),
    ApproximatedPath(QiCutMask),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmClipPathRectGeometry {
    pub center_x_percent: f64,
    pub center_y_percent: f64,
    pub width_percent: f64,
    pub height_percent: f64,
    pub corner_radii_percent: Option<QiCutCornerRadii>,
    pub shape: QiCutMaskShape,
}

impl QiCutOpenFilmClipPathRectGeometry {
    pub(super) fn from_crop(crop: QiCutCrop) -> Result<Self, String> {
        let width_percent = (100.0 - crop.left_percent - crop.right_percent).max(0.0);
        let height_percent = (100.0 - crop.top_percent - crop.bottom_percent).max(0.0);
        let geometry = Self {
            center_x_percent: 50.0 + (crop.left_percent - crop.right_percent) / 2.0,
            center_y_percent: 50.0 + (crop.top_percent - crop.bottom_percent) / 2.0,
            width_percent,
            height_percent,
            corner_radii_percent: None,
            shape: QiCutMaskShape::Rect,
        };
        if !geometry.center_x_percent.is_finite()
            || !geometry.center_y_percent.is_finite()
            || !(-500.0..=600.0).contains(&geometry.center_x_percent)
            || !(-500.0..=600.0).contains(&geometry.center_y_percent)
            || !geometry.width_percent.is_finite()
            || !geometry.height_percent.is_finite()
            || !(0.0..=1000.0).contains(&geometry.width_percent)
            || !(0.0..=1000.0).contains(&geometry.height_percent)
        {
            return Err("inset() exceeds QiCut's bounded rectangular mask geometry".to_owned());
        }
        Ok(geometry)
    }

    pub fn to_mask(self) -> QiCutMask {
        QiCutMask {
            shape: self.shape,
            x_percent: self.center_x_percent,
            y_percent: self.center_y_percent,
            width_percent: self.width_percent.max(0.5),
            height_percent: self.height_percent.max(0.5),
            corner_radii_percent: self.corner_radii_percent,
            ..QiCutMask::default()
        }
    }

    pub(super) fn from_clip_path(
        value: &str,
        box_dimensions: (u32, u32),
        viewport_dimensions: (u32, u32),
    ) -> Result<Self, String> {
        match qicut_parse_openfilm_clip_path(value, box_dimensions, viewport_dimensions)? {
            QiCutOpenFilmClipPath::None => Self::from_crop(QiCutCrop::default()),
            QiCutOpenFilmClipPath::Crop(crop) => Self::from_crop(crop),
            QiCutOpenFilmClipPath::RoundedCrop(crop, mask) if mask.shape == QiCutMaskShape::Rect => {
                let mut geometry = Self::from_crop(crop)?;
                geometry.corner_radii_percent = mask.corner_radii_percent;
                Ok(geometry)
            }
            QiCutOpenFilmClipPath::Mask(mask) if mask.shape == QiCutMaskShape::Ellipse => Ok(Self {
                center_x_percent: mask.x_percent,
                center_y_percent: mask.y_percent,
                width_percent: mask.width_percent,
                height_percent: mask.height_percent,
                corner_radii_percent: None,
                shape: QiCutMaskShape::Ellipse,
            }),
            QiCutOpenFilmClipPath::RoundedCrop(_, _)
            | QiCutOpenFilmClipPath::Mask(_)
            | QiCutOpenFilmClipPath::ApproximatedPath(_) => Err(
                "animated clip-path supports inset(), inset() round, circle(), and ellipse(); polygon() and path() need native vertex animation"
                    .to_owned(),
            ),
        }
    }
}

pub(super) fn qicut_parse_openfilm_rect_clip_path_animation_value(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPathRectGeometry, String> {
    QiCutOpenFilmClipPathRectGeometry::from_clip_path(value, box_dimensions, viewport_dimensions)
}

#[derive(Clone, Copy)]
enum QiCutOpenFilmInsetLength {
    Pixels(f64),
    Percent(f64),
}

/// Parse bounded static CSS clip-path basic shapes and a single closed SVG path.
pub(super) fn qicut_parse_openfilm_clip_path(
    value: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPath, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(QiCutOpenFilmClipPath::None);
    }
    if let Some(body) = qicut_css_function_body(value, "inset") {
        return qicut_parse_css_inset(body, box_dimensions, viewport_dimensions);
    }
    if let Some(body) = qicut_css_function_body(value, "polygon") {
        return qicut_parse_css_polygon(body, box_dimensions);
    }
    if let Some(body) = qicut_css_function_body(value, "path") {
        let path = qicut_parse_css_path_argument(body)?;
        return qicut_parse_css_path(path, box_dimensions);
    }
    let (is_circle, body) = if let Some(body) = qicut_css_function_body(value, "circle") {
        (true, body)
    } else if let Some(body) = qicut_css_function_body(value, "ellipse") {
        (false, body)
    } else {
        return Err(
            "supported static clip-path shapes are inset(), circle(), ellipse(), polygon(), path(), and none"
                .to_owned(),
        );
    };
    if box_dimensions.0 == 0 || box_dimensions.1 == 0 {
        return Err("circle() and ellipse() need a non-empty reference box".to_owned());
    }

    let (radius_tokens, position_tokens) = qicut_split_shape_position(body)?;
    let (center_x, center_y) = qicut_parse_shape_position(&position_tokens, box_dimensions)?;
    let (radius_x_px, radius_y_px) = if is_circle {
        if radius_tokens.len() > 1 {
            return Err("circle() accepts one radius before its optional at position".to_owned());
        }
        let radius = radius_tokens
            .first()
            .map(|token| {
                qicut_parse_shape_radius(token, None, box_dimensions, (center_x, center_y))
            })
            .transpose()?
            .unwrap_or_else(|| {
                qicut_shape_radius_for_keyword(
                    "closest-side",
                    None,
                    box_dimensions,
                    (center_x, center_y),
                )
            });
        (radius, radius)
    } else {
        if radius_tokens.len() != 2 {
            return Err("ellipse() requires horizontal and vertical radii".to_owned());
        }
        (
            qicut_parse_shape_radius(
                radius_tokens[0],
                Some(0),
                box_dimensions,
                (center_x, center_y),
            )?,
            qicut_parse_shape_radius(
                radius_tokens[1],
                Some(1),
                box_dimensions,
                (center_x, center_y),
            )?,
        )
    };

    if radius_x_px <= 0.0 || radius_y_px <= 0.0 {
        return Err("zero-radius clip paths are outside QiCut's mask model".to_owned());
    }
    let width_percent = radius_x_px * 200.0 / f64::from(box_dimensions.0);
    let height_percent = radius_y_px * 200.0 / f64::from(box_dimensions.1);
    if !(0.5..=1000.0).contains(&width_percent)
        || !(0.5..=1000.0).contains(&height_percent)
        || !(-500.0..=600.0).contains(&center_x)
        || !(-500.0..=600.0).contains(&center_y)
    {
        return Err(
            "circle() or ellipse() exceeds QiCut's bounded native mask geometry".to_owned(),
        );
    }
    Ok(QiCutOpenFilmClipPath::Mask(QiCutMask {
        shape: QiCutMaskShape::Ellipse,
        x_percent: center_x,
        y_percent: center_y,
        width_percent,
        height_percent,
        ..QiCutMask::default()
    }))
}

fn qicut_parse_css_path_argument(value: &str) -> Result<&str, String> {
    let value = value.trim();
    let value = if let Some((rule, path)) = value.split_once(',') {
        if !matches!(
            rule.trim().to_ascii_lowercase().as_str(),
            "evenodd" | "nonzero"
        ) {
            return Err("path() supports only the evenodd or nonzero fill rule".to_owned());
        }
        path.trim()
    } else {
        value
    };
    let quote = value
        .as_bytes()
        .first()
        .copied()
        .filter(|quote| matches!(quote, b'\'' | b'"'))
        .ok_or_else(|| "path() requires one quoted SVG path string".to_owned())?;
    if value.as_bytes().last() != Some(&quote) || value.len() < 2 {
        return Err("path() has an unterminated quoted SVG path string".to_owned());
    }
    let path = &value[1..value.len() - 1];
    if path.is_empty() || path.len() > 8_192 {
        return Err("path() data must contain 1..=8192 bytes".to_owned());
    }
    Ok(path)
}

fn qicut_parse_css_path(
    value: &str,
    box_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPath, String> {
    if box_dimensions.0 == 0 || box_dimensions.1 == 0 {
        return Err("path() needs a non-empty reference box".to_owned());
    }
    let points = qicut_flatten_svg_path(value)?;
    let mask = qicut_mask_from_path_points(&points, box_dimensions)?;
    Ok(QiCutOpenFilmClipPath::ApproximatedPath(mask))
}

fn qicut_flatten_svg_path(value: &str) -> Result<Vec<(f64, f64)>, String> {
    let bytes = value.as_bytes();
    let mut cursor = 0;
    let mut active_command = None;
    let mut previous_command = None;
    let mut points = Vec::new();
    let mut current = (0.0, 0.0);
    let mut start = None;
    let mut last_cubic_control = None;
    let mut last_quadratic_control = None;
    let mut closed = false;
    let mut segment_count = 0usize;

    while {
        qicut_skip_path_separators(bytes, &mut cursor);
        cursor < bytes.len()
    } {
        if bytes[cursor].is_ascii_alphabetic() {
            active_command = Some(char::from(bytes[cursor]));
            cursor += 1;
        }
        let raw_command =
            active_command.ok_or_else(|| "path() must begin with a move command".to_owned())?;
        let relative = raw_command.is_ascii_lowercase();
        let command = raw_command.to_ascii_uppercase();
        if start.is_none() && command != 'M' {
            return Err("path() must begin with a move command".to_owned());
        }
        if closed {
            return Err("path() supports one closed subpath only".to_owned());
        }

        if command == 'Z' {
            let start = start.ok_or_else(|| "path() has no starting point".to_owned())?;
            qicut_push_path_point(&mut points, start)?;
            current = start;
            closed = true;
            active_command = None;
            previous_command = Some('Z');
            last_cubic_control = None;
            last_quadratic_control = None;
            continue;
        }

        if !matches!(command, 'M' | 'L' | 'H' | 'V' | 'C' | 'S' | 'Q' | 'T' | 'A') {
            return Err(format!("path() command '{raw_command}' is unsupported"));
        }

        let mut group_count = 0usize;
        while qicut_path_next_is_number(bytes, cursor) {
            if segment_count >= 64 {
                return Err("path() exceeds the 64-segment import limit".to_owned());
            }
            segment_count += 1;
            group_count += 1;
            let prior = current;
            let effective_command = if command == 'M' && group_count > 1 {
                'L'
            } else {
                command
            };
            match effective_command {
                'M' | 'L' | 'T' => {
                    let x = qicut_read_path_number(bytes, &mut cursor)?;
                    let y = qicut_read_path_number(bytes, &mut cursor)?;
                    let target = qicut_path_point(x, y, prior, relative)?;
                    if effective_command == 'M' {
                        if start.is_some() || !points.is_empty() {
                            return Err("path() supports one subpath only".to_owned());
                        }
                        start = Some(target);
                    } else if command == 'T' {
                        let control = if matches!(previous_command, Some('Q' | 'T')) {
                            qicut_reflect_control(last_quadratic_control, prior)
                        } else {
                            prior
                        };
                        qicut_push_quadratic(&mut points, prior, control, target)?;
                        last_quadratic_control = Some(control);
                        current = target;
                    } else {
                        qicut_push_path_point(&mut points, target)?;
                        current = target;
                    }
                    if command == 'M' {
                        current = target;
                        qicut_push_path_point(&mut points, target)?;
                    }
                    if matches!(effective_command, 'M' | 'L') {
                        last_cubic_control = None;
                        last_quadratic_control = None;
                    }
                }
                'H' => {
                    let x = qicut_read_path_number(bytes, &mut cursor)?;
                    let target = if relative {
                        (prior.0 + x, prior.1)
                    } else {
                        (x, prior.1)
                    };
                    qicut_push_path_point(&mut points, target)?;
                    current = target;
                    last_cubic_control = None;
                    last_quadratic_control = None;
                }
                'V' => {
                    let y = qicut_read_path_number(bytes, &mut cursor)?;
                    let target = if relative {
                        (prior.0, prior.1 + y)
                    } else {
                        (prior.0, y)
                    };
                    qicut_push_path_point(&mut points, target)?;
                    current = target;
                    last_cubic_control = None;
                    last_quadratic_control = None;
                }
                'C' | 'S' => {
                    let (control_one, control_two) = if command == 'C' {
                        let first_x = qicut_read_path_number(bytes, &mut cursor)?;
                        let first_y = qicut_read_path_number(bytes, &mut cursor)?;
                        let second_x = qicut_read_path_number(bytes, &mut cursor)?;
                        let second_y = qicut_read_path_number(bytes, &mut cursor)?;
                        (
                            qicut_path_point(first_x, first_y, prior, relative)?,
                            qicut_path_point(second_x, second_y, prior, relative)?,
                        )
                    } else {
                        let first = if matches!(previous_command, Some('C' | 'S')) {
                            qicut_reflect_control(last_cubic_control, prior)
                        } else {
                            prior
                        };
                        let second_x = qicut_read_path_number(bytes, &mut cursor)?;
                        let second_y = qicut_read_path_number(bytes, &mut cursor)?;
                        (
                            first,
                            qicut_path_point(second_x, second_y, prior, relative)?,
                        )
                    };
                    let target_x = qicut_read_path_number(bytes, &mut cursor)?;
                    let target_y = qicut_read_path_number(bytes, &mut cursor)?;
                    let target = qicut_path_point(target_x, target_y, prior, relative)?;
                    qicut_push_cubic(&mut points, prior, control_one, control_two, target)?;
                    current = target;
                    last_cubic_control = Some(control_two);
                    last_quadratic_control = None;
                }
                'Q' => {
                    let control_x = qicut_read_path_number(bytes, &mut cursor)?;
                    let control_y = qicut_read_path_number(bytes, &mut cursor)?;
                    let target_x = qicut_read_path_number(bytes, &mut cursor)?;
                    let target_y = qicut_read_path_number(bytes, &mut cursor)?;
                    let control = qicut_path_point(control_x, control_y, prior, relative)?;
                    let target = qicut_path_point(target_x, target_y, prior, relative)?;
                    qicut_push_quadratic(&mut points, prior, control, target)?;
                    current = target;
                    last_quadratic_control = Some(control);
                    last_cubic_control = None;
                }
                'A' => {
                    let radius_x = qicut_read_path_number(bytes, &mut cursor)?.abs();
                    let radius_y = qicut_read_path_number(bytes, &mut cursor)?.abs();
                    let axis_rotation_deg = qicut_read_path_number(bytes, &mut cursor)?;
                    let large_arc = qicut_read_path_flag(bytes, &mut cursor)?;
                    let sweep = qicut_read_path_flag(bytes, &mut cursor)?;
                    let target_x = qicut_read_path_number(bytes, &mut cursor)?;
                    let target_y = qicut_read_path_number(bytes, &mut cursor)?;
                    let target = qicut_path_point(target_x, target_y, prior, relative)?;
                    qicut_push_svg_arc(
                        &mut points,
                        prior,
                        target,
                        radius_x,
                        radius_y,
                        axis_rotation_deg,
                        large_arc,
                        sweep,
                    )?;
                    current = target;
                    last_cubic_control = None;
                    last_quadratic_control = None;
                }
                _ => unreachable!("path command was validated above"),
            }
            previous_command = Some(effective_command);
            if command == 'M' {
                active_command = Some(if relative { 'l' } else { 'L' });
            }
        }
        if group_count == 0 {
            return Err(format!("path() command '{raw_command}' has no coordinates"));
        }
    }

    if !closed {
        let start = start.ok_or_else(|| "path() has no starting point".to_owned())?;
        qicut_push_path_point(&mut points, start)?;
    }
    if points.len() > 1 && qicut_points_nearly_equal(points[0], *points.last().unwrap()) {
        points.pop();
    }
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&points.len()) {
        return Err(format!(
            "path() flattening must produce 3..={QICUT_MASK_POLYGON_VERTEX_LIMIT} polygon vertices"
        ));
    }
    Ok(points)
}

fn qicut_mask_from_path_points(
    points: &[(f64, f64)],
    box_dimensions: (u32, u32),
) -> Result<QiCutMask, String> {
    let absolute_points = points
        .iter()
        .map(|(x, y)| {
            (
                *x * 100.0 / f64::from(box_dimensions.0),
                *y * 100.0 / f64::from(box_dimensions.1),
            )
        })
        .collect::<Vec<_>>();
    let min_x = absolute_points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = absolute_points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = absolute_points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let max_y = absolute_points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let width_percent = max_x - min_x;
    let height_percent = max_y - min_y;
    let x_percent = (min_x + max_x) / 2.0;
    let y_percent = (min_y + max_y) / 2.0;
    if !(0.5..=1000.0).contains(&width_percent)
        || !(0.5..=1000.0).contains(&height_percent)
        || !(-500.0..=600.0).contains(&x_percent)
        || !(-500.0..=600.0).contains(&y_percent)
    {
        return Err("path() exceeds QiCut's bounded native mask geometry".to_owned());
    }
    let mut mask = QiCutMask {
        shape: QiCutMaskShape::Polygon,
        x_percent,
        y_percent,
        width_percent,
        height_percent,
        polygon_vertex_count: absolute_points.len() as u8,
        ..QiCutMask::default()
    };
    for (slot, (x, y)) in mask
        .polygon_vertices
        .iter_mut()
        .zip(absolute_points.iter().copied())
    {
        *slot = QiCutMaskPoint {
            x_percent: (x - min_x) * 100.0 / width_percent,
            y_percent: (y - min_y) * 100.0 / height_percent,
        };
    }
    if !qicut_mask_polygon_is_valid(&mask) {
        return Err("path() must flatten to a non-zero-area simple polygon".to_owned());
    }
    Ok(mask)
}

fn qicut_push_cubic(
    points: &mut Vec<(f64, f64)>,
    start: (f64, f64),
    control_one: (f64, f64),
    control_two: (f64, f64),
    end: (f64, f64),
) -> Result<(), String> {
    for step in 1..=4 {
        let amount = f64::from(step) / 4.0;
        let inverse = 1.0 - amount;
        let point = (
            inverse.powi(3) * start.0
                + 3.0 * inverse.powi(2) * amount * control_one.0
                + 3.0 * inverse * amount.powi(2) * control_two.0
                + amount.powi(3) * end.0,
            inverse.powi(3) * start.1
                + 3.0 * inverse.powi(2) * amount * control_one.1
                + 3.0 * inverse * amount.powi(2) * control_two.1
                + amount.powi(3) * end.1,
        );
        qicut_push_path_point(points, point)?;
    }
    Ok(())
}

fn qicut_push_quadratic(
    points: &mut Vec<(f64, f64)>,
    start: (f64, f64),
    control: (f64, f64),
    end: (f64, f64),
) -> Result<(), String> {
    for step in 1..=4 {
        let amount = f64::from(step) / 4.0;
        let inverse = 1.0 - amount;
        qicut_push_path_point(
            points,
            (
                inverse.powi(2) * start.0
                    + 2.0 * inverse * amount * control.0
                    + amount.powi(2) * end.0,
                inverse.powi(2) * start.1
                    + 2.0 * inverse * amount * control.1
                    + amount.powi(2) * end.1,
            ),
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn qicut_push_svg_arc(
    points: &mut Vec<(f64, f64)>,
    start: (f64, f64),
    end: (f64, f64),
    mut radius_x: f64,
    mut radius_y: f64,
    axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
) -> Result<(), String> {
    if !axis_rotation_deg.is_finite() {
        return Err("path() arc rotation must be finite".to_owned());
    }
    if radius_x > 65_536.0 || radius_y > 65_536.0 {
        return Err("path() arc radii exceed 65,536 px".to_owned());
    }
    if qicut_points_nearly_equal(start, end) {
        return Ok(());
    }
    if radius_x == 0.0 || radius_y == 0.0 {
        return qicut_push_path_point(points, end);
    }

    let rotation = axis_rotation_deg.rem_euclid(360.0).to_radians();
    let (sin_rotation, cos_rotation) = rotation.sin_cos();
    let half_delta_x = (start.0 - end.0) / 2.0;
    let half_delta_y = (start.1 - end.1) / 2.0;
    let start_prime = (
        cos_rotation * half_delta_x + sin_rotation * half_delta_y,
        -sin_rotation * half_delta_x + cos_rotation * half_delta_y,
    );
    let radii_ratio =
        start_prime.0.powi(2) / radius_x.powi(2) + start_prime.1.powi(2) / radius_y.powi(2);
    if radii_ratio > 1.0 {
        let scale = radii_ratio.sqrt();
        radius_x *= scale;
        radius_y *= scale;
    }

    let numerator = (radius_x.powi(2) * radius_y.powi(2)
        - radius_x.powi(2) * start_prime.1.powi(2)
        - radius_y.powi(2) * start_prime.0.powi(2))
    .max(0.0);
    let denominator =
        radius_x.powi(2) * start_prime.1.powi(2) + radius_y.powi(2) * start_prime.0.powi(2);
    if denominator <= f64::EPSILON {
        return Err("path() arc geometry is degenerate".to_owned());
    }
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coefficient = sign * (numerator / denominator).sqrt();
    let center_prime = (
        coefficient * radius_x * start_prime.1 / radius_y,
        coefficient * -radius_y * start_prime.0 / radius_x,
    );
    let center = (
        cos_rotation * center_prime.0 - sin_rotation * center_prime.1 + (start.0 + end.0) / 2.0,
        sin_rotation * center_prime.0 + cos_rotation * center_prime.1 + (start.1 + end.1) / 2.0,
    );
    let start_vector = (
        (start_prime.0 - center_prime.0) / radius_x,
        (start_prime.1 - center_prime.1) / radius_y,
    );
    let end_vector = (
        (-start_prime.0 - center_prime.0) / radius_x,
        (-start_prime.1 - center_prime.1) / radius_y,
    );
    let start_angle = start_vector.1.atan2(start_vector.0);
    let cross = start_vector.0 * end_vector.1 - start_vector.1 * end_vector.0;
    let dot = start_vector.0 * end_vector.0 + start_vector.1 * end_vector.1;
    let mut sweep_angle = cross.atan2(dot);
    if !sweep && sweep_angle > 0.0 {
        sweep_angle -= std::f64::consts::TAU;
    } else if sweep && sweep_angle < 0.0 {
        sweep_angle += std::f64::consts::TAU;
    }

    let samples = (sweep_angle.abs() / (std::f64::consts::PI / 8.0))
        .ceil()
        .max(1.0) as usize;
    for step in 1..=samples {
        if step == samples {
            qicut_push_path_point(points, end)?;
            continue;
        }
        let amount = step as f64 / samples as f64;
        let angle = start_angle + sweep_angle * amount;
        let ellipse_point = (radius_x * angle.cos(), radius_y * angle.sin());
        qicut_push_path_point(
            points,
            (
                cos_rotation * ellipse_point.0 - sin_rotation * ellipse_point.1 + center.0,
                sin_rotation * ellipse_point.0 + cos_rotation * ellipse_point.1 + center.1,
            ),
        )?;
    }
    Ok(())
}

fn qicut_push_path_point(points: &mut Vec<(f64, f64)>, point: (f64, f64)) -> Result<(), String> {
    if !point.0.is_finite() || !point.1.is_finite() {
        return Err("path() coordinates must be finite".to_owned());
    }
    if point.0.abs() > 65_536.0 || point.1.abs() > 65_536.0 {
        return Err("path() coordinates exceed ±65,536 px".to_owned());
    }
    if points
        .last()
        .is_some_and(|last| qicut_points_nearly_equal(*last, point))
    {
        return Ok(());
    }
    if points.len() >= QICUT_MASK_POLYGON_VERTEX_LIMIT {
        return Err(format!(
            "path() flattening exceeds QiCut's {}-vertex polygon limit",
            QICUT_MASK_POLYGON_VERTEX_LIMIT
        ));
    }
    points.push(point);
    Ok(())
}

fn qicut_points_nearly_equal(left: (f64, f64), right: (f64, f64)) -> bool {
    (left.0 - right.0).abs() < 1e-7 && (left.1 - right.1).abs() < 1e-7
}

fn qicut_reflect_control(control: Option<(f64, f64)>, current: (f64, f64)) -> (f64, f64) {
    control.map_or(current, |control| {
        (2.0 * current.0 - control.0, 2.0 * current.1 - control.1)
    })
}

fn qicut_path_point(
    x: f64,
    y: f64,
    current: (f64, f64),
    relative: bool,
) -> Result<(f64, f64), String> {
    let point = if relative {
        (current.0 + x, current.1 + y)
    } else {
        (x, y)
    };
    if !point.0.is_finite() || !point.1.is_finite() {
        return Err("path() coordinates must be finite".to_owned());
    }
    if point.0.abs() > 65_536.0 || point.1.abs() > 65_536.0 {
        return Err("path() coordinates exceed ±65,536 px".to_owned());
    }
    Ok(point)
}

fn qicut_skip_path_separators(bytes: &[u8], cursor: &mut usize) {
    while bytes
        .get(*cursor)
        .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',')
    {
        *cursor += 1;
    }
}

fn qicut_path_next_is_number(bytes: &[u8], mut cursor: usize) -> bool {
    qicut_skip_path_separators(bytes, &mut cursor);
    bytes
        .get(cursor)
        .is_some_and(|byte| byte.is_ascii_digit() || matches!(*byte, b'+' | b'-' | b'.'))
}

fn qicut_read_path_number(bytes: &[u8], cursor: &mut usize) -> Result<f64, String> {
    qicut_skip_path_separators(bytes, cursor);
    let start = *cursor;
    if bytes
        .get(*cursor)
        .is_some_and(|byte| matches!(*byte, b'+' | b'-'))
    {
        *cursor += 1;
    }
    let integer_start = *cursor;
    while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
        *cursor += 1;
    }
    let mut digits = *cursor > integer_start;
    if bytes.get(*cursor) == Some(&b'.') {
        *cursor += 1;
        let fraction_start = *cursor;
        while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
            *cursor += 1;
        }
        digits |= *cursor > fraction_start;
    }
    if !digits {
        return Err("path() contains an invalid number".to_owned());
    }
    if bytes
        .get(*cursor)
        .is_some_and(|byte| matches!(*byte, b'e' | b'E'))
    {
        let exponent = *cursor;
        *cursor += 1;
        if bytes
            .get(*cursor)
            .is_some_and(|byte| matches!(*byte, b'+' | b'-'))
        {
            *cursor += 1;
        }
        let exponent_start = *cursor;
        while bytes.get(*cursor).is_some_and(u8::is_ascii_digit) {
            *cursor += 1;
        }
        if *cursor == exponent_start {
            *cursor = exponent;
            return Err("path() contains an invalid exponent".to_owned());
        }
    }
    let number = std::str::from_utf8(&bytes[start..*cursor])
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .ok_or_else(|| "path() contains a non-finite number".to_owned())?;
    Ok(number)
}

fn qicut_read_path_flag(bytes: &[u8], cursor: &mut usize) -> Result<bool, String> {
    qicut_skip_path_separators(bytes, cursor);
    let flag = bytes
        .get(*cursor)
        .copied()
        .filter(|byte| matches!(byte, b'0' | b'1'))
        .ok_or_else(|| "path() arc flags must be 0 or 1".to_owned())?;
    *cursor += 1;
    Ok(flag == b'1')
}

fn qicut_parse_css_polygon(
    body: &str,
    box_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPath, String> {
    if box_dimensions.0 == 0 || box_dimensions.1 == 0 {
        return Err("polygon() needs a non-empty reference box".to_owned());
    }
    let mut components = body.split(',').map(str::trim).collect::<Vec<_>>();
    if components.first().is_some_and(|component| {
        matches!(
            component.to_ascii_lowercase().as_str(),
            "evenodd" | "nonzero"
        )
    }) {
        components.remove(0);
    }
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&components.len()) {
        return Err(format!(
            "polygon() requires 3..={QICUT_MASK_POLYGON_VERTEX_LIMIT} vertices"
        ));
    }
    let mut absolute_points = Vec::with_capacity(components.len());
    for component in components {
        let coordinates = component.split_ascii_whitespace().collect::<Vec<_>>();
        if coordinates.len() != 2 {
            return Err(
                "polygon() vertices must each contain one x and one y coordinate".to_owned(),
            );
        }
        absolute_points.push((
            qicut_parse_polygon_coordinate(coordinates[0], box_dimensions.0)?,
            qicut_parse_polygon_coordinate(coordinates[1], box_dimensions.1)?,
        ));
    }
    if absolute_points.first() == absolute_points.last() {
        absolute_points.pop();
    }
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&absolute_points.len()) {
        return Err("polygon() must contain at least three distinct vertices".to_owned());
    }
    let min_x = absolute_points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = absolute_points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = absolute_points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let max_y = absolute_points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let width_percent = max_x - min_x;
    let height_percent = max_y - min_y;
    let x_percent = (min_x + max_x) / 2.0;
    let y_percent = (min_y + max_y) / 2.0;
    if !(0.5..=1000.0).contains(&width_percent)
        || !(0.5..=1000.0).contains(&height_percent)
        || !(-500.0..=600.0).contains(&x_percent)
        || !(-500.0..=600.0).contains(&y_percent)
    {
        return Err("polygon() exceeds QiCut's bounded native mask geometry".to_owned());
    }
    let mut mask = QiCutMask {
        shape: QiCutMaskShape::Polygon,
        x_percent,
        y_percent,
        width_percent,
        height_percent,
        polygon_vertex_count: absolute_points.len() as u8,
        ..QiCutMask::default()
    };
    for (slot, (x, y)) in mask
        .polygon_vertices
        .iter_mut()
        .zip(absolute_points.iter().copied())
    {
        *slot = QiCutMaskPoint {
            x_percent: (x - min_x) * 100.0 / width_percent,
            y_percent: (y - min_y) * 100.0 / height_percent,
        };
    }
    if !qicut_mask_polygon_is_valid(&mask) {
        return Err(
            "polygon() must have a non-zero area and simple edges within QiCut's native mask bounds"
                .to_owned(),
        );
    }
    Ok(QiCutOpenFilmClipPath::Mask(mask))
}

fn qicut_parse_polygon_coordinate(value: &str, reference_px: u32) -> Result<f64, String> {
    let value = value.trim();
    let percent = if let Some(percent) = value.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("invalid polygon() coordinate '{value}'"))?
    } else {
        let pixels = value
            .strip_suffix("px")
            .map(str::trim)
            .unwrap_or(value)
            .parse::<f64>()
            .map_err(|_| format!("polygon() coordinate '{value}' must use px or percent"))?;
        if !pixels.is_finite()
            || pixels.abs() > 65_536.0
            || (!value.ends_with("px") && pixels != 0.0)
        {
            return Err(format!(
                "polygon() pixel coordinate '{value}' must be 0 or within -65536..=65536 px"
            ));
        }
        pixels * 100.0 / f64::from(reference_px)
    };
    if !percent.is_finite() || !(-500.0..=600.0).contains(&percent) {
        return Err("polygon() coordinates must map within -500..=600 percent".to_owned());
    }
    Ok(percent)
}

fn qicut_css_function_body<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("{name}(");
    value
        .get(..prefix.len())
        .filter(|candidate| candidate.eq_ignore_ascii_case(&prefix))?;
    value.strip_suffix(')').map(|body| &body[prefix.len()..])
}

fn qicut_split_shape_position(body: &str) -> Result<(Vec<&str>, Vec<&str>), String> {
    let tokens = body.split_ascii_whitespace().collect::<Vec<_>>();
    let at_positions = tokens
        .iter()
        .enumerate()
        .filter_map(|(index, token)| token.eq_ignore_ascii_case("at").then_some(index))
        .collect::<Vec<_>>();
    match at_positions.as_slice() {
        [] => Ok((tokens, Vec::new())),
        [index] if index < &tokens.len() => {
            let index = *index;
            if index + 1 == tokens.len() {
                return Err("clip-path at position requires coordinates".to_owned());
            }
            Ok((tokens[..index].to_vec(), tokens[index + 1..].to_vec()))
        }
        _ => Err("clip-path contains an invalid or repeated at position".to_owned()),
    }
}

fn qicut_parse_shape_position(
    tokens: &[&str],
    box_dimensions: (u32, u32),
) -> Result<(f64, f64), String> {
    if tokens.is_empty() {
        return Ok((50.0, 50.0));
    }
    if tokens.len() > 2 {
        return Err("clip-path position supports one or two simple coordinates".to_owned());
    }
    let (x_token, y_token) = match tokens {
        [one] if qicut_is_vertical_position(one) => ("center", *one),
        [one] => (*one, "center"),
        [first, second] if qicut_is_vertical_position(first) => (*second, *first),
        [first, second] => (*first, *second),
        _ => return Err("clip-path position supports one or two simple coordinates".to_owned()),
    };
    Ok((
        qicut_parse_position_axis(x_token, 0, box_dimensions)?,
        qicut_parse_position_axis(y_token, 1, box_dimensions)?,
    ))
}

fn qicut_is_vertical_position(token: &str) -> bool {
    matches!(token.to_ascii_lowercase().as_str(), "top" | "bottom")
}

fn qicut_parse_position_axis(
    token: &str,
    axis: usize,
    box_dimensions: (u32, u32),
) -> Result<f64, String> {
    let length = match axis {
        0 => f64::from(box_dimensions.0),
        1 => f64::from(box_dimensions.1),
        _ => return Err("clip-path position axis is invalid".to_owned()),
    };
    let keyword = match (axis, token.to_ascii_lowercase().as_str()) {
        (_, "center") => Some(50.0),
        (0, "left") | (1, "top") => Some(0.0),
        (0, "right") | (1, "bottom") => Some(100.0),
        _ => None,
    };
    if let Some(percent) = keyword {
        return Ok(percent);
    }
    let value = token.trim();
    let position = if let Some(percent) = value.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("invalid clip-path position coordinate '{token}'"))?
    } else {
        qicut_parse_px(value)? * 100.0 / length
    };
    if !position.is_finite() || !(-500.0..=600.0).contains(&position) {
        return Err("clip-path position must map within -500..=600 percent".to_owned());
    }
    Ok(position)
}

fn qicut_parse_shape_radius(
    token: &str,
    axis: Option<usize>,
    box_dimensions: (u32, u32),
    center_percent: (f64, f64),
) -> Result<f64, String> {
    let lower = token.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"
    ) {
        if axis.is_some() && lower.ends_with("corner") {
            return Err("ellipse() radii support closest-side or farthest-side".to_owned());
        }
        return Ok(qicut_shape_radius_for_keyword(
            &lower,
            axis,
            box_dimensions,
            center_percent,
        ));
    }
    if let Some(percent) = token.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("invalid clip-path radius '{token}'"))?;
        if !percent.is_finite() || !(0.0..=1000.0).contains(&percent) {
            return Err("clip-path radius percentage must be within 0..=1000".to_owned());
        }
        let reference = match axis {
            Some(0) => f64::from(box_dimensions.0),
            Some(1) => f64::from(box_dimensions.1),
            _ => ((f64::from(box_dimensions.0).powi(2) + f64::from(box_dimensions.1).powi(2))
                / 2.0)
                .sqrt(),
        };
        return Ok(reference * percent / 100.0);
    }
    let length = qicut_parse_px(token)?;
    if !(0.0..=65_536.0).contains(&length) {
        return Err("clip-path radius must be within 0..=65536 px".to_owned());
    }
    Ok(length)
}

fn qicut_shape_radius_for_keyword(
    keyword: &str,
    axis: Option<usize>,
    box_dimensions: (u32, u32),
    center_percent: (f64, f64),
) -> f64 {
    let width = f64::from(box_dimensions.0);
    let height = f64::from(box_dimensions.1);
    let x = width * center_percent.0 / 100.0;
    let y = height * center_percent.1 / 100.0;
    let horizontal = [x, width - x];
    let vertical = [y, height - y];
    match keyword {
        "closest-side" => match axis {
            Some(0) => horizontal.into_iter().fold(f64::INFINITY, f64::min),
            Some(1) => vertical.into_iter().fold(f64::INFINITY, f64::min),
            _ => horizontal
                .into_iter()
                .chain(vertical)
                .fold(f64::INFINITY, f64::min),
        },
        "farthest-side" => match axis {
            Some(0) => horizontal.into_iter().fold(0.0, f64::max),
            Some(1) => vertical.into_iter().fold(0.0, f64::max),
            _ => horizontal.into_iter().chain(vertical).fold(0.0, f64::max),
        },
        "closest-corner" => qicut_corner_distances(x, y, width, height)
            .into_iter()
            .fold(f64::INFINITY, f64::min),
        "farthest-corner" => qicut_corner_distances(x, y, width, height)
            .into_iter()
            .fold(0.0, f64::max),
        _ => 0.0,
    }
}

fn qicut_corner_distances(x: f64, y: f64, width: f64, height: f64) -> [f64; 4] {
    [
        x.hypot(y),
        (width - x).hypot(y),
        x.hypot(height - y),
        (width - x).hypot(height - y),
    ]
}

fn qicut_parse_px(value: &str) -> Result<f64, String> {
    let raw = value.trim();
    let number = raw.strip_suffix("px").unwrap_or(raw).trim();
    let parsed = number
        .parse::<f64>()
        .map_err(|_| format!("expected a pixel value or percentage, found '{value}'"))?;
    if !parsed.is_finite() || parsed.abs() > 65_536.0 {
        return Err("clip-path pixel value is outside -65536..=65536 px".to_owned());
    }
    Ok(parsed)
}

fn qicut_parse_css_inset(
    body: &str,
    box_dimensions: (u32, u32),
    viewport_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPath, String> {
    let tokens = body.split_ascii_whitespace().collect::<Vec<_>>();
    let round_positions = tokens
        .iter()
        .enumerate()
        .filter_map(|(index, token)| token.eq_ignore_ascii_case("round").then_some(index))
        .collect::<Vec<_>>();
    let (inset_tokens, radius_text) = match round_positions.as_slice() {
        [] => (tokens.as_slice(), None),
        [index] if *index > 0 && *index + 1 < tokens.len() => {
            (&tokens[..*index], Some(tokens[*index + 1..].join(" ")))
        }
        _ => return Err("inset() has an invalid round radius clause".to_owned()),
    };
    let crop = qicut_parse_inset_offsets(inset_tokens, box_dimensions)?;
    let Some(radius_text) = radius_text else {
        return Ok(QiCutOpenFilmClipPath::Crop(crop));
    };
    if box_dimensions.0 == 0 || box_dimensions.1 == 0 {
        return Err("rounded inset() needs a non-empty reference box".to_owned());
    }

    let mut sides = radius_text.split('/');
    let horizontal_tokens = sides.next().unwrap_or_default().split_ascii_whitespace();
    let vertical_tokens = sides.next().map(str::split_ascii_whitespace);
    if sides.next().is_some() {
        return Err("inset() round accepts at most one slash for elliptical radii".to_owned());
    }
    let horizontal =
        qicut_parse_inset_radius_list(horizontal_tokens, box_dimensions.0, viewport_dimensions)?;
    let vertical = match vertical_tokens {
        Some(tokens) => {
            qicut_parse_inset_radius_list(tokens, box_dimensions.1, viewport_dimensions)?
        }
        None => horizontal.clone(),
    };
    let mut x_radii = qicut_expand_inset_radius_list(&horizontal)?;
    let mut y_radii = qicut_expand_inset_radius_list(&vertical)?;
    for index in 0..4 {
        if x_radii[index] == 0.0 || y_radii[index] == 0.0 {
            x_radii[index] = 0.0;
            y_radii[index] = 0.0;
        }
    }

    let width =
        f64::from(box_dimensions.0) * (1.0 - (crop.left_percent + crop.right_percent) / 100.0);
    let height =
        f64::from(box_dimensions.1) * (1.0 - (crop.top_percent + crop.bottom_percent) / 100.0);
    if !width.is_finite() || !height.is_finite() {
        return Err("rounded inset() has non-finite reference-box geometry".to_owned());
    }
    if width <= 0.0 || height <= 0.0 {
        return Ok(QiCutOpenFilmClipPath::Crop(crop));
    }
    let overlap_scale = [
        qicut_inset_radius_overlap_scale(width, x_radii[0] + x_radii[1]),
        qicut_inset_radius_overlap_scale(width, x_radii[3] + x_radii[2]),
        qicut_inset_radius_overlap_scale(height, y_radii[0] + y_radii[3]),
        qicut_inset_radius_overlap_scale(height, y_radii[1] + y_radii[2]),
    ]
    .into_iter()
    .fold(1.0_f64, f64::min);
    for radius in &mut x_radii {
        *radius *= overlap_scale;
    }
    for radius in &mut y_radii {
        *radius *= overlap_scale;
    }
    if x_radii
        .iter()
        .chain(&y_radii)
        .all(|radius| *radius <= f64::EPSILON)
    {
        return Ok(QiCutOpenFilmClipPath::Crop(crop));
    }

    let corner_radii_percent = QiCutCornerRadii {
        top_left: QiCutCornerRadius {
            x_percent: x_radii[0] * 100.0 / width,
            y_percent: y_radii[0] * 100.0 / height,
        },
        top_right: QiCutCornerRadius {
            x_percent: x_radii[1] * 100.0 / width,
            y_percent: y_radii[1] * 100.0 / height,
        },
        bottom_right: QiCutCornerRadius {
            x_percent: x_radii[2] * 100.0 / width,
            y_percent: y_radii[2] * 100.0 / height,
        },
        bottom_left: QiCutCornerRadius {
            x_percent: x_radii[3] * 100.0 / width,
            y_percent: y_radii[3] * 100.0 / height,
        },
    };
    let width_percent = 100.0 - crop.left_percent - crop.right_percent;
    let height_percent = 100.0 - crop.top_percent - crop.bottom_percent;
    let x_percent = 50.0 + (crop.left_percent - crop.right_percent) / 2.0;
    let y_percent = 50.0 + (crop.top_percent - crop.bottom_percent) / 2.0;
    if !(0.5..=1000.0).contains(&width_percent)
        || !(0.5..=1000.0).contains(&height_percent)
        || !(-500.0..=600.0).contains(&x_percent)
        || !(-500.0..=600.0).contains(&y_percent)
    {
        return Err("rounded inset() exceeds QiCut's bounded native mask geometry".to_owned());
    }
    Ok(QiCutOpenFilmClipPath::RoundedCrop(
        crop,
        QiCutMask {
            shape: QiCutMaskShape::Rect,
            x_percent,
            y_percent,
            width_percent,
            height_percent,
            corner_radii_percent: Some(corner_radii_percent),
            ..QiCutMask::default()
        },
    ))
}

fn qicut_parse_inset_radius_list<'a>(
    tokens: impl Iterator<Item = &'a str>,
    reference_px: u32,
    viewport_dimensions: (u32, u32),
) -> Result<Vec<f64>, String> {
    let values = tokens
        .map(|token| qicut_parse_inset_radius(token, reference_px, viewport_dimensions))
        .collect::<Result<Vec<_>, _>>()?;
    if !(1..=4).contains(&values.len()) {
        return Err("inset() round needs one to four radii on each axis".to_owned());
    }
    Ok(values)
}

fn qicut_parse_inset_radius(
    value: &str,
    reference_px: u32,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(percent) = value.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("invalid inset() round radius '{value}'"))?;
        if !percent.is_finite() || !(0.0..=1000.0).contains(&percent) {
            return Err("inset() round percentages must be within 0..=1000".to_owned());
        }
        return Ok(f64::from(reference_px) * percent / 100.0);
    }
    let (number, unit) = ["vmin", "vmax", "vw", "vh", "px"]
        .into_iter()
        .find_map(|unit| value.strip_suffix(unit).map(|number| (number.trim(), unit)))
        .unwrap_or((value.as_str(), ""));
    let number = number
        .parse::<f64>()
        .map_err(|_| format!("invalid inset() round radius '{value}'"))?;
    if !number.is_finite() || number.abs() > 65_536.0 {
        return Err("inset() round radius exceeds the supported 65536 px bound".to_owned());
    }
    let viewport_width = f64::from(viewport_dimensions.0);
    let viewport_height = f64::from(viewport_dimensions.1);
    let viewport_basis = match unit {
        "vw" => Some(viewport_width),
        "vh" => Some(viewport_height),
        "vmin" => Some(viewport_width.min(viewport_height)),
        "vmax" => Some(viewport_width.max(viewport_height)),
        _ => None,
    };
    if unit.is_empty() && number != 0.0 {
        return Err(
            "inset() round radii must use px, percent, viewport units, or unitless zero".to_owned(),
        );
    }
    if viewport_basis.is_some_and(|basis| basis <= 0.0) {
        return Err("viewport-relative inset() round radii need a non-empty viewport".to_owned());
    }
    let pixels = match unit {
        "vw" | "vh" | "vmin" | "vmax" => number * viewport_basis.unwrap_or_default() / 100.0,
        _ => number,
    };
    if !pixels.is_finite() || pixels > 65_536.0 {
        return Err("inset() round radius exceeds the supported 65536 px bound".to_owned());
    }
    if pixels < 0.0 {
        return Err("inset() round radii must use px, percent, or unitless zero".to_owned());
    }
    Ok(pixels)
}

fn qicut_expand_inset_radius_list(values: &[f64]) -> Result<[f64; 4], String> {
    match values {
        [a] => Ok([*a; 4]),
        [a, b] => Ok([*a, *b, *a, *b]),
        [a, b, c] => Ok([*a, *b, *c, *b]),
        [a, b, c, d] => Ok([*a, *b, *c, *d]),
        _ => Err("inset() round needs one to four radii on each axis".to_owned()),
    }
}

fn qicut_inset_radius_overlap_scale(box_px: f64, radius_sum_px: f64) -> f64 {
    if radius_sum_px <= 0.0 {
        1.0
    } else {
        (box_px / radius_sum_px).min(1.0)
    }
}

fn qicut_parse_inset_offsets(
    tokens: &[&str],
    box_dimensions: (u32, u32),
) -> Result<QiCutCrop, String> {
    if !(1..=4).contains(&tokens.len()) {
        return Err("inset() needs one to four edge values".to_owned());
    }
    let parsed = tokens
        .iter()
        .map(|token| {
            let raw = token.trim();
            if let Some(percent) = raw.strip_suffix('%') {
                percent
                    .trim()
                    .parse::<f64>()
                    .map(QiCutOpenFilmInsetLength::Percent)
                    .map_err(|_| format!("invalid crop inset: {raw}"))
            } else {
                qicut_parse_px(raw).map(QiCutOpenFilmInsetLength::Pixels)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (top, right, bottom, left) = match parsed.as_slice() {
        [top] => (*top, *top, *top, *top),
        [top, right] => (*top, *right, *top, *right),
        [top, right, bottom] => (*top, *right, *bottom, *right),
        [top, right, bottom, left] => (*top, *right, *bottom, *left),
        _ => return Err("inset() needs one to four edge values".to_owned()),
    };
    let resolve = |value: QiCutOpenFilmInsetLength, axis: usize| -> Result<f64, String> {
        let dimension = match axis {
            0 => f64::from(box_dimensions.0),
            _ => f64::from(box_dimensions.1),
        };
        let resolved = match value {
            QiCutOpenFilmInsetLength::Pixels(pixels) => {
                if pixels.abs() > f64::EPSILON && dimension == 0.0 {
                    return Err("pixel inset() values need a non-empty reference box".to_owned());
                }
                if dimension == 0.0 {
                    0.0
                } else {
                    pixels * 100.0 / dimension
                }
            }
            QiCutOpenFilmInsetLength::Percent(percent) => percent,
        };
        if !resolved.is_finite() || !(-100.0..=100.0).contains(&resolved) {
            return Err("inset() offsets must map within -100..=100 percent".to_owned());
        }
        Ok(resolved)
    };
    let top = resolve(top, 1)?;
    let right = resolve(right, 0)?;
    let bottom = resolve(bottom, 1)?;
    let left = resolve(left, 0)?;
    Ok(QiCutCrop {
        top_percent: top,
        right_percent: right,
        bottom_percent: bottom,
        left_percent: left,
    })
}

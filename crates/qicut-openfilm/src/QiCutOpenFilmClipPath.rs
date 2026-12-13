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
}

#[derive(Clone, Copy)]
enum QiCutOpenFilmInsetLength {
    Pixels(f64),
    Percent(f64),
}

/// Parse the static `inset()`, `circle()`, and `ellipse()` subset used by OpenFilm clips/layers.
pub(super) fn qicut_parse_openfilm_clip_path(
    value: &str,
    box_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmClipPath, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(QiCutOpenFilmClipPath::None);
    }
    if let Some(body) = qicut_css_function_body(value, "inset") {
        return qicut_parse_css_inset(body, box_dimensions);
    }
    if let Some(body) = qicut_css_function_body(value, "polygon") {
        return qicut_parse_css_polygon(body, box_dimensions);
    }
    let (is_circle, body) = if let Some(body) = qicut_css_function_body(value, "circle") {
        (true, body)
    } else if let Some(body) = qicut_css_function_body(value, "ellipse") {
        (false, body)
    } else {
        return Err(
            "supported static clip-path shapes are inset(), circle(), ellipse(), polygon(), and none"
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
    let horizontal = qicut_parse_inset_radius_list(horizontal_tokens, box_dimensions.0)?;
    let vertical = match vertical_tokens {
        Some(tokens) => qicut_parse_inset_radius_list(tokens, box_dimensions.1)?,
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
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("rounded inset() must leave a positive reference-box area".to_owned());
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
) -> Result<Vec<f64>, String> {
    let values = tokens
        .map(|token| qicut_parse_inset_radius(token, reference_px))
        .collect::<Result<Vec<_>, _>>()?;
    if !(1..=4).contains(&values.len()) {
        return Err("inset() round needs one to four radii on each axis".to_owned());
    }
    Ok(values)
}

fn qicut_parse_inset_radius(value: &str, reference_px: u32) -> Result<f64, String> {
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
    let pixels = qicut_parse_px(&value)?;
    if pixels < 0.0 || (!value.ends_with("px") && pixels != 0.0) {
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

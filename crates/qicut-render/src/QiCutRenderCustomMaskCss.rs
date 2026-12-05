use qicut_project::{QiCutAnimatedProperty, QiCutAnimationTrack, QiCutCustomMaskCss, QiCutValue};

const QICUT_CSS_MASK_MAX_LAYERS: usize = 8;
const QICUT_CSS_MASK_MAX_STOPS: usize = 32;
const QICUT_CSS_MASK_ANIMATION_MAX_EXPRESSION_BYTES: usize = 2 << 20;

enum QiCutCssMaskLayer {
    Linear {
        angle_degrees: f64,
        repeating: bool,
        stops: Vec<QiCutAlphaStop>,
    },
    Radial {
        center_x_percent: f64,
        center_y_percent: f64,
        radius_x_percent: f64,
        radius_y_percent: f64,
        repeating: bool,
        stops: Vec<QiCutAlphaStop>,
    },
    Conic {
        center_x_percent: f64,
        center_y_percent: f64,
        from_degrees: f64,
        repeating: bool,
        stops: Vec<QiCutAlphaStop>,
    },
}

#[derive(Clone, Copy)]
struct QiCutAlphaStop {
    position_percent: f64,
    alpha: f64,
}

#[derive(Clone, Copy)]
enum QiCutMaskComposite {
    Add,
    Intersect,
    Subtract,
    Exclude,
}

pub(super) fn qicut_custom_mask_css_filter(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<String, String> {
    let coverage = qicut_custom_mask_css_coverage(mask, width, height, padding)?;
    Ok(qicut_alpha_mask_filter(&coverage))
}

pub(super) fn qicut_custom_mask_css_animation_filter(
    track: &QiCutAnimationTrack,
    width: u32,
    height: u32,
    padding: u32,
    time_expression: &str,
) -> Result<Option<String>, String> {
    if track.property != QiCutAnimatedProperty::CustomMaskCss || track.keyframes.is_empty() {
        return Ok(None);
    }
    let coverages = track
        .keyframes
        .iter()
        .map(|keyframe| match &keyframe.value {
            QiCutValue::CustomMaskCss { value: Some(mask) } => {
                qicut_custom_mask_css_coverage(mask, width, height, padding)
            }
            QiCutValue::CustomMaskCss { value: None } => Ok("1".to_owned()),
            _ => Err("custom CSS mask animation contains an invalid keyframe value".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut coverage = coverages
        .last()
        .cloned()
        .ok_or_else(|| "custom CSS mask animation is empty".to_owned())?;
    for index in (0..coverages.len().saturating_sub(1)).rev() {
        if coverages[index] == coverages[index + 1] {
            coverage = coverages[index].clone();
            continue;
        }
        let switch_time_us = qicut_custom_mask_css_switch_time_us(
            &track.keyframes[index],
            &track.keyframes[index + 1],
        );
        let switch_time_seconds = (switch_time_us as f64) / 1_000_000.0;
        coverage = format!(
            "if(lt(({time_expression}),{switch_time_seconds:.6}),{},{} )",
            coverages[index], coverage
        );
        if coverage.len() > QICUT_CSS_MASK_ANIMATION_MAX_EXPRESSION_BYTES {
            return Err(format!(
                "custom CSS mask animation exceeds QiCut's {} MiB expression limit",
                QICUT_CSS_MASK_ANIMATION_MAX_EXPRESSION_BYTES >> 20
            ));
        }
    }
    Ok(Some(qicut_alpha_mask_filter(&coverage)))
}

fn qicut_custom_mask_css_switch_time_us(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
) -> u64 {
    if left.easing == qicut_project::QiCutEasing::Hold {
        return right.at_us;
    }
    let span_us = right.at_us.saturating_sub(left.at_us);
    if span_us == 0 {
        return right.at_us;
    }
    let progress = match left.easing {
        qicut_project::QiCutEasing::Hold => 1.0,
        qicut_project::QiCutEasing::Linear => 0.5,
        qicut_project::QiCutEasing::Bezier => {
            let curve = left.bezier.unwrap_or_default();
            let mut lower = 0.0;
            let mut upper = 1.0;
            for _ in 0..48 {
                let midpoint = (lower + upper) / 2.0;
                if curve.sample(midpoint) < 0.5 {
                    lower = midpoint;
                } else {
                    upper = midpoint;
                }
            }
            (lower + upper) / 2.0
        }
    };
    left.at_us
        .saturating_add((span_us as f64 * progress).round() as u64)
}

fn qicut_custom_mask_css_coverage(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<String, String> {
    qicut_validate_mask_layout(mask)?;
    let images = qicut_split_css_layers(&mask.image);
    if images.len() > QICUT_CSS_MASK_MAX_LAYERS {
        return Err(format!(
            "custom CSS mask has {} layers; the native renderer supports at most {QICUT_CSS_MASK_MAX_LAYERS}",
            images.len()
        ));
    }
    if images.is_empty() {
        return Ok("1".to_owned());
    }
    let layers = images
        .iter()
        .map(|image| qicut_parse_css_mask_layer(image, width, height))
        .collect::<Result<Vec<_>, _>>()?;
    let operations = qicut_parse_mask_composite(mask.composite.as_deref(), layers.len())?;
    let mut coverage = qicut_css_mask_layer_expression(
        layers
            .last()
            .ok_or_else(|| "custom CSS mask is empty".to_owned())?,
        width,
        height,
        padding,
    );
    for index in (0..layers.len().saturating_sub(1)).rev() {
        let source = qicut_css_mask_layer_expression(&layers[index], width, height, padding);
        coverage = qicut_composite_alpha(source, coverage, operations[index]);
    }
    Ok(coverage)
}

fn qicut_validate_mask_layout(mask: &QiCutCustomMaskCss) -> Result<(), String> {
    let normalized = |value: Option<&str>| {
        value
            .map(|value| value.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    for (name, value, allowed) in [
        (
            "mask-mode",
            normalized(mask.mode.as_deref()),
            &["", "alpha", "match-source"][..],
        ),
        (
            "mask-size",
            normalized(mask.size.as_deref()),
            &["", "auto", "auto auto"][..],
        ),
        (
            "mask-position",
            normalized(mask.position.as_deref()),
            &["", "0 0", "0% 0%", "0px 0px", "left top", "top left"][..],
        ),
        (
            "mask-repeat",
            normalized(mask.repeat.as_deref()),
            &["", "repeat", "repeat repeat"][..],
        ),
        (
            "mask-origin",
            normalized(mask.origin.as_deref()),
            &["", "border-box"][..],
        ),
        (
            "mask-clip",
            normalized(mask.clip.as_deref()),
            &["", "border-box"][..],
        ),
    ] {
        if !allowed.iter().any(|candidate| *candidate == value) {
            return Err(format!("custom CSS mask uses unsupported {name}: {value}"));
        }
    }
    Ok(())
}

fn qicut_split_css_layers(value: &str) -> Vec<&str> {
    let mut layers = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut start = 0;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                layers.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    layers.push(value[start..].trim());
    if layers.len() == 1 && layers[0].eq_ignore_ascii_case("none") {
        Vec::new()
    } else {
        layers
    }
}

fn qicut_parse_mask_composite(
    value: Option<&str>,
    layer_count: usize,
) -> Result<Vec<QiCutMaskComposite>, String> {
    let entries = value
        .unwrap_or("add")
        .split(',')
        .map(str::trim)
        .map(|value| match value.to_ascii_lowercase().as_str() {
            "add" => Ok(QiCutMaskComposite::Add),
            "intersect" => Ok(QiCutMaskComposite::Intersect),
            "subtract" => Ok(QiCutMaskComposite::Subtract),
            "exclude" => Ok(QiCutMaskComposite::Exclude),
            _ => Err(format!(
                "custom CSS mask uses unsupported mask-composite: {value}"
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if entries.is_empty() || entries.len() > QICUT_CSS_MASK_MAX_LAYERS {
        return Err("custom CSS mask has an invalid mask-composite list".to_owned());
    }
    Ok((0..layer_count)
        .map(|index| entries[index % entries.len()])
        .collect())
}

fn qicut_parse_css_mask_layer(
    value: &str,
    width: u32,
    height: u32,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported gradient".to_owned())?;
    match value[..open].trim().to_ascii_lowercase().as_str() {
        "linear-gradient" | "repeating-linear-gradient" => {
            qicut_parse_linear_mask_layer(value, width, height)
        }
        "radial-gradient" | "repeating-radial-gradient" => {
            qicut_parse_radial_mask_layer(value, width, height)
        }
        "conic-gradient" | "repeating-conic-gradient" => qicut_parse_conic_mask_layer(value),
        name => Err(format!(
            "custom CSS mask layer `{name}` is retained but not supported by the native renderer"
        )),
    }
}

fn qicut_parse_linear_mask_layer(
    value: &str,
    width: u32,
    height: u32,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported linear gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "linear-gradient" => false,
        "repeating-linear-gradient" => true,
        _ => {
            return Err(format!(
                "custom CSS mask layer `{name}` is retained but not supported by the native renderer"
            ));
        }
    };
    if !value.ends_with(')') {
        return Err("custom CSS mask gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_components(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS linear gradient needs at least two color stops".to_owned());
    }
    let mut angle_degrees = 180.0;
    if let Some(first) = components.first() {
        if let Some(angle) = qicut_parse_css_angle(first) {
            angle_degrees = angle;
            components.remove(0);
        } else if first.trim_start().to_ascii_lowercase().starts_with("to ") {
            angle_degrees = qicut_parse_css_direction(first, width, height)
                .ok_or_else(|| format!("unsupported linear-gradient direction: {first}"))?;
            components.remove(0);
        }
    }
    if components.len() < 2 || components.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS linear gradient needs 2..={QICUT_CSS_MASK_MAX_STOPS} color stops"
        ));
    }
    let stops = qicut_parse_css_alpha_stops(&components)?;
    Ok(QiCutCssMaskLayer::Linear {
        angle_degrees,
        repeating,
        stops,
    })
}

fn qicut_parse_conic_mask_layer(value: &str) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported conic gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "conic-gradient" => false,
        "repeating-conic-gradient" => true,
        _ => return Err("custom CSS conic gradient name is invalid".to_owned()),
    };
    if !value.ends_with(')') {
        return Err("custom CSS conic gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_layers(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS conic gradient needs at least two color stops".to_owned());
    }

    let geometry = components[0];
    let mut center = (50.0, 50.0);
    let mut from_degrees = 0.0;
    let mut has_geometry = false;
    if !qicut_is_css_conic_color_stop(geometry) {
        has_geometry = true;
        let tokens = qicut_split_css_components(geometry);
        let mut index = 0;
        let mut saw_from = false;
        let mut saw_at = false;
        while index < tokens.len() {
            if tokens[index].eq_ignore_ascii_case("from") {
                if saw_from || index + 1 >= tokens.len() {
                    return Err("custom CSS conic gradient has invalid `from` geometry".to_owned());
                }
                from_degrees = qicut_parse_css_angle(tokens[index + 1]).ok_or_else(|| {
                    "custom CSS conic gradient `from` value must use a CSS angle".to_owned()
                })?;
                saw_from = true;
                index += 2;
            } else if tokens[index].eq_ignore_ascii_case("at") {
                if saw_at || index + 1 >= tokens.len() {
                    return Err("custom CSS conic gradient has invalid `at` geometry".to_owned());
                }
                let position_start = index + 1;
                let position_end = tokens[position_start..]
                    .iter()
                    .position(|token| token.eq_ignore_ascii_case("from"))
                    .map_or(tokens.len(), |offset| position_start + offset);
                if position_end == position_start {
                    return Err("custom CSS conic gradient position is empty".to_owned());
                }
                let position = tokens[position_start..position_end].join(" ");
                center = qicut_parse_radial_position(&position, 50.0, 50.0)?;
                saw_at = true;
                index = position_end;
            } else {
                return Err(format!(
                    "custom CSS conic gradient geometry is unsupported: {}",
                    tokens[index]
                ));
            }
        }
    }
    if has_geometry {
        components.remove(0);
    }
    let stops = qicut_parse_css_conic_alpha_stops(&components)?;
    Ok(QiCutCssMaskLayer::Conic {
        center_x_percent: center.0,
        center_y_percent: center.1,
        from_degrees,
        repeating,
        stops,
    })
}

fn qicut_parse_radial_mask_layer(
    value: &str,
    width: u32,
    height: u32,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported radial gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "radial-gradient" => false,
        "repeating-radial-gradient" => true,
        _ => return Err("custom CSS radial gradient name is invalid".to_owned()),
    };
    if !value.ends_with(')') {
        return Err("custom CSS radial gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_layers(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS radial gradient needs at least two color stops".to_owned());
    }
    let width_px = f64::from(width.max(1));
    let height_px = f64::from(height.max(1));
    let geometry = components[0];
    let is_color_stop = qicut_is_css_color_stop(geometry);
    let (specification, position, has_geometry) = if is_color_stop {
        ("", "50% 50%", false)
    } else {
        let normalized_geometry = geometry.to_ascii_lowercase();
        if let Some(index) = normalized_geometry.find(" at ") {
            let (specification, position) = geometry.split_at(index);
            (specification.trim(), position[4..].trim(), true)
        } else if normalized_geometry.starts_with("at ") {
            ("", geometry[3..].trim(), true)
        } else {
            (geometry.trim(), "50% 50%", true)
        }
    };
    let (center_x_percent, center_y_percent) = qicut_parse_radial_position(position, 50.0, 50.0)?;
    let horizontal_distances = [
        width_px * center_x_percent / 100.0,
        width_px * (100.0 - center_x_percent) / 100.0,
    ];
    let vertical_distances = [
        height_px * center_y_percent / 100.0,
        height_px * (100.0 - center_y_percent) / 100.0,
    ];
    let corners = horizontal_distances
        .into_iter()
        .flat_map(|x| vertical_distances.map(|y| (x, y)))
        .collect::<Vec<_>>();
    let size = specification.split_ascii_whitespace().collect::<Vec<_>>();
    let mut is_circle = false;
    let mut explicit_radii = None;
    let size_keyword = match size.as_slice() {
        [] => "farthest-corner",
        [ellipse] if ellipse.eq_ignore_ascii_case("ellipse") => "farthest-corner",
        [circle] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            "farthest-corner"
        }
        [ellipse, size] if ellipse.eq_ignore_ascii_case("ellipse") => *size,
        [circle, size] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            *size
        }
        [ellipse, x, y] if ellipse.eq_ignore_ascii_case("ellipse") => {
            explicit_radii = Some((
                qicut_parse_radial_length(x, width_px)?,
                qicut_parse_radial_length(y, height_px)?,
            ));
            "explicit"
        }
        [circle, radius] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            let radius = qicut_parse_radial_length(radius, width_px.min(height_px))?;
            explicit_radii = Some((radius, radius));
            "explicit"
        }
        [x, y] if qicut_is_percent_or_length(x) && qicut_is_percent_or_length(y) => {
            explicit_radii = Some((
                qicut_parse_radial_length(x, width_px)?,
                qicut_parse_radial_length(y, height_px)?,
            ));
            "explicit"
        }
        _ => return Err("custom CSS radial gradient geometry is unsupported".to_owned()),
    };
    if !matches!(
        size_keyword,
        "explicit" | "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"
    ) {
        return Err(format!(
            "custom CSS radial gradient size `{size_keyword}` is unsupported"
        ));
    }
    let (radius_x_px, radius_y_px) = if let Some(radii) = explicit_radii {
        radii
    } else if is_circle {
        let side = match size_keyword {
            "closest-side" => horizontal_distances
                .into_iter()
                .chain(vertical_distances)
                .fold(f64::INFINITY, f64::min),
            "farthest-side" => horizontal_distances
                .into_iter()
                .chain(vertical_distances)
                .fold(0.0, f64::max),
            "closest-corner" => corners
                .iter()
                .map(|(x, y)| x.hypot(*y))
                .fold(f64::INFINITY, f64::min),
            _ => corners.iter().map(|(x, y)| x.hypot(*y)).fold(0.0, f64::max),
        };
        (side, side)
    } else {
        match size_keyword {
            "closest-side" => (
                horizontal_distances
                    .into_iter()
                    .fold(f64::INFINITY, f64::min),
                vertical_distances.into_iter().fold(f64::INFINITY, f64::min),
            ),
            "farthest-side" => (
                horizontal_distances.into_iter().fold(0.0, f64::max),
                vertical_distances.into_iter().fold(0.0, f64::max),
            ),
            "closest-corner" | "farthest-corner" => {
                let farthest = size_keyword == "farthest-corner";
                let scale = corners
                    .iter()
                    .map(|(x, y)| (x / width_px).hypot(y / height_px))
                    .fold(
                        if farthest { 0.0 } else { f64::INFINITY },
                        |current, value| {
                            if farthest {
                                current.max(value)
                            } else {
                                current.min(value)
                            }
                        },
                    );
                (scale * width_px, scale * height_px)
            }
            _ => unreachable!(),
        }
    };
    let radius_x_percent = radius_x_px / width_px * 100.0;
    let radius_y_percent = radius_y_px / height_px * 100.0;
    if !radius_x_percent.is_finite()
        || !radius_y_percent.is_finite()
        || !(0.001..=100_000.0).contains(&radius_x_percent)
        || !(0.001..=100_000.0).contains(&radius_y_percent)
    {
        return Err("custom CSS radial gradient radius exceeds QiCut's bounds".to_owned());
    }
    if has_geometry {
        components.remove(0);
    }
    let stops = qicut_parse_css_alpha_stops(&components)?;
    Ok(QiCutCssMaskLayer::Radial {
        center_x_percent,
        center_y_percent,
        radius_x_percent,
        radius_y_percent,
        repeating,
        stops,
    })
}

fn qicut_is_percent_or_length(value: &str) -> bool {
    value.trim().ends_with('%') || value.trim().ends_with("px")
}

fn qicut_is_css_color_stop(value: &str) -> bool {
    let tokens = qicut_split_css_components(value);
    (1..=3).contains(&tokens.len())
        && qicut_css_color_alpha(tokens[0]).is_some()
        && tokens[1..]
            .iter()
            .all(|token| qicut_parse_percent(token).is_ok())
}

fn qicut_is_css_conic_color_stop(value: &str) -> bool {
    let tokens = qicut_split_css_components(value);
    (1..=3).contains(&tokens.len())
        && qicut_css_color_alpha(tokens[0]).is_some()
        && tokens[1..]
            .iter()
            .all(|token| qicut_parse_css_conic_position(token).is_ok())
}

fn qicut_parse_radial_length(value: &str, percent_basis: f64) -> Result<f64, String> {
    let value = value.trim();
    let normalized = value.to_ascii_lowercase();
    let radius = if let Some(percent) = normalized.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "custom CSS radial gradient radius is invalid".to_owned())?
            * percent_basis
            / 100.0
    } else if let Some(pixels) = normalized.strip_suffix("px") {
        pixels
            .trim()
            .parse::<f64>()
            .map_err(|_| "custom CSS radial gradient radius is invalid".to_owned())?
    } else {
        return Err("custom CSS radial gradient radius must use % or px".to_owned());
    };
    if radius.is_finite() && (0.001..=1_000_000.0).contains(&radius) {
        Ok(radius)
    } else {
        Err("custom CSS radial gradient radius exceeds QiCut's bounds".to_owned())
    }
}

fn qicut_parse_css_alpha_stops(components: &[&str]) -> Result<Vec<QiCutAlphaStop>, String> {
    qicut_parse_css_alpha_stops_with_positions(components, qicut_parse_percent)
}

fn qicut_parse_css_conic_alpha_stops(components: &[&str]) -> Result<Vec<QiCutAlphaStop>, String> {
    qicut_parse_css_alpha_stops_with_positions(components, qicut_parse_css_conic_position)
}

fn qicut_parse_css_alpha_stops_with_positions(
    components: &[&str],
    mut parse_position: impl FnMut(&str) -> Result<f64, String>,
) -> Result<Vec<QiCutAlphaStop>, String> {
    if components.len() < 2 || components.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS gradient needs 2..={QICUT_CSS_MASK_MAX_STOPS} color stops"
        ));
    }
    let mut stops = Vec::with_capacity(components.len() + 4);
    for component in components {
        let tokens = qicut_split_css_components(component);
        if tokens.is_empty() || tokens.len() > 3 {
            return Err("custom CSS gradient has an invalid color stop".to_owned());
        }
        let alpha = qicut_css_color_alpha(tokens[0])
            .ok_or_else(|| format!("unsupported CSS color in mask gradient: {}", tokens[0]))?;
        match tokens.len() {
            1 => stops.push(QiCutAlphaStop {
                position_percent: f64::NAN,
                alpha,
            }),
            2 => stops.push(QiCutAlphaStop {
                position_percent: parse_position(tokens[1])?,
                alpha,
            }),
            3 => {
                let start = parse_position(tokens[1])?;
                let end = parse_position(tokens[2])?;
                stops.push(QiCutAlphaStop {
                    position_percent: start,
                    alpha,
                });
                stops.push(QiCutAlphaStop {
                    position_percent: end,
                    alpha,
                });
            }
            _ => unreachable!(),
        }
    }
    if stops.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS gradient expands beyond {QICUT_CSS_MASK_MAX_STOPS} stops"
        ));
    }
    qicut_distribute_css_gradient_stops(&mut stops)?;
    Ok(stops)
}

fn qicut_parse_radial_position(
    value: &str,
    default_x: f64,
    default_y: f64,
) -> Result<(f64, f64), String> {
    let tokens = qicut_split_css_components(value);
    let keyword_axis = |token: &str| match token.to_ascii_lowercase().as_str() {
        "left" => Some((Some(0.0), None)),
        "right" => Some((Some(100.0), None)),
        "top" => Some((None, Some(0.0))),
        "bottom" => Some((None, Some(100.0))),
        "center" => Some((None, None)),
        _ => None,
    };
    match tokens.as_slice() {
        [token] => {
            if let Some((x, y)) = keyword_axis(token) {
                Ok((x.unwrap_or(default_x), y.unwrap_or(default_y)))
            } else {
                Ok((qicut_parse_percent(token)?, default_y))
            }
        }
        [first, second] => {
            let first_axis = keyword_axis(first);
            let second_axis = keyword_axis(second);
            if first_axis.is_none() || second_axis.is_none() {
                return Ok((qicut_parse_percent(first)?, qicut_parse_percent(second)?));
            }
            let (mut x, mut y) = (None, None);
            for (axis_x, axis_y) in [first_axis, second_axis].into_iter().flatten() {
                if axis_x.is_some() {
                    x = axis_x;
                }
                if axis_y.is_some() {
                    y = axis_y;
                }
            }
            if first.eq_ignore_ascii_case("center") && second.eq_ignore_ascii_case("center") {
                return Ok((50.0, 50.0));
            }
            if first.eq_ignore_ascii_case("center") {
                if second.eq_ignore_ascii_case("left") || second.eq_ignore_ascii_case("right") {
                    y = Some(50.0);
                } else {
                    x = Some(50.0);
                }
            }
            if second.eq_ignore_ascii_case("center") {
                if first.eq_ignore_ascii_case("left") || first.eq_ignore_ascii_case("right") {
                    y = Some(50.0);
                } else {
                    x = Some(50.0);
                }
            }
            Ok((x.unwrap_or(default_x), y.unwrap_or(default_y)))
        }
        _ => Err("custom CSS radial gradient position must use one or two coordinates".to_owned()),
    }
}

fn qicut_distribute_css_gradient_stops(stops: &mut [QiCutAlphaStop]) -> Result<(), String> {
    if stops.len() < 2 {
        return Err("custom CSS linear gradient needs at least two color stops".to_owned());
    }
    if !stops[0].position_percent.is_finite() {
        stops[0].position_percent = 0.0;
    }
    let last = stops.len() - 1;
    if !stops[last].position_percent.is_finite() {
        stops[last].position_percent = 100.0;
    }
    let mut index = 0;
    while index < stops.len() {
        if stops[index].position_percent.is_finite() {
            index += 1;
            continue;
        }
        let start = index - 1;
        let end = (index..stops.len())
            .find(|candidate| stops[*candidate].position_percent.is_finite())
            .ok_or_else(|| "custom CSS gradient has no trailing stop bound".to_owned())?;
        let left = stops[start].position_percent;
        let right = stops[end].position_percent.max(left);
        let interval = (end - start) as f64;
        for (offset, stop) in stops[start + 1..end].iter_mut().enumerate() {
            stop.position_percent = left + (right - left) * ((offset + 1) as f64 / interval);
        }
        index = end + 1;
    }
    for index in 1..stops.len() {
        if !stops[index].position_percent.is_finite()
            || !(-100_000.0..=100_000.0).contains(&stops[index].position_percent)
        {
            return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
        }
        stops[index].position_percent = stops[index]
            .position_percent
            .max(stops[index - 1].position_percent);
    }
    if !stops[0].position_percent.is_finite()
        || !(-100_000.0..=100_000.0).contains(&stops[0].position_percent)
    {
        return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
    }
    Ok(())
}

fn qicut_split_css_components(value: &str) -> Vec<&str> {
    let mut components = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut start = None;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            c if c.is_ascii_whitespace() && depth == 0 => {
                if let Some(component_start) = start.take() {
                    components.push(value[component_start..index].trim());
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(index);
                }
            }
        }
    }
    if let Some(component_start) = start {
        components.push(value[component_start..].trim());
    }
    components
}

fn qicut_parse_css_angle(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    if value == "0" {
        return Some(0.0);
    }
    let (number, scale) = if let Some(value) = value.strip_suffix("deg") {
        (value, 1.0)
    } else if let Some(value) = value.strip_suffix("turn") {
        (value, 360.0)
    } else if let Some(value) = value.strip_suffix("rad") {
        (value, 180.0 / std::f64::consts::PI)
    } else if let Some(value) = value.strip_suffix("grad") {
        (value, 0.9)
    } else {
        return None;
    };
    let angle = number.trim().parse::<f64>().ok()? * scale;
    angle.is_finite().then_some(angle)
}

fn qicut_parse_css_direction(value: &str, width: u32, height: u32) -> Option<f64> {
    let direction = value.trim().to_ascii_lowercase();
    match direction.as_str() {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        _ => {
            let sides = direction
                .strip_prefix("to ")?
                .split_ascii_whitespace()
                .collect::<Vec<_>>();
            if sides.len() != 2
                || !sides.contains(&"top") && !sides.contains(&"bottom")
                || !sides.contains(&"left") && !sides.contains(&"right")
            {
                return None;
            }
            let corner = f64::from(width.max(1))
                .atan2(f64::from(height.max(1)))
                .to_degrees();
            Some(match sides.as_slice() {
                ["top", "right"] | ["right", "top"] => corner,
                ["bottom", "right"] | ["right", "bottom"] => 180.0 - corner,
                ["bottom", "left"] | ["left", "bottom"] => 180.0 + corner,
                ["top", "left"] | ["left", "top"] => 360.0 - corner,
                _ => return None,
            })
        }
    }
}

fn qicut_parse_percent(value: &str) -> Result<f64, String> {
    let position = value
        .trim()
        .strip_suffix('%')
        .ok_or_else(|| "custom CSS mask currently requires percentage gradient stops".to_owned())?
        .trim()
        .parse::<f64>()
        .map_err(|_| "custom CSS gradient stop is not a valid percentage".to_owned())?;
    if !position.is_finite() || !(-100_000.0..=100_000.0).contains(&position) {
        return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
    }
    Ok(position)
}

fn qicut_parse_css_conic_position(value: &str) -> Result<f64, String> {
    if value.trim().ends_with('%') {
        return qicut_parse_percent(value);
    }
    let degrees = qicut_parse_css_angle(value).ok_or_else(|| {
        "custom CSS conic gradient stops must use percentages or CSS angles".to_owned()
    })?;
    let position = degrees / 3.6;
    if position.is_finite() && (-100_000.0..=100_000.0).contains(&position) {
        Ok(position)
    } else {
        Err("custom CSS conic gradient stop position exceeds QiCut's bounds".to_owned())
    }
}

fn qicut_css_color_alpha(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("transparent") {
        return Some(0.0);
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
        return Some(match hex.len() {
            4 => f64::from(u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?) / 255.0,
            8 => f64::from(u8::from_str_radix(&hex[6..8], 16).ok()?) / 255.0,
            _ => 1.0,
        });
    }
    if qicut_is_css_named_color(value) {
        return Some(1.0);
    }
    let (function, arguments) = value.split_once('(')?;
    if !value.ends_with(')')
        || !matches!(
            function.trim().to_ascii_lowercase().as_str(),
            "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color"
        )
    {
        return None;
    }
    let arguments = arguments.strip_suffix(')')?.trim();
    let alpha = if let Some((_, alpha)) = arguments.rsplit_once('/') {
        alpha.trim().to_owned()
    } else if arguments.contains(',') {
        let components = arguments.split(',').map(str::trim).collect::<Vec<_>>();
        match components.as_slice() {
            [_, _, _, alpha] => (*alpha).to_owned(),
            [_, _, _] => return Some(1.0),
            _ => return None,
        }
    } else {
        return Some(1.0);
    };
    let alpha = if let Some(percent) = alpha.strip_suffix('%') {
        percent.trim().parse::<f64>().ok()? / 100.0
    } else {
        alpha.parse::<f64>().ok()?
    };
    (alpha.is_finite() && (0.0..=1.0).contains(&alpha)).then_some(alpha)
}

fn qicut_is_css_named_color(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen"
        .split_ascii_whitespace()
        .any(|name| name == value)
}

fn qicut_css_mask_layer_expression(
    layer: &QiCutCssMaskLayer,
    width: u32,
    height: u32,
    padding: u32,
) -> String {
    let width = f64::from(width.max(1));
    let height = f64::from(height.max(1));
    match layer {
        QiCutCssMaskLayer::Linear {
            angle_degrees,
            repeating,
            stops,
        } => {
            let radians = angle_degrees.to_radians();
            let sin = radians.sin();
            let cos = radians.cos();
            let length = (width * sin).abs() + (height * cos).abs();
            let center_x = f64::from(padding) + width / 2.0;
            let center_y = f64::from(padding) + height / 2.0;
            let position = format!(
                "((((X+0.5-{})*{}-(Y+0.5-{})*{}+{}/2)/{})*100)",
                qicut_css_mask_number(center_x),
                qicut_css_mask_number(sin),
                qicut_css_mask_number(center_y),
                qicut_css_mask_number(cos),
                qicut_css_mask_number(length),
                qicut_css_mask_number(length),
            );
            let position = qicut_repeating_gradient_position(stops, *repeating, position);
            qicut_alpha_stops_expression(stops, &position)
        }
        QiCutCssMaskLayer::Radial {
            center_x_percent,
            center_y_percent,
            radius_x_percent,
            radius_y_percent,
            repeating,
            stops,
        } => {
            let center_x = f64::from(padding) + width * center_x_percent / 100.0;
            let center_y = f64::from(padding) + height * center_y_percent / 100.0;
            let radius_x = width * radius_x_percent / 100.0;
            let radius_y = height * radius_y_percent / 100.0;
            let position = format!(
                "(sqrt(pow((X+0.5-{})/{},2)+pow((Y+0.5-{})/{},2))*100)",
                qicut_css_mask_number(center_x),
                qicut_css_mask_number(radius_x.max(0.001)),
                qicut_css_mask_number(center_y),
                qicut_css_mask_number(radius_y.max(0.001)),
            );
            let position = qicut_repeating_gradient_position(stops, *repeating, position);
            qicut_alpha_stops_expression(stops, &position)
        }
        QiCutCssMaskLayer::Conic {
            center_x_percent,
            center_y_percent,
            from_degrees,
            repeating,
            stops,
        } => {
            let center_x = f64::from(padding) + width * center_x_percent / 100.0;
            let center_y = f64::from(padding) + height * center_y_percent / 100.0;
            let angle = format!(
                "(atan2(X+0.5-{},{}-(Y+0.5))*{})",
                qicut_css_mask_number(center_x),
                qicut_css_mask_number(center_y),
                qicut_css_mask_number(180.0 / std::f64::consts::PI),
            );
            let position = format!(
                "(mod(mod(({angle})-{},360)+360,360)/3.6)",
                qicut_css_mask_number(*from_degrees),
            );
            let position = qicut_repeating_gradient_position(stops, *repeating, position);
            qicut_alpha_stops_expression(stops, &position)
        }
    }
}

fn qicut_repeating_gradient_position(
    stops: &[QiCutAlphaStop],
    repeating: bool,
    position: String,
) -> String {
    let first = stops[0].position_percent;
    let last = stops.last().map_or(100.0, |stop| stop.position_percent);
    let period = last - first;
    if !repeating || period <= 0.0 {
        return position;
    }
    format!(
        "(mod(mod(({position})-{},{} )+{},{} )+{})",
        qicut_css_mask_number(first),
        qicut_css_mask_number(period),
        qicut_css_mask_number(period),
        qicut_css_mask_number(period),
        qicut_css_mask_number(first),
    )
}

fn qicut_alpha_stops_expression(stops: &[QiCutAlphaStop], position: &str) -> String {
    let last_alpha = stops.last().map_or(1.0, |stop| stop.alpha);
    let mut expression = qicut_css_mask_number(last_alpha);
    for pair in stops.windows(2).rev() {
        let left = pair[0];
        let right = pair[1];
        let right_position = qicut_css_mask_number(right.position_percent);
        let alpha = if (right.position_percent - left.position_percent).abs() <= f64::EPSILON {
            qicut_css_mask_number(left.alpha)
        } else {
            let left_position = qicut_css_mask_number(left.position_percent);
            let interval = qicut_css_mask_number(right.position_percent - left.position_percent);
            let slope = qicut_css_mask_number(right.alpha - left.alpha);
            format!(
                "({}+{}*clip(({}-{})/{},0,1))",
                qicut_css_mask_number(left.alpha),
                slope,
                position,
                left_position,
                interval,
            )
        };
        expression = format!("if(lt({position},{right_position}),{alpha},{expression})");
    }
    let first = stops[0];
    format!(
        "if(lt({position},{}),{},{expression})",
        qicut_css_mask_number(first.position_percent),
        qicut_css_mask_number(first.alpha),
    )
}

fn qicut_composite_alpha(
    source: String,
    destination: String,
    operation: QiCutMaskComposite,
) -> String {
    match operation {
        QiCutMaskComposite::Add => format!("(({source})+({destination})*(1-({source})))"),
        QiCutMaskComposite::Intersect => format!("(({source})*({destination}))"),
        QiCutMaskComposite::Subtract => format!("(({source})*(1-({destination})))"),
        QiCutMaskComposite::Exclude => {
            format!("(({source})*(1-({destination}))+({destination})*(1-({source})))")
        }
    }
}

fn qicut_css_mask_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value:.12}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn qicut_alpha_mask_filter(coverage: &str) -> String {
    format!("geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='alpha(X,Y)*({coverage})")
}

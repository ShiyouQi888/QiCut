use base64::{Engine, engine::general_purpose::STANDARD};
use qicut_project::{
    QICUT_MASK_POLYGON_VERTEX_LIMIT, QiCutCornerRadii, QiCutCornerRadius, QiCutCustomMaskCss,
    QiCutMask, QiCutMaskFade, QiCutMaskFeatherBasis, QiCutMaskPoint, QiCutMaskShape,
    QiCutMaskStroke, QiCutMaskStrokePosition, qicut_mask_polygon_is_valid,
};

use super::qicut_openfilm_mask_export::{
    qicut_openfilm_mask_number, qicut_openfilm_rounded_rect_path,
};

#[derive(Clone, Debug)]
pub(super) struct QiCutOpenFilmMask {
    pub mask: Option<QiCutMask>,
    pub fade: Option<QiCutMaskFade>,
    pub stroke: Option<QiCutMaskStroke>,
    pub custom_css: Option<QiCutCustomMaskCss>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug)]
struct QiCutMaskLinear {
    degrees: f64,
    solid: Vec<bool>,
    stops_percent: Vec<f64>,
}

#[derive(Clone, Copy)]
struct QiCutMaskUnits {
    width: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct QiCutMaskFadeGradient {
    horizontal: bool,
    leading_edge: bool,
    trailing_edge: bool,
    size_percent: f64,
}

pub(super) fn qicut_parse_openfilm_mask_css(
    image: Option<&str>,
    composite: Option<&str>,
    filter: Option<&str>,
    box_width: u32,
    box_height: u32,
) -> Result<Option<QiCutOpenFilmMask>, String> {
    let image = image
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("none"));
    let stroke = qicut_parse_openfilm_mask_stroke_filter(filter)?;
    let Some(image) = image else {
        return if stroke.is_some() {
            Err("an OpenFilm mask stroke has no supported geometric mask".to_owned())
        } else {
            Ok(None)
        };
    };
    let mut layers = qicut_split_top_level(image);
    let mut ops = qicut_mask_composite_ops(composite, layers.len());
    let stroke_layer = layers
        .iter()
        .enumerate()
        .find_map(|(index, layer)| qicut_openfilm_stroke_layer(layer).map(|meta| (index, meta)));
    match (stroke.clone(), stroke_layer) {
        (Some(stroke), Some((index, layer_stroke))) => {
            if ops.get(index).is_none_or(|operation| operation != "add")
                || !qicut_mask_strokes_equal(&stroke, &layer_stroke)
            {
                return Err(
                    "OpenFilm stroke mask layer does not match its generated filter".to_owned(),
                );
            }
            layers.remove(index);
            ops.remove(index);
        }
        (Some(stroke), None)
            if stroke.width_percent > 0.0 && stroke.position != QiCutMaskStrokePosition::Inside =>
        {
            return Err(
                "generated center/outside mask stroke is missing its auxiliary mask layer"
                    .to_owned(),
            );
        }
        (None, Some(_)) => {
            return Err("OpenFilm stroke mask layer has no matching generated filter".to_owned());
        }
        _ => {}
    }
    let units = qicut_mask_units(box_width, box_height);
    let mut imported = qicut_mask_and_fade_from_layers(&layers, &ops, units).ok_or_else(|| {
        "mask-image is not one of OpenFilm's generated static mask shapes or has unsupported composite/fade layers".to_owned()
    })?;
    if stroke.is_some() && imported.mask.is_none() {
        return Err("an OpenFilm mask stroke requires a typed geometric shape mask".to_owned());
    }
    imported.stroke = stroke;
    if imported
        .mask
        .as_ref()
        .is_some_and(|mask| !qicut_native_mask_bounds(mask))
    {
        return Err("generated mask geometry exceeds QiCut's typed mask limits".to_owned());
    }
    if imported
        .fade
        .as_ref()
        .is_some_and(|fade| !qicut_native_fade_bounds(fade))
    {
        return Err("generated fade edges exceed QiCut's typed mask limits".to_owned());
    }
    if imported.stroke.as_ref().is_some_and(|stroke| {
        !stroke.width_percent.is_finite()
            || !(0.0..=100_000.0).contains(&stroke.width_percent)
            || !qicut_mask_stroke_color_is_valid(&stroke.color)
    }) {
        return Err("generated mask stroke exceeds QiCut's typed stroke limits".to_owned());
    }
    Ok(Some(imported))
}

fn qicut_parse_openfilm_mask_stroke_filter(
    filter: Option<&str>,
) -> Result<Option<QiCutMaskStroke>, String> {
    let Some(filter) = filter else {
        return Ok(None);
    };
    let Some(url) = qicut_css_url_containing(filter, "openfilm-mask-stroke") else {
        return Ok(None);
    };
    let Some(svg) = qicut_svg_data_text(url) else {
        return Err("generated mask stroke filter is malformed".to_owned());
    };
    if !svg.contains("id='openfilm-mask-stroke'") && !svg.contains("id=\"openfilm-mask-stroke\"") {
        return Err("filter URL does not identify OpenFilm's generated mask stroke".to_owned());
    }
    let image_marker = "href='data:image/svg+xml;base64,";
    let image_start = svg
        .find(image_marker)
        .map(|index| index + image_marker.len())
        .ok_or_else(|| "generated mask stroke filter has no base64 SVG image".to_owned())?;
    let image_end = svg[image_start..]
        .find('\'')
        .map(|index| index + image_start)
        .ok_or_else(|| "generated mask stroke image is unterminated".to_owned())?;
    let image = STANDARD
        .decode(&svg[image_start..image_end])
        .map_err(|_| "generated mask stroke image is not valid base64".to_owned())?;
    let image = String::from_utf8(image)
        .map_err(|_| "generated mask stroke image is not UTF-8 SVG".to_owned())?;
    qicut_openfilm_stroke_metadata(&image)
        .ok_or_else(|| {
            "generated mask stroke image has no readable data-stroke metadata".to_owned()
        })
        .map(Some)
}

fn qicut_openfilm_stroke_layer(layer: &str) -> Option<QiCutMaskStroke> {
    let svg = qicut_svg_data_text(layer)?;
    qicut_openfilm_stroke_metadata(&svg)
}

fn qicut_openfilm_stroke_metadata(svg: &str) -> Option<QiCutMaskStroke> {
    let root_end = svg.find('>')?;
    let root = &svg[..root_end];
    let value = qicut_svg_attribute(root, "data-stroke")?;
    let mut fields = value.splitn(3, char::is_whitespace);
    let position = match fields.next()?.trim() {
        "inside" => QiCutMaskStrokePosition::Inside,
        "center" => QiCutMaskStrokePosition::Center,
        "outside" => QiCutMaskStrokePosition::Outside,
        _ => return None,
    };
    let width_percent = fields.next()?.parse::<f64>().ok()?;
    let color = qicut_normalize_mask_stroke_color(fields.next()?.trim())?;
    (width_percent.is_finite() && (0.0..=100_000.0).contains(&width_percent)).then_some(
        QiCutMaskStroke {
            width_percent,
            color,
            position,
        },
    )
}

fn qicut_mask_strokes_equal(left: &QiCutMaskStroke, right: &QiCutMaskStroke) -> bool {
    left.position == right.position
        && (left.width_percent - right.width_percent).abs() < 0.000_001
        && left.color.eq_ignore_ascii_case(&right.color)
}

fn qicut_css_url_containing<'a>(value: &'a str, marker: &str) -> Option<&'a str> {
    let lower = value.to_ascii_lowercase();
    let marker_position = lower.find(&marker.to_ascii_lowercase())?;
    let start = lower[..marker_position].rfind("url(")?;
    let open = start + 3;
    let mut depth = 0_usize;
    let mut quote = None;
    for (offset, character) in value[open..].char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return value.get(start..open + offset + character.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

fn qicut_svg_data_text(value: &str) -> Option<String> {
    let arguments = qicut_css_function(value, "url")?.trim();
    let arguments = arguments.trim_matches(['\'', '"']);
    let payload = arguments
        .strip_prefix("data:image/svg+xml,")
        .or_else(|| arguments.strip_prefix("data:image/svg+xml;utf8,"))?;
    super::qicut_percent_decode(payload).ok()
}

fn qicut_normalize_mask_stroke_color(value: &str) -> Option<String> {
    let value = value.trim();
    let rgba = if let Some(hex) = value.strip_prefix('#') {
        let nibble = |index: usize| u8::from_str_radix(&hex[index..index + 1], 16).ok();
        let byte = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
        match hex.len() {
            3 => [nibble(0)? * 17, nibble(1)? * 17, nibble(2)? * 17, 255],
            4 => [
                nibble(0)? * 17,
                nibble(1)? * 17,
                nibble(2)? * 17,
                nibble(3)? * 17,
            ],
            6 => [byte(0)?, byte(2)?, byte(4)?, 255],
            8 => [byte(0)?, byte(2)?, byte(4)?, byte(6)?],
            _ => return None,
        }
    } else if let Some((red, green, blue, alpha)) = qicut_mask_named_color(value) {
        [red, green, blue, alpha]
    } else {
        let function = value.split_once('(')?.0.trim().to_ascii_lowercase();
        if !matches!(function.as_str(), "rgb" | "rgba") {
            return None;
        }
        let arguments = qicut_css_function(value, &function)?.replace([',', '/'], " ");
        let channels = arguments.split_ascii_whitespace().collect::<Vec<_>>();
        if !(channels.len() == 3 || channels.len() == 4) {
            return None;
        }
        let channel = |token: &str| {
            if let Some(percent) = token.strip_suffix('%') {
                let number = percent.parse::<f64>().ok()?;
                (number.is_finite() && (0.0..=100.0).contains(&number))
                    .then(|| (number * 2.55).round() as u8)
            } else {
                let number = token.parse::<f64>().ok()?;
                (number.is_finite() && (0.0..=255.0).contains(&number))
                    .then(|| number.round() as u8)
            }
        };
        let alpha = channels.get(3).map_or(Some(255), |token| {
            if let Some(percent) = token.strip_suffix('%') {
                let number = percent.parse::<f64>().ok()?;
                (number.is_finite() && (0.0..=100.0).contains(&number))
                    .then(|| (number * 2.55).round() as u8)
            } else {
                let number = token.parse::<f64>().ok()?;
                (number.is_finite() && (0.0..=1.0).contains(&number))
                    .then(|| (number * 255.0).round() as u8)
            }
        })?;
        [
            channel(channels[0])?,
            channel(channels[1])?,
            channel(channels[2])?,
            alpha,
        ]
    };
    Some(format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        rgba[0], rgba[1], rgba[2], rgba[3]
    ))
}

fn qicut_mask_named_color(value: &str) -> Option<(u8, u8, u8, u8)> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0, 255),
        "white" => (255, 255, 255, 255),
        "red" => (255, 0, 0, 255),
        "green" => (0, 128, 0, 255),
        "blue" => (0, 0, 255, 255),
        "yellow" => (255, 255, 0, 255),
        "cyan" | "aqua" => (0, 255, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255, 255),
        "lime" => (0, 255, 0, 255),
        "gray" | "grey" => (128, 128, 128, 255),
        "silver" => (192, 192, 192, 255),
        "navy" => (0, 0, 128, 255),
        "orange" => (255, 165, 0, 255),
        "purple" => (128, 0, 128, 255),
        "transparent" => (0, 0, 0, 0),
        _ => return None,
    })
}

fn qicut_mask_stroke_color_is_valid(color: &str) -> bool {
    color.len() == 9
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn qicut_native_fade_bounds(fade: &QiCutMaskFade) -> bool {
    (fade.top || fade.right || fade.bottom || fade.left)
        && fade.size_percent.is_finite()
        && (0.5..=50.0).contains(&fade.size_percent)
}

fn qicut_native_mask_bounds(mask: &QiCutMask) -> bool {
    let sized_shape = matches!(
        mask.shape,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Diamond
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
            | QiCutMaskShape::Polygon
    );
    mask.x_percent.is_finite()
        && (-500.0..=600.0).contains(&mask.x_percent)
        && mask.y_percent.is_finite()
        && (-500.0..=600.0).contains(&mask.y_percent)
        && mask.width_percent.is_finite()
        && (if sized_shape {
            (0.5..=1000.0).contains(&mask.width_percent)
        } else {
            (0.0..=1000.0).contains(&mask.width_percent)
        })
        && mask.height_percent.is_finite()
        && (if sized_shape || mask.shape == QiCutMaskShape::Mirror {
            (0.5..=1000.0).contains(&mask.height_percent)
        } else {
            (0.0..=1000.0).contains(&mask.height_percent)
        })
        && mask.rotation_deg.is_finite()
        && (-180.0..=180.0).contains(&mask.rotation_deg)
        && (mask.shape != QiCutMaskShape::Ellipse || mask.rotation_deg == 0.0)
        && mask.feather_percent.is_finite()
        && (0.0..=100.0).contains(&mask.feather_percent)
        && (!matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
            || mask.feather_percent == 0.0)
        && (mask.shape != QiCutMaskShape::Polygon || qicut_mask_polygon_is_valid(mask))
        && mask.radius_percent.is_finite()
        && (0.0..=100.0).contains(&mask.radius_percent)
}

fn qicut_mask_units(width: u32, height: u32) -> QiCutMaskUnits {
    let width = f64::from(width.max(1));
    let height = f64::from(height.max(1));
    let scale = 100.0 / width.min(height);
    QiCutMaskUnits {
        width: width * scale,
        height: height * scale,
    }
}

fn qicut_mask_composite_ops(value: Option<&str>, count: usize) -> Vec<String> {
    let values = value
        .unwrap_or_default()
        .split(',')
        .map(|entry| entry.trim().to_ascii_lowercase())
        .filter(|entry| !entry.is_empty())
        .collect::<Vec<_>>();
    let values = if values.is_empty() {
        vec!["add".to_owned()]
    } else {
        values
    };
    (0..count)
        .map(|index| values[index % values.len()].clone())
        .collect()
}

fn qicut_parse_openfilm_fade_layers(layers: &[&str], ops: &[String]) -> Option<QiCutMaskFade> {
    if layers.is_empty()
        || layers.len() > 2
        || layers.len() != ops.len()
        || ops
            .iter()
            .any(|operation| !matches!(operation.as_str(), "add" | "intersect"))
        || (layers.len() == 2 && ops.iter().any(|operation| operation != "intersect"))
    {
        return None;
    }
    let mut fade = QiCutMaskFade::default();
    let mut size = None;
    let mut horizontal_seen = false;
    let mut vertical_seen = false;
    for layer in layers {
        let gradient = qicut_parse_openfilm_fade_gradient(layer)?;
        if size.is_some_and(|previous: f64| (previous - gradient.size_percent).abs() > 0.01) {
            return None;
        }
        size = Some(gradient.size_percent);
        let axis_seen = if gradient.horizontal {
            &mut horizontal_seen
        } else {
            &mut vertical_seen
        };
        if *axis_seen {
            return None;
        }
        *axis_seen = true;
        if gradient.horizontal {
            fade.left = gradient.leading_edge;
            fade.right = gradient.trailing_edge;
        } else {
            fade.top = gradient.leading_edge;
            fade.bottom = gradient.trailing_edge;
        }
    }
    fade.size_percent = size?;
    Some(fade)
}

fn qicut_parse_openfilm_fade_gradient(value: &str) -> Option<QiCutMaskFadeGradient> {
    let arguments = qicut_css_function(value, "linear-gradient")?;
    let mut parts = qicut_split_top_level(arguments);
    let direction = parts.first()?.trim().to_ascii_lowercase();
    let (horizontal, leading_edge, trailing_edge, both_edges) = match direction.as_str() {
        "to right" => (true, true, false, true),
        "to left" => (true, false, true, false),
        "to bottom" => (false, true, false, true),
        "to top" => (false, false, true, false),
        _ => return None,
    };
    parts.remove(0);
    if both_edges && parts.len() == 4 {
        let first_clear = qicut_parse_fade_stop(parts[0], false, 0.0)?;
        let first_solid = qicut_parse_fade_stop(parts[1], true, f64::NAN)?;
        let second_solid = qicut_parse_fade_stop(parts[2], true, f64::NAN)?;
        let last_clear = qicut_parse_fade_stop(parts[3], false, 100.0)?;
        let size = first_solid;
        if first_clear.abs() > 0.01
            || (100.0 - size - second_solid).abs() > 0.01
            || (last_clear - 100.0).abs() > 0.01
            || !(0.5..=50.0).contains(&size)
        {
            return None;
        }
        return Some(QiCutMaskFadeGradient {
            horizontal,
            leading_edge: true,
            trailing_edge: true,
            size_percent: size,
        });
    }
    if parts.len() == 2 {
        let first_clear = qicut_parse_fade_stop(parts[0], false, 0.0)?;
        let size = qicut_parse_fade_stop(parts[1], true, f64::NAN)?;
        if first_clear.abs() > 0.01 || !(0.5..=50.0).contains(&size) {
            return None;
        }
        return Some(QiCutMaskFadeGradient {
            horizontal,
            leading_edge,
            trailing_edge,
            size_percent: size,
        });
    }
    None
}

fn qicut_parse_fade_stop(value: &str, solid: bool, default_position: f64) -> Option<f64> {
    let value = value.trim();
    let (color, position) = match value.rfind(char::is_whitespace) {
        Some(split) if value[split..].trim().ends_with('%') => {
            let position = value[split..]
                .trim()
                .strip_suffix('%')?
                .trim()
                .parse::<f64>()
                .ok()?;
            (value[..split].trim(), position)
        }
        _ => (value, default_position),
    };
    let color_matches = if solid {
        qicut_css_color_is_solid(color)
    } else {
        qicut_css_color_is_clear(color)
    };
    (color_matches && position.is_finite()).then_some(position)
}

fn qicut_split_top_level(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut start = 0_usize;
    let chars = value.char_indices().collect::<Vec<_>>();
    for (index, character) in chars {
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
                parts.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim());
    parts
}

fn qicut_mask_and_fade_from_layers(
    layers: &[&str],
    ops: &[String],
    units: QiCutMaskUnits,
) -> Option<QiCutOpenFilmMask> {
    if layers.is_empty() || layers.len() != ops.len() {
        return None;
    }
    for shape_layer_count in [3, 2, 1] {
        if shape_layer_count > layers.len() {
            continue;
        }
        let fade_layer_count = layers.len() - shape_layer_count;
        let (fade_layers, shape_layers) = layers.split_at(fade_layer_count);
        let (fade_ops, shape_ops) = ops.split_at(fade_layer_count);
        let Some(mask) = qicut_mask_from_shape_layers(shape_layers, shape_ops, units) else {
            continue;
        };
        let fade = if fade_layers.is_empty() {
            None
        } else {
            if fade_ops.iter().any(|operation| operation != "intersect") {
                continue;
            }
            let Some(fade) = qicut_parse_openfilm_fade_layers(fade_layers, fade_ops) else {
                continue;
            };
            Some(fade)
        };
        return Some(QiCutOpenFilmMask {
            mask: Some(mask),
            fade,
            stroke: None,
            custom_css: None,
            warning: None,
        });
    }
    let fade = qicut_parse_openfilm_fade_layers(layers, ops)?;
    Some(QiCutOpenFilmMask {
        mask: None,
        fade: Some(fade),
        stroke: None,
        custom_css: None,
        warning: None,
    })
}

fn qicut_mask_from_shape_layers(
    layers: &[&str],
    ops: &[String],
    units: QiCutMaskUnits,
) -> Option<QiCutMask> {
    if layers.is_empty() || layers.len() != ops.len() {
        return None;
    }
    if layers.len() >= 2 && qicut_is_full_black_gradient(layers[0]) && ops[0] == "exclude" {
        if ops[1..].iter().any(|operation| operation != "intersect") {
            return None;
        }
        let mut inner = qicut_mask_from_shape_layers(&layers[1..], &ops[1..], units)?;
        if !matches!(
            inner.shape,
            QiCutMaskShape::Rect
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
                | QiCutMaskShape::Polygon
        ) || inner.invert
        {
            return None;
        }
        inner.invert = true;
        return Some(inner);
    }
    if layers.len() == 2 && ops.iter().all(|operation| operation == "intersect") {
        return qicut_parse_rect_bands(layers, ops, units);
    }
    if layers.len() != 1 || !matches!(ops[0].as_str(), "add" | "intersect") {
        return None;
    }
    let layer = layers[0];
    if let Some(mask) = qicut_parse_svg_mask(layer) {
        return Some(mask);
    }
    if let Some(mask) = qicut_parse_radial_ellipse(layer, units) {
        return Some(mask);
    }
    qicut_parse_linear_mask(layer, units)
}

fn qicut_is_full_black_gradient(value: &str) -> bool {
    let Some(arguments) = qicut_css_function(value, "linear-gradient") else {
        return false;
    };
    let mut parts = qicut_split_top_level(arguments);
    if parts
        .first()
        .is_some_and(|part| qicut_parse_css_angle(part).is_some())
    {
        parts.remove(0);
    }
    parts.len() == 2
        && parts
            .iter()
            .all(|part| qicut_css_color_is_solid(part.trim()))
}

fn qicut_parse_rect_bands(
    layers: &[&str],
    ops: &[String],
    units: QiCutMaskUnits,
) -> Option<QiCutMask> {
    if layers.len() != 2 || ops.first().is_none_or(|operation| operation != "intersect") {
        return None;
    }
    let first = qicut_parse_linear_gradient(layers[0])?;
    let second = qicut_parse_linear_gradient(layers[1])?;
    let first = qicut_band_of(units, first)?;
    let second = qicut_band_of(units, second)?;
    if first.invert || second.invert || !qicut_same_angle(second.degrees, first.degrees + 90.0) {
        return None;
    }
    let first_direction = qicut_mask_direction(first.degrees);
    let second_direction = qicut_mask_direction(second.degrees);
    let first_point = qicut_point_along(units, first.degrees, first.center);
    let second_point = qicut_point_along(units, second.degrees, second.center);
    let first_offset = (first_point.0 - units.width / 2.0) * first_direction.0
        + (first_point.1 - units.height / 2.0) * first_direction.1;
    let second_offset = (second_point.0 - units.width / 2.0) * second_direction.0
        + (second_point.1 - units.height / 2.0) * second_direction.1;
    let center_x =
        units.width / 2.0 + first_offset * first_direction.0 + second_offset * second_direction.0;
    let center_y =
        units.height / 2.0 + first_offset * first_direction.1 + second_offset * second_direction.1;
    Some(QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: qicut_percent(center_x, units.width),
        y_percent: qicut_percent(center_y, units.height),
        width_percent: qicut_percent(first.half_width * 2.0, units.width),
        height_percent: qicut_percent(second.half_width * 2.0, units.height),
        rotation_deg: qicut_degrees_180(first.degrees - 90.0),
        feather_percent: qicut_round((first.feather + second.feather) / 2.0),
        feather_basis: QiCutMaskFeatherBasis::ShortSide,
        radius_percent: 0.0,
        corner_radii_percent: None,
        invert: false,
        ..QiCutMask::default()
    })
}

#[derive(Clone, Copy)]
struct QiCutMaskBand {
    degrees: f64,
    center: f64,
    half_width: f64,
    feather: f64,
    invert: bool,
}

fn qicut_band_of(units: QiCutMaskUnits, gradient: QiCutMaskLinear) -> Option<QiCutMaskBand> {
    if gradient.stops_percent.len() != 4 {
        return None;
    }
    let pattern = gradient.solid.as_slice();
    let invert = pattern == [true, false, false, true];
    if !invert && pattern != [false, true, true, false] {
        return None;
    }
    let length = qicut_mask_line_length(units, gradient.degrees);
    let stops = gradient
        .stops_percent
        .iter()
        .map(|percent| percent * length / 100.0)
        .collect::<Vec<_>>();
    Some(QiCutMaskBand {
        degrees: gradient.degrees,
        center: stops.iter().sum::<f64>() / 4.0,
        half_width: (stops[2] + stops[3] - stops[0] - stops[1]) / 4.0,
        feather: ((stops[1] - stops[0]) + (stops[3] - stops[2])) / 2.0,
        invert,
    })
}

fn qicut_parse_linear_mask(value: &str, units: QiCutMaskUnits) -> Option<QiCutMask> {
    let gradient = qicut_parse_linear_gradient(value)?;
    let length = qicut_mask_line_length(units, gradient.degrees);
    if gradient.stops_percent.len() == 2 {
        if gradient.solid[0] == gradient.solid[1] {
            return None;
        }
        let first = gradient.stops_percent[0] * length / 100.0;
        let second = gradient.stops_percent[1] * length / 100.0;
        let center = qicut_point_along(units, gradient.degrees, (first + second) / 2.0);
        return Some(QiCutMask {
            shape: QiCutMaskShape::Linear,
            x_percent: qicut_percent(center.0, units.width),
            y_percent: qicut_percent(center.1, units.height),
            width_percent: 0.0,
            height_percent: 0.0,
            rotation_deg: qicut_degrees_180(gradient.degrees),
            feather_percent: qicut_round(second - first),
            feather_basis: QiCutMaskFeatherBasis::ShortSide,
            radius_percent: 0.0,
            corner_radii_percent: None,
            invert: !gradient.solid[0],
            ..QiCutMask::default()
        });
    }
    let band = qicut_band_of(units, gradient)?;
    let center = qicut_point_along(units, band.degrees, band.center);
    Some(QiCutMask {
        shape: QiCutMaskShape::Mirror,
        x_percent: qicut_percent(center.0, units.width),
        y_percent: qicut_percent(center.1, units.height),
        width_percent: 0.0,
        height_percent: qicut_round(band.half_width * 2.0),
        rotation_deg: qicut_degrees_180(band.degrees),
        feather_percent: qicut_round(band.feather),
        feather_basis: QiCutMaskFeatherBasis::ShortSide,
        radius_percent: 0.0,
        corner_radii_percent: None,
        invert: band.invert,
        ..QiCutMask::default()
    })
}

fn qicut_parse_radial_ellipse(value: &str, units: QiCutMaskUnits) -> Option<QiCutMask> {
    let arguments = qicut_css_function(value, "radial-gradient")?;
    let parts = qicut_split_top_level(arguments);
    if parts.len() != 3 {
        return None;
    }
    let geometry = parts[0].trim();
    let geometry = geometry.strip_prefix("ellipse ").unwrap_or(geometry);
    let (radii, center) = geometry.split_once(" at ")?;
    let radii = qicut_parse_percent_pair(radii)?;
    let center = qicut_parse_percent_pair(center)?;
    let first = qicut_parse_color_stop(parts[1])?;
    let second = qicut_parse_color_stop(parts[2])?;
    if first.0 == second.0 || second.1 < first.1 {
        return None;
    }
    let invert = !first.0;
    let edge = (first.1 + second.1) / 200.0;
    let mean_radius = (radii.0 * units.width + radii.1 * units.height) / 200.0;
    Some(QiCutMask {
        shape: QiCutMaskShape::Ellipse,
        x_percent: qicut_round(center.0),
        y_percent: qicut_round(center.1),
        width_percent: qicut_round(radii.0 * 2.0 * edge),
        height_percent: qicut_round(radii.1 * 2.0 * edge),
        rotation_deg: 0.0,
        feather_percent: qicut_round((second.1 - first.1) / 100.0 * mean_radius),
        feather_basis: QiCutMaskFeatherBasis::ShortSide,
        radius_percent: 0.0,
        corner_radii_percent: None,
        invert,
        ..QiCutMask::default()
    })
}

fn qicut_parse_linear_gradient(value: &str) -> Option<QiCutMaskLinear> {
    let arguments = qicut_css_function(value, "linear-gradient")?;
    let mut parts = qicut_split_top_level(arguments);
    let degrees = if let Some(degrees) = parts
        .first()
        .and_then(|part| qicut_parse_css_angle(part).or_else(|| qicut_parse_css_direction(part)))
    {
        parts.remove(0);
        degrees
    } else if parts
        .first()
        .is_some_and(|part| part.trim_start().starts_with("to "))
    {
        return None;
    } else {
        180.0
    };
    if parts.len() != 2 && parts.len() != 4 {
        return None;
    }
    let stops = parts
        .into_iter()
        .map(qicut_parse_color_stop)
        .collect::<Option<Vec<_>>>()?;
    if stops
        .windows(2)
        .any(|pair| pair[1].1 < pair[0].1 - 0.000_001)
    {
        return None;
    }
    Some(QiCutMaskLinear {
        degrees,
        solid: stops.iter().map(|stop| stop.0).collect(),
        stops_percent: stops.iter().map(|stop| stop.1).collect(),
    })
}

fn qicut_parse_css_angle(value: &str) -> Option<f64> {
    let value = value.trim();
    if value == "0" {
        return Some(0.0);
    }
    if let Some(turns) = value.strip_suffix("turn") {
        return turns
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| value * 360.0);
    }
    if let Some(radians) = value.strip_suffix("rad") {
        return radians
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(f64::to_degrees);
    }
    if let Some(gradians) = value.strip_suffix("grad") {
        return gradians
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| value * 0.9);
    }
    value
        .strip_suffix("deg")?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn qicut_parse_css_direction(value: &str) -> Option<f64> {
    match value.trim().to_ascii_lowercase().as_str() {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        _ => None,
    }
}

fn qicut_parse_color_stop(value: &str) -> Option<(bool, f64)> {
    let value = value.trim();
    let split = value.rfind(char::is_whitespace)?;
    let color = value[..split].trim();
    let position = value[split..]
        .trim()
        .strip_suffix('%')?
        .trim()
        .parse::<f64>()
        .ok()?;
    if !position.is_finite() || !(-10_000.0..=10_000.0).contains(&position) {
        return None;
    }
    if qicut_css_color_is_solid(color) {
        Some((true, position))
    } else if qicut_css_color_is_clear(color) {
        Some((false, position))
    } else {
        None
    }
}

fn qicut_css_color_is_solid(value: &str) -> bool {
    qicut_css_color_coverage(value) == Some(true)
}

fn qicut_css_color_is_clear(value: &str) -> bool {
    qicut_css_color_coverage(value) == Some(false)
}

fn qicut_css_color_coverage(value: &str) -> Option<bool> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("transparent") {
        return Some(false);
    }
    if let Some(hex) = value.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return None;
        }
        let alpha = match hex.len() {
            4 => u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?,
            8 => u8::from_str_radix(&hex[6..8], 16).ok()?,
            _ => 255,
        };
        return match alpha {
            0 => Some(false),
            255 => Some(true),
            _ => None,
        };
    }

    let lower = value.to_ascii_lowercase();
    if "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen"
        .split_ascii_whitespace()
        .any(|name| name == lower)
    {
        return Some(true);
    }

    let (function, arguments) = value.split_once('(')?;
    let function = function.trim().to_ascii_lowercase();
    if !matches!(
        function.as_str(),
        "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color"
    ) || !value.ends_with(')')
    {
        return None;
    }
    let arguments = arguments.strip_suffix(')')?.trim();
    let expected_channels = if function == "color" { 4 } else { 3 };
    let (channels, alpha) = if let Some((channels, alpha)) = arguments.rsplit_once('/') {
        (channels.trim().to_owned(), Some(alpha.trim()))
    } else if arguments.contains(',') {
        let components = arguments.split(',').map(str::trim).collect::<Vec<_>>();
        match components.as_slice() {
            [first, second, third] if expected_channels == 3 => {
                ([*first, *second, *third].join(" "), None)
            }
            [first, second, third, alpha] if expected_channels == 3 => {
                ([*first, *second, *third].join(" "), Some(*alpha))
            }
            _ => return None,
        }
    } else {
        (arguments.to_owned(), None)
    };
    if channels
        .split_ascii_whitespace()
        .filter(|component| !component.is_empty())
        .count()
        != expected_channels
    {
        return None;
    }
    let Some(alpha) = alpha else {
        return Some(true);
    };
    let alpha = if let Some(percent) = alpha.strip_suffix('%') {
        let percent = percent.trim().parse::<f64>().ok()?;
        if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
            return None;
        }
        percent / 100.0
    } else {
        let alpha = alpha.parse::<f64>().ok()?;
        if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
            return None;
        }
        alpha
    };
    if alpha == 0.0 {
        Some(false)
    } else if alpha == 1.0 {
        Some(true)
    } else {
        None
    }
}

fn qicut_parse_percent_pair(value: &str) -> Option<(f64, f64)> {
    let values = value.split_ascii_whitespace().collect::<Vec<_>>();
    if values.len() != 2 {
        return None;
    }
    Some((
        qicut_parse_percent(values[0])?,
        qicut_parse_percent(values[1])?,
    ))
}

fn qicut_parse_percent(value: &str) -> Option<f64> {
    let value = value.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn qicut_parse_svg_mask(value: &str) -> Option<QiCutMask> {
    let value = value.trim();
    let value = qicut_css_function(value, "url")?.trim();
    let value = value.trim_matches(['\'', '"']);
    let payload = value
        .strip_prefix("data:image/svg+xml,")
        .or_else(|| value.strip_prefix("data:image/svg+xml;utf8,"))?;
    let svg = super::qicut_percent_decode(payload).ok()?;
    let root_end = svg.find('>')?;
    let root = &svg[..root_end];
    if qicut_svg_attribute(root, "xmlns")? != "http://www.w3.org/2000/svg"
        || qicut_svg_attribute(root, "preserveAspectRatio")? != "none"
    {
        return None;
    }
    let view_box = qicut_svg_attribute(root, "viewBox")?;
    let dimensions = view_box.split_ascii_whitespace().collect::<Vec<_>>();
    if dimensions.len() != 4 || dimensions[0] != "0" || dimensions[1] != "0" {
        return None;
    }
    let view_width = dimensions[2].parse::<f64>().ok()?;
    let view_height = dimensions[3].parse::<f64>().ok()?;
    if !(view_width > 0.0 && view_height > 0.0) {
        return None;
    }
    let body_end = svg.rfind("</svg>")?;
    let body = &svg[root_end + 1..body_end];
    if let Some(path) = qicut_svg_element(body, "path") {
        if qicut_svg_attribute(path, "data-qicut-corners").is_some() {
            return qicut_parse_svg_rounded_rect_mask(root, body, path, view_width, view_height);
        }
        return qicut_parse_svg_path_mask(path, view_width, view_height);
    }
    if let Some(polygon) = qicut_svg_element(body, "polygon") {
        return qicut_parse_svg_polygon_mask(polygon, view_width, view_height);
    }
    let rect = qicut_svg_element(body, "rect")?;
    qicut_parse_svg_rect_mask(body, rect, view_width, view_height)
}

fn qicut_parse_svg_polygon_mask(
    polygon: &str,
    view_width: f64,
    view_height: f64,
) -> Option<QiCutMask> {
    if qicut_svg_attribute(polygon, "fill").is_some_and(|fill| !fill.eq_ignore_ascii_case("black"))
    {
        return None;
    }
    let raw_points = qicut_svg_attribute(polygon, "points")?;
    let values = raw_points
        .split(|character: char| character == ',' || character.is_ascii_whitespace())
        .filter(|value| !value.is_empty())
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if values.len() % 2 != 0 {
        return None;
    }
    let count = values.len() / 2;
    if !(3..=QICUT_MASK_POLYGON_VERTEX_LIMIT).contains(&count)
        || !view_width.is_finite()
        || !view_height.is_finite()
        || view_width <= 0.0
        || view_height <= 0.0
    {
        return None;
    }
    let points = values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0] * 100.0 / view_width, pair[1] * 100.0 / view_height))
        .collect::<Vec<_>>();
    let min_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let max_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let width_percent = max_x - min_x;
    let height_percent = max_y - min_y;
    if width_percent <= 0.0 || height_percent <= 0.0 {
        return None;
    }
    let mut mask = QiCutMask {
        shape: QiCutMaskShape::Polygon,
        x_percent: (min_x + max_x) / 2.0,
        y_percent: (min_y + max_y) / 2.0,
        width_percent,
        height_percent,
        polygon_vertex_count: count as u8,
        ..QiCutMask::default()
    };
    for (destination, (x, y)) in mask.polygon_vertices.iter_mut().zip(points) {
        *destination = QiCutMaskPoint {
            x_percent: (x - min_x) * 100.0 / width_percent,
            y_percent: (y - min_y) * 100.0 / height_percent,
        };
    }
    qicut_mask_polygon_is_valid(&mask).then_some(mask)
}

fn qicut_parse_svg_rounded_rect_mask(
    root: &str,
    body: &str,
    path: &str,
    view_width: f64,
    view_height: f64,
) -> Option<QiCutMask> {
    if qicut_svg_attribute(path, "fill").is_some_and(|fill| !fill.eq_ignore_ascii_case("black")) {
        return None;
    }
    let transform = qicut_svg_attribute(path, "transform")?;
    let (translations, rotations, scales) = qicut_svg_rounded_rect_transform(transform)?;
    if !view_width.is_finite()
        || !view_height.is_finite()
        || view_width <= 0.0
        || view_height <= 0.0
        || scales.iter().any(|scale| *scale <= 0.0)
    {
        return None;
    }
    let values = qicut_svg_attribute(path, "data-qicut-corners")?
        .split_ascii_whitespace()
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if values.len() != 8
        || values
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=100.0).contains(value))
    {
        return None;
    }
    let corner_radii_percent = QiCutCornerRadii {
        top_left: QiCutCornerRadius {
            x_percent: values[0],
            y_percent: values[1],
        },
        top_right: QiCutCornerRadius {
            x_percent: values[2],
            y_percent: values[3],
        },
        bottom_right: QiCutCornerRadius {
            x_percent: values[4],
            y_percent: values[5],
        },
        bottom_left: QiCutCornerRadius {
            x_percent: values[6],
            y_percent: values[7],
        },
    };
    if corner_radii_percent.top_left.x_percent + corner_radii_percent.top_right.x_percent
        > 100.0 + 1e-9
        || corner_radii_percent.bottom_left.x_percent + corner_radii_percent.bottom_right.x_percent
            > 100.0 + 1e-9
        || corner_radii_percent.top_left.y_percent + corner_radii_percent.bottom_left.y_percent
            > 100.0 + 1e-9
        || corner_radii_percent.top_right.y_percent + corner_radii_percent.bottom_right.y_percent
            > 100.0 + 1e-9
    {
        return None;
    }
    let expected_root = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}' preserveAspectRatio='none'",
        qicut_openfilm_mask_number(view_width),
        qicut_openfilm_mask_number(view_height),
    );
    if root != expected_root || body.matches("<path ").count() != 1 {
        return None;
    }
    let feather_percent = qicut_svg_attribute(path, "data-qicut-feather")?
        .parse::<f64>()
        .ok()?;
    if !feather_percent.is_finite() || !(0.0..=100.0).contains(&feather_percent) {
        return None;
    }
    let corners_metadata = values
        .iter()
        .map(|value| qicut_openfilm_mask_number(*value))
        .collect::<Vec<_>>()
        .join(" ");
    let expected_path = qicut_openfilm_rounded_rect_path(corner_radii_percent);
    let expected_transform = format!(
        "translate({} {}) rotate({}) scale({} {})",
        qicut_openfilm_mask_number(translations[0]),
        qicut_openfilm_mask_number(translations[1]),
        qicut_openfilm_mask_number(rotations[0]),
        qicut_openfilm_mask_number(scales[0]),
        qicut_openfilm_mask_number(scales[1]),
    );
    let body_path_start = body.find(path)?;
    let filter_markup = &body[..body_path_start];
    if !body[body_path_start + path.len()..].is_empty() {
        return None;
    }
    let filter_reference = match qicut_svg_attribute(path, "filter") {
        Some("url(#f)") if feather_percent > 0.0 => {
            let prefix =
                "<filter id='f' x='-1' y='-1' width='3' height='3'><feGaussianBlur stdDeviation='";
            let suffix = "'/></filter>";
            let sigma = filter_markup
                .strip_prefix(prefix)?
                .strip_suffix(suffix)?
                .parse::<f64>()
                .ok()?;
            let expected_sigma = feather_percent.min(scales[0] * 2.0).min(scales[1] * 2.0) / 3.0;
            if !sigma.is_finite() || (sigma - expected_sigma).abs() > 1e-6 {
                return None;
            }
            " filter='url(#f)'"
        }
        None if feather_percent <= 0.0 && filter_markup.is_empty() => "",
        _ => return None,
    };
    let expected_path_element = format!(
        "<path transform='{expected_transform}' d='{expected_path}' fill='black' data-qicut-corners='{corners_metadata}' data-qicut-feather='{}'{filter_reference}/>",
        qicut_openfilm_mask_number(feather_percent),
    );
    if path != expected_path_element {
        return None;
    }
    Some(QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: qicut_percent(translations[0], view_width),
        y_percent: qicut_percent(translations[1], view_height),
        width_percent: qicut_percent(scales[0] * 2.0, view_width),
        height_percent: qicut_percent(scales[1] * 2.0, view_height),
        rotation_deg: qicut_degrees_180(rotations[0]),
        feather_percent,
        corner_radii_percent: Some(corner_radii_percent),
        ..QiCutMask::default()
    })
}

fn qicut_svg_rounded_rect_transform(transform: &str) -> Option<([f64; 2], [f64; 1], [f64; 2])> {
    fn parse_function(transform: &mut &str, name: &str) -> Option<Vec<f64>> {
        *transform = transform.trim_start();
        let expression = transform.strip_prefix(name)?.strip_prefix('(')?;
        let end = expression.find(')')?;
        let values = expression[..end]
            .split_ascii_whitespace()
            .map(|value| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|number| number.is_finite())
            })
            .collect::<Option<Vec<_>>>()?;
        *transform = &expression[end + 1..];
        Some(values)
    }

    let mut remaining = transform;
    let translations = parse_function(&mut remaining, "translate")?;
    let rotations = parse_function(&mut remaining, "rotate")?;
    let scales = parse_function(&mut remaining, "scale")?;
    if !remaining.trim().is_empty()
        || translations.len() != 2
        || rotations.len() != 1
        || scales.len() != 2
    {
        return None;
    }
    Some((
        [translations[0], translations[1]],
        [rotations[0]],
        [scales[0], scales[1]],
    ))
}

fn qicut_parse_svg_path_mask(path: &str, view_width: f64, view_height: f64) -> Option<QiCutMask> {
    let transform = qicut_svg_attribute(path, "transform")?;
    let translations = qicut_transform_values(transform, "translate")?;
    let rotations = qicut_transform_values(transform, "rotate")?;
    let scales = qicut_transform_values(transform, "scale")?;
    if translations.len() != 2 || rotations.len() != 1 || scales.len() != 2 {
        return None;
    }
    let path_data = qicut_svg_attribute(path, "d")?;
    let shape = if path_data == qicut_openfilm_star_path() {
        QiCutMaskShape::Star
    } else if path_data == qicut_openfilm_heart_path() {
        QiCutMaskShape::Heart
    } else {
        return None;
    };
    Some(QiCutMask {
        shape,
        x_percent: qicut_percent(translations[0], view_width),
        y_percent: qicut_percent(translations[1], view_height),
        width_percent: qicut_percent(scales[0] * 2.0, view_width),
        height_percent: qicut_percent(scales[1] * 2.0, view_height),
        rotation_deg: qicut_degrees_180(rotations[0]),
        feather_percent: 0.0,
        feather_basis: QiCutMaskFeatherBasis::ShortSide,
        radius_percent: 0.0,
        corner_radii_percent: None,
        invert: false,
        ..QiCutMask::default()
    })
}

fn qicut_parse_svg_rect_mask(
    body: &str,
    rect: &str,
    view_width: f64,
    view_height: f64,
) -> Option<QiCutMask> {
    let transform = qicut_svg_attribute(rect, "transform")?;
    let translations = qicut_transform_values(transform, "translate")?;
    let rotations = qicut_transform_values(transform, "rotate")?;
    if translations.len() != 2 || rotations.len() != 1 {
        return None;
    }
    let x = qicut_svg_attribute(rect, "x")?.parse::<f64>().ok()?;
    let y = qicut_svg_attribute(rect, "y")?.parse::<f64>().ok()?;
    let width = qicut_svg_attribute(rect, "width")?.parse::<f64>().ok()?;
    let height = qicut_svg_attribute(rect, "height")?.parse::<f64>().ok()?;
    let radius = qicut_svg_attribute(rect, "rx")?.parse::<f64>().ok()?;
    if [x, y, width, height, radius]
        .into_iter()
        .any(|value| !value.is_finite())
        || width <= 0.0
        || height <= 0.0
        || (x + width / 2.0).abs() > 0.02
        || (y + height / 2.0).abs() > 0.02
    {
        return None;
    }
    let filter_reference = qicut_svg_attribute(rect, "filter");
    let filter_element = qicut_svg_element(body, "filter");
    let blur_sigma = filter_element.and_then(|filter| {
        qicut_svg_element(filter, "feGaussianBlur")
            .and_then(|blur| qicut_svg_attribute(blur, "stdDeviation"))
            .and_then(|value| value.parse::<f64>().ok())
    });
    if filter_reference.is_some() != blur_sigma.is_some() {
        return None;
    }
    let short_side = view_width.min(view_height) / 100.0;
    let feather = blur_sigma.unwrap_or(0.0) * 3.0 / short_side;
    Some(QiCutMask {
        shape: QiCutMaskShape::Rect,
        x_percent: qicut_percent(translations[0], view_width),
        y_percent: qicut_percent(translations[1], view_height),
        width_percent: qicut_percent(width, view_width),
        height_percent: qicut_percent(height, view_height),
        rotation_deg: qicut_degrees_180(rotations[0]),
        feather_percent: qicut_round(feather),
        feather_basis: QiCutMaskFeatherBasis::ShortSide,
        radius_percent: qicut_round(radius / short_side),
        corner_radii_percent: None,
        invert: false,
        ..QiCutMask::default()
    })
}

fn qicut_svg_element<'a>(body: &'a str, tag: &str) -> Option<&'a str> {
    let start = body.find(&format!("<{tag} "))?;
    let end = body[start..].find("/>")? + start + 2;
    Some(&body[start..end])
}

fn qicut_svg_attribute<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let bytes = element.as_bytes();
    let mut search_from = 0;
    while let Some(offset) = element[search_from..].find(name) {
        let start = search_from + offset;
        let before = start
            .checked_sub(1)
            .and_then(|index| bytes.get(index))
            .copied();
        let after = bytes.get(start + name.len()).copied();
        if before.is_some_and(|byte| byte.is_ascii_whitespace()) && after == Some(b'=') {
            let mut index = start + name.len() + 1;
            while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
                index += 1;
            }
            let quote = *bytes.get(index)?;
            if !matches!(quote, b'\'' | b'"') {
                return None;
            }
            index += 1;
            let value_start = index;
            while bytes.get(index).is_some_and(|byte| *byte != quote) {
                index += 1;
            }
            return element.get(value_start..index);
        }
        search_from = start + name.len();
    }
    None
}

fn qicut_transform_values(transform: &str, function: &str) -> Option<Vec<f64>> {
    let start = transform.find(&format!("{function}("))? + function.len() + 1;
    let end = transform[start..].find(')')? + start;
    transform[start..end]
        .split_ascii_whitespace()
        .map(|value| value.parse::<f64>().ok().filter(|value| value.is_finite()))
        .collect()
}

fn qicut_openfilm_star_path() -> String {
    let points = (0..10)
        .map(|index| {
            let angle = (-90.0 + f64::from(index) * 36.0).to_radians();
            let radius = if index % 2 == 0 { 1.0 } else { 0.382 };
            format!(
                "{} {}",
                qicut_format_svg_number(radius * angle.cos()),
                qicut_format_svg_number(radius * angle.sin())
            )
        })
        .collect::<Vec<_>>();
    format!("M{}Z", points.join("L"))
}

fn qicut_openfilm_heart_path() -> &'static str {
    "M0 1C-.55 .62 -1 .22 -1 -.32C-1 -.72 -.72 -1 -.45 -1C-.22 -1 -.06 -.86 0 -.68C.06 -.86 .22 -1 .45 -1C.72 -1 1 -.72 1 -.32C1 .22 .55 .62 0 1Z"
}

fn qicut_format_svg_number(value: f64) -> String {
    let rounded = qicut_round_to(value, 3);
    let value = format!("{rounded:.3}");
    value.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn qicut_css_function<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let value = value.trim();
    let open = value.find('(')?;
    if !value[..open].trim().eq_ignore_ascii_case(name) || !value.ends_with(')') {
        return None;
    }
    Some(&value[open + 1..value.len() - 1])
}

fn qicut_mask_direction(degrees: f64) -> (f64, f64) {
    let radians = degrees.to_radians();
    (radians.sin(), -radians.cos())
}

fn qicut_mask_line_length(units: QiCutMaskUnits, degrees: f64) -> f64 {
    let direction = qicut_mask_direction(degrees);
    (units.width * direction.0).abs() + (units.height * direction.1).abs()
}

fn qicut_point_along(units: QiCutMaskUnits, degrees: f64, distance: f64) -> (f64, f64) {
    let direction = qicut_mask_direction(degrees);
    let line_length = qicut_mask_line_length(units, degrees);
    let offset = distance - line_length / 2.0;
    (
        units.width / 2.0 + offset * direction.0,
        units.height / 2.0 + offset * direction.1,
    )
}

fn qicut_percent(value: f64, dimension: f64) -> f64 {
    qicut_round(value / dimension * 100.0)
}

fn qicut_round(value: f64) -> f64 {
    qicut_round_to(value, 2)
}

fn qicut_round_to(value: f64, digits: i32) -> f64 {
    let scale = 10_f64.powi(digits);
    let rounded = (value * scale).round() / scale;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn qicut_degrees_180(degrees: f64) -> f64 {
    let value = ((degrees + 180.0).rem_euclid(360.0)) - 180.0;
    if value == -180.0 {
        180.0
    } else {
        qicut_round(value)
    }
}

fn qicut_same_angle(left: f64, right: f64) -> bool {
    (qicut_degrees_180(left - right)).abs() < 0.05
}

//! Bounded CSS border parsing and SVG overlays for static OpenFilm title pages.

use super::qicut_openfilm_page_box::qicut_page_css_length;
use super::{qicut_page_color_to_native, qicut_page_css_space_tokens};
use qicut_project::QiCutCornerRadii;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmPageBorder {
    pub sides: [QiCutOpenFilmPageBorderSide; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmPageBorderSide {
    pub width_px: f64,
    pub color: String,
    pub style: QiCutOpenFilmPageBorderStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutOpenFilmPageBorderStyle {
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}

pub(super) fn qicut_page_parse_border(
    declarations: &[(String, String)],
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<Option<QiCutOpenFilmPageBorder>, String> {
    let initial_side = QiCutOpenFilmPageBorderSide {
        width_px: 3.0,
        color: qicut_page_color_to_native(current_color)
            .ok_or_else(|| "border currentColor could not be resolved".to_owned())?,
        style: QiCutOpenFilmPageBorderStyle::None,
    };
    let mut sides = std::array::from_fn(|_| initial_side.clone());
    let mut saw_border_declaration = false;

    for (property, value) in declarations {
        let property = property.to_ascii_lowercase();
        match property.as_str() {
            "border" => {
                saw_border_declaration = true;
                let border = qicut_page_parse_border_shorthand(
                    value,
                    font_size_px,
                    viewport_dimensions,
                    current_color,
                )?;
                sides = std::array::from_fn(|_| border.clone());
            }
            "border-width" => {
                saw_border_declaration = true;
                for (side, width) in sides.iter_mut().zip(qicut_page_parse_border_widths(
                    value,
                    font_size_px,
                    viewport_dimensions,
                )?) {
                    side.width_px = width;
                }
            }
            "border-style" => {
                saw_border_declaration = true;
                for (side, style) in sides.iter_mut().zip(qicut_page_parse_border_styles(value)?) {
                    side.style = style;
                }
            }
            "border-color" => {
                saw_border_declaration = true;
                for (side, color) in sides
                    .iter_mut()
                    .zip(qicut_page_parse_border_colors(value, current_color)?)
                {
                    side.color = color;
                }
            }
            "border-top" | "border-right" | "border-bottom" | "border-left" => {
                saw_border_declaration = true;
                let index = qicut_page_border_side_index(&property).expect("known side property");
                sides[index] = qicut_page_parse_border_shorthand(
                    value,
                    font_size_px,
                    viewport_dimensions,
                    current_color,
                )?;
            }
            "border-top-width"
            | "border-right-width"
            | "border-bottom-width"
            | "border-left-width" => {
                saw_border_declaration = true;
                let index = qicut_page_border_side_index(&property).expect("known side property");
                sides[index].width_px =
                    qicut_page_parse_single_border_width(value, font_size_px, viewport_dimensions)?;
            }
            "border-top-style"
            | "border-right-style"
            | "border-bottom-style"
            | "border-left-style" => {
                saw_border_declaration = true;
                let index = qicut_page_border_side_index(&property).expect("known side property");
                sides[index].style = qicut_page_parse_single_border_style(value)?;
            }
            "border-top-color"
            | "border-right-color"
            | "border-bottom-color"
            | "border-left-color" => {
                saw_border_declaration = true;
                let index = qicut_page_border_side_index(&property).expect("known side property");
                sides[index].color = qicut_page_parse_single_border_color(value, current_color)?;
            }
            "border-radius"
            | "border-top-left-radius"
            | "border-top-right-radius"
            | "border-bottom-right-radius"
            | "border-bottom-left-radius" => {}
            property if property.starts_with("border-") => {
                return Err(format!("unsupported border declaration ({property})"));
            }
            _ => {}
        }
    }

    if !saw_border_declaration || !sides.iter().any(qicut_page_border_side_is_visible) {
        return Ok(None);
    }
    Ok(Some(QiCutOpenFilmPageBorder { sides }))
}

fn qicut_page_parse_border_shorthand(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<QiCutOpenFilmPageBorderSide, String> {
    let mut state = QiCutOpenFilmPageBorderSide {
        width_px: 3.0,
        color: qicut_page_color_to_native(current_color)
            .ok_or_else(|| "border currentColor could not be resolved".to_owned())?,
        style: QiCutOpenFilmPageBorderStyle::None,
    };
    let tokens = qicut_page_css_space_tokens(value);
    if tokens.is_empty() || tokens.len() > 3 {
        return Err(
            "border shorthand requires one width, one supported style, and one color at most"
                .to_owned(),
        );
    }
    let mut has_width = false;
    let mut has_style = false;
    let mut has_color = false;
    for token in tokens {
        if let Some(width) =
            qicut_page_parse_border_width_token(token, font_size_px, viewport_dimensions)?
        {
            if has_width {
                return Err("border shorthand can only specify one uniform width".to_owned());
            }
            state.width_px = width;
            has_width = true;
        } else if let Some(style) = qicut_page_border_style(token) {
            if has_style {
                return Err("border shorthand can only specify one style".to_owned());
            }
            state.style = style;
            has_style = true;
        } else if !has_color {
            state.color = qicut_page_parse_single_border_color(token, current_color)?;
            has_color = true;
        } else {
            return Err(
                "border shorthand contains an unsupported or repeated component".to_owned(),
            );
        }
    }
    Ok(state)
}

fn qicut_page_parse_border_widths(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<[f64; 4], String> {
    let tokens = qicut_page_css_space_tokens(value);
    qicut_page_expand_border_quad(&tokens, "border-width", |token| {
        qicut_page_parse_border_width_token(token, font_size_px, viewport_dimensions)?.ok_or_else(
            || "border-width must be a nonnegative CSS length or thin, medium, or thick".to_owned(),
        )
    })
}

fn qicut_page_parse_single_border_width(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    qicut_page_parse_border_width_token(value, font_size_px, viewport_dimensions)?.ok_or_else(
        || "border width must be a nonnegative CSS length or thin, medium, or thick".to_owned(),
    )
}

fn qicut_page_expand_border_quad<T: Clone>(
    tokens: &[&str],
    property: &str,
    mut parse: impl FnMut(&str) -> Result<T, String>,
) -> Result<[T; 4], String> {
    if !(1..=4).contains(&tokens.len()) {
        return Err(format!("{property} requires one to four values"));
    }
    let values = tokens
        .iter()
        .map(|token| parse(token))
        .collect::<Result<Vec<_>, _>>()?;
    match values.as_slice() {
        [all] => Ok(std::array::from_fn(|_| all.clone())),
        [vertical, horizontal] => Ok([
            vertical.clone(),
            horizontal.clone(),
            vertical.clone(),
            horizontal.clone(),
        ]),
        [top, horizontal, bottom] => Ok([
            top.clone(),
            horizontal.clone(),
            bottom.clone(),
            horizontal.clone(),
        ]),
        [top, right, bottom, left] => {
            Ok([top.clone(), right.clone(), bottom.clone(), left.clone()])
        }
        _ => unreachable!("border quad length was checked"),
    }
}

fn qicut_page_parse_border_width_token(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<Option<f64>, String> {
    let value = value.trim();
    let keyword_width = if value.eq_ignore_ascii_case("thin") {
        Some(1.0)
    } else if value.eq_ignore_ascii_case("medium") {
        Some(3.0)
    } else if value.eq_ignore_ascii_case("thick") {
        Some(5.0)
    } else {
        None
    };
    let width_px = if let Some(width_px) = keyword_width {
        width_px
    } else {
        if value.ends_with('%') {
            return Err("border widths cannot be percentages".to_owned());
        }
        let starts_numeric = value
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.'));
        let is_length =
            value == "0" || starts_numeric || value.to_ascii_lowercase().starts_with("calc(");
        if !is_length {
            return Ok(None);
        }
        qicut_page_css_length(
            value,
            viewport_dimensions.0,
            viewport_dimensions,
            font_size_px,
        )
        .map_err(|message| format!("border width is not a supported CSS length: {message}"))?
    };
    if !width_px.is_finite() || !(0.0..=512.0).contains(&width_px) {
        return Err("border width must resolve to 0 through 512 px".to_owned());
    }
    Ok(Some(width_px))
}

fn qicut_page_parse_border_styles(
    value: &str,
) -> Result<[QiCutOpenFilmPageBorderStyle; 4], String> {
    let tokens = qicut_page_css_space_tokens(value);
    qicut_page_expand_border_quad(
        &tokens,
        "border-style",
        qicut_page_parse_single_border_style,
    )
}

fn qicut_page_parse_single_border_style(
    value: &str,
) -> Result<QiCutOpenFilmPageBorderStyle, String> {
    qicut_page_border_style(value).ok_or_else(|| {
        "border-style supports solid, dashed, dotted, double, none, or hidden".to_owned()
    })
}

fn qicut_page_border_style(value: &str) -> Option<QiCutOpenFilmPageBorderStyle> {
    if value.eq_ignore_ascii_case("solid") {
        Some(QiCutOpenFilmPageBorderStyle::Solid)
    } else if value.eq_ignore_ascii_case("dashed") {
        Some(QiCutOpenFilmPageBorderStyle::Dashed)
    } else if value.eq_ignore_ascii_case("dotted") {
        Some(QiCutOpenFilmPageBorderStyle::Dotted)
    } else if value.eq_ignore_ascii_case("double") {
        Some(QiCutOpenFilmPageBorderStyle::Double)
    } else if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("hidden") {
        Some(QiCutOpenFilmPageBorderStyle::None)
    } else {
        None
    }
}

fn qicut_page_parse_border_colors(value: &str, current_color: &str) -> Result<[String; 4], String> {
    let tokens = qicut_page_css_space_tokens(value);
    qicut_page_expand_border_quad(&tokens, "border-color", |token| {
        qicut_page_parse_single_border_color(token, current_color)
    })
}

fn qicut_page_parse_single_border_color(
    token: &str,
    current_color: &str,
) -> Result<String, String> {
    let color = if token.eq_ignore_ascii_case("currentcolor") {
        current_color
    } else {
        token
    };
    qicut_page_color_to_native(color)
        .ok_or_else(|| "border color must be a supported CSS color".to_owned())
}

fn qicut_page_border_side_index(property: &str) -> Option<usize> {
    match property.strip_prefix("border-")?.split('-').next()? {
        "top" => Some(0),
        "right" => Some(1),
        "bottom" => Some(2),
        "left" => Some(3),
        _ => None,
    }
}

fn qicut_page_border_side_is_visible(side: &QiCutOpenFilmPageBorderSide) -> bool {
    side.width_px > 0.0 && side.style != QiCutOpenFilmPageBorderStyle::None
}

pub(super) fn qicut_page_has_border_declaration(property: &str) -> bool {
    property == "border"
        || (property.starts_with("border-")
            && !matches!(
                property,
                "border-radius"
                    | "border-top-left-radius"
                    | "border-top-right-radius"
                    | "border-bottom-right-radius"
                    | "border-bottom-left-radius"
            ))
}

pub(super) fn qicut_page_border_svg(
    width_px: u32,
    height_px: u32,
    radii: Option<QiCutCornerRadii>,
    border: &QiCutOpenFilmPageBorder,
) -> Result<String, String> {
    let first = &border.sides[0];
    if border.sides.iter().all(|side| side == first) {
        return qicut_page_uniform_border_svg(width_px, height_px, radii, first);
    }

    let width = f64::from(width_px);
    let height = f64::from(height_px);
    let effective_widths: [f64; 4] = std::array::from_fn(|index| {
        let side = &border.sides[index];
        if qicut_page_border_side_is_visible(side) {
            side.width_px
        } else {
            0.0
        }
    });
    for (index, _) in border.sides.iter().enumerate() {
        if !effective_widths[index].is_finite() || !(0.0..=512.0).contains(&effective_widths[index])
        {
            return Err("border width must resolve to 0 through 512 px".to_owned());
        }
        let max_width = if index % 2 == 0 { height } else { width };
        if effective_widths[index] >= max_width {
            return Err("border width must be smaller than the resolved layer edge".to_owned());
        }
    }
    if effective_widths[1] + effective_widths[3] >= width
        || effective_widths[0] + effective_widths[2] >= height
    {
        return Err("opposing border widths cannot consume the resolved layer box".to_owned());
    }

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"{width_px}\" height=\"{height_px}\" viewBox=\"0 0 {width_px} {height_px}\">"
    );
    for (index, side) in border.sides.iter().enumerate() {
        if !qicut_page_border_side_is_visible(side) {
            continue;
        }
        match side.style {
            QiCutOpenFilmPageBorderStyle::None => {}
            QiCutOpenFilmPageBorderStyle::Solid => qicut_page_append_border_path(
                &mut svg,
                &qicut_page_border_edge_path(width, height, &effective_widths, index, 0.5),
                side.width_px,
                &side.color,
                None,
                false,
            ),
            QiCutOpenFilmPageBorderStyle::Dashed => qicut_page_append_border_path(
                &mut svg,
                &qicut_page_border_edge_path(width, height, &effective_widths, index, 0.5),
                side.width_px,
                &side.color,
                Some((side.width_px * 3.0, side.width_px * 2.0)),
                false,
            ),
            QiCutOpenFilmPageBorderStyle::Dotted => qicut_page_append_border_path(
                &mut svg,
                &qicut_page_border_edge_path(width, height, &effective_widths, index, 0.5),
                side.width_px,
                &side.color,
                Some((0.0, side.width_px * 2.0)),
                true,
            ),
            QiCutOpenFilmPageBorderStyle::Double => {
                let line_width = side.width_px / 3.0;
                for rail in [1.0 / 6.0, 5.0 / 6.0] {
                    qicut_page_append_border_path(
                        &mut svg,
                        &qicut_page_border_edge_path(width, height, &effective_widths, index, rail),
                        line_width,
                        &side.color,
                        None,
                        false,
                    );
                }
            }
        }
    }
    svg.push_str("</svg>");
    Ok(svg)
}

fn qicut_page_border_edge_path(
    width: f64,
    height: f64,
    effective_widths: &[f64],
    index: usize,
    rail: f64,
) -> String {
    let top_width = effective_widths[0];
    let right_width = effective_widths[1];
    let bottom_width = effective_widths[2];
    let left_width = effective_widths[3];
    let (x1, y1, x2, y2) = match index {
        0 => (
            left_width / 2.0,
            top_width * rail,
            width - right_width / 2.0,
            top_width * rail,
        ),
        1 => (
            width - right_width * rail,
            top_width / 2.0,
            width - right_width * rail,
            height - bottom_width / 2.0,
        ),
        2 => (
            width - right_width / 2.0,
            height - bottom_width * rail,
            left_width / 2.0,
            height - bottom_width * rail,
        ),
        3 => (
            left_width * rail,
            height - bottom_width / 2.0,
            left_width * rail,
            top_width / 2.0,
        ),
        _ => unreachable!("border side index is in the four-side range"),
    };
    if index.is_multiple_of(2) {
        format!(
            "M {} {} H {}",
            qicut_page_border_number(x1),
            qicut_page_border_number(y1),
            qicut_page_border_number(x2),
        )
    } else {
        format!(
            "M {} {} V {}",
            qicut_page_border_number(x1),
            qicut_page_border_number(y1),
            qicut_page_border_number(y2),
        )
    }
}

fn qicut_page_uniform_border_svg(
    width_px: u32,
    height_px: u32,
    radii: Option<QiCutCornerRadii>,
    border: &QiCutOpenFilmPageBorderSide,
) -> Result<String, String> {
    let width = f64::from(width_px);
    let height = f64::from(height_px);
    let stroke_width = border.width_px;
    if !stroke_width.is_finite() || stroke_width <= 0.0 || stroke_width >= width.min(height) {
        return Err(
            "border width must be positive and smaller than the resolved layer box".to_owned(),
        );
    }
    let inset = stroke_width / 2.0;
    let radius_px = |x_percent: f64, y_percent: f64| {
        (
            (x_percent.clamp(0.0, 100.0) * width / 100.0 - inset).max(0.0),
            (y_percent.clamp(0.0, 100.0) * height / 100.0 - inset).max(0.0),
        )
    };
    let radii = radii.unwrap_or_default();
    let top_left = radius_px(radii.top_left.x_percent, radii.top_left.y_percent);
    let top_right = radius_px(radii.top_right.x_percent, radii.top_right.y_percent);
    let bottom_right = radius_px(radii.bottom_right.x_percent, radii.bottom_right.y_percent);
    let bottom_left = radius_px(radii.bottom_left.x_percent, radii.bottom_left.y_percent);
    let left = inset;
    let top = inset;
    let right = width - inset;
    let bottom = height - inset;
    let d = format!(
        "M {} {} H {} Q {} {} {} {} V {} Q {} {} {} {} H {} Q {} {} {} {} V {} Q {} {} {} {} Z",
        qicut_page_border_number(left + top_left.0),
        qicut_page_border_number(top),
        qicut_page_border_number(right - top_right.0),
        qicut_page_border_number(right),
        qicut_page_border_number(top),
        qicut_page_border_number(right),
        qicut_page_border_number(top + top_right.1),
        qicut_page_border_number(bottom - bottom_right.1),
        qicut_page_border_number(right),
        qicut_page_border_number(bottom),
        qicut_page_border_number(right - bottom_right.0),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left + bottom_left.0),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left),
        qicut_page_border_number(top + top_left.1),
        qicut_page_border_number(left),
        qicut_page_border_number(top),
        qicut_page_border_number(left + top_left.0),
        qicut_page_border_number(top),
    );
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" width=\"{width_px}\" height=\"{height_px}\" viewBox=\"0 0 {width_px} {height_px}\">"
    );
    match border.style {
        QiCutOpenFilmPageBorderStyle::None => {}
        QiCutOpenFilmPageBorderStyle::Solid => {
            qicut_page_append_border_path(
                &mut svg,
                &d,
                border.width_px,
                &border.color,
                None,
                false,
            );
        }
        QiCutOpenFilmPageBorderStyle::Dashed => {
            qicut_page_append_border_path(
                &mut svg,
                &d,
                border.width_px,
                &border.color,
                Some((border.width_px * 3.0, border.width_px * 2.0)),
                false,
            );
        }
        QiCutOpenFilmPageBorderStyle::Dotted => {
            qicut_page_append_border_path(
                &mut svg,
                &d,
                border.width_px,
                &border.color,
                Some((0.0, border.width_px * 2.0)),
                true,
            );
        }
        QiCutOpenFilmPageBorderStyle::Double => {
            let line_width = border.width_px / 3.0;
            let outer_d = qicut_page_border_path_for_inset(width, height, line_width / 2.0, radii);
            let inner_d = qicut_page_border_path_for_inset(
                width,
                height,
                border.width_px - line_width / 2.0,
                radii,
            );
            qicut_page_append_border_path(
                &mut svg,
                &outer_d,
                line_width,
                &border.color,
                None,
                false,
            );
            qicut_page_append_border_path(
                &mut svg,
                &inner_d,
                line_width,
                &border.color,
                None,
                false,
            );
        }
    }
    svg.push_str("</svg>");
    Ok(svg)
}

fn qicut_page_border_path_for_inset(
    width: f64,
    height: f64,
    inset: f64,
    radii: QiCutCornerRadii,
) -> String {
    let radius_px = |x_percent: f64, y_percent: f64| {
        (
            (x_percent.clamp(0.0, 100.0) * width / 100.0 - inset).max(0.0),
            (y_percent.clamp(0.0, 100.0) * height / 100.0 - inset).max(0.0),
        )
    };
    let top_left = radius_px(radii.top_left.x_percent, radii.top_left.y_percent);
    let top_right = radius_px(radii.top_right.x_percent, radii.top_right.y_percent);
    let bottom_right = radius_px(radii.bottom_right.x_percent, radii.bottom_right.y_percent);
    let bottom_left = radius_px(radii.bottom_left.x_percent, radii.bottom_left.y_percent);
    let left = inset;
    let top = inset;
    let right = width - inset;
    let bottom = height - inset;
    format!(
        "M {} {} H {} Q {} {} {} {} V {} Q {} {} {} {} H {} Q {} {} {} {} V {} Q {} {} {} {} Z",
        qicut_page_border_number(left + top_left.0),
        qicut_page_border_number(top),
        qicut_page_border_number(right - top_right.0),
        qicut_page_border_number(right),
        qicut_page_border_number(top),
        qicut_page_border_number(right),
        qicut_page_border_number(top + top_right.1),
        qicut_page_border_number(bottom - bottom_right.1),
        qicut_page_border_number(right),
        qicut_page_border_number(bottom),
        qicut_page_border_number(right - bottom_right.0),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left + bottom_left.0),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left),
        qicut_page_border_number(bottom),
        qicut_page_border_number(left),
        qicut_page_border_number(top + top_left.1),
        qicut_page_border_number(left),
        qicut_page_border_number(top),
        qicut_page_border_number(left + top_left.0),
        qicut_page_border_number(top),
    )
}

fn qicut_page_append_border_path(
    svg: &mut String,
    path: &str,
    width_px: f64,
    color: &str,
    dash: Option<(f64, f64)>,
    round_cap: bool,
) {
    svg.push_str(&format!(
        "<path d=\"{path}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
        qicut_page_border_number(width_px),
    ));
    if let Some((dash, gap)) = dash {
        svg.push_str(&format!(
            " stroke-dasharray=\"{} {}\"",
            qicut_page_border_number(dash),
            qicut_page_border_number(gap),
        ));
    }
    if round_cap {
        svg.push_str(" stroke-linecap=\"round\"");
    }
    svg.push_str("/>");
}

fn qicut_page_border_number(value: f64) -> String {
    let mut value = format!("{value:.3}");
    while value.contains('.') && value.ends_with('0') {
        value.pop();
    }
    if value.ends_with('.') {
        value.pop();
    }
    if value == "-0" { "0".to_owned() } else { value }
}

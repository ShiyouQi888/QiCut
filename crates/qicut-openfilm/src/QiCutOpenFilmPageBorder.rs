//! Bounded CSS border parsing and SVG overlays for static OpenFilm title pages.

use super::qicut_openfilm_page_box::qicut_page_css_length;
use super::{qicut_page_color_to_native, qicut_page_css_space_tokens};
use qicut_project::QiCutCornerRadii;

#[derive(Clone, Debug)]
pub(super) struct QiCutOpenFilmPageBorder {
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

#[derive(Clone)]
struct QiCutOpenFilmPageBorderState {
    width_px: f64,
    color: String,
    style: QiCutOpenFilmPageBorderStyle,
}

pub(super) fn qicut_page_parse_border(
    declarations: &[(String, String)],
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<Option<QiCutOpenFilmPageBorder>, String> {
    let mut state = QiCutOpenFilmPageBorderState {
        width_px: 3.0,
        color: qicut_page_color_to_native(current_color)
            .ok_or_else(|| "border currentColor could not be resolved".to_owned())?,
        style: QiCutOpenFilmPageBorderStyle::None,
    };
    let mut saw_border_declaration = false;

    for (property, value) in declarations {
        match property.to_ascii_lowercase().as_str() {
            "border" => {
                saw_border_declaration = true;
                state = qicut_page_parse_border_shorthand(
                    value,
                    font_size_px,
                    viewport_dimensions,
                    current_color,
                )?;
            }
            "border-width" => {
                saw_border_declaration = true;
                state.width_px =
                    qicut_page_parse_border_width(value, font_size_px, viewport_dimensions)?;
            }
            "border-style" => {
                saw_border_declaration = true;
                state.style = qicut_page_parse_border_style(value)?;
            }
            "border-color" => {
                saw_border_declaration = true;
                state.color = qicut_page_parse_border_color(value, current_color)?;
            }
            property if property.starts_with("border-") && property != "border-radius" => {
                return Err(format!(
                    "per-edge and border-image declarations are outside the uniform border subset ({property})"
                ));
            }
            _ => {}
        }
    }

    if !saw_border_declaration
        || state.width_px <= 0.0
        || state.style == QiCutOpenFilmPageBorderStyle::None
    {
        return Ok(None);
    }
    Ok(Some(QiCutOpenFilmPageBorder {
        width_px: state.width_px,
        color: state.color,
        style: state.style,
    }))
}

fn qicut_page_parse_border_shorthand(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
    current_color: &str,
) -> Result<QiCutOpenFilmPageBorderState, String> {
    let mut state = QiCutOpenFilmPageBorderState {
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
            state.color = qicut_page_parse_border_color(token, current_color)?;
            has_color = true;
        } else {
            return Err(
                "border shorthand contains an unsupported or repeated component".to_owned(),
            );
        }
    }
    Ok(state)
}

fn qicut_page_parse_border_width(
    value: &str,
    font_size_px: f64,
    viewport_dimensions: (u32, u32),
) -> Result<f64, String> {
    let tokens = qicut_page_css_space_tokens(value);
    let [token] = tokens.as_slice() else {
        return Err("border-width supports one uniform edge width".to_owned());
    };
    qicut_page_parse_border_width_token(token, font_size_px, viewport_dimensions)?.ok_or_else(
        || "border-width must be a nonnegative CSS length or thin, medium, or thick".to_owned(),
    )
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

fn qicut_page_parse_border_style(value: &str) -> Result<QiCutOpenFilmPageBorderStyle, String> {
    let tokens = qicut_page_css_space_tokens(value);
    let [token] = tokens.as_slice() else {
        return Err("border-style supports one uniform edge style".to_owned());
    };
    qicut_page_border_style(token).ok_or_else(|| {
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

fn qicut_page_parse_border_color(value: &str, current_color: &str) -> Result<String, String> {
    let tokens = qicut_page_css_space_tokens(value);
    let [token] = tokens.as_slice() else {
        return Err("border-color supports one uniform edge color".to_owned());
    };
    let color = if token.eq_ignore_ascii_case("currentcolor") {
        current_color
    } else {
        token
    };
    qicut_page_color_to_native(color)
        .ok_or_else(|| "border color must be a supported CSS color".to_owned())
}

pub(super) fn qicut_page_border_svg(
    width_px: u32,
    height_px: u32,
    radii: Option<QiCutCornerRadii>,
    border: &QiCutOpenFilmPageBorder,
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

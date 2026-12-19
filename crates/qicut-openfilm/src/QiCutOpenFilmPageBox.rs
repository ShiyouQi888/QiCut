//! Resolve the supported fixed-canvas CSS box subset for editable page layers.

use super::{
    QiCutOpenFilmElement, QiCutOpenFilmNode, qicut_page_css_value, qicut_parse_css_dimension,
};

pub(super) fn qicut_page_containing_dimensions(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
) -> (u32, u32) {
    if qicut_page_css_value(&styles[index], "position")
        .is_some_and(|p| p.eq_ignore_ascii_case("fixed"))
    {
        return viewport;
    }
    let mut parent = nodes[index].parent;
    while let Some(i) = parent {
        let style = &styles[i];
        if qicut_page_css_value(style, "position")
            .is_some_and(|p| !p.eq_ignore_ascii_case("static"))
        {
            let width = qicut_page_css_value(style, "width")
                .and_then(|v| qicut_parse_css_dimension(v).ok());
            let height = qicut_page_css_value(style, "height")
                .and_then(|v| qicut_parse_css_dimension(v).ok());
            return (width.unwrap_or(viewport.0), height.unwrap_or(viewport.1));
        }
        parent = nodes[i].parent;
    }
    viewport
}

pub(super) fn qicut_page_resolve_box(
    element: &QiCutOpenFilmElement,
    style: &[(String, String)],
    containing: (u32, u32),
    font_size: f64,
    text: Option<&str>,
    viewport: (u32, u32),
) -> Result<(f64, f64, u32, u32), String> {
    let intrinsic_svg = if element.tag == "svg" {
        let view_box = element.attrs.get("viewbox").and_then(|v| {
            let values = v
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            if let [_, _, w, h] = values.as_slice() {
                Some((*w, *h))
            } else {
                None
            }
        });
        Some((
            element
                .attrs
                .get("width")
                .map(String::as_str)
                .or(view_box.map(|v| v.0))
                .and_then(|v| qicut_parse_css_dimension(v).ok()),
            element
                .attrs
                .get("height")
                .map(String::as_str)
                .or(view_box.map(|v| v.1))
                .and_then(|v| qicut_parse_css_dimension(v).ok()),
        ))
    } else {
        None
    };
    // Text without an explicit box uses a conservative line box. Its editable text
    // remains available for adjustment when a platform font has different metrics.
    let text_box = text.map(|text| {
        let spacing = qicut_page_css_value(style, "letter-spacing")
            .and_then(|value| qicut_page_css_length(value, containing.0, viewport, font_size).ok())
            .unwrap_or(0.0);
        let width = text
            .lines()
            .map(|line| {
                line.chars()
                    .map(|c| {
                        if c.is_ascii_whitespace() {
                            0.33
                        } else if c.is_ascii_digit() {
                            0.62
                        } else if c.is_ascii_punctuation() {
                            0.42
                        } else if c.is_ascii() {
                            0.72
                        } else {
                            1.0
                        }
                    })
                    .sum::<f64>()
                    * font_size
                    + line.chars().count() as f64 * spacing
            })
            .fold(1.0_f64, f64::max);
        let height = font_size * 1.2 * text.lines().count().max(1) as f64;
        (
            width.ceil().clamp(1.0, 16384.0) as u32,
            height.ceil().clamp(1.0, 16384.0) as u32,
        )
    });
    let dimension = |name: &str,
                     reference: u32,
                     intrinsic: Option<u32>,
                     fallback: Option<u32>|
     -> Result<u32, String> {
        match qicut_page_css_value(style, name) {
            Some(value) if !value.eq_ignore_ascii_case("auto") => {
                let pixels = qicut_page_css_length(value, reference, viewport, font_size)?;
                if !(1.0..=16_384.0).contains(&pixels) {
                    return Err(format!("page {name} must resolve to 1 through 16384 px"));
                }
                Ok(pixels.round() as u32)
            }
            _ => intrinsic
                .or(fallback)
                .ok_or_else(|| format!("page node is missing a supported {name}")),
        }
    };
    let stretch = |size: &str, start: &str, end: &str, total: u32| -> Option<u32> {
        if qicut_page_css_value(style, size).is_some_and(|v| !v.eq_ignore_ascii_case("auto")) {
            return None;
        }
        let a = qicut_page_position_value(style, start)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
            .and_then(|value| qicut_page_css_length(&value, total, viewport, font_size).ok())?;
        let b = qicut_page_position_value(style, end)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
            .and_then(|value| qicut_page_css_length(&value, total, viewport, font_size).ok())?;
        let size = f64::from(total) - a - b;
        (1.0..=16_384.0)
            .contains(&size)
            .then_some(size.round() as u32)
    };
    let width = dimension(
        "width",
        containing.0,
        intrinsic_svg.and_then(|v| v.0),
        stretch("width", "left", "right", containing.0).or(text_box.map(|v| v.0)),
    )?;
    let height = dimension(
        "height",
        containing.1,
        intrinsic_svg.and_then(|v| v.1),
        stretch("height", "top", "bottom", containing.1).or(text_box.map(|v| v.1)),
    )?;
    let coordinate = |start: &str, end: &str, total: u32, size: u32| -> Result<f64, String> {
        if let Some(value) = qicut_page_position_value(style, start)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
        {
            qicut_page_css_length(&value, total, viewport, font_size)
        } else if let Some(value) = qicut_page_position_value(style, end)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
        {
            Ok(f64::from(total)
                - f64::from(size)
                - qicut_page_css_length(&value, total, viewport, font_size)?)
        } else {
            Err(format!("page node is missing a supported {start} or {end}"))
        }
    };
    let margin_left = qicut_page_margin_value(style, "left")
        .map(|value| qicut_page_css_length(&value, containing.0, viewport, font_size))
        .transpose()?
        .unwrap_or(0.0);
    let margin_top = qicut_page_margin_value(style, "top")
        .map(|value| qicut_page_css_length(&value, containing.0, viewport, font_size))
        .transpose()?
        .unwrap_or(0.0);
    Ok((
        coordinate("left", "right", containing.0, width)? + margin_left,
        coordinate("top", "bottom", containing.1, height)? + margin_top,
        width,
        height,
    ))
}

pub(super) fn qicut_page_css_length(
    value: &str,
    percentage_reference_px: u32,
    viewport: (u32, u32),
    font_size_px: f64,
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let (number, scale) = if let Some(number) = value.strip_suffix("vmin") {
        (number, f64::from(viewport.0.min(viewport.1)) / 100.0)
    } else if let Some(number) = value.strip_suffix("vmax") {
        (number, f64::from(viewport.0.max(viewport.1)) / 100.0)
    } else if let Some(number) = value.strip_suffix("vw") {
        (number, f64::from(viewport.0) / 100.0)
    } else if let Some(number) = value.strip_suffix("vh") {
        (number, f64::from(viewport.1) / 100.0)
    } else if let Some(number) = value.strip_suffix("rem") {
        (number, 16.0)
    } else if let Some(number) = value.strip_suffix("em") {
        (number, font_size_px)
    } else if let Some(number) = value.strip_suffix("px") {
        (number, 1.0)
    } else if let Some(number) = value.strip_suffix("pt") {
        (number, 96.0 / 72.0)
    } else if let Some(number) = value.strip_suffix("pc") {
        (number, 16.0)
    } else if let Some(number) = value.strip_suffix("in") {
        (number, 96.0)
    } else if let Some(number) = value.strip_suffix("cm") {
        (number, 96.0 / 2.54)
    } else if let Some(number) = value.strip_suffix("mm") {
        (number, 96.0 / 25.4)
    } else if let Some(number) = value.strip_suffix("q") {
        (number, 96.0 / 101.6)
    } else if let Some(number) = value.strip_suffix('%') {
        (number, f64::from(percentage_reference_px) / 100.0)
    } else {
        (value.as_str(), 1.0)
    };
    let length = number
        .trim()
        .parse::<f64>()
        .map_err(|_| "expected a supported CSS length".to_owned())?
        * scale;
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("resolved CSS length is outside the supported range".to_owned());
    }
    Ok(length)
}

pub(super) fn qicut_page_position_value(style: &[(String, String)], edge: &str) -> Option<String> {
    if let Some(value) = qicut_page_css_value(style, edge) {
        return Some(value.to_owned());
    }
    let index = match edge {
        "top" => 0,
        "right" => 1,
        "bottom" => 2,
        "left" => 3,
        _ => return None,
    };
    let values = qicut_page_css_value(style, "inset")?
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    let expanded = match values.as_slice() {
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return None,
    };
    Some(expanded[index].to_owned())
}

pub(super) fn qicut_page_margin_value(style: &[(String, String)], edge: &str) -> Option<String> {
    if let Some(value) = qicut_page_css_value(style, &format!("margin-{edge}")) {
        return Some(value.to_owned());
    }
    let values = qicut_page_css_value(style, "margin")?
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    let expanded = match values.as_slice() {
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return None,
    };
    let index = match edge {
        "top" => 0,
        "right" => 1,
        "bottom" => 2,
        "left" => 3,
        _ => return None,
    };
    (expanded[index] != "auto").then(|| expanded[index].to_owned())
}

//! Resolve the supported fixed-canvas CSS box subset for editable page layers.

use super::{
    QiCutOpenFilmElement, QiCutOpenFilmNode, qicut_page_css_value, qicut_parse_css_dimension,
    qicut_parse_css_length,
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
            .and_then(|v| {
                if let Some(em) = v.strip_suffix("em") {
                    em.parse::<f64>().ok().map(|n| n * font_size)
                } else {
                    qicut_parse_css_length(v).ok()
                }
            })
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
    let dimension =
        |name: &str, intrinsic: Option<u32>, fallback: Option<u32>| -> Result<u32, String> {
            match qicut_page_css_value(style, name) {
                Some(v) if !v.eq_ignore_ascii_case("auto") => qicut_parse_css_dimension(v),
                _ => intrinsic
                    .or(fallback)
                    .ok_or_else(|| format!("page node is missing a supported {name}")),
            }
        };
    let stretch = |size: &str, start: &str, end: &str, total: u32| -> Option<u32> {
        if qicut_page_css_value(style, size).is_some_and(|v| !v.eq_ignore_ascii_case("auto")) {
            return None;
        }
        let a = qicut_page_css_value(style, start).and_then(|v| qicut_parse_css_length(v).ok())?;
        let b = qicut_page_css_value(style, end).and_then(|v| qicut_parse_css_length(v).ok())?;
        let size = f64::from(total) - a - b;
        (1.0..=16_384.0)
            .contains(&size)
            .then_some(size.round() as u32)
    };
    let width = dimension(
        "width",
        intrinsic_svg.and_then(|v| v.0),
        stretch("width", "left", "right", containing.0).or(text_box.map(|v| v.0)),
    )?;
    let height = dimension(
        "height",
        intrinsic_svg.and_then(|v| v.1),
        stretch("height", "top", "bottom", containing.1).or(text_box.map(|v| v.1)),
    )?;
    let coordinate = |start: &str, end: &str, total: u32, size: u32| -> Result<f64, String> {
        if let Some(value) =
            qicut_page_css_value(style, start).filter(|v| !v.eq_ignore_ascii_case("auto"))
        {
            qicut_parse_css_length(value)
        } else if let Some(value) =
            qicut_page_css_value(style, end).filter(|v| !v.eq_ignore_ascii_case("auto"))
        {
            Ok(f64::from(total) - f64::from(size) - qicut_parse_css_length(value)?)
        } else {
            Err(format!("page node is missing a supported {start} or {end}"))
        }
    };
    Ok((
        coordinate("left", "right", containing.0, width)?,
        coordinate("top", "bottom", containing.1, height)?,
        width,
        height,
    ))
}

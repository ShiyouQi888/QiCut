//! Resolve the supported fixed-canvas CSS box subset for editable page layers.

use super::{
    QiCutOpenFilmElement, QiCutOpenFilmNode, qicut_page_css_space_tokens, qicut_page_css_value,
    qicut_parse_css_dimension,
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
    let padding = super::qicut_openfilm_page_layout::qicut_page_padding(
        style,
        font_size,
        viewport,
        containing.0,
    )?;
    let horizontal_padding = padding[1] + padding[3];
    let vertical_padding = padding[0] + padding[2];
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
            (width + horizontal_padding).ceil().clamp(1.0, 16384.0) as u32,
            (height + vertical_padding).ceil().clamp(1.0, 16384.0) as u32,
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
                let padding = match name {
                    "width" => horizontal_padding,
                    "height" => vertical_padding,
                    _ => 0.0,
                };
                let pixels = qicut_page_css_box_dimension(style, pixels, padding)?;
                if !(1.0..=16_384.0).contains(&pixels) {
                    return Err(format!("page {name} must resolve to 1 through 16384 px"));
                }
                Ok(pixels.round() as u32)
            }
            _ => {
                let padding = match name {
                    "width" => horizontal_padding,
                    "height" => vertical_padding,
                    _ => 0.0,
                };
                intrinsic
                    .map(|size| (f64::from(size) + padding).ceil().clamp(1.0, 16_384.0) as u32)
                    .or(fallback)
                    .ok_or_else(|| format!("page node is missing a supported {name}"))
            }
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
        let start_margin =
            qicut_page_margin_edge_length(style, start, containing.0, viewport, font_size).ok()?;
        let end_margin =
            qicut_page_margin_edge_length(style, end, containing.0, viewport, font_size).ok()?;
        let size = f64::from(total) - a - b - start_margin - end_margin;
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
            Ok(qicut_page_css_length(&value, total, viewport, font_size)?
                + qicut_page_margin_edge_length(style, start, containing.0, viewport, font_size)?)
        } else if let Some(value) = qicut_page_position_value(style, end)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
        {
            Ok(f64::from(total)
                - f64::from(size)
                - qicut_page_css_length(&value, total, viewport, font_size)?
                - qicut_page_margin_edge_length(style, end, containing.0, viewport, font_size)?)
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

pub(super) fn qicut_page_css_box_dimension(
    style: &[(String, String)],
    declared_size_px: f64,
    padding_px: f64,
) -> Result<f64, String> {
    let size_px = if qicut_page_css_value(style, "box-sizing")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("border-box"))
    {
        declared_size_px
    } else {
        declared_size_px + padding_px
    };
    if !size_px.is_finite() || !(1.0..=16_384.0).contains(&size_px) {
        return Err("resolved CSS border-box dimension must be within 1..=16384 px".to_owned());
    }
    Ok(size_px)
}

pub(super) fn qicut_page_css_content_dimension(
    style: &[(String, String)],
    outer_size_px: f64,
    padding_px: f64,
) -> Option<f64> {
    let size_px = if qicut_page_css_value(style, "box-sizing")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("border-box"))
    {
        outer_size_px
    } else {
        outer_size_px - padding_px
    };
    (size_px.is_finite() && (0.0..=16_384.0).contains(&size_px)).then_some(size_px)
}

pub(super) fn qicut_page_css_length(
    value: &str,
    percentage_reference_px: u32,
    viewport: (u32, u32),
    font_size_px: f64,
) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(expression) = value
        .strip_prefix("calc(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let mut parser = QiCutOpenFilmCssLengthParser {
            expression: expression.as_bytes(),
            cursor: 0,
            percentage_reference_px,
            viewport,
            font_size_px,
        };
        let result = parser.parse_expression()?;
        parser.skip_whitespace();
        if parser.cursor != parser.expression.len() || (!result.is_length && result.value != 0.0) {
            return Err("expected a supported CSS calc() length".to_owned());
        }
        return qicut_page_validate_css_length(result.value);
    }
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
    qicut_page_validate_css_length(length)
}

fn qicut_page_validate_css_length(length: f64) -> Result<f64, String> {
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("resolved CSS length is outside the supported range".to_owned());
    }
    Ok(length)
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmCssMathValue {
    value: f64,
    is_length: bool,
}

struct QiCutOpenFilmCssLengthParser<'a> {
    expression: &'a [u8],
    cursor: usize,
    percentage_reference_px: u32,
    viewport: (u32, u32),
    font_size_px: f64,
}

impl QiCutOpenFilmCssLengthParser<'_> {
    fn parse_expression(&mut self) -> Result<QiCutOpenFilmCssMathValue, String> {
        let mut value = self.parse_term()?;
        loop {
            self.skip_whitespace();
            let operation = match self.peek() {
                Some(b'+') => 1.0,
                Some(b'-') => -1.0,
                _ => break,
            };
            self.cursor += 1;
            let right = self.parse_term()?;
            if value.is_length != right.is_length {
                return Err("CSS calc() cannot add a number and a length".to_owned());
            }
            value.value += operation * right.value;
            qicut_page_validate_css_length(value.value)?;
        }
        Ok(value)
    }

    fn parse_term(&mut self) -> Result<QiCutOpenFilmCssMathValue, String> {
        let mut value = self.parse_unary()?;
        loop {
            self.skip_whitespace();
            let Some(operation) = self.peek() else {
                break;
            };
            if !matches!(operation, b'*' | b'/') {
                break;
            }
            self.cursor += 1;
            let right = self.parse_unary()?;
            if operation == b'*' {
                if value.is_length && right.is_length {
                    return Err("CSS calc() cannot multiply two lengths".to_owned());
                }
                value = QiCutOpenFilmCssMathValue {
                    value: value.value * right.value,
                    is_length: value.is_length || right.is_length,
                };
            } else {
                if right.is_length || right.value == 0.0 {
                    return Err("CSS calc() division requires a nonzero number".to_owned());
                }
                value.value /= right.value;
            }
            qicut_page_validate_css_length(value.value)?;
        }
        Ok(value)
    }

    fn parse_unary(&mut self) -> Result<QiCutOpenFilmCssMathValue, String> {
        self.skip_whitespace();
        let sign = match self.peek() {
            Some(b'+') => {
                self.cursor += 1;
                1.0
            }
            Some(b'-') => {
                self.cursor += 1;
                -1.0
            }
            _ => 1.0,
        };
        let mut value = self.parse_primary()?;
        value.value *= sign;
        Ok(value)
    }

    fn parse_primary(&mut self) -> Result<QiCutOpenFilmCssMathValue, String> {
        self.skip_whitespace();
        if self.peek() == Some(b'(') {
            self.cursor += 1;
            let value = self.parse_expression()?;
            self.skip_whitespace();
            if self.peek() != Some(b')') {
                return Err("unclosed CSS calc() group".to_owned());
            }
            self.cursor += 1;
            return Ok(value);
        }
        let start = self.cursor;
        let mut saw_digit = false;
        while self
            .peek()
            .is_some_and(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            saw_digit |= self.peek().is_some_and(|byte| byte.is_ascii_digit());
            self.cursor += 1;
        }
        if !saw_digit {
            return Err("expected a numeric CSS calc() term".to_owned());
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let exponent_start = self.cursor;
            self.cursor += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.cursor += 1;
            }
            let digits_start = self.cursor;
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.cursor += 1;
            }
            if digits_start == self.cursor {
                self.cursor = exponent_start;
            }
        }
        let number_end = self.cursor;
        while self
            .peek()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'%')
        {
            self.cursor += 1;
        }
        let number = std::str::from_utf8(&self.expression[start..number_end])
            .ok()
            .and_then(|number| number.parse::<f64>().ok())
            .filter(|number| number.is_finite())
            .ok_or_else(|| "expected a finite CSS calc() number".to_owned())?;
        let unit = std::str::from_utf8(&self.expression[number_end..self.cursor])
            .map_err(|_| "invalid CSS calc() unit".to_owned())?;
        if unit.is_empty() {
            return Ok(QiCutOpenFilmCssMathValue {
                value: number,
                is_length: false,
            });
        }
        let scale = qicut_page_css_length_unit_scale(
            unit,
            self.percentage_reference_px,
            self.viewport,
            self.font_size_px,
        )
        .ok_or_else(|| "unsupported CSS calc() length unit".to_owned())?;
        Ok(QiCutOpenFilmCssMathValue {
            value: number * scale,
            is_length: true,
        })
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.cursor += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.expression.get(self.cursor).copied()
    }
}

fn qicut_page_css_length_unit_scale(
    unit: &str,
    percentage_reference_px: u32,
    viewport: (u32, u32),
    font_size_px: f64,
) -> Option<f64> {
    Some(match unit {
        "vmin" => f64::from(viewport.0.min(viewport.1)) / 100.0,
        "vmax" => f64::from(viewport.0.max(viewport.1)) / 100.0,
        "vw" => f64::from(viewport.0) / 100.0,
        "vh" => f64::from(viewport.1) / 100.0,
        "rem" => 16.0,
        "em" => font_size_px,
        "px" => 1.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "%" => f64::from(percentage_reference_px) / 100.0,
        _ => return None,
    })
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
    let values = qicut_page_css_space_tokens(qicut_page_css_value(style, "inset")?);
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
    let values = qicut_page_css_space_tokens(qicut_page_css_value(style, "margin")?);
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

fn qicut_page_margin_edge_length(
    style: &[(String, String)],
    edge: &str,
    percentage_reference_px: u32,
    viewport: (u32, u32),
    font_size: f64,
) -> Result<f64, String> {
    qicut_page_margin_value(style, edge)
        .map(|value| qicut_page_css_length(&value, percentage_reference_px, viewport, font_size))
        .transpose()
        .map(|value| value.unwrap_or(0.0))
}

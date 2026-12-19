//! Resolve the supported fixed-canvas CSS box subset for editable page layers.

use super::{
    QiCutOpenFilmElement, QiCutOpenFilmNode, qicut_page_computed_font_size_px,
    qicut_page_css_value, qicut_parse_css_dimension,
};

struct QiCutOpenFilmFlexItem {
    node_index: usize,
    order: i32,
    width: u32,
    height: u32,
    margin: [f64; 4],
    shrink: f64,
}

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

/// Resolve leaf children of a fixed or absolutely positioned, nowrap flex container.
///
/// Nested layout containers, flex growth, and unsupported item decoration remain diagnostic-only.
pub(super) fn qicut_page_resolve_flex_item_box(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
) -> Option<(f64, f64, u32, u32)> {
    let node = nodes.get(index)?;
    let item_style = styles.get(index)?;
    if qicut_page_css_value(item_style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) {
        return None;
    }
    let parent_index = node.parent?;
    let parent = nodes.get(parent_index)?;
    let parent_style = styles.get(parent_index)?;
    if !qicut_page_css_value(parent_style, "display").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "flex" | "inline-flex"
        )
    }) || !qicut_page_css_value(parent_style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) {
        return None;
    }
    let visible_children = nodes
        .iter()
        .enumerate()
        .filter(|(_, child)| child.parent == Some(parent_index))
        .filter(|(child_index, _)| {
            let child_style = &styles[*child_index];
            !qicut_page_css_value(child_style, "display")
                .is_some_and(|value| value.eq_ignore_ascii_case("none"))
                && !qicut_page_css_value(child_style, "visibility")
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
        })
        .filter(|(child_index, _)| {
            !qicut_page_css_value(&styles[*child_index], "position").is_some_and(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "absolute" | "fixed"
                )
            })
        })
        .collect::<Vec<_>>();
    if !visible_children
        .iter()
        .any(|(child_index, _)| *child_index == index)
    {
        return None;
    }
    if qicut_page_css_value(parent_style, "flex-wrap")
        .is_some_and(|value| !value.eq_ignore_ascii_case("nowrap"))
        || qicut_page_css_value(parent_style, "flex-flow").is_some()
        || !qicut_page_css_value(parent_style, "direction")
            .unwrap_or("ltr")
            .trim()
            .eq_ignore_ascii_case("ltr")
    {
        return None;
    }

    let parent_font_size =
        qicut_page_computed_font_size_px(parent_index, nodes, styles, viewport).unwrap_or(32.0);
    let parent_containing = qicut_page_containing_dimensions(parent_index, nodes, styles, viewport);
    let (parent_x, parent_y, parent_width, parent_height) = qicut_page_resolve_box(
        &parent.element,
        parent_style,
        parent_containing,
        parent_font_size,
        None,
        viewport,
    )
    .ok()?;
    let parent_padding = qicut_page_padding(parent_style, parent_font_size, viewport).ok()?;
    let content_x = parent_x + parent_padding[3];
    let content_y = parent_y + parent_padding[0];
    let content_width = f64::from(parent_width) - parent_padding[1] - parent_padding[3];
    let content_height = f64::from(parent_height) - parent_padding[0] - parent_padding[2];
    if !(1.0..=16_384.0).contains(&content_width) || !(1.0..=16_384.0).contains(&content_height) {
        return None;
    }

    let direction = qicut_page_css_value(parent_style, "flex-direction")
        .unwrap_or("row")
        .trim()
        .to_ascii_lowercase();
    if !matches!(direction.as_str(), "row" | "column") {
        return None;
    }
    let mut items = Vec::with_capacity(visible_children.len());
    for (child_index, child) in visible_children {
        let style = &styles[child_index];
        let position = qicut_page_css_value(style, "position").unwrap_or("static");
        if !matches!(
            position.trim().to_ascii_lowercase().as_str(),
            "static" | "relative"
        ) || qicut_page_css_value(style, "flex-grow").is_some_and(|value| {
            !value
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && value == 0.0)
        }) || qicut_page_css_value(style, "flex-basis")
            .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
            || qicut_page_css_value(style, "align-self")
                .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
            || qicut_page_css_value(style, "flex")
                .is_some_and(|value| !matches!(value.trim(), "0 1 auto" | "0 0 auto" | "none"))
            || [
                "left",
                "right",
                "top",
                "bottom",
                "inset",
                "transform",
                "translate",
                "rotate",
                "scale",
            ]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(style, property).is_some_and(|value| {
                    !matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "0" | "0px" | "none"
                    )
                })
            })
        {
            return None;
        }
        if nodes
            .iter()
            .any(|candidate| candidate.parent == Some(child_index))
            && child.element.tag != "svg"
        {
            return None;
        }
        let child_text = child
            .replacement_text
            .as_deref()
            .or_else(|| {
                child
                    .element
                    .attrs
                    .get("data-qicut-text")
                    .map(String::as_str)
            })
            .unwrap_or(&child.text);
        let child_text = if child_index == index {
            text.or_else(|| (!child_text.trim().is_empty()).then_some(child_text))
        } else {
            (!child_text.trim().is_empty()).then_some(child_text)
        };
        let child_font_size =
            qicut_page_computed_font_size_px(child_index, nodes, styles, viewport)
                .unwrap_or(parent_font_size);
        let mut layout_style = style.clone();
        layout_style.extend([
            ("position".to_owned(), "absolute".to_owned()),
            ("left".to_owned(), "0px".to_owned()),
            ("top".to_owned(), "0px".to_owned()),
        ]);
        let (_, _, width, height) = qicut_page_resolve_box(
            &child.element,
            &layout_style,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport),
            child_font_size,
            child_text,
            viewport,
        )
        .ok()?;
        let margin = qicut_page_margin(style, child_font_size, viewport).ok()?;
        let order = qicut_page_css_value(style, "order")
            .map_or(Some(0), |value| value.parse::<i32>().ok())?;
        let shrink = qicut_page_css_value(style, "flex-shrink")
            .map_or(Some(1.0), |value| value.parse::<f64>().ok())?;
        if !shrink.is_finite() || shrink < 0.0 {
            return None;
        }
        items.push(QiCutOpenFilmFlexItem {
            node_index: child_index,
            order,
            width,
            height,
            margin,
            shrink,
        });
    }
    items.sort_by_key(|item| (item.order, item.node_index));
    let target_position = items.iter().position(|item| item.node_index == index)?;
    let justify = qicut_page_css_value(parent_style, "justify-content")
        .unwrap_or("flex-start")
        .trim()
        .to_ascii_lowercase();
    let align = qicut_page_css_value(parent_style, "align-items")
        .unwrap_or("stretch")
        .trim()
        .to_ascii_lowercase();
    let main_available = if direction == "row" {
        content_width
    } else {
        content_height
    };
    let main_start_margin = if direction == "row" { 3 } else { 0 };
    let main_end_margin = if direction == "row" { 1 } else { 2 };
    let item_main_size = |item: &QiCutOpenFilmFlexItem| {
        if direction == "row" {
            f64::from(item.width)
        } else {
            f64::from(item.height)
        }
    };
    let item_main_margins = |item: &QiCutOpenFilmFlexItem| {
        item.margin[main_start_margin] + item.margin[main_end_margin]
    };
    let gap_property = if direction == "row" {
        "column-gap"
    } else {
        "row-gap"
    };
    let shorthand_gap = qicut_page_css_value(parent_style, "gap")
        .map(|value| value.split_ascii_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    let gap_fallback = match (direction.as_str(), shorthand_gap.as_slice()) {
        (_, []) => "0",
        (_, [single]) => single,
        ("row", [_, column]) => column,
        ("column", [row, _]) => row,
        _ => return None,
    };
    let gap = qicut_page_css_value(parent_style, gap_property).unwrap_or(gap_fallback);
    let gap = qicut_page_css_length(gap, parent_width, viewport, parent_font_size).ok()?;
    if gap < 0.0 {
        return None;
    }
    let total_main = items.iter().map(item_main_size).sum::<f64>()
        + items.iter().map(item_main_margins).sum::<f64>()
        + gap * items.len().saturating_sub(1) as f64;
    let mut item_width = items[target_position].width;
    let mut item_height = items[target_position].height;
    let mut total_main = total_main;
    if total_main > main_available + 0.5 {
        if items.len() != 1 || items[0].shrink <= 0.0 {
            return None;
        }
        let main_size = (main_available
            - items[0].margin[main_start_margin]
            - items[0].margin[main_end_margin])
            .max(1.0);
        if direction == "row" {
            item_width = main_size.round() as u32;
        } else {
            item_height = main_size.round() as u32;
        }
        total_main = main_size + item_main_margins(&items[0]);
    }
    let free_main = (main_available - total_main).max(0.0);
    let distributed_gap = match justify.as_str() {
        "flex-start" | "start" | "flex-end" | "end" | "center" => gap,
        "space-between" if items.len() > 1 => gap + free_main / (items.len() - 1) as f64,
        "space-around" => gap + free_main / items.len() as f64,
        "space-evenly" => gap + free_main / (items.len() + 1) as f64,
        "space-between" => gap,
        _ => return None,
    };
    let mut main_offset = match justify.as_str() {
        "flex-start" | "start" | "space-between" => 0.0,
        "center" => free_main / 2.0,
        "flex-end" | "end" => free_main,
        "space-around" => free_main / (items.len() as f64 * 2.0),
        "space-evenly" => free_main / (items.len() as f64 + 1.0),
        _ => return None,
    };
    for item in items.iter().take(target_position) {
        main_offset += item_main_size(item) + item_main_margins(item) + distributed_gap;
    }
    main_offset += items[target_position].margin[main_start_margin];
    let target_margin = items[target_position].margin;
    let cross_available = if direction == "row" {
        content_height
    } else {
        content_width
    };
    let cross_start_margin = if direction == "row" {
        target_margin[0]
    } else {
        target_margin[3]
    };
    let cross_end_margin = if direction == "row" {
        target_margin[2]
    } else {
        target_margin[1]
    };
    let cross_dimension = if direction == "row" {
        "height"
    } else {
        "width"
    };
    let cross_size_is_auto = qicut_page_css_value(&styles[index], cross_dimension)
        .is_none_or(|value| value.eq_ignore_ascii_case("auto"));
    let cross_offset = match (direction.as_str(), align.as_str()) {
        (_, "stretch") if cross_size_is_auto => {
            let stretched_size = cross_available - cross_start_margin - cross_end_margin;
            if !(1.0..=16_384.0).contains(&stretched_size) {
                return None;
            }
            if direction == "row" {
                item_height = stretched_size.round() as u32;
            } else {
                item_width = stretched_size.round() as u32;
            }
            cross_start_margin
        }
        ("row", "flex-start" | "start" | "stretch") => target_margin[0],
        ("row", "center") => {
            (content_height - f64::from(item_height) - target_margin[0] - target_margin[2]) / 2.0
                + target_margin[0]
        }
        ("row", "flex-end" | "end") => content_height - f64::from(item_height) - target_margin[2],
        ("column", "flex-start" | "start" | "stretch") => target_margin[3],
        ("column", "center") => {
            (content_width - f64::from(item_width) - target_margin[3] - target_margin[1]) / 2.0
                + target_margin[3]
        }
        ("column", "flex-end" | "end") => content_width - f64::from(item_width) - target_margin[1],
        _ => return None,
    };
    let (item_x, item_y) = if direction == "row" {
        (content_x + main_offset, content_y + cross_offset)
    } else {
        (content_x + cross_offset, content_y + main_offset)
    };
    Some((item_x, item_y, item_width, item_height))
}

fn qicut_page_padding(
    style: &[(String, String)],
    font_size: f64,
    viewport: (u32, u32),
) -> Result<[f64; 4], String> {
    let shorthand = qicut_page_css_value(style, "padding")
        .map(|value| value.split_ascii_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    let expanded = match shorthand.as_slice() {
        [] => ["0", "0", "0", "0"],
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return Err("unsupported flex padding shorthand".to_owned()),
    };
    let mut result = [0.0; 4];
    for (index, edge) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
        let value =
            qicut_page_css_value(style, &format!("padding-{edge}")).unwrap_or(expanded[index]);
        result[index] = qicut_page_css_length(value, viewport.0, viewport, font_size)?;
        if result[index] < 0.0 {
            return Err("flex padding cannot be negative".to_owned());
        }
    }
    Ok(result)
}

fn qicut_page_margin(
    style: &[(String, String)],
    font_size: f64,
    viewport: (u32, u32),
) -> Result<[f64; 4], String> {
    let shorthand = qicut_page_css_value(style, "margin")
        .map(|value| value.split_ascii_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    let expanded = match shorthand.as_slice() {
        [] => ["0", "0", "0", "0"],
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return Err("unsupported flex margin shorthand".to_owned()),
    };
    let mut result = [0.0; 4];
    for (index, edge) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
        let margin_value = qicut_page_margin_value(style, edge);
        let value = margin_value.as_deref().unwrap_or(expanded[index]);
        result[index] = qicut_page_css_length(value, viewport.0, viewport, font_size)?;
    }
    Ok(result)
}

fn qicut_page_css_length(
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

fn qicut_page_position_value(style: &[(String, String)], edge: &str) -> Option<String> {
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

fn qicut_page_margin_value(style: &[(String, String)], edge: &str) -> Option<String> {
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

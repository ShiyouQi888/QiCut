//! Resolve the bounded static flex and block/inline flow subset for imported pages.

use super::qicut_openfilm_page_box::{
    qicut_page_containing_dimensions, qicut_page_css_length, qicut_page_margin_value,
    qicut_page_resolve_box,
};
use super::{QiCutOpenFilmNode, qicut_page_computed_font_size_px, qicut_page_css_value};
struct QiCutOpenFilmFlexItem {
    node_index: usize,
    order: i32,
    width: u32,
    height: u32,
    margin: [f64; 4],
    shrink: f64,
}
/// Resolve an element's box through the bounded native static-page layout subset.
pub(super) fn qicut_page_resolve_layout_box(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
) -> Option<(f64, f64, u32, u32)> {
    qicut_page_resolve_layout_box_at_depth(index, nodes, styles, viewport, text, 0)
}

fn qicut_page_resolve_layout_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    depth: usize,
) -> Option<(f64, f64, u32, u32)> {
    if depth > 64 {
        return None;
    }
    let node = nodes.get(index)?;
    let style = styles.get(index)?;
    if qicut_page_css_value(style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) {
        return qicut_page_resolve_box(
            &node.element,
            style,
            qicut_page_containing_dimensions(index, nodes, styles, viewport),
            qicut_page_computed_font_size_px(index, nodes, styles, viewport).unwrap_or(32.0),
            text,
            viewport,
        )
        .ok();
    }
    let parent_index = node.parent?;
    let parent_style = styles.get(parent_index)?;
    if qicut_page_css_value(parent_style, "display").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "flex" | "inline-flex"
        )
    }) {
        qicut_page_resolve_flex_item_box_at_depth(index, nodes, styles, viewport, text, depth + 1)
    } else {
        qicut_page_resolve_flow_item_box_at_depth(index, nodes, styles, viewport, text, depth + 1)
    }
}

/// Resolve a flex item against the positioned or recursively laid out flex parent.
fn qicut_page_resolve_flex_item_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    depth: usize,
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
    let _parent = nodes.get(parent_index)?;
    let parent_style = styles.get(parent_index)?;
    if !qicut_page_css_value(parent_style, "display").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "flex" | "inline-flex"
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
    let (parent_x, parent_y, parent_width, parent_height) = qicut_page_resolve_layout_box_at_depth(
        parent_index,
        nodes,
        styles,
        viewport,
        None,
        depth + 1,
    )?;
    let parent_padding = qicut_page_padding(
        parent_style,
        parent_font_size,
        viewport,
        qicut_page_containing_dimensions(parent_index, nodes, styles, viewport).0,
    )
    .ok()?;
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
        let (width, height) = qicut_page_intrinsic_dimensions_at_depth(
            child_index,
            nodes,
            styles,
            viewport,
            child_text,
            depth + 1,
        )?;
        let margin = qicut_page_margin(
            style,
            child_font_size,
            viewport,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport).0,
        )
        .ok()?;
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
    let gap = qicut_page_flex_gap(
        parent_style,
        gap_property,
        direction == "row",
        if direction == "row" {
            parent_width
        } else {
            parent_height
        },
        viewport,
        parent_font_size,
    )?;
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

struct QiCutOpenFilmFlowItem {
    node_index: usize,
    width: u32,
    height: u32,
    margin: [f64; 4],
}

fn qicut_page_flow_item_dimensions_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    parent_content_size: (u32, u32),
    viewport: (u32, u32),
    text: Option<&str>,
    depth: usize,
) -> Option<(u32, u32)> {
    let node = nodes.get(index)?;
    let style = styles.get(index)?;
    let display = qicut_page_static_display(node, style);
    if !matches!(display.as_str(), "block" | "flex" | "flow-root") {
        return qicut_page_intrinsic_dimensions_at_depth(
            index,
            nodes,
            styles,
            viewport,
            text,
            depth + 1,
        );
    }

    let font_size =
        qicut_page_computed_font_size_px(index, nodes, styles, viewport).unwrap_or(32.0);
    let margin = qicut_page_margin(style, font_size, viewport, parent_content_size.0).ok()?;
    let padding = qicut_page_padding(style, font_size, viewport, parent_content_size.0).ok()?;
    let explicit_width =
        qicut_page_css_value(style, "width").filter(|value| !value.eq_ignore_ascii_case("auto"));
    let explicit_height =
        qicut_page_css_value(style, "height").filter(|value| !value.eq_ignore_ascii_case("auto"));
    let width = if let Some(value) = explicit_width {
        qicut_page_resolve_intrinsic_dimension(
            Some(value),
            1,
            parent_content_size.0,
            viewport,
            font_size,
        )?
        .saturating_add((padding[1] + padding[3]).round() as u32)
    } else {
        let outer_width = f64::from(parent_content_size.0) - margin[1] - margin[3];
        if !(1.0..=16_384.0).contains(&outer_width) {
            return None;
        }
        outer_width.round() as u32
    };
    let height = if let Some(value) = explicit_height {
        qicut_page_resolve_intrinsic_dimension(
            Some(value),
            1,
            parent_content_size.1,
            viewport,
            font_size,
        )?
        .saturating_add((padding[0] + padding[2]).round() as u32)
    } else {
        qicut_page_intrinsic_dimensions_at_depth(index, nodes, styles, viewport, text, depth + 1)?.1
    };
    Some((width, height))
}

fn qicut_page_intrinsic_dimensions_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    depth: usize,
) -> Option<(u32, u32)> {
    if depth > 64 {
        return None;
    }
    let node = nodes.get(index)?;
    let style = styles.get(index)?;
    if node.element.tag == "br" {
        return Some((0, 0));
    }
    let font_size =
        qicut_page_computed_font_size_px(index, nodes, styles, viewport).unwrap_or(32.0);
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let explicit_width =
        qicut_page_css_value(style, "width").filter(|value| !value.eq_ignore_ascii_case("auto"));
    let explicit_height =
        qicut_page_css_value(style, "height").filter(|value| !value.eq_ignore_ascii_case("auto"));
    if let (Some(width), Some(height)) = (explicit_width, explicit_height) {
        let width = qicut_page_resolve_intrinsic_dimension(
            Some(width),
            1,
            containing.0,
            viewport,
            font_size,
        )?;
        let height = qicut_page_resolve_intrinsic_dimension(
            Some(height),
            1,
            containing.1,
            viewport,
            font_size,
        )?;
        let padding = qicut_page_padding(style, font_size, viewport, containing.0).ok()?;
        return Some((
            width.saturating_add((padding[1] + padding[3]).round() as u32),
            height.saturating_add((padding[0] + padding[2]).round() as u32),
        ));
    }
    let children = nodes
        .iter()
        .enumerate()
        .filter(|(_, child)| child.parent == Some(index))
        .filter(|(child_index, _)| {
            let child_style = &styles[*child_index];
            !qicut_page_css_value(child_style, "display")
                .is_some_and(|value| value.eq_ignore_ascii_case("none"))
                && !qicut_page_css_value(child_style, "visibility")
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
                && !qicut_page_css_value(child_style, "position").is_some_and(|value| {
                    matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "absolute" | "fixed"
                    )
                })
        })
        .collect::<Vec<_>>();
    if children.is_empty() || node.element.tag == "svg" {
        let font_size =
            qicut_page_computed_font_size_px(index, nodes, styles, viewport).unwrap_or(32.0);
        let mut layout_style = style.clone();
        layout_style.extend([
            ("position".to_owned(), "absolute".to_owned()),
            ("left".to_owned(), "0px".to_owned()),
            ("top".to_owned(), "0px".to_owned()),
        ]);
        let (_, _, width, height) = qicut_page_resolve_box(
            &node.element,
            &layout_style,
            qicut_page_containing_dimensions(index, nodes, styles, viewport),
            font_size,
            text.or_else(|| {
                node.replacement_text
                    .as_deref()
                    .or_else(|| {
                        node.element
                            .attrs
                            .get("data-qicut-text")
                            .map(String::as_str)
                    })
                    .or_else(|| (!node.text.trim().is_empty()).then_some(node.text.as_str()))
            }),
            viewport,
        )
        .ok()?;
        return Some((width, height));
    }
    if !node.text.trim().is_empty() {
        return None;
    }
    let display = qicut_page_static_display(node, style);
    let (natural_width, natural_height) = if matches!(display.as_str(), "flex" | "inline-flex") {
        qicut_page_flex_intrinsic_dimensions(index, nodes, styles, viewport, font_size, depth + 1)?
    } else if matches!(
        display.as_str(),
        "block" | "flow-root" | "inline" | "inline-block"
    ) {
        qicut_page_flow_intrinsic_dimensions(index, nodes, styles, viewport, font_size, depth + 1)?
    } else {
        return None;
    };
    let width = qicut_page_resolve_intrinsic_dimension(
        qicut_page_css_value(style, "width"),
        natural_width,
        containing.0,
        viewport,
        font_size,
    )?;
    let height = qicut_page_resolve_intrinsic_dimension(
        qicut_page_css_value(style, "height"),
        natural_height,
        containing.1,
        viewport,
        font_size,
    )?;
    let padding = qicut_page_padding(style, font_size, viewport, containing.0).ok()?;
    Some((
        width.saturating_add((padding[1] + padding[3]).round() as u32),
        height.saturating_add((padding[0] + padding[2]).round() as u32),
    ))
}

fn qicut_page_flex_intrinsic_dimensions(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_size: f64,
    depth: usize,
) -> Option<(u32, u32)> {
    let style = styles.get(index)?;
    if qicut_page_css_value(style, "flex-wrap")
        .is_some_and(|value| !value.eq_ignore_ascii_case("nowrap"))
        || qicut_page_css_value(style, "flex-flow").is_some()
    {
        return None;
    }
    let direction = qicut_page_css_value(style, "flex-direction")
        .unwrap_or("row")
        .trim()
        .to_ascii_lowercase();
    if !matches!(direction.as_str(), "row" | "column") {
        return None;
    }
    let mut main_total = 0.0_f64;
    let mut cross_max = 0.0_f64;
    let mut count = 0_usize;
    for (child_index, child) in nodes
        .iter()
        .enumerate()
        .filter(|(_, child)| child.parent == Some(index))
    {
        let child_style = &styles[child_index];
        if qicut_page_css_value(child_style, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
            || qicut_page_css_value(child_style, "visibility")
                .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            || qicut_page_css_value(child_style, "position").is_some_and(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "absolute" | "fixed"
                )
            })
        {
            continue;
        }
        if !matches!(
            qicut_page_css_value(child_style, "position")
                .unwrap_or("static")
                .trim()
                .to_ascii_lowercase()
                .as_str(),
            "static" | "relative"
        ) || qicut_page_css_value(child_style, "flex-grow").is_some_and(|value| {
            !value
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && value == 0.0)
        }) || qicut_page_css_value(child_style, "flex-basis")
            .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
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
            .or_else(|| (!child.text.trim().is_empty()).then_some(child.text.as_str()));
        let (width, height) = qicut_page_intrinsic_dimensions_at_depth(
            child_index,
            nodes,
            styles,
            viewport,
            child_text,
            depth + 1,
        )?;
        let child_font_size =
            qicut_page_computed_font_size_px(child_index, nodes, styles, viewport)
                .unwrap_or(font_size);
        let margin = qicut_page_margin(
            child_style,
            child_font_size,
            viewport,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport).0,
        )
        .ok()?;
        let (main_size, cross_size, main_margins, cross_size_outer) = if direction == "row" {
            (
                f64::from(width),
                f64::from(height),
                margin[1] + margin[3],
                f64::from(height) + margin[0] + margin[2],
            )
        } else {
            (
                f64::from(height),
                f64::from(width),
                margin[0] + margin[2],
                f64::from(width) + margin[1] + margin[3],
            )
        };
        main_total += main_size + main_margins;
        cross_max = cross_max.max(cross_size_outer.max(cross_size));
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let gap_property = if direction == "row" {
        "column-gap"
    } else {
        "row-gap"
    };
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let gap = qicut_page_flex_gap(
        style,
        gap_property,
        direction == "row",
        if direction == "row" {
            containing.0
        } else {
            containing.1
        },
        viewport,
        font_size,
    )?;
    main_total += gap * count.saturating_sub(1) as f64;
    let (natural_width, natural_height) = if direction == "row" {
        (main_total, cross_max)
    } else {
        (cross_max, main_total)
    };
    Some((
        natural_width.ceil().clamp(1.0, 16_384.0) as u32,
        natural_height.ceil().clamp(1.0, 16_384.0) as u32,
    ))
}

fn qicut_page_flow_intrinsic_dimensions(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_size: f64,
    depth: usize,
) -> Option<(u32, u32)> {
    let mut line_width = 0.0_f64;
    let mut line_height = 0.0_f64;
    let mut max_width = 0.0_f64;
    let mut total_height = 0.0_f64;
    let flush_line =
        |line_width: f64, line_height: f64, max_width: &mut f64, total_height: &mut f64| {
            if line_height > 0.0 {
                *max_width = max_width.max(line_width);
                *total_height += line_height;
            }
        };
    for (child_index, child) in nodes
        .iter()
        .enumerate()
        .filter(|(_, child)| child.parent == Some(index))
    {
        let style = &styles[child_index];
        if qicut_page_css_value(style, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
            || qicut_page_css_value(style, "visibility")
                .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            || qicut_page_css_value(style, "position").is_some_and(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "absolute" | "fixed"
                )
            })
        {
            continue;
        }
        if child.element.tag == "br" {
            flush_line(line_width, line_height, &mut max_width, &mut total_height);
            line_width = 0.0;
            line_height = font_size * 1.2;
            continue;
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
            .or_else(|| (!child.text.trim().is_empty()).then_some(child.text.as_str()));
        let (width, height) = qicut_page_intrinsic_dimensions_at_depth(
            child_index,
            nodes,
            styles,
            viewport,
            child_text,
            depth + 1,
        )?;
        let margin = qicut_page_margin(
            style,
            qicut_page_computed_font_size_px(child_index, nodes, styles, viewport)
                .unwrap_or(font_size),
            viewport,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport).0,
        )
        .ok()?;
        let display = qicut_page_static_display(child, style);
        if matches!(display.as_str(), "block" | "flex" | "flow-root") {
            flush_line(line_width, line_height, &mut max_width, &mut total_height);
            line_width = 0.0;
            line_height = 0.0;
            total_height += margin[0];
            max_width = max_width.max(f64::from(width) + margin[1] + margin[3]);
            total_height += f64::from(height) + margin[2];
        } else {
            line_width += f64::from(width) + margin[1] + margin[3];
            line_height = line_height.max(f64::from(height) + margin[0] + margin[2]);
        }
    }
    flush_line(line_width, line_height, &mut max_width, &mut total_height);
    Some((
        max_width.ceil().clamp(1.0, 16_384.0) as u32,
        total_height.ceil().clamp(1.0, 16_384.0) as u32,
    ))
}

fn qicut_page_resolve_intrinsic_dimension(
    value: Option<&str>,
    natural_size: u32,
    containing_size: u32,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<u32> {
    let Some(value) = value.filter(|value| !value.eq_ignore_ascii_case("auto")) else {
        return Some(natural_size);
    };
    let size = qicut_page_css_length(value, containing_size, viewport, font_size).ok()?;
    (1.0..=16_384.0)
        .contains(&size)
        .then_some(size.round() as u32)
}

fn qicut_page_static_display(node: &QiCutOpenFilmNode, style: &[(String, String)]) -> String {
    if let Some(display) = qicut_page_css_value(style, "display") {
        return display.trim().to_ascii_lowercase();
    }
    if matches!(
        node.element.tag.as_str(),
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "body"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "html"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "ul"
    ) {
        "block".to_owned()
    } else {
        "inline".to_owned()
    }
}

fn qicut_page_flex_gap(
    style: &[(String, String)],
    gap_property: &str,
    row_direction: bool,
    percentage_reference: u32,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<f64> {
    let shorthand = qicut_page_css_value(style, "gap")
        .map(|value| value.split_ascii_whitespace().collect::<Vec<_>>())
        .unwrap_or_default();
    let fallback = match (row_direction, shorthand.as_slice()) {
        (_, []) => "0",
        (_, [single]) => single,
        (true, [_, column]) => column,
        (false, [row, _]) => row,
        _ => return None,
    };
    let value = qicut_page_css_value(style, gap_property).unwrap_or(fallback);
    let gap = qicut_page_css_length(value, percentage_reference, viewport, font_size).ok()?;
    (gap >= 0.0).then_some(gap)
}

fn qicut_page_resolve_flow_item_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    depth: usize,
) -> Option<(f64, f64, u32, u32)> {
    let node = nodes.get(index)?;
    let parent_index = node.parent?;
    let parent_style = styles.get(parent_index)?;
    if matches!(
        qicut_page_static_display(&nodes[parent_index], parent_style).as_str(),
        "grid" | "inline-grid"
    ) {
        return None;
    }
    let (parent_x, parent_y, parent_width, parent_height) = qicut_page_resolve_layout_box_at_depth(
        parent_index,
        nodes,
        styles,
        viewport,
        None,
        depth + 1,
    )?;
    let parent_font_size =
        qicut_page_computed_font_size_px(parent_index, nodes, styles, viewport).unwrap_or(32.0);
    let padding = qicut_page_padding(
        parent_style,
        parent_font_size,
        viewport,
        qicut_page_containing_dimensions(parent_index, nodes, styles, viewport).0,
    )
    .ok()?;
    let content_x = parent_x + padding[3];
    let content_y = parent_y + padding[0];
    let content_width = f64::from(parent_width) - padding[1] - padding[3];
    let content_height = f64::from(parent_height) - padding[0] - padding[2];
    if !(1.0..=16_384.0).contains(&content_width) || !(1.0..=16_384.0).contains(&content_height) {
        return None;
    }
    let parent_content_size = (content_width.round() as u32, content_height.round() as u32);
    let mut y = 0.0_f64;
    let mut inline_items = Vec::<QiCutOpenFilmFlowItem>::new();
    let mut placements = Vec::<(usize, f64, f64, u32, u32)>::new();
    let flush_inline = |items: &mut Vec<QiCutOpenFilmFlowItem>,
                        placements: &mut Vec<(usize, f64, f64, u32, u32)>,
                        y: &mut f64| {
        if items.is_empty() {
            return;
        }
        let line_width = items
            .iter()
            .map(|item| f64::from(item.width) + item.margin[1] + item.margin[3])
            .sum::<f64>();
        let line_height = items
            .iter()
            .map(|item| f64::from(item.height) + item.margin[0] + item.margin[2])
            .fold(0.0_f64, f64::max);
        let parent_text_align = qicut_page_css_value(parent_style, "text-align")
            .unwrap_or("start")
            .trim()
            .to_ascii_lowercase();
        let line_offset = match parent_text_align.as_str() {
            "center" => (content_width - line_width).max(0.0) / 2.0,
            "right" | "end" => (content_width - line_width).max(0.0),
            "left" | "start" | "justify" => 0.0,
            _ => 0.0,
        };
        let mut x = line_offset;
        for item in items.iter() {
            x += item.margin[3];
            placements.push((
                item.node_index,
                x,
                *y + item.margin[0],
                item.width,
                item.height,
            ));
            x += f64::from(item.width) + item.margin[1];
        }
        *y += line_height;
        items.clear();
    };
    for (child_index, child) in nodes
        .iter()
        .enumerate()
        .filter(|(_, child)| child.parent == Some(parent_index))
    {
        let style = &styles[child_index];
        if qicut_page_css_value(style, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
            || qicut_page_css_value(style, "visibility")
                .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
            || qicut_page_css_value(style, "position").is_some_and(|value| {
                matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "absolute" | "fixed"
                )
            })
        {
            continue;
        }
        if !matches!(
            qicut_page_css_value(style, "position")
                .unwrap_or("static")
                .trim()
                .to_ascii_lowercase()
                .as_str(),
            "static" | "relative"
        ) || [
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
        }) {
            return None;
        }
        if child.element.tag == "br" {
            flush_inline(&mut inline_items, &mut placements, &mut y);
            y += qicut_page_computed_font_size_px(parent_index, nodes, styles, viewport)
                .unwrap_or(32.0)
                * 1.2;
            continue;
        }
        let child_text = if child_index == index {
            text
        } else {
            child
                .replacement_text
                .as_deref()
                .or_else(|| {
                    child
                        .element
                        .attrs
                        .get("data-qicut-text")
                        .map(String::as_str)
                })
                .or_else(|| (!child.text.trim().is_empty()).then_some(child.text.as_str()))
        };
        let child_font_size =
            qicut_page_computed_font_size_px(child_index, nodes, styles, viewport)
                .unwrap_or(parent_font_size);
        let margin =
            qicut_page_margin(style, child_font_size, viewport, parent_content_size.0).ok()?;
        let display = qicut_page_static_display(child, style);
        let (width, height) = qicut_page_flow_item_dimensions_at_depth(
            child_index,
            nodes,
            styles,
            parent_content_size,
            viewport,
            child_text,
            depth + 1,
        )?;
        if matches!(display.as_str(), "block" | "flex" | "flow-root") {
            flush_inline(&mut inline_items, &mut placements, &mut y);
            y += margin[0];
            placements.push((child_index, margin[3], y, width, height));
            y += f64::from(height) + margin[2];
        } else {
            inline_items.push(QiCutOpenFilmFlowItem {
                node_index: child_index,
                width,
                height,
                margin,
            });
        }
    }
    flush_inline(&mut inline_items, &mut placements, &mut y);
    let (_, x, y, width, height) = placements
        .into_iter()
        .find(|(child_index, ..)| *child_index == index)?;
    Some((content_x + x, content_y + y, width, height))
}

fn qicut_page_padding(
    style: &[(String, String)],
    font_size: f64,
    viewport: (u32, u32),
    percentage_reference: u32,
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
        result[index] = qicut_page_css_length(value, percentage_reference, viewport, font_size)?;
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
    percentage_reference: u32,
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
        result[index] = qicut_page_css_length(value, percentage_reference, viewport, font_size)?;
    }
    Ok(result)
}

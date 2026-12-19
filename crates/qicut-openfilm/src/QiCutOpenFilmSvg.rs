//! Bounded SVG serialization between OpenFilm HTML and QiCut's static vector subset.

use std::collections::BTreeMap;

use super::QiCutOpenFilmNode;
use qicut_project::qicut_validate_vector_svg;

const QICUT_OPENFILM_SVG_MAX_BYTES: usize = 1_048_576;
const QICUT_OPENFILM_SVG_PAGE_MAX_BYTES: usize = 8 * 1_048_576;

pub(super) struct QiCutSplitSvg {
    pub(super) base: String,
    pub(super) circle: String,
    pub(super) view_width: f64,
    pub(super) view_height: f64,
    pub(super) center_x: f64,
    pub(super) center_y: f64,
}

/// Separate a directly animated circle from its SVG while preserving the viewport.
pub(super) fn qicut_split_svg_circle(
    nodes: &[QiCutOpenFilmNode],
    root: usize,
    circle: usize,
) -> Result<QiCutSplitSvg, String> {
    if nodes
        .get(circle)
        .is_none_or(|n| n.parent != Some(root) || n.element.tag != "circle")
    {
        return Err("Animated circle must be a direct SVG child".to_owned());
    }
    let view_box = nodes[root]
        .element
        .attrs
        .get("viewbox")
        .ok_or_else(|| "Animated SVG requires a viewBox".to_owned())?
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|v| !v.is_empty())
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Invalid SVG viewBox".to_owned())?;
    let [left, top, width, height] = view_box.as_slice() else {
        return Err("Invalid SVG viewBox".to_owned());
    };
    if !width.is_finite() || !height.is_finite() || *width <= 0.0 || *height <= 0.0 {
        return Err("Invalid SVG viewBox dimensions".to_owned());
    }
    if nodes[root]
        .element
        .attrs
        .get("preserveaspectratio")
        .is_some_and(|v| !matches!(v.trim(), "xMidYMid" | "xMidYMid meet"))
    {
        return Err("Animated SVG requires the default aspect ratio".to_owned());
    }
    if nodes
        .iter()
        .skip(circle + 1)
        .any(|node| node.parent == Some(root))
    {
        return Err(
            "Animated circle must be the final SVG child to preserve paint order".to_owned(),
        );
    }
    let mut base = nodes.to_vec();
    base[circle].parent = None;
    let mut dot = nodes.to_vec();
    let center = (*left + *width / 2.0, *top + *height / 2.0);
    dot[circle]
        .element
        .attrs
        .insert("cx".to_owned(), center.0.to_string());
    dot[circle]
        .element
        .attrs
        .insert("cy".to_owned(), center.1.to_string());
    for (index, node) in dot.iter_mut().enumerate() {
        if node.parent == Some(root) && index != circle {
            node.parent = None;
        }
    }
    Ok(QiCutSplitSvg {
        base: qicut_serialize_openfilm_static_svg(&base, root)?,
        circle: qicut_serialize_openfilm_static_svg(&dot, root)?,
        view_width: *width,
        view_height: *height,
        center_x: center.0,
        center_y: center.1,
    })
}

pub(super) fn qicut_serialize_openfilm_static_svg(
    nodes: &[QiCutOpenFilmNode],
    root_index: usize,
) -> Result<String, String> {
    let root = nodes
        .get(root_index)
        .filter(|node| node.element.tag == "svg")
        .ok_or_else(|| "static SVG root node is unavailable".to_owned())?;
    let mut children = vec![Vec::new(); nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent
            && let Some(parent_children) = children.get_mut(parent)
        {
            parent_children.push(index);
        }
    }

    let mut output = String::new();
    qicut_write_svg_node(nodes, &children, root_index, &mut output, 0)?;
    if !root.element.attrs.contains_key("xmlns") {
        output.insert_str(4, " xmlns=\"http://www.w3.org/2000/svg\"");
    }
    qicut_validate_vector_svg(&output)?;
    Ok(output)
}

pub(super) fn qicut_openfilm_svg_set_root_attribute(
    svg: &str,
    name: &str,
    value: &str,
) -> Result<String, String> {
    if !matches!(
        name,
        "stroke"
            | "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-dasharray"
            | "stroke-opacity"
            | "color"
            | "fill"
            | "fill-opacity"
            | "fill-rule"
    ) {
        return Err(
            "Only bounded SVG fill/stroke presentation attributes can be inherited".to_owned(),
        );
    }
    let document = roxmltree::Document::parse(svg)
        .map_err(|error| format!("SVG XML is malformed: {error}"))?;
    let root = document.root_element();
    let start = root.range().start;
    let end = qicut_openfilm_svg_start_tag_end(svg, start)
        .ok_or_else(|| "SVG root start tag is malformed".to_owned())?;
    let replacement = qicut_openfilm_svg_set_start_tag_attribute(&svg[start..end], name, value)?;
    let mut output = svg.to_owned();
    output.replace_range(start..end, &replacement);
    qicut_validate_vector_svg(&output)?;
    Ok(output)
}

pub(super) fn qicut_openfilm_svg_prepare_page_markup(
    svg: &str,
    layer_index: usize,
    root_style: &str,
) -> Result<String, String> {
    qicut_validate_vector_svg(svg)?;
    let document = roxmltree::Document::parse(svg)
        .map_err(|error| format!("SVG XML is malformed: {error}"))?;
    let root = document.root_element();
    let root_id = format!("qicut-page-layer-{layer_index:04}");
    let ids = root
        .descendants()
        .filter_map(|node| node.attribute("id"))
        .map(|id| (id.to_owned(), format!("qicut-svg-{layer_index:04}-{id}")))
        .chain(
            root.attribute("id")
                .map(|id| (id.to_owned(), root_id.clone())),
        )
        .collect::<BTreeMap<_, _>>();
    let mut output = String::with_capacity(svg.len().saturating_add(root_style.len() + 128));
    qicut_openfilm_svg_write_page_node(root, true, &ids, &root_id, root_style, &mut output, 0)?;
    if output.len() > QICUT_OPENFILM_SVG_PAGE_MAX_BYTES {
        return Err("exported inline SVG exceeds the bounded page markup limit".to_owned());
    }
    Ok(output)
}

pub(super) fn qicut_openfilm_svg_page_geometry_supported(svg: &str) -> bool {
    if qicut_validate_vector_svg(svg).is_err() {
        return false;
    }
    let Ok(document) = roxmltree::Document::parse(svg) else {
        return false;
    };
    let root = document.root_element();
    if !root.attribute("preserveAspectRatio").is_none_or(|value| {
        matches!(
            value.trim(),
            "xMidYMid" | "xMidYMid meet" | "defer xMidYMid meet"
        )
    }) {
        return false;
    }
    let Some(view_box) = root.attribute("viewBox") else {
        return false;
    };
    let view_box = view_box
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|component| !component.is_empty())
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>();
    let Ok(view_box) = view_box else {
        return false;
    };
    let [_, _, view_box_width, view_box_height] = view_box.as_slice() else {
        return false;
    };
    if !view_box_width.is_finite()
        || !view_box_height.is_finite()
        || *view_box_width <= 0.0
        || *view_box_height <= 0.0
    {
        return false;
    }
    let Ok(tree) = usvg::Tree::from_str(svg, &usvg::Options::default()) else {
        return false;
    };
    let size = tree.size();
    let width = f64::from(size.width());
    let height = f64::from(size.height());
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || width > 16_384.0
        || height > 16_384.0
        || width * height > 100_000_000.0
    {
        return false;
    }
    let view_box_ratio = view_box_width / view_box_height;
    let viewport_ratio = width / height;
    (view_box_ratio - viewport_ratio).abs() <= view_box_ratio.max(viewport_ratio) * 1e-6
}

fn qicut_openfilm_svg_start_tag_end(svg: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, character) in svg.get(start..)?.char_indices() {
        match (quote, character) {
            (Some(active), character) if active == character => quote = None,
            (None, '\'' | '"') => quote = Some(character),
            (None, '>') => return Some(start + offset + 1),
            _ => {}
        }
    }
    None
}

fn qicut_openfilm_svg_set_start_tag_attribute(
    start_tag: &str,
    name: &str,
    value: &str,
) -> Result<String, String> {
    let bytes = start_tag.as_bytes();
    let open_end = bytes
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/'))
        .ok_or_else(|| "SVG element start tag is malformed".to_owned())?;
    let mut output = String::with_capacity(start_tag.len() + value.len() + name.len() + 4);
    output.push_str(&start_tag[..open_end]);
    let mut cursor = open_end;
    let mut replaced = false;
    while cursor < bytes.len() {
        let whitespace_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || matches!(bytes[cursor], b'>' | b'/') {
            output.push_str(&start_tag[whitespace_start..]);
            break;
        }
        let attribute_start = cursor;
        while cursor < bytes.len()
            && !bytes[cursor].is_ascii_whitespace()
            && !matches!(bytes[cursor], b'=' | b'>' | b'/')
        {
            cursor += 1;
        }
        let attribute_name = &start_tag[attribute_start..cursor];
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'=' {
            return Err("SVG attributes must have a value".to_owned());
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || !matches!(bytes[cursor], b'\'' | b'"') {
            return Err("SVG attributes must use quoted values".to_owned());
        }
        let quote = bytes[cursor];
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor] != quote {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return Err("SVG attribute quote is not closed".to_owned());
        }
        cursor += 1;
        if attribute_name == name {
            output.push_str(&start_tag[whitespace_start..attribute_start]);
            output.push_str(name);
            output.push_str("=\"");
            qicut_escape_xml_attribute(value, &mut output);
            output.push('"');
            replaced = true;
        } else {
            output.push_str(&start_tag[whitespace_start..cursor]);
        }
    }
    if !replaced {
        if let Some(close) = output.rfind('>') {
            let insert_at = if close > 0 && output.as_bytes()[close - 1] == b'/' {
                close - 1
            } else {
                close
            };
            let mut attribute = format!(" {name}=\"");
            qicut_escape_xml_attribute(value, &mut attribute);
            attribute.push('"');
            output.insert_str(insert_at, &attribute);
        } else {
            return Err("SVG element start tag is malformed".to_owned());
        }
    }
    Ok(output)
}

fn qicut_openfilm_svg_write_page_node(
    node: roxmltree::Node<'_, '_>,
    is_root: bool,
    ids: &BTreeMap<String, String>,
    synthetic_root_id: &str,
    root_style: &str,
    output: &mut String,
    depth: usize,
) -> Result<(), String> {
    if depth >= 64 {
        return Err("SVG nesting exceeds the 64-level export limit".to_owned());
    }
    output.push('<');
    output.push_str(node.tag_name().name());
    if is_root {
        output.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
    }
    let mut attributes = node.attributes().collect::<Vec<_>>();
    attributes.sort_unstable_by_key(|attribute| attribute.name());
    for attribute in attributes {
        if is_root && matches!(attribute.name(), "xmlns" | "id") {
            continue;
        }
        output.push(' ');
        output.push_str(attribute.name());
        output.push_str("=\"");
        let value = if attribute.name() == "id" {
            ids.get(attribute.value())
                .map(String::as_str)
                .unwrap_or(attribute.value())
        } else {
            let value = qicut_openfilm_svg_rewrite_local_references(attribute.value(), ids);
            qicut_escape_xml_attribute(&value, output);
            output.push('"');
            continue;
        };
        qicut_escape_xml_attribute(value, output);
        output.push('"');
    }
    if is_root {
        output.push_str(" id=\"");
        qicut_escape_xml_attribute(synthetic_root_id, output);
        output.push('"');
        output.push_str(" style=\"");
        qicut_escape_xml_attribute(root_style, output);
        output.push('"');
    }
    output.push('>');
    for child in node.children() {
        if child.is_element() {
            qicut_openfilm_svg_write_page_node(
                child,
                false,
                ids,
                synthetic_root_id,
                root_style,
                output,
                depth + 1,
            )?;
        }
    }
    output.push_str("</");
    output.push_str(node.tag_name().name());
    output.push('>');
    Ok(())
}

fn qicut_openfilm_svg_rewrite_local_references(
    value: &str,
    ids: &BTreeMap<String, String>,
) -> String {
    let mut output = String::with_capacity(value.len());
    let mut cursor = 0;
    while let Some(relative_start) = value[cursor..].find("url(") {
        let start = cursor + relative_start;
        output.push_str(&value[cursor..start + 4]);
        let inner_start = start + 4;
        let Some(relative_end) = value[inner_start..].find(')') else {
            output.push_str(&value[inner_start..]);
            return output;
        };
        let end = inner_start + relative_end;
        let inner = &value[inner_start..end];
        let trimmed = inner.trim();
        let whitespace_start = inner.len() - inner.trim_start().len();
        let whitespace_end = inner.len() - inner.trim_end().len();
        let (quote, reference) = if trimmed.len() >= 2
            && matches!(trimmed.as_bytes()[0], b'\'' | b'"')
            && trimmed.as_bytes()[trimmed.len() - 1] == trimmed.as_bytes()[0]
        {
            (
                Some(trimmed.as_bytes()[0] as char),
                &trimmed[1..trimmed.len() - 1],
            )
        } else {
            (None, trimmed)
        };
        if let Some(id) = reference.strip_prefix('#')
            && let Some(replacement) = ids.get(id)
        {
            output.push_str(&inner[..whitespace_start]);
            if let Some(quote) = quote {
                output.push(quote);
            }
            output.push('#');
            output.push_str(replacement);
            if let Some(quote) = quote {
                output.push(quote);
            }
            output.push_str(&inner[inner.len() - whitespace_end..]);
        } else {
            output.push_str(inner);
        }
        output.push(')');
        cursor = end + 1;
    }
    output.push_str(&value[cursor..]);
    output
}

fn qicut_write_svg_node(
    nodes: &[QiCutOpenFilmNode],
    children: &[Vec<usize>],
    index: usize,
    output: &mut String,
    depth: usize,
) -> Result<(), String> {
    if depth >= 64 {
        return Err("inline SVG nesting exceeds the 64-level limit".to_owned());
    }
    let node = nodes
        .get(index)
        .ok_or_else(|| "inline SVG contains an invalid node reference".to_owned())?;
    let tag = qicut_svg_element_name(&node.element.tag);
    output.push('<');
    output.push_str(tag);
    let mut attributes = node.element.attrs.iter().collect::<Vec<_>>();
    attributes.sort_unstable_by_key(|(name, _)| name.as_str());
    for (name, value) in attributes {
        if depth == 0 && name == "style" {
            continue;
        }
        let name = qicut_svg_attribute_name(name);
        output.push(' ');
        output.push_str(name);
        output.push_str("=\"");
        qicut_escape_xml_attribute(value, output);
        output.push('"');
    }
    output.push('>');
    if node
        .text
        .chars()
        .any(|character| !character.is_whitespace())
    {
        return Err("inline SVG text content is unsupported".to_owned());
    }
    if let Some(child_indices) = children.get(index) {
        for child in child_indices {
            qicut_write_svg_node(nodes, children, *child, output, depth + 1)?;
        }
    }
    output.push_str("</");
    output.push_str(tag);
    output.push('>');
    if output.len() > QICUT_OPENFILM_SVG_MAX_BYTES {
        return Err("inline SVG exceeds the 1 MiB static markup limit".to_owned());
    }
    Ok(())
}

fn qicut_svg_element_name(name: &str) -> &str {
    match name {
        "lineargradient" => "linearGradient",
        "radialgradient" => "radialGradient",
        "clippath" => "clipPath",
        _ => name,
    }
}

fn qicut_svg_attribute_name(name: &str) -> &str {
    match name {
        "viewbox" => "viewBox",
        "pathlength" => "pathLength",
        "preserveaspectratio" => "preserveAspectRatio",
        "gradienttransform" => "gradientTransform",
        "gradientunits" => "gradientUnits",
        "clippathunits" => "clipPathUnits",
        _ => name,
    }
}

fn qicut_escape_xml_attribute(value: &str, output: &mut String) {
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(character),
        }
    }
}

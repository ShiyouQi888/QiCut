//! Bounded serialization of static inline SVG from the OpenFilm HTML token stream.

use super::QiCutOpenFilmNode;
use qicut_project::qicut_validate_vector_svg;

const QICUT_OPENFILM_SVG_MAX_BYTES: usize = 1_048_576;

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

pub(super) fn qicut_openfilm_svg_add_root_attribute(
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
    ) {
        return Err("Only bounded SVG stroke presentation attributes can be inherited".to_owned());
    }
    let document = roxmltree::Document::parse(svg)
        .map_err(|error| format!("SVG XML is malformed: {error}"))?;
    let root = document.root_element();
    if root.attribute(name).is_some() {
        return Ok(svg.to_owned());
    }
    let start = root.range().start;
    let end = qicut_openfilm_svg_start_tag_end(svg, start)
        .ok_or_else(|| "SVG root start tag is malformed".to_owned())?;
    let mut output = svg.to_owned();
    let close = if output.as_bytes()[end - 2] == b'/' {
        end - 2
    } else {
        end - 1
    };
    let mut attribute = format!(" {name}=\"");
    qicut_escape_xml_attribute(value, &mut attribute);
    attribute.push('"');
    output.insert_str(close, &attribute);
    qicut_validate_vector_svg(&output)?;
    Ok(output)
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

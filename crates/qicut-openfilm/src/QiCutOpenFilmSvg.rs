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
    attributes.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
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

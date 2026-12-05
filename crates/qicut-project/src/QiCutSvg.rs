//! Bounded validation policy for static, native QiCut SVG composition layers.

use std::collections::BTreeSet;

const QICUT_SVG_MAX_BYTES: usize = 1_048_576;
const QICUT_SVG_MAX_NODES: usize = 8_192;
const QICUT_SVG_MAX_DEPTH: usize = 64;

const QICUT_SVG_ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
];

const QICUT_SVG_ATTRIBUTES: &[&str] = &[
    "id",
    "xmlns",
    "version",
    "width",
    "height",
    "viewBox",
    "preserveAspectRatio",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "d",
    "points",
    "transform",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-opacity",
    "opacity",
    "clip-path",
    "clipPathUnits",
    "gradientTransform",
    "gradientUnits",
    "spreadMethod",
    "offset",
    "stop-color",
    "stop-opacity",
];

/// Validate the static SVG subset stored in a project manifest.
pub fn qicut_validate_vector_svg(svg: &str) -> Result<(), String> {
    if svg.len() > QICUT_SVG_MAX_BYTES {
        return Err("SVG content exceeds the 1 MiB limit".to_owned());
    }
    if svg.to_ascii_lowercase().contains("<!doctype") {
        return Err("SVG document type declarations are not supported".to_owned());
    }

    let document = roxmltree::Document::parse(svg)
        .map_err(|error| format!("SVG XML is malformed: {error}"))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err("SVG document root must be <svg>".to_owned());
    }

    let mut node_count = 0_usize;
    let mut ids = BTreeSet::new();
    let mut references = Vec::new();
    qicut_validate_svg_node(root, 1, &mut node_count, &mut ids, &mut references)?;
    for reference in references {
        if !ids.contains(&reference) {
            return Err(format!("SVG references missing local id '{reference}'"));
        }
    }
    Ok(())
}

fn qicut_validate_svg_node<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    depth: usize,
    node_count: &mut usize,
    ids: &mut BTreeSet<String>,
    references: &mut Vec<String>,
) -> Result<(), String> {
    if depth > QICUT_SVG_MAX_DEPTH {
        return Err("SVG nesting exceeds the 64-level limit".to_owned());
    }
    *node_count += 1;
    if *node_count > QICUT_SVG_MAX_NODES {
        return Err("SVG document exceeds the 8192-node limit".to_owned());
    }
    if !QICUT_SVG_ELEMENTS.contains(&node.tag_name().name()) {
        return Err(format!(
            "SVG element <{}> is outside QiCut's static vector subset",
            node.tag_name().name()
        ));
    }
    if node
        .tag_name()
        .namespace()
        .is_some_and(|namespace| namespace != "http://www.w3.org/2000/svg")
    {
        return Err("SVG elements must use the standard SVG namespace".to_owned());
    }

    for attribute in node.attributes() {
        let name = attribute.name();
        let value = attribute.value();
        if attribute.namespace().is_some() || !QICUT_SVG_ATTRIBUTES.contains(&name) {
            return Err(format!("SVG attribute '{name}' is not supported"));
        }
        if value.len() > 65_536 || value.chars().any(char::is_control) {
            return Err(format!(
                "SVG attribute '{name}' exceeds its safe value limit"
            ));
        }
        if name == "id"
            && (value.is_empty()
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
                || !ids.insert(value.to_owned()))
        {
            return Err("SVG ids must be unique, non-empty local identifiers".to_owned());
        }
        qicut_collect_svg_local_references(value, references)?;
    }

    for child in node.children() {
        if child.is_element() {
            qicut_validate_svg_node(child, depth + 1, node_count, ids, references)?;
        } else if child.is_text() {
            if child.text().is_some_and(|text| !text.trim().is_empty()) {
                return Err("SVG text nodes are unsupported; use a native text layer".to_owned());
            }
        } else if child.is_comment() {
            continue;
        } else {
            return Err("SVG processing instructions and declarations are unsupported".to_owned());
        }
    }
    Ok(())
}

fn qicut_collect_svg_local_references(
    value: &str,
    references: &mut Vec<String>,
) -> Result<(), String> {
    let mut remaining = value;
    while let Some(start) = remaining.find("url(") {
        remaining = &remaining[start + 4..];
        let end = remaining
            .find(')')
            .ok_or_else(|| "SVG local reference is malformed".to_owned())?;
        let target = remaining[..end].trim().trim_matches(['\'', '"']);
        let id = target
            .strip_prefix('#')
            .filter(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
            })
            .ok_or_else(|| "SVG references may only target local ids".to_owned())?;
        references.push(id.to_owned());
        remaining = &remaining[end + 1..];
    }
    if value.to_ascii_lowercase().contains("url(") && !value.contains("url(") {
        return Err("SVG URL references must use lowercase url(#id) syntax".to_owned());
    }
    Ok(())
}

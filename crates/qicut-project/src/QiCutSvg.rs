//! Bounded validation policy for static, native QiCut SVG composition layers.

use std::collections::BTreeSet;

use super::{QiCutTextGradientFill, QiCutTextGradientKind, QiCutTextGradientRadialShape};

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
    "pathLength",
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
    "color",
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

/// Build the canonical editable SVG representation used for a CSS box gradient.
pub fn qicut_vector_svg_css_background_gradient(
    fill: &QiCutTextGradientFill,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if width == 0 || height == 0 || width > 65_536 || height > 65_536 {
        return Err("CSS gradient background dimensions must be from 1 to 65536 pixels".to_owned());
    }
    if !(2..=16).contains(&fill.stops.len())
        || !fill.size_width_percent.is_finite()
        || !(0.01..=10_000.0).contains(&fill.size_width_percent)
        || !fill.size_height_percent.is_finite()
        || !(0.01..=10_000.0).contains(&fill.size_height_percent)
        || !fill.position_x_percent.is_finite()
        || !(-10_000.0..=10_000.0).contains(&fill.position_x_percent)
        || !fill.position_y_percent.is_finite()
        || !(-10_000.0..=10_000.0).contains(&fill.position_y_percent)
        || fill
            .stops
            .iter()
            .any(|stop| !stop.offset.is_finite() || !(0.0..=1.0).contains(&stop.offset))
        || fill
            .stops
            .windows(2)
            .any(|pair| pair[0].offset > pair[1].offset)
    {
        return Err("CSS gradient background needs 2–16 ordered color stops".to_owned());
    }

    let gradient = match fill.kind {
        QiCutTextGradientKind::Linear => {
            if !fill.angle_deg.is_finite() {
                return Err("CSS linear gradient angle must be finite".to_owned());
            }
            let box_width = f64::from(width);
            let box_height = f64::from(height);
            let gradient_width = box_width * fill.size_width_percent / 100.0;
            let gradient_height = box_height * fill.size_height_percent / 100.0;
            let origin_x = (box_width - gradient_width) * fill.position_x_percent / 100.0;
            let origin_y = (box_height - gradient_height) * fill.position_y_percent / 100.0;
            let angle = fill.angle_deg.to_radians();
            let direction_x = angle.sin();
            let direction_y = -angle.cos();
            let half_length =
                (direction_x.abs() * gradient_width + direction_y.abs() * gradient_height) / 2.0;
            let center_x = gradient_width / 2.0;
            let center_y = gradient_height / 2.0;
            format!(
                "<linearGradient id=\"qicut_background_gradient\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
                qicut_svg_gradient_number(origin_x + center_x - direction_x * half_length),
                qicut_svg_gradient_number(origin_y + center_y - direction_y * half_length),
                qicut_svg_gradient_number(origin_x + center_x + direction_x * half_length),
                qicut_svg_gradient_number(origin_y + center_y + direction_y * half_length),
            )
        }
        QiCutTextGradientKind::Radial => {
            let box_width = f64::from(width);
            let box_height = f64::from(height);
            let gradient_width = box_width * fill.size_width_percent / 100.0;
            let gradient_height = box_height * fill.size_height_percent / 100.0;
            let origin_x = (box_width - gradient_width) * fill.position_x_percent / 100.0;
            let origin_y = (box_height - gradient_height) * fill.position_y_percent / 100.0;
            let center_x = gradient_width / 2.0;
            let center_y = gradient_height / 2.0;
            let (radius_x, radius_y) = match fill.radial_shape {
                QiCutTextGradientRadialShape::Circle => {
                    let radius = (gradient_width * gradient_width
                        + gradient_height * gradient_height)
                        .sqrt()
                        / 2.0;
                    (radius, radius)
                }
                QiCutTextGradientRadialShape::Ellipse => (
                    gradient_width / std::f64::consts::SQRT_2,
                    gradient_height / std::f64::consts::SQRT_2,
                ),
            };
            format!(
                "<radialGradient id=\"qicut_background_gradient\" gradientUnits=\"userSpaceOnUse\" cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"matrix({} 0 0 {} {} {})\">",
                qicut_svg_gradient_number(radius_x),
                qicut_svg_gradient_number(radius_y),
                qicut_svg_gradient_number(origin_x + center_x),
                qicut_svg_gradient_number(origin_y + center_y),
            )
        }
    };

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\"><defs>{gradient}"
    );
    for stop in &fill.stops {
        let (color, alpha) = qicut_vector_css_gradient_stop_color(&stop.color)
            .ok_or_else(|| format!("unsupported CSS gradient stop color `{}`", stop.color))?;
        svg.push_str(&format!(
            "<stop offset=\"{}%\" stop-color=\"{color}\" stop-opacity=\"{}\" />",
            qicut_svg_gradient_number(stop.offset * 100.0),
            qicut_svg_gradient_number(f64::from(alpha) / 255.0),
        ));
    }
    svg.push_str(match fill.kind {
        QiCutTextGradientKind::Linear => "</linearGradient>",
        QiCutTextGradientKind::Radial => "</radialGradient>",
    });
    svg.push_str(
        "</defs><rect x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" fill=\"url(#qicut_background_gradient)\" /></svg>",
    );
    qicut_validate_vector_svg(&svg)?;
    Ok(svg)
}

/// Check that editable gradient metadata still matches its canonical SVG layer.
pub fn qicut_vector_svg_css_background_gradient_matches(
    svg: &str,
    fill: &QiCutTextGradientFill,
) -> bool {
    let Ok(document) = roxmltree::Document::parse(svg) else {
        return false;
    };
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return false;
    }
    let Some(width) = root
        .attribute("width")
        .and_then(|value| value.parse::<u32>().ok())
    else {
        return false;
    };
    let Some(height) = root
        .attribute("height")
        .and_then(|value| value.parse::<u32>().ok())
    else {
        return false;
    };
    qicut_vector_svg_css_background_gradient(fill, width, height)
        .is_ok_and(|canonical| canonical == svg)
}

/// Normalize a bounded CSS gradient stop to a CSS color and alpha byte.
pub fn qicut_vector_css_gradient_stop_color(value: &str) -> Option<(String, u8)> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let (rgb, alpha) = match bytes.len() {
            3 => (
                format!(
                    "#{}{}{}{}{}{}",
                    bytes[0] as char,
                    bytes[0] as char,
                    bytes[1] as char,
                    bytes[1] as char,
                    bytes[2] as char,
                    bytes[2] as char
                ),
                u8::MAX,
            ),
            4 => (
                format!(
                    "#{}{}{}{}{}{}",
                    bytes[0] as char,
                    bytes[0] as char,
                    bytes[1] as char,
                    bytes[1] as char,
                    bytes[2] as char,
                    bytes[2] as char
                ),
                qicut_svg_gradient_hex_byte(bytes[3], bytes[3])?,
            ),
            6 => (value.to_ascii_uppercase(), u8::MAX),
            8 => (
                format!("#{}", &hex[..6]).to_ascii_uppercase(),
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            ),
            _ => return None,
        };
        return Some((rgb, alpha));
    }

    let name = value.to_ascii_lowercase();
    if name == "transparent" {
        return Some(("#000000".to_owned(), 0));
    }
    matches!(
        name.as_str(),
        "black"
            | "white"
            | "red"
            | "green"
            | "blue"
            | "yellow"
            | "cyan"
            | "aqua"
            | "magenta"
            | "fuchsia"
            | "lime"
            | "gray"
            | "grey"
            | "silver"
            | "navy"
            | "orange"
            | "purple"
    )
    .then_some((name, u8::MAX))
}

fn qicut_svg_gradient_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

fn qicut_svg_gradient_hex_byte(first: u8, second: u8) -> Option<u8> {
    let high = (first as char).to_digit(16)? as u8;
    let low = (second as char).to_digit(16)? as u8;
    Some((high << 4) | low)
}

/// Whether a static SVG contains a stroked drawing element with one measurable dash length.
/// OpenFilm's trim effect uses that length as the complete path circumference.
pub fn qicut_vector_svg_supports_stroke_trim(svg: &str) -> bool {
    QiCutVectorSvgTrimTemplate::new(svg).is_ok()
}

/// Rewrite stroked SVG drawing elements to the dash offset for an OpenFilm trim percentage.
pub fn qicut_vector_svg_with_stroke_trim(svg: &str, percent: f64) -> Result<String, String> {
    QiCutVectorSvgTrimTemplate::new(svg)?.with_trim_percent(percent)
}

/// Read the shared trim percentage when all eligible SVG elements use the same value.
pub fn qicut_vector_svg_stroke_trim_percent(svg: &str) -> Option<f64> {
    QiCutVectorSvgTrimTemplate::new(svg)
        .ok()?
        .current_trim_percent()
}

/// Return a common positive dash length when every trim target shares the same geometry.
pub fn qicut_vector_svg_stroke_trim_dash_length(svg: &str) -> Option<f64> {
    QiCutVectorSvgTrimTemplate::new(svg)
        .ok()?
        .shared_dash_length()
}

/// Whether OpenFilm's whole-layer Trim CSS can target every visible stroked drawing element.
pub fn qicut_vector_svg_stroke_trim_covers_all_strokes(svg: &str) -> bool {
    QiCutVectorSvgTrimTemplate::new(svg).is_ok_and(|template| template.all_strokes_trimmed())
}

/// Parsed, bounded SVG trim targets reused for every frame of one native render.
#[derive(Clone, Debug)]
pub struct QiCutVectorSvgTrimTemplate {
    svg: String,
    targets: Vec<(usize, usize, f64)>,
    current_trim_percent: Option<f64>,
    shared_dash_length: Option<f64>,
    all_strokes_trimmed: bool,
}

impl QiCutVectorSvgTrimTemplate {
    pub fn new(svg: &str) -> Result<Self, String> {
        qicut_validate_vector_svg(svg)?;
        let document = roxmltree::Document::parse(svg)
            .map_err(|error| format!("SVG XML is malformed: {error}"))?;
        let mut targets = Vec::new();
        let mut current_trim_values = Vec::new();
        let mut all_strokes_trimmed = true;
        for node in document.descendants().filter(|node| {
            matches!(
                node.tag_name().name(),
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
            )
        }) {
            if node
                .ancestors()
                .any(|ancestor| matches!(ancestor.tag_name().name(), "defs" | "clipPath"))
            {
                continue;
            }
            let effective_attribute = |name: &str| {
                node.ancestors()
                    .find_map(|ancestor| ancestor.attribute(name))
            };
            if !effective_attribute("stroke")
                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("none"))
            {
                continue;
            }
            let Some(dash_length) =
                effective_attribute("stroke-dasharray").and_then(qicut_svg_dasharray_length)
            else {
                all_strokes_trimmed = false;
                continue;
            };
            let dash_offset = effective_attribute("stroke-dashoffset")
                .map(qicut_svg_dash_offset)
                .unwrap_or(Some(0.0));
            if let Some(dash_offset) = dash_offset {
                let percent = 100.0 * (1.0 - dash_offset / dash_length);
                if percent.is_finite() && (0.0..=100.0).contains(&percent) {
                    current_trim_values.push(percent);
                } else {
                    current_trim_values.push(f64::NAN);
                }
            } else {
                current_trim_values.push(f64::NAN);
            }
            let start = node.range().start;
            let end = qicut_svg_start_tag_end(svg, start)
                .ok_or_else(|| "SVG element start tag is malformed".to_owned())?;
            targets.push((start, end, dash_length));
        }
        if targets.is_empty() {
            return Err(
                "SVG has no stroked drawing element with one positive dash length".to_owned(),
            );
        }
        let current_trim_percent = current_trim_values.first().copied().filter(|first| {
            first.is_finite()
                && current_trim_values
                    .iter()
                    .all(|value| value.is_finite() && (value - first).abs() <= 0.001)
        });
        let shared_dash_length = targets.first().map(|target| target.2).filter(|first| {
            targets
                .iter()
                .all(|target| (target.2 - first).abs() <= 0.000_001)
        });
        Ok(Self {
            svg: svg.to_owned(),
            targets,
            current_trim_percent,
            shared_dash_length,
            all_strokes_trimmed,
        })
    }

    pub fn current_trim_percent(&self) -> Option<f64> {
        self.current_trim_percent
    }

    pub fn shared_dash_length(&self) -> Option<f64> {
        self.shared_dash_length
    }

    pub fn all_strokes_trimmed(&self) -> bool {
        self.all_strokes_trimmed
    }

    pub fn with_trim_percent(&self, percent: f64) -> Result<String, String> {
        if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
            return Err("SVG stroke trim must be between 0 and 100 percent".to_owned());
        }
        let mut replacements = Vec::with_capacity(self.targets.len());
        for (start, end, dash_length) in &self.targets {
            let offset = dash_length * (1.0 - percent / 100.0);
            let replacement = qicut_svg_rewrite_dash_offset(&self.svg[*start..*end], offset)?;
            replacements.push((*start, *end, replacement));
        }
        replacements.sort_unstable_by_key(|(start, _, _)| std::cmp::Reverse(*start));
        let mut output = self.svg.clone();
        for (start, end, replacement) in replacements {
            output.replace_range(start..end, &replacement);
        }
        Ok(output)
    }
}

fn qicut_svg_start_tag_end(svg: &str, start: usize) -> Option<usize> {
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

fn qicut_svg_dasharray_length(value: &str) -> Option<f64> {
    let mut components = value
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|component| !component.is_empty());
    let length = components.next()?;
    let second = components.next();
    if components.next().is_some()
        || second.is_some_and(|other| other != length)
        || length.eq_ignore_ascii_case("none")
    {
        return None;
    }
    length
        .strip_suffix("px")
        .unwrap_or(length)
        .parse::<f64>()
        .ok()
        .filter(|length| length.is_finite() && *length > 0.0)
}

fn qicut_svg_dash_offset(value: &str) -> Option<f64> {
    let value = value.trim().strip_suffix("px").unwrap_or(value.trim());
    value
        .parse::<f64>()
        .ok()
        .filter(|offset| offset.is_finite())
}

fn qicut_svg_rewrite_dash_offset(start_tag: &str, offset: f64) -> Result<String, String> {
    let bytes = start_tag.as_bytes();
    let Some(open_end) = bytes
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/')
    else {
        return Err("SVG element start tag is malformed".to_owned());
    };
    let mut output = String::with_capacity(start_tag.len() + 48);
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
        if attribute_name == "stroke-dashoffset" {
            output.push(' ');
            output.push_str("stroke-dashoffset=\"");
            output.push_str(&format!("{offset:.6}px\""));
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
            output.insert_str(insert_at, &format!(" stroke-dashoffset=\"{offset:.6}px\""));
        } else {
            return Err("SVG element start tag is malformed".to_owned());
        }
    }
    Ok(output)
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
        if name == "pathLength"
            && (!matches!(
                node.tag_name().name(),
                "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
            ) || value
                .parse::<f64>()
                .ok()
                .is_none_or(|length| !length.is_finite() || length <= 0.0))
        {
            return Err(
                "SVG pathLength must be a positive finite number on a drawing element".to_owned(),
            );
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

#[cfg(test)]
mod tests {
    use super::qicut_svg_dasharray_length;

    #[test]
    fn qicut_accepts_equal_dash_and_gap_lengths() {
        assert_eq!(qicut_svg_dasharray_length("100 100"), Some(100.0));
        assert_eq!(qicut_svg_dasharray_length("100"), Some(100.0));
        assert_eq!(qicut_svg_dasharray_length("100 50"), None);
        assert_eq!(qicut_svg_dasharray_length("100 100 100"), None);
    }
}

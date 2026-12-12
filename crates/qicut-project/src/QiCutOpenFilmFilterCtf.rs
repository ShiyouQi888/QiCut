//! Bounded parser for OpenFilm's catalog-backed library-filter CTF files.

use roxmltree::{Document, Node};

use super::qicut_openfilm_filter::QiCutOpenFilmFilterCurves;

/// A parsed OpenFilm library-filter CTF before validating it against the preset catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct QiCutOpenFilmFilterCtf {
    pub filter_id: String,
    pub amount: f64,
    /// Matrix coefficients after OpenFilm has applied the CTF strength.
    pub matrix: Option<Vec<f64>>,
    /// Saturation after OpenFilm has applied the CTF strength.
    pub saturation: f64,
    /// 17-point curves after OpenFilm has applied the CTF strength.
    pub curves: Option<QiCutOpenFilmFilterCurves>,
}

/// Parse the exact Matrix / ASC CDL / LUT1D shape emitted by OpenFilm's filterCtf().
pub fn qicut_parse_openfilm_filter_ctf(
    input: &str,
) -> Result<Option<QiCutOpenFilmFilterCtf>, String> {
    const MAX_BYTES: usize = 64 * 1024;
    if input.len() > MAX_BYTES {
        return Err(format!(
            "OpenFilm filter CTF exceeds the {MAX_BYTES} byte limit"
        ));
    }
    let document =
        Document::parse(input).map_err(|error| format!("Invalid filter CTF XML: {error}"))?;
    let root = document.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("ProcessList")
        || root.attribute("version") != Some("2.5")
    {
        return Ok(None);
    }
    let descriptions = qicut_openfilm_filter_ctf_elements(root)
        .into_iter()
        .filter(|node| node.tag_name().name().eq_ignore_ascii_case("Description"))
        .collect::<Vec<_>>();
    let [description] = descriptions.as_slice() else {
        return Ok(None);
    };
    let description = description.text().unwrap_or_default().trim();
    let Some(description) =
        description.strip_suffix(", made for the screen (after a clip's output)")
    else {
        return Ok(None);
    };
    let Some((prefix, filter_id)) = description.rsplit_once("OpenFilm's library filter ") else {
        return Ok(None);
    };
    let Some(prefix) = prefix.strip_suffix(": ") else {
        return Ok(None);
    };
    let Some((title, amount)) = prefix.rsplit_once(", ") else {
        return Ok(None);
    };
    let Some(amount) = amount.strip_suffix(" %") else {
        return Ok(None);
    };
    if amount.is_empty() || !amount.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }
    let amount = amount
        .parse::<u8>()
        .ok()
        .filter(|amount| *amount <= 100)
        .ok_or_else(|| {
            "OpenFilm filter CTF has an invalid strength in its description".to_owned()
        })?;
    if title.is_empty()
        || !filter_id.starts_with("filters/")
        || filter_id.len() > 128
        || !filter_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_-".contains(&byte))
        || root.attribute("id") != Some(filter_id)
        || root.attribute("name") != Some(title)
        || !qicut_openfilm_filter_ctf_attributes_match(root, &["version", "id", "name"])
    {
        return Ok(None);
    }
    if root
        .children()
        .any(|node| node.is_text() && !node.text().unwrap_or_default().trim().is_empty())
    {
        return Ok(None);
    }

    let operations = qicut_openfilm_filter_ctf_elements(root)
        .into_iter()
        .filter(|node| !node.tag_name().name().eq_ignore_ascii_case("Description"))
        .collect::<Vec<_>>();
    let mut operation_index = 0;
    let matrix = if operations
        .get(operation_index)
        .is_some_and(|node| node.tag_name().name().eq_ignore_ascii_case("Matrix"))
    {
        let operation = operations[operation_index];
        operation_index += 1;
        if operation.attribute("name") != Some("mix")
            || operation.attribute("inBitDepth") != Some("32f")
            || operation.attribute("outBitDepth") != Some("32f")
            || !qicut_openfilm_filter_ctf_attributes_match(
                operation,
                &["name", "inBitDepth", "outBitDepth"],
            )
        {
            return Ok(None);
        }
        let operation_children = qicut_openfilm_filter_ctf_elements(operation);
        let [array] = operation_children.as_slice() else {
            return Ok(None);
        };
        if !array.tag_name().name().eq_ignore_ascii_case("Array")
            || array.attribute("dim") != Some("3 4")
            || !qicut_openfilm_filter_ctf_attributes_match(*array, &["dim"])
        {
            return Ok(None);
        }
        let values = qicut_openfilm_filter_ctf_numbers(*array, 12, "Matrix")?;
        if values.iter().any(|value| value.abs() > 16.0) {
            return Ok(None);
        }
        Some(values)
    } else {
        None
    };

    let Some(operation) = operations.get(operation_index).copied() else {
        return Ok(None);
    };
    operation_index += 1;
    if !operation.tag_name().name().eq_ignore_ascii_case("ASC_CDL")
        || operation.attribute("name") != Some("saturation")
        || operation.attribute("inBitDepth") != Some("32f")
        || operation.attribute("outBitDepth") != Some("32f")
        || operation.attribute("style") != Some("Fwd")
        || !qicut_openfilm_filter_ctf_attributes_match(
            operation,
            &["name", "inBitDepth", "outBitDepth", "style"],
        )
    {
        return Ok(None);
    }
    let operation_children = qicut_openfilm_filter_ctf_elements(operation);
    if operation_children.len() != 2
        || !operation_children[0]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("SOPNode")
        || !operation_children[1]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("SatNode")
    {
        return Ok(None);
    }
    let sop = operation_children[0];
    let sop_children = qicut_openfilm_filter_ctf_elements(sop);
    if sop_children.len() != 3
        || !sop_children[0]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("Slope")
        || !sop_children[1]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("Offset")
        || !sop_children[2]
            .tag_name()
            .name()
            .eq_ignore_ascii_case("Power")
        || !qicut_openfilm_filter_ctf_numbers(sop_children[0], 3, "ASC_CDL slope")?
            .iter()
            .all(|value| *value == 1.0)
        || !qicut_openfilm_filter_ctf_numbers(sop_children[1], 3, "ASC_CDL offset")?
            .iter()
            .all(|value| *value == 0.0)
        || !qicut_openfilm_filter_ctf_numbers(sop_children[2], 3, "ASC_CDL power")?
            .iter()
            .all(|value| *value == 1.0)
    {
        return Ok(None);
    }
    let sat_children = qicut_openfilm_filter_ctf_elements(operation_children[1]);
    let [saturation_node] = sat_children.as_slice() else {
        return Ok(None);
    };
    if !saturation_node
        .tag_name()
        .name()
        .eq_ignore_ascii_case("Saturation")
    {
        return Ok(None);
    }
    let saturation_values =
        qicut_openfilm_filter_ctf_numbers(*saturation_node, 1, "ASC_CDL saturation")?;
    let saturation = saturation_values[0];
    if !(0.0..=3.0).contains(&saturation) {
        return Ok(None);
    }

    let curves = if operations
        .get(operation_index)
        .is_some_and(|node| node.tag_name().name().eq_ignore_ascii_case("LUT1D"))
    {
        let operation = operations[operation_index];
        operation_index += 1;
        if operation.attribute("name") != Some("curves")
            || operation.attribute("inBitDepth") != Some("32f")
            || operation.attribute("outBitDepth") != Some("32f")
            || operation.attribute("interpolation") != Some("linear")
            || !qicut_openfilm_filter_ctf_attributes_match(
                operation,
                &["name", "inBitDepth", "outBitDepth", "interpolation"],
            )
        {
            return Ok(None);
        }
        let operation_children = qicut_openfilm_filter_ctf_elements(operation);
        let [array] = operation_children.as_slice() else {
            return Ok(None);
        };
        if !array.tag_name().name().eq_ignore_ascii_case("Array")
            || array.attribute("dim") != Some("17 3")
            || !qicut_openfilm_filter_ctf_attributes_match(*array, &["dim"])
        {
            return Ok(None);
        }
        let values = qicut_openfilm_filter_ctf_numbers(*array, 51, "LUT1D")?;
        if values.iter().any(|value| !(0.0..=1.0).contains(value)) {
            return Ok(None);
        }
        let red = (0..17).map(|index| values[index * 3]).collect();
        let green = (0..17).map(|index| values[index * 3 + 1]).collect();
        let blue = (0..17).map(|index| values[index * 3 + 2]).collect();
        Some(QiCutOpenFilmFilterCurves { red, green, blue })
    } else {
        None
    };
    if operation_index != operations.len() {
        return Ok(None);
    }
    Ok(Some(QiCutOpenFilmFilterCtf {
        filter_id: filter_id.to_owned(),
        amount: f64::from(amount) / 100.0,
        matrix,
        saturation,
        curves,
    }))
}

fn qicut_openfilm_filter_ctf_elements<'a, 'input>(node: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    node.children().filter(Node::is_element).collect()
}

fn qicut_openfilm_filter_ctf_attributes_match(node: Node<'_, '_>, expected: &[&str]) -> bool {
    node.attributes()
        .all(|attribute| expected.contains(&attribute.name()))
}

fn qicut_openfilm_filter_ctf_numbers(
    node: Node<'_, '_>,
    expected: usize,
    label: &str,
) -> Result<Vec<f64>, String> {
    if node.children().any(|child| child.is_element()) {
        return Ok(Vec::new());
    }
    let values = node
        .text()
        .unwrap_or_default()
        .split_ascii_whitespace()
        .map(|token| {
            token
                .parse::<f64>()
                .map_err(|_| format!("OpenFilm filter CTF has an invalid {label} value"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() != expected || values.iter().any(|value| !value.is_finite()) {
        return Err(format!(
            "OpenFilm filter CTF {label} must contain {expected} finite values"
        ));
    }
    Ok(values)
}

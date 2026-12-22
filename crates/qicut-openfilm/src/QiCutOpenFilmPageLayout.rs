//! Resolve bounded static flex, CSS Grid, and block/inline flow layouts.

use super::qicut_openfilm_page_box::{
    qicut_page_containing_dimensions, qicut_page_css_box_dimension,
    qicut_page_css_content_dimension, qicut_page_css_length, qicut_page_margin_value,
    qicut_page_position_value, qicut_page_resolve_box,
};
use super::{
    QiCutOpenFilmNode, qicut_page_computed_font_size_px, qicut_page_css_space_tokens,
    qicut_page_css_value,
};
use read_fonts::{FontRef, TableProvider};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[path = "QiCutOpenFilmGridLayout.rs"]
mod qicut_openfilm_grid_layout;
use qicut_openfilm_grid_layout::{
    QiCutOpenFilmGridResolveContext, qicut_page_grid_auto_flow,
    qicut_page_grid_auto_track_list_is_supported, qicut_page_grid_placement_is_supported,
    qicut_page_grid_template_areas_is_supported, qicut_page_grid_track_list_is_supported,
    qicut_page_multicell_grid_intrinsic_dimensions,
    qicut_page_resolve_multicell_grid_item_at_depth,
};

struct QiCutOpenFilmFlexItem {
    node_index: usize,
    order: i32,
    width: u32,
    height: u32,
    baseline: f64,
    margin: [f64; 4],
    main_size: f64,
    grow: f64,
    shrink: f64,
    min_main: f64,
    max_main: f64,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmFlexFlow {
    direction: &'static str,
    reverse_main: bool,
    wrap: &'static str,
    reverse_cross: bool,
}

fn qicut_page_flex_alignment<'a>(value: &'a str, direction: &str) -> Option<&'a str> {
    if value.trim().eq_ignore_ascii_case("baseline") {
        return Some(if direction == "row" {
            "baseline"
        } else {
            "start"
        });
    }
    qicut_page_grid_alignment(value)
}

fn qicut_page_parse_flex_flow(value: &str) -> Option<QiCutOpenFilmFlexFlow> {
    let mut direction = None;
    let mut wrap = None;
    for token in value.split_ascii_whitespace() {
        match token.to_ascii_lowercase().as_str() {
            "row" => {
                if direction.replace(("row", false)).is_some() {
                    return None;
                }
            }
            "row-reverse" => {
                if direction.replace(("row", true)).is_some() {
                    return None;
                }
            }
            "column" => {
                if direction.replace(("column", false)).is_some() {
                    return None;
                }
            }
            "column-reverse" => {
                if direction.replace(("column", true)).is_some() {
                    return None;
                }
            }
            "nowrap" => {
                if wrap.replace(("nowrap", false)).is_some() {
                    return None;
                }
            }
            "wrap" => {
                if wrap.replace(("wrap", false)).is_some() {
                    return None;
                }
            }
            "wrap-reverse" => {
                if wrap.replace(("wrap", true)).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if direction.is_none() && wrap.is_none() {
        return None;
    }
    let (direction, reverse_main) = direction.unwrap_or(("row", false));
    let (wrap, reverse_cross) = wrap.unwrap_or(("nowrap", false));
    Some(QiCutOpenFilmFlexFlow {
        direction,
        reverse_main,
        wrap,
        reverse_cross,
    })
}

fn qicut_page_flex_flow(style: &[(String, String)]) -> Option<QiCutOpenFilmFlexFlow> {
    let mut direction = None;
    let mut wrap = None;
    for (index, (property, value)) in style.iter().enumerate() {
        let property = property.to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        match property.as_str() {
            "flex-flow" => {
                let flow = qicut_page_parse_flex_flow(&value)?;
                direction = Some((index, flow.direction, flow.reverse_main));
                wrap = Some((index, flow.wrap, flow.reverse_cross));
            }
            "flex-direction" => {
                let flow_direction = match value.as_str() {
                    "row" => ("row", false),
                    "row-reverse" => ("row", true),
                    "column" => ("column", false),
                    "column-reverse" => ("column", true),
                    _ => return None,
                };
                direction = Some((index, flow_direction.0, flow_direction.1));
            }
            "flex-wrap" => {
                let flow_wrap = match value.as_str() {
                    "nowrap" => ("nowrap", false),
                    "wrap" => ("wrap", false),
                    "wrap-reverse" => ("wrap", true),
                    _ => return None,
                };
                wrap = Some((index, flow_wrap.0, flow_wrap.1));
            }
            _ => {}
        }
    }
    let (_, direction, reverse_main) = direction.unwrap_or((0, "row", false));
    let (_, wrap, reverse_cross) = wrap.unwrap_or((0, "nowrap", false));
    Some(QiCutOpenFilmFlexFlow {
        direction,
        reverse_main,
        wrap,
        reverse_cross,
    })
}

pub(super) struct QiCutOpenFilmBaselineContext<'a> {
    pub(super) nodes: &'a [QiCutOpenFilmNode],
    pub(super) styles: &'a [Vec<(String, String)>],
    pub(super) viewport: (u32, u32),
    pub(super) local_font_database: Option<&'a QiCutOpenFilmPageFontDatabase>,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmPageFontFace {
    id: fontdb::ID,
    weight: u16,
    style: super::QiCutFontStyle,
}

fn qicut_page_system_font_database() -> &'static fontdb::Database {
    static SYSTEM_FONTS: OnceLock<fontdb::Database> = OnceLock::new();
    SYSTEM_FONTS.get_or_init(|| {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        database
    })
}

pub(super) struct QiCutOpenFilmPageFontDatabase {
    database: fontdb::Database,
    faces_by_alias: BTreeMap<String, Vec<QiCutOpenFilmPageFontFace>>,
}

pub(super) fn qicut_page_local_font_database(
    project_root: &Path,
    page_document_path: &str,
    project_fonts: &[qicut_project::QiCutProjectFont],
) -> Result<QiCutOpenFilmPageFontDatabase, String> {
    let canonical_root = std::fs::canonicalize(project_root)
        .map_err(|error| format!("project root could not be resolved for local fonts: {error}"))?;
    let mut database = fontdb::Database::new();
    let mut loaded_faces = BTreeMap::<PathBuf, Vec<fontdb::ID>>::new();
    let mut faces_by_alias = BTreeMap::<String, Vec<QiCutOpenFilmPageFontFace>>::new();
    for font in project_fonts.iter().filter(|font| {
        font.openfilm_sources
            .iter()
            .any(|source| source.document_path == page_document_path)
    }) {
        let Ok(path) = std::fs::canonicalize(project_root.join(&font.relative_path)) else {
            continue;
        };
        if !path.starts_with(&canonical_root) {
            return Err(format!(
                "project font {:?} resolves outside the project",
                font.family
            ));
        }
        if !path.is_file() {
            continue;
        }
        if !loaded_faces.contains_key(&path) {
            let face_ids = database.load_font_source(fontdb::Source::File(path.clone()));
            if face_ids.is_empty() {
                continue;
            }
            loaded_faces.insert(path.clone(), face_ids.into_iter().collect());
        }
        let alias = font.family.trim().to_lowercase();
        let aliases = faces_by_alias.entry(alias).or_default();
        for face_id in loaded_faces.get(&path).into_iter().flatten() {
            let face = QiCutOpenFilmPageFontFace {
                id: *face_id,
                weight: font.weight,
                style: font.style,
            };
            if !aliases.iter().any(|existing| {
                existing.id == face.id
                    && existing.weight == face.weight
                    && existing.style == face.style
            }) {
                aliases.push(face);
            }
        }
    }
    Ok(QiCutOpenFilmPageFontDatabase {
        database,
        faces_by_alias,
    })
}

pub(super) fn qicut_page_text_baseline(
    index: usize,
    text: Option<&str>,
    height: u32,
    font_size: f64,
    context: &QiCutOpenFilmBaselineContext<'_>,
) -> f64 {
    qicut_page_flex_item_baseline(index, text, height, font_size, context)
}

fn qicut_page_flex_item_baseline(
    index: usize,
    text: Option<&str>,
    height: u32,
    font_size: f64,
    context: &QiCutOpenFilmBaselineContext<'_>,
) -> f64 {
    let Some(node) = context.nodes.get(index) else {
        return f64::from(height);
    };
    let Some(declarations) = context.styles.get(index) else {
        return f64::from(height);
    };
    let has_text = text
        .or_else(|| (!node.text.trim().is_empty()).then_some(node.text.as_str()))
        .is_some_and(|text| !text.is_empty());
    if !has_text {
        return f64::from(height);
    }

    let font_family = super::qicut_page_inherited_css_value(
        index,
        context.nodes,
        context.styles,
        declarations,
        "font-family",
    )
    .map(|value| super::qicut_page_font_family(&value))
    .unwrap_or_else(|| "Times New Roman".to_owned());
    let font_weight = super::qicut_page_inherited_css_value(
        index,
        context.nodes,
        context.styles,
        declarations,
        "font-weight",
    )
    .and_then(|value| super::qicut_parse_page_font_weight(&value))
    .unwrap_or(400.0);
    let font_style = super::qicut_page_inherited_css_value(
        index,
        context.nodes,
        context.styles,
        declarations,
        "font-style",
    )
    .and_then(|value| super::qicut_parse_page_font_style(&value))
    .unwrap_or(super::QiCutFontStyle::Normal);
    let font_face_style = match font_style {
        super::QiCutFontStyle::Normal => fontdb::Style::Normal,
        super::QiCutFontStyle::Italic => fontdb::Style::Italic,
        super::QiCutFontStyle::Oblique => fontdb::Style::Oblique,
    };
    let measure_ascent = |database: &fontdb::Database, face_id: fontdb::ID| {
        database
            .with_face_data(face_id, |data, face_index| {
                let font = FontRef::from_index(data, face_index).ok()?;
                let units_per_em = f64::from(font.head().ok()?.units_per_em());
                if units_per_em <= 0.0 {
                    return None;
                }
                let ascent = font
                    .os2()
                    .ok()
                    .map(|table| table.s_typo_ascender())
                    .filter(|ascent| *ascent > 0)
                    .map(f64::from)
                    .or_else(|| {
                        font.hhea()
                            .ok()
                            .map(|table| i16::from(table.ascender()))
                            .filter(|ascent| *ascent > 0)
                            .map(f64::from)
                    })?;
                Some((ascent / units_per_em).clamp(0.5, 1.5))
            })
            .flatten()
    };
    let ascent_em = context
        .local_font_database
        .and_then(|local_fonts| {
            let faces = local_fonts
                .faces_by_alias
                .get(&font_family.to_lowercase())?;
            let requested_weight = font_weight.round().clamp(1.0, 1000.0) as u16;
            let selected_face = faces.iter().min_by_key(|face| {
                (
                    u8::from(face.style != font_style),
                    face.weight.abs_diff(requested_weight),
                )
            })?;
            measure_ascent(&local_fonts.database, selected_face.id)
        })
        .or_else(|| {
            let families = [
                fontdb::Family::Name(&font_family),
                fontdb::Family::SansSerif,
            ];
            let query = fontdb::Query {
                families: &families,
                weight: fontdb::Weight(font_weight.round().clamp(1.0, 1000.0) as u16),
                style: font_face_style,
                ..fontdb::Query::default()
            };
            qicut_page_system_font_database()
                .query(&query)
                .and_then(|face_id| measure_ascent(qicut_page_system_font_database(), face_id))
        })
        .unwrap_or(0.8);
    let line_height = super::qicut_resolve_page_line_height(
        index,
        context.nodes,
        context.styles,
        declarations,
        font_size,
    )
    .ok()
    .flatten()
    .unwrap_or(font_size * 1.2);
    let padding_top = qicut_page_padding(
        declarations,
        font_size,
        context.viewport,
        qicut_page_containing_dimensions(index, context.nodes, context.styles, context.viewport).0,
    )
    .map(|padding| padding[0])
    .unwrap_or(0.0);
    (padding_top + (line_height - font_size) / 2.0 + font_size * ascent_em)
        .clamp(0.0, f64::from(height))
}

#[derive(Clone)]
struct QiCutOpenFilmFlexSizing {
    grow: f64,
    shrink: f64,
    basis: String,
}

struct QiCutOpenFilmFlexContext<'a> {
    nodes: &'a [QiCutOpenFilmNode],
    styles: &'a [Vec<(String, String)>],
    viewport: (u32, u32),
    direction: &'a str,
    main_reference: u32,
    cross_reference: u32,
    font_size: f64,
    depth: usize,
}

fn qicut_page_flex_sizing(style: &[(String, String)]) -> Option<QiCutOpenFilmFlexSizing> {
    let mut sizing = QiCutOpenFilmFlexSizing {
        grow: 0.0,
        shrink: 1.0,
        basis: "auto".to_owned(),
    };
    for (property, value) in style {
        match property.to_ascii_lowercase().as_str() {
            "flex" => sizing = qicut_page_parse_flex_shorthand(value)?,
            "flex-grow" => {
                sizing.grow = value.trim().parse::<f64>().ok()?;
                if !sizing.grow.is_finite() || sizing.grow < 0.0 {
                    return None;
                }
            }
            "flex-shrink" => {
                sizing.shrink = value.trim().parse::<f64>().ok()?;
                if !sizing.shrink.is_finite() || sizing.shrink < 0.0 {
                    return None;
                }
            }
            "flex-basis" => sizing.basis = value.trim().to_owned(),
            _ => {}
        }
    }
    Some(sizing)
}

fn qicut_page_parse_flex_shorthand(value: &str) -> Option<QiCutOpenFilmFlexSizing> {
    let value = value.trim().to_ascii_lowercase();
    let sizing = match value.as_str() {
        "none" => QiCutOpenFilmFlexSizing {
            grow: 0.0,
            shrink: 0.0,
            basis: "auto".to_owned(),
        },
        "auto" => QiCutOpenFilmFlexSizing {
            grow: 1.0,
            shrink: 1.0,
            basis: "auto".to_owned(),
        },
        "initial" => QiCutOpenFilmFlexSizing {
            grow: 0.0,
            shrink: 1.0,
            basis: "auto".to_owned(),
        },
        _ => {
            let tokens = qicut_page_css_space_tokens(&value);
            let grow = tokens.first()?.parse::<f64>().ok()?;
            if !grow.is_finite() || grow < 0.0 {
                return None;
            }
            let (shrink, basis) = match tokens.as_slice() {
                [_] => (1.0, "0%".to_owned()),
                [_, second] => {
                    if let Ok(shrink) = second.parse::<f64>() {
                        if !shrink.is_finite() || shrink < 0.0 {
                            return None;
                        }
                        (shrink, "0%".to_owned())
                    } else {
                        (1.0, (*second).to_owned())
                    }
                }
                [_, second, third] => {
                    let shrink = second.parse::<f64>().ok()?;
                    if !shrink.is_finite() || shrink < 0.0 {
                        return None;
                    }
                    (shrink, (*third).to_owned())
                }
                _ => return None,
            };
            QiCutOpenFilmFlexSizing {
                grow,
                shrink,
                basis,
            }
        }
    };
    if sizing.basis.eq_ignore_ascii_case("auto")
        || qicut_page_css_length(&sizing.basis, 1_000, (1920, 1080), 32.0)
            .is_ok_and(|length| length >= 0.0)
    {
        Some(sizing)
    } else {
        None
    }
}

fn qicut_page_flex_item_main_limits(
    style: &[(String, String)],
    direction: &str,
    percentage_reference: u32,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<(f64, f64)> {
    let (minimum, maximum) = if direction == "row" {
        ("min-width", "max-width")
    } else {
        ("min-height", "max-height")
    };
    let parse_limit = |property: &str, fallback: f64| -> Option<f64> {
        let Some(value) = qicut_page_css_value(style, property) else {
            return Some(fallback);
        };
        if value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("auto") {
            return Some(fallback);
        }
        qicut_page_css_length(value, percentage_reference, viewport, font_size)
            .ok()
            .filter(|size| size.is_finite() && (0.0..=16_384.0).contains(size))
    };
    let minimum = parse_limit(minimum, 0.0)?;
    let maximum = parse_limit(maximum, 16_384.0)?;
    (minimum <= maximum).then_some((minimum, maximum))
}

fn qicut_page_flex_base_dimensions(
    index: usize,
    text: Option<&str>,
    sizing: &QiCutOpenFilmFlexSizing,
    context: &QiCutOpenFilmFlexContext<'_>,
) -> Option<(u32, u32, f64, f64, f64)> {
    let node = context.nodes.get(index)?;
    let style = context.styles.get(index)?;
    let intrinsic = qicut_page_intrinsic_dimensions_at_depth(
        index,
        context.nodes,
        context.styles,
        context.viewport,
        text.or_else(|| (!node.text.trim().is_empty()).then_some(node.text.as_str())),
        context.depth + 1,
    );
    let (intrinsic_width, intrinsic_height) = intrinsic.unwrap_or((0, 0));
    let (main_intrinsic, cross_intrinsic, cross_dimension) = if context.direction == "row" {
        (intrinsic_width, intrinsic_height, "height")
    } else {
        (intrinsic_height, intrinsic_width, "width")
    };
    let basis_size = if sizing.basis.eq_ignore_ascii_case("auto") {
        f64::from(main_intrinsic)
    } else {
        qicut_page_css_length(
            &sizing.basis,
            context.main_reference,
            context.viewport,
            context.font_size,
        )
        .ok()?
    };
    if !(0.0..=16_384.0).contains(&basis_size) {
        return None;
    }
    let cross_size = if intrinsic.is_some() {
        f64::from(cross_intrinsic)
    } else {
        qicut_page_css_value(style, cross_dimension)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
            .and_then(|value| {
                qicut_page_css_length(
                    value,
                    context.cross_reference,
                    context.viewport,
                    context.font_size,
                )
                .ok()
            })
            .unwrap_or(0.0)
    };
    if !(0.0..=16_384.0).contains(&cross_size) {
        return None;
    }
    let (minimum, maximum) = qicut_page_flex_item_main_limits(
        style,
        context.direction,
        context.main_reference,
        context.viewport,
        context.font_size,
    )?;
    let main_size = basis_size.clamp(minimum, maximum);
    let main_size_px = main_size.round() as u32;
    let cross_size_px = cross_size.round() as u32;
    let (width, height) = if context.direction == "row" {
        (main_size_px, cross_size_px)
    } else {
        (cross_size_px, main_size_px)
    };
    Some((width, height, main_size, minimum, maximum))
}

fn qicut_page_flex_main_sizes(
    items: &[QiCutOpenFilmFlexItem],
    direction: &str,
    main_available: f64,
    gap: f64,
) -> Option<Vec<f64>> {
    let (start_margin, end_margin) = if direction == "row" { (3, 1) } else { (0, 2) };
    let mut sizes = items.iter().map(|item| item.main_size).collect::<Vec<_>>();
    let spacing = items
        .iter()
        .map(|item| item.margin[start_margin] + item.margin[end_margin])
        .sum::<f64>()
        + gap * items.len().saturating_sub(1) as f64;
    let mut free = main_available - sizes.iter().sum::<f64>() - spacing;
    if free > 0.5 {
        let mut active = items
            .iter()
            .enumerate()
            .map(|(index, item)| item.grow > 0.0 && sizes[index] + 0.5 < item.max_main)
            .collect::<Vec<_>>();
        for _ in 0..=items.len() {
            let total_grow = items
                .iter()
                .enumerate()
                .filter(|(index, _)| active[*index])
                .map(|(_, item)| item.grow)
                .sum::<f64>();
            if total_grow <= 0.0 || free <= 0.5 {
                break;
            }
            let mut consumed = 0.0;
            for (index, item) in items.iter().enumerate() {
                if !active[index] {
                    continue;
                }
                let candidate = sizes[index] + free * item.grow / total_grow;
                let resolved = candidate.min(item.max_main);
                consumed += resolved - sizes[index];
                sizes[index] = resolved;
                active[index] = resolved + 0.5 < item.max_main;
            }
            if consumed <= 0.5 {
                break;
            }
            free -= consumed;
        }
    } else if free < -0.5 {
        let mut deficit = -free;
        let mut active = items
            .iter()
            .enumerate()
            .map(|(index, item)| item.shrink > 0.0 && sizes[index] > item.min_main + 0.5)
            .collect::<Vec<_>>();
        for _ in 0..=items.len() {
            let total_shrink = items
                .iter()
                .enumerate()
                .filter(|(index, _)| active[*index])
                .map(|(_, item)| item.shrink * item.main_size)
                .sum::<f64>();
            if total_shrink <= 0.0 || deficit <= 0.5 {
                break;
            }
            let mut consumed = 0.0;
            for (index, item) in items.iter().enumerate() {
                if !active[index] {
                    continue;
                }
                let factor = item.shrink * item.main_size;
                let candidate = sizes[index] - deficit * factor / total_shrink;
                let resolved = candidate.max(item.min_main);
                consumed += sizes[index] - resolved;
                sizes[index] = resolved;
                active[index] = resolved > item.min_main + 0.5;
            }
            if consumed <= 0.5 {
                break;
            }
            deficit -= consumed;
        }
    }
    let used = sizes.iter().sum::<f64>() + spacing;
    (used <= main_available + 0.5
        && sizes
            .iter()
            .all(|size| size.is_finite() && (0.0..=16_384.0).contains(size)))
    .then_some(sizes)
}
/// Resolve an element's box through the bounded native static-page layout subset.
pub(super) fn qicut_page_resolve_layout_box(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
) -> Option<(f64, f64, u32, u32)> {
    qicut_page_resolve_layout_box_at_depth(index, nodes, styles, viewport, text, font_database, 0)
}

fn qicut_page_layout_outer_dimension(
    style: &[(String, String)],
    property: &str,
    content_size_px: u32,
    padding_px: f64,
) -> Option<u32> {
    let size = if qicut_page_css_value(style, property)
        .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
    {
        qicut_page_css_box_dimension(style, f64::from(content_size_px), padding_px).ok()?
    } else {
        f64::from(content_size_px) + padding_px
    };
    (size.is_finite() && (1.0..=16_384.0).contains(&size)).then_some(size.round() as u32)
}

/// Resolve the CSS static horizontal position when an absolute decorative sibling follows only
/// positioned siblings inside a positioned block container.
pub(super) fn qicut_page_auto_left_static_position(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
    depth: usize,
) -> Option<f64> {
    if depth > 64 {
        return None;
    }
    let node = nodes.get(index)?;
    let style = styles.get(index)?;
    if !qicut_page_css_value(style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) || qicut_page_position_value(style, "left")
        .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
        || qicut_page_position_value(style, "right")
            .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
        || qicut_page_position_value(style, "top")
            .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
        || qicut_page_css_value(style, "width").is_none()
        || qicut_page_css_value(style, "height").is_none()
        || !node.text.trim().is_empty()
        || node.replacement_text.is_some()
    {
        return None;
    }
    let parent_index = node.parent?;
    let parent_style = styles.get(parent_index)?;
    if !qicut_page_css_value(parent_style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) || matches!(
        qicut_page_static_display(&nodes[parent_index], parent_style).as_str(),
        "flex" | "inline-flex" | "grid" | "inline-grid"
    ) {
        return None;
    }
    for (sibling_index, sibling) in nodes.iter().enumerate().take(index) {
        if sibling.parent != Some(parent_index) {
            continue;
        }
        let sibling_style = styles.get(sibling_index)?;
        if qicut_page_css_value(sibling_style, "display")
            .is_some_and(|value| value.eq_ignore_ascii_case("none"))
        {
            continue;
        }
        if !qicut_page_css_value(sibling_style, "position").is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "absolute" | "fixed"
            )
        }) {
            return None;
        }
    }
    let (parent_x, _, parent_width, _) = qicut_page_resolve_layout_box_at_depth(
        parent_index,
        nodes,
        styles,
        viewport,
        None,
        font_database,
        depth + 1,
    )?;
    let font_size =
        qicut_page_computed_font_size_px(parent_index, nodes, styles, viewport).unwrap_or(32.0);
    let padding = qicut_page_padding(
        parent_style,
        font_size,
        viewport,
        qicut_page_containing_dimensions(parent_index, nodes, styles, viewport).0,
    )
    .ok()?;
    let left = parent_x + padding[3];
    (left.is_finite() && (0.0..=f64::from(parent_width)).contains(&left)).then_some(left)
}

fn qicut_page_resolve_layout_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
    depth: usize,
) -> Option<(f64, f64, u32, u32)> {
    if depth > 64 {
        return None;
    }
    let node = nodes.get(index)?;
    let style = styles.get(index)?;
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let font_size =
        qicut_page_computed_font_size_px(index, nodes, styles, viewport).unwrap_or(32.0);
    let padding = qicut_page_padding(style, font_size, viewport, containing.0).ok()?;
    if qicut_page_css_value(style, "position").is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "absolute" | "fixed"
        )
    }) {
        let mut positioned_style = style.clone();
        if let Some(left) = qicut_page_auto_left_static_position(
            index,
            nodes,
            styles,
            viewport,
            font_database,
            depth + 1,
        ) {
            positioned_style.push(("left".to_owned(), format!("{left}px")));
        }
        let has_children = nodes.iter().any(|child| child.parent == Some(index));
        if has_children
            && node.text.trim().is_empty()
            && let Some((natural_width, natural_height)) = qicut_page_intrinsic_dimensions_at_depth(
                index,
                nodes,
                styles,
                viewport,
                None,
                depth + 1,
            )
        {
            let horizontal_stretch = ["left", "right"].into_iter().all(|edge| {
                qicut_page_position_value(style, edge)
                    .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
            });
            let vertical_stretch = ["top", "bottom"].into_iter().all(|edge| {
                qicut_page_position_value(style, edge)
                    .is_some_and(|value| !value.eq_ignore_ascii_case("auto"))
            });
            if !horizontal_stretch
                && qicut_page_css_value(style, "width")
                    .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
            {
                let content_width = qicut_page_css_content_dimension(
                    style,
                    f64::from(natural_width),
                    padding[1] + padding[3],
                )?;
                positioned_style.push(("width".to_owned(), format!("{content_width}px")));
            }
            if !vertical_stretch
                && qicut_page_css_value(style, "height")
                    .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
            {
                let content_height = qicut_page_css_content_dimension(
                    style,
                    f64::from(natural_height),
                    padding[0] + padding[2],
                )?;
                positioned_style.push(("height".to_owned(), format!("{content_height}px")));
            }
        }
        return qicut_page_resolve_box(
            &node.element,
            &positioned_style,
            containing,
            font_size,
            text,
            viewport,
        )
        .ok();
    }
    let parent_index = node.parent?;
    let parent_style = styles.get(parent_index)?;
    match qicut_page_static_display(&nodes[parent_index], parent_style).as_str() {
        "flex" | "inline-flex" => qicut_page_resolve_flex_item_box_at_depth(
            index,
            nodes,
            styles,
            viewport,
            text,
            font_database,
            depth + 1,
        ),
        "grid" | "inline-grid" => qicut_page_resolve_grid_item_box_at_depth(
            index,
            nodes,
            styles,
            viewport,
            text,
            font_database,
            depth + 1,
        ),
        _ => qicut_page_resolve_flow_item_box_at_depth(
            index,
            nodes,
            styles,
            viewport,
            text,
            font_database,
            depth + 1,
        ),
    }
}

/// Resolve a flex item against the positioned or recursively laid out flex parent.
fn qicut_page_resolve_flex_item_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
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
    let flex_flow = qicut_page_flex_flow(parent_style)?;
    let direction = flex_flow.direction;
    let flex_wrap = flex_flow.wrap;
    if !qicut_page_css_value(parent_style, "direction")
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
        font_database,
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

    let main_available = if direction == "row" {
        content_width
    } else {
        content_height
    };
    let cross_available = if direction == "row" {
        content_height
    } else {
        content_width
    };
    let main_reference = main_available.round() as u32;
    let cross_reference = cross_available.round() as u32;
    let mut items = Vec::with_capacity(visible_children.len());
    for (child_index, child) in visible_children {
        let style = &styles[child_index];
        let position = qicut_page_css_value(style, "position").unwrap_or("static");
        if !matches!(
            position.trim().to_ascii_lowercase().as_str(),
            "static" | "relative"
        ) || qicut_page_css_value(style, "align-self").is_some_and(|value| {
            !value.eq_ignore_ascii_case("auto")
                && qicut_page_flex_alignment(value, direction).is_none()
        }) || ["left", "right", "top", "bottom", "inset"]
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
        let sizing = qicut_page_flex_sizing(style)?;
        let flex_context = QiCutOpenFilmFlexContext {
            nodes,
            styles,
            viewport,
            direction,
            main_reference,
            cross_reference,
            font_size: child_font_size,
            depth: depth + 1,
        };
        let (width, height, main_size, min_main, max_main) =
            qicut_page_flex_base_dimensions(child_index, child_text, &sizing, &flex_context)?;
        let margin = qicut_page_margin(
            style,
            child_font_size,
            viewport,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport).0,
        )
        .ok()?;
        let order = qicut_page_css_value(style, "order")
            .map_or(Some(0), |value| value.parse::<i32>().ok())?;
        let item_align = qicut_page_css_value(style, "align-self")
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
            .or_else(|| qicut_page_css_value(parent_style, "align-items"))
            .unwrap_or("stretch");
        let baseline = if qicut_page_flex_alignment(item_align, direction) == Some("baseline") {
            qicut_page_flex_item_baseline(
                child_index,
                child_text,
                height,
                child_font_size,
                &QiCutOpenFilmBaselineContext {
                    nodes,
                    styles,
                    viewport,
                    local_font_database: font_database,
                },
            )
        } else if direction == "row" {
            f64::from(height)
        } else {
            f64::from(width)
        };
        items.push(QiCutOpenFilmFlexItem {
            node_index: child_index,
            order,
            width,
            height,
            baseline,
            margin,
            main_size,
            grow: sizing.grow,
            shrink: sizing.shrink,
            min_main,
            max_main,
        });
    }
    items.sort_by_key(|item| (item.order, item.node_index));
    let target_position = items.iter().position(|item| item.node_index == index)?;
    let main_start_margin = match (direction, flex_flow.reverse_main) {
        ("row", false) => 3,
        ("row", true) => 1,
        ("column", false) => 0,
        ("column", true) => 2,
        _ => return None,
    };
    let main_end_margin = match (direction, flex_flow.reverse_main) {
        ("row", false) => 1,
        ("row", true) => 3,
        ("column", false) => 2,
        ("column", true) => 0,
        _ => return None,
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
    let mut line_ranges = Vec::<(usize, usize)>::new();
    let mut line_start = 0;
    let mut line_main_used = 0.0;
    for (position, item) in items.iter().enumerate() {
        let item_outer_main = item.main_size + item_main_margins(item);
        let preceding_gap = if position == line_start { 0.0 } else { gap };
        if flex_wrap == "wrap"
            && position > line_start
            && line_main_used + preceding_gap + item_outer_main > main_available + 0.5
        {
            line_ranges.push((line_start, position));
            line_start = position;
            line_main_used = item_outer_main;
        } else {
            line_main_used += preceding_gap + item_outer_main;
        }
    }
    line_ranges.push((line_start, items.len()));
    let target_line = line_ranges
        .iter()
        .position(|(start, end)| (*start..*end).contains(&target_position))?;
    let (target_line_start, target_line_end) = line_ranges[target_line];
    let line_cross_gap_property = if direction == "row" {
        "row-gap"
    } else {
        "column-gap"
    };
    let line_cross_gap = qicut_page_flex_gap(
        parent_style,
        line_cross_gap_property,
        direction != "row",
        if direction == "row" {
            parent_height
        } else {
            parent_width
        },
        viewport,
        parent_font_size,
    )?;
    let cross_start_margin = if direction == "row" { 0 } else { 3 };
    let cross_end_margin = if direction == "row" { 2 } else { 1 };
    let line_metrics = line_ranges
        .iter()
        .map(|(start, end)| {
            let mut line_cross_size = items[*start..*end]
                .iter()
                .map(|item| {
                    let cross_size = if direction == "row" {
                        f64::from(item.height)
                    } else {
                        f64::from(item.width)
                    };
                    cross_size + item.margin[cross_start_margin] + item.margin[cross_end_margin]
                })
                .fold(0.0_f64, f64::max);
            let mut baseline_ascent = 0.0_f64;
            let mut baseline_descent = 0.0_f64;
            let mut has_baseline_item = false;
            if direction == "row" {
                for item in &items[*start..*end] {
                    let item_style = &styles[item.node_index];
                    let align_value = qicut_page_css_value(item_style, "align-self")
                        .filter(|value| !value.eq_ignore_ascii_case("auto"))
                        .or_else(|| qicut_page_css_value(parent_style, "align-items"))
                        .unwrap_or("stretch");
                    if qicut_page_flex_alignment(align_value, direction) != Some("baseline") {
                        continue;
                    }
                    has_baseline_item = true;
                    let cross_size = f64::from(item.height);
                    baseline_ascent = baseline_ascent.max(item.margin[0] + item.baseline);
                    baseline_descent =
                        baseline_descent.max(item.margin[2] + cross_size - item.baseline);
                }
            }
            if has_baseline_item {
                line_cross_size = line_cross_size.max(baseline_ascent + baseline_descent);
                (line_cross_size, Some(baseline_ascent))
            } else {
                (line_cross_size, None)
            }
        })
        .collect::<Vec<_>>();
    let line_baselines = line_metrics
        .iter()
        .map(|(_, baseline)| *baseline)
        .collect::<Vec<_>>();
    let mut line_cross_sizes = line_metrics
        .into_iter()
        .map(|(line_cross_size, _)| line_cross_size)
        .collect::<Vec<_>>();
    let (line_cross_offset, distributed_line_gap) = if flex_wrap == "nowrap" {
        line_cross_sizes[0] = cross_available;
        (0.0, line_cross_gap)
    } else {
        let align_content_value = qicut_page_css_value(parent_style, "align-content")
            .unwrap_or("stretch")
            .trim()
            .to_ascii_lowercase();
        let align_content = qicut_page_grid_alignment(&align_content_value)
            .map(str::to_owned)
            .or_else(|| {
                matches!(
                    align_content_value.as_str(),
                    "space-between" | "space-around" | "space-evenly"
                )
                .then_some(align_content_value)
            })?;
        let occupied_cross = line_cross_sizes.iter().sum::<f64>()
            + line_cross_gap * line_cross_sizes.len().saturating_sub(1) as f64;
        let free_cross = (cross_available - occupied_cross).max(0.0);
        if align_content == "stretch" && !line_cross_sizes.is_empty() {
            let extra_per_line = free_cross / line_cross_sizes.len() as f64;
            line_cross_sizes
                .iter_mut()
                .for_each(|size| *size += extra_per_line);
        }
        let align_gap = match align_content.as_str() {
            "space-between" if line_cross_sizes.len() > 1 => {
                line_cross_gap + free_cross / (line_cross_sizes.len() - 1) as f64
            }
            "space-around" => line_cross_gap + free_cross / line_cross_sizes.len() as f64,
            "space-evenly" => line_cross_gap + free_cross / (line_cross_sizes.len() + 1) as f64,
            _ => line_cross_gap,
        };
        let offset = match align_content.as_str() {
            "end" => free_cross,
            "center" => free_cross / 2.0,
            "space-around" => free_cross / (line_cross_sizes.len() as f64 * 2.0),
            "space-evenly" => free_cross / (line_cross_sizes.len() as f64 + 1.0),
            _ => 0.0,
        };
        (offset, align_gap)
    };
    let mut target_line_cross_offset = line_cross_offset;
    for size in line_cross_sizes.iter().take(target_line) {
        target_line_cross_offset += size + distributed_line_gap;
    }
    let target_line_cross_size = line_cross_sizes[target_line];
    if flex_flow.reverse_cross {
        target_line_cross_offset =
            cross_available - target_line_cross_offset - target_line_cross_size;
    }
    let line_items = &items[target_line_start..target_line_end];
    let line_target_position = target_position - target_line_start;
    let justify_value =
        qicut_page_css_value(parent_style, "justify-content").unwrap_or("flex-start");
    let justify = qicut_page_grid_alignment(justify_value)
        .map(|alignment| match alignment {
            "stretch" => "flex-start".to_owned(),
            value => value.to_owned(),
        })
        .or_else(|| {
            matches!(
                justify_value.trim().to_ascii_lowercase().as_str(),
                "space-between" | "space-around" | "space-evenly"
            )
            .then(|| justify_value.trim().to_ascii_lowercase())
        })?;
    let align_value = qicut_page_css_value(&styles[index], "align-self")
        .filter(|value| !value.eq_ignore_ascii_case("auto"))
        .or_else(|| qicut_page_css_value(parent_style, "align-items"))
        .unwrap_or("stretch");
    let align = qicut_page_flex_alignment(align_value, direction)?;
    let align = if flex_flow.reverse_cross {
        match align {
            "start" => "end",
            "end" => "start",
            value => value,
        }
    } else {
        align
    };
    let align = align.to_owned();
    let main_sizes = qicut_page_flex_main_sizes(line_items, direction, main_available, gap)?;
    let total_main = main_sizes.iter().sum::<f64>()
        + line_items.iter().map(item_main_margins).sum::<f64>()
        + gap * line_items.len().saturating_sub(1) as f64;
    let mut item_width = items[target_position].width;
    let mut item_height = items[target_position].height;
    if direction == "row" {
        item_width = main_sizes[line_target_position].round() as u32;
    } else {
        item_height = main_sizes[line_target_position].round() as u32;
    }
    let free_main = (main_available - total_main).max(0.0);
    let distributed_gap = match justify.as_str() {
        "flex-start" | "start" | "flex-end" | "end" | "center" => gap,
        "space-between" if line_items.len() > 1 => gap + free_main / (line_items.len() - 1) as f64,
        "space-around" => gap + free_main / line_items.len() as f64,
        "space-evenly" => gap + free_main / (line_items.len() + 1) as f64,
        "space-between" => gap,
        _ => return None,
    };
    let mut main_offset = match justify.as_str() {
        "flex-start" | "start" | "space-between" => 0.0,
        "center" => free_main / 2.0,
        "flex-end" | "end" => free_main,
        "space-around" => free_main / (line_items.len() as f64 * 2.0),
        "space-evenly" => free_main / (line_items.len() as f64 + 1.0),
        _ => return None,
    };
    for (item, size) in line_items
        .iter()
        .zip(&main_sizes)
        .take(line_target_position)
    {
        main_offset += size + item_main_margins(item) + distributed_gap;
    }
    main_offset += items[target_position].margin[main_start_margin];
    let target_margin = items[target_position].margin;
    let cross_available = target_line_cross_size;
    let (cross_start_margin_index, cross_end_margin_index) =
        match (direction, flex_flow.reverse_cross) {
            ("row", false) => (0, 2),
            ("row", true) => (2, 0),
            ("column", false) => (3, 1),
            ("column", true) => (1, 3),
            _ => return None,
        };
    let cross_start_margin = target_margin[cross_start_margin_index];
    let cross_end_margin = target_margin[cross_end_margin_index];
    let cross_dimension = if direction == "row" {
        "height"
    } else {
        "width"
    };
    let cross_size_is_auto = qicut_page_css_value(&styles[index], cross_dimension)
        .is_none_or(|value| value.eq_ignore_ascii_case("auto"));
    let cross_offset = match (direction, align.as_str()) {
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
        ("row", "flex-start" | "start" | "stretch") => cross_start_margin,
        ("row", "center") => {
            (cross_available - f64::from(item_height) - cross_start_margin - cross_end_margin) / 2.0
                + cross_start_margin
        }
        ("row", "flex-end" | "end") => cross_available - f64::from(item_height) - cross_end_margin,
        ("row", "baseline") => line_baselines[target_line]? - items[target_position].baseline,
        ("column", "flex-start" | "start" | "stretch") => cross_start_margin,
        ("column", "center") => {
            (cross_available - f64::from(item_width) - cross_start_margin - cross_end_margin) / 2.0
                + cross_start_margin
        }
        ("column", "flex-end" | "end") => {
            cross_available - f64::from(item_width) - cross_end_margin
        }
        _ => return None,
    };
    let (item_x, item_y) = if direction == "row" {
        let main_x = if flex_flow.reverse_main {
            content_x + main_available - main_offset - f64::from(item_width)
        } else {
            content_x + main_offset
        };
        (main_x, content_y + target_line_cross_offset + cross_offset)
    } else {
        let main_y = if flex_flow.reverse_main {
            content_y + main_available - main_offset - f64::from(item_height)
        } else {
            content_y + main_offset
        };
        (content_x + target_line_cross_offset + cross_offset, main_y)
    };
    Some((item_x, item_y, item_width, item_height))
}

fn qicut_page_resolve_grid_item_box_at_depth(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    text: Option<&str>,
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
    depth: usize,
) -> Option<(f64, f64, u32, u32)> {
    if depth > 64 {
        return None;
    }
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
    let parent_style = styles.get(parent_index)?;
    if !matches!(
        qicut_page_static_display(&nodes[parent_index], parent_style).as_str(),
        "grid" | "inline-grid"
    ) {
        return None;
    }
    let children = qicut_page_grid_visible_children(parent_index, nodes, styles);
    if !children.contains(&index) || !qicut_page_grid_tracks_are_supported(parent_style) {
        return None;
    }
    if !qicut_page_grid_uses_single_cell_layout(parent_style, &children, styles) {
        return qicut_page_resolve_multicell_grid_item_at_depth(
            index,
            &children,
            QiCutOpenFilmGridResolveContext {
                nodes,
                styles,
                viewport,
                text,
                font_database,
                depth: depth + 1,
            },
        );
    }

    let (parent_x, parent_y, parent_width, parent_height) = qicut_page_resolve_layout_box_at_depth(
        parent_index,
        nodes,
        styles,
        viewport,
        None,
        font_database,
        depth + 1,
    )?;
    let parent_font_size =
        qicut_page_computed_font_size_px(parent_index, nodes, styles, viewport).unwrap_or(32.0);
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
    let content_size = (content_width.round() as u32, content_height.round() as u32);
    let mut natural_width = 0.0_f64;
    let mut natural_height = 0.0_f64;
    for child_index in &children {
        let child = &nodes[*child_index];
        let child_text = if *child_index == index {
            text.or_else(|| {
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
            })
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
        let (width, height) = qicut_page_intrinsic_dimensions_at_depth(
            *child_index,
            nodes,
            styles,
            viewport,
            child_text,
            depth + 1,
        )?;
        let child_font_size =
            qicut_page_computed_font_size_px(*child_index, nodes, styles, viewport)
                .unwrap_or(parent_font_size);
        let margin = qicut_page_margin(
            &styles[*child_index],
            child_font_size,
            viewport,
            content_size.0,
        )
        .ok()?;
        natural_width = natural_width.max(f64::from(width) + margin[1] + margin[3]);
        natural_height = natural_height.max(f64::from(height) + margin[0] + margin[2]);
    }
    let normalize_track = |value: &str| value.to_ascii_lowercase().replace(' ', "");
    let cell_width = match qicut_page_css_value(parent_style, "grid-template-columns")
        .map(normalize_track)
        .as_deref()
    {
        Some("minmax(0,1fr)" | "1fr") => content_width,
        Some("auto" | "none") | None => natural_width,
        _ => return None,
    };
    let cell_height = match qicut_page_css_value(parent_style, "grid-template-rows")
        .map(normalize_track)
        .as_deref()
    {
        Some("1fr") => content_height,
        Some("auto" | "none") | None => natural_height,
        _ => return None,
    };
    if !(1.0..=16_384.0).contains(&cell_width) || !(1.0..=16_384.0).contains(&cell_height) {
        return None;
    }
    let track_x = qicut_page_grid_track_offset(
        qicut_page_css_value(parent_style, "justify-content").unwrap_or("stretch"),
        content_width,
        cell_width,
    )?;
    let track_y = qicut_page_grid_track_offset(
        qicut_page_css_value(parent_style, "align-content").unwrap_or("stretch"),
        content_height,
        cell_height,
    )?;
    let margin = qicut_page_margin(item_style, parent_font_size, viewport, content_size.0).ok()?;
    let (mut width, mut height) =
        qicut_page_intrinsic_dimensions_at_depth(index, nodes, styles, viewport, text, depth + 1)?;
    let justify_self = qicut_page_css_value(item_style, "justify-self")
        .filter(|value| !value.eq_ignore_ascii_case("auto"))
        .or_else(|| {
            qicut_page_css_value(parent_style, "justify-items")
                .filter(|value| !value.eq_ignore_ascii_case("auto"))
        })
        .unwrap_or("stretch");
    let align_self = qicut_page_css_value(item_style, "align-self")
        .filter(|value| !value.eq_ignore_ascii_case("auto"))
        .or_else(|| {
            qicut_page_css_value(parent_style, "align-items")
                .filter(|value| !value.eq_ignore_ascii_case("auto"))
        })
        .unwrap_or("stretch");
    let justify_self = qicut_page_grid_alignment(justify_self)?;
    let align_self = qicut_page_grid_alignment(align_self)?;
    if justify_self == "stretch"
        && qicut_page_css_value(item_style, "width")
            .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
    {
        width = (cell_width - margin[1] - margin[3]).max(1.0).round() as u32;
    }
    if align_self == "stretch"
        && qicut_page_css_value(item_style, "height")
            .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
    {
        height = (cell_height - margin[0] - margin[2]).max(1.0).round() as u32;
    }
    let item_x = qicut_page_grid_item_offset(
        justify_self,
        cell_width,
        f64::from(width),
        margin[3],
        margin[1],
    )?;
    let item_y = qicut_page_grid_item_offset(
        align_self,
        cell_height,
        f64::from(height),
        margin[0],
        margin[2],
    )?;
    Some((
        content_x + track_x + item_x,
        content_y + track_y + item_y,
        width,
        height,
    ))
}

fn qicut_page_grid_alignment(value: &str) -> Option<&str> {
    let mut tokens = value.split_ascii_whitespace();
    let first = tokens.next()?.to_ascii_lowercase();
    let alignment = if matches!(first.as_str(), "safe" | "unsafe") {
        tokens.next()?.to_ascii_lowercase()
    } else {
        first
    };
    if tokens.next().is_some() {
        return None;
    }
    match alignment.as_str() {
        "normal" | "stretch" => Some("stretch"),
        "start" | "flex-start" | "self-start" | "left" => Some("start"),
        "end" | "flex-end" | "self-end" | "right" => Some("end"),
        "center" => Some("center"),
        _ => None,
    }
}

fn qicut_page_grid_track_offset(alignment: &str, available: f64, size: f64) -> Option<f64> {
    match alignment.trim().to_ascii_lowercase().as_str() {
        "normal" | "stretch" | "start" | "flex-start" | "left" => Some(0.0),
        "end" | "flex-end" | "right" => Some(available - size),
        "center" => Some((available - size) / 2.0),
        "space-around" => Some((available - size) / 2.0),
        "space-evenly" => Some((available - size) / 2.0),
        "space-between" => Some(0.0),
        _ => None,
    }
}

fn qicut_page_grid_item_offset(
    alignment: &str,
    available: f64,
    size: f64,
    start_margin: f64,
    end_margin: f64,
) -> Option<f64> {
    match alignment {
        "stretch" | "start" => Some(start_margin),
        "center" => Some((available - size - start_margin - end_margin) / 2.0 + start_margin),
        "end" => Some(available - size - end_margin),
        _ => None,
    }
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
    if !matches!(display.as_str(), "block" | "flex" | "flow-root" | "grid") {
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
        let content_width = qicut_page_resolve_intrinsic_dimension(
            Some(value),
            1,
            parent_content_size.0,
            viewport,
            font_size,
        )?;
        qicut_page_layout_outer_dimension(style, "width", content_width, padding[1] + padding[3])?
    } else {
        let outer_width = f64::from(parent_content_size.0) - margin[1] - margin[3];
        if !(1.0..=16_384.0).contains(&outer_width) {
            return None;
        }
        outer_width.round() as u32
    };
    let height = if let Some(value) = explicit_height {
        let content_height = qicut_page_resolve_intrinsic_dimension(
            Some(value),
            1,
            parent_content_size.1,
            viewport,
            font_size,
        )?;
        qicut_page_layout_outer_dimension(style, "height", content_height, padding[0] + padding[2])?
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
        let content_width = qicut_page_resolve_intrinsic_dimension(
            Some(width),
            1,
            containing.0,
            viewport,
            font_size,
        )?;
        let content_height = qicut_page_resolve_intrinsic_dimension(
            Some(height),
            1,
            containing.1,
            viewport,
            font_size,
        )?;
        let padding = qicut_page_padding(style, font_size, viewport, containing.0).ok()?;
        return Some((
            qicut_page_layout_outer_dimension(
                style,
                "width",
                content_width,
                padding[1] + padding[3],
            )?,
            qicut_page_layout_outer_dimension(
                style,
                "height",
                content_height,
                padding[0] + padding[2],
            )?,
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
    } else if matches!(display.as_str(), "grid" | "inline-grid") {
        qicut_page_grid_intrinsic_dimensions(index, nodes, styles, viewport, font_size, depth + 1)?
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
        qicut_page_layout_outer_dimension(style, "width", width, padding[1] + padding[3])?,
        qicut_page_layout_outer_dimension(style, "height", height, padding[0] + padding[2])?,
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
    let flex_flow = qicut_page_flex_flow(style)?;
    let direction = flex_flow.direction;
    let flex_wrap = flex_flow.wrap;
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let padding = qicut_page_padding(style, font_size, viewport, containing.0).ok()?;
    let wrapping = flex_wrap == "wrap";
    let main_available = if wrapping {
        let (dimension, containing_size, padding_size) = if direction == "row" {
            ("width", containing.0, padding[1] + padding[3])
        } else {
            ("height", containing.1, padding[0] + padding[2])
        };
        if let Some(declared_size) = qicut_page_css_value(style, dimension)
            .filter(|value| !value.eq_ignore_ascii_case("auto"))
        {
            let declared_size =
                qicut_page_css_length(declared_size, containing_size, viewport, font_size).ok()?;
            let outer_size =
                qicut_page_css_box_dimension(style, declared_size, padding_size).ok()?;
            qicut_page_css_content_dimension(style, outer_size, padding_size)?
        } else if direction == "row"
            && qicut_page_static_display(&nodes[index], style) == "flex"
            && nodes[index].parent.is_some_and(|parent_index| {
                matches!(
                    qicut_page_static_display(&nodes[parent_index], &styles[parent_index]).as_str(),
                    "block" | "flow-root"
                )
            })
        {
            let margin = qicut_page_margin(style, font_size, viewport, containing.0).ok()?;
            f64::from(containing.0) - margin[1] - margin[3] - padding[1] - padding[3]
        } else {
            return None;
        }
    } else if direction == "row" {
        f64::from(containing.0)
    } else {
        f64::from(containing.1)
    };
    if !(1.0..=16_384.0).contains(&main_available) {
        return None;
    }
    if wrapping
        && direction == "column"
        && ["gap", "row-gap", "column-gap"]
            .into_iter()
            .any(|property| {
                qicut_page_css_value(style, property).is_some_and(|value| value.contains('%'))
            })
    {
        return None;
    }
    let main_reference = main_available.round() as u32;
    let main_gap_property = if direction == "row" {
        "column-gap"
    } else {
        "row-gap"
    };
    let main_gap = qicut_page_flex_gap(
        style,
        main_gap_property,
        direction == "row",
        main_reference,
        viewport,
        font_size,
    )?;
    let cross_gap_property = if direction == "row" {
        "row-gap"
    } else {
        "column-gap"
    };
    let cross_gap = qicut_page_flex_gap(
        style,
        cross_gap_property,
        direction != "row",
        if direction == "row" {
            main_reference
        } else {
            containing.0
        },
        viewport,
        font_size,
    )?;
    let mut main_total = 0.0_f64;
    let mut cross_max = 0.0_f64;
    let mut count = 0_usize;
    let mut line_main_used = 0.0_f64;
    let mut line_cross_size = 0.0_f64;
    let mut wrapped_cross_total = 0.0_f64;
    let mut line_count = 0_usize;
    let mut line_item_count = 0_usize;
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
        ) {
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
        let child_font_size =
            qicut_page_computed_font_size_px(child_index, nodes, styles, viewport)
                .unwrap_or(font_size);
        let sizing = qicut_page_flex_sizing(child_style)?;
        let cross_reference = if direction == "row" {
            containing.1
        } else {
            containing.0
        };
        let flex_context = QiCutOpenFilmFlexContext {
            nodes,
            styles,
            viewport,
            direction,
            main_reference,
            cross_reference,
            font_size: child_font_size,
            depth: depth + 1,
        };
        let (width, height, main_size, _, _) =
            qicut_page_flex_base_dimensions(child_index, child_text, &sizing, &flex_context)?;
        let margin = qicut_page_margin(
            child_style,
            child_font_size,
            viewport,
            qicut_page_containing_dimensions(child_index, nodes, styles, viewport).0,
        )
        .ok()?;
        let (cross_size, main_margins, cross_size_outer) = if direction == "row" {
            (
                f64::from(height),
                margin[1] + margin[3],
                f64::from(height) + margin[0] + margin[2],
            )
        } else {
            (
                f64::from(width),
                margin[0] + margin[2],
                f64::from(width) + margin[1] + margin[3],
            )
        };
        main_total += main_size + main_margins;
        cross_max = cross_max.max(cross_size_outer.max(cross_size));
        let item_main_outer = main_size
            + if direction == "row" {
                margin[1] + margin[3]
            } else {
                margin[0] + margin[2]
            };
        if wrapping
            && line_count > 0
            && line_main_used + main_gap + item_main_outer > main_available + 0.5
        {
            wrapped_cross_total += line_cross_size;
            line_count += 1;
            line_main_used = item_main_outer;
            line_cross_size = cross_size_outer.max(cross_size);
            line_item_count = 1;
        } else {
            line_main_used += if line_item_count == 0 {
                item_main_outer
            } else {
                main_gap + item_main_outer
            };
            line_cross_size = line_cross_size.max(cross_size_outer.max(cross_size));
            if line_count == 0 {
                line_count = 1;
            }
            line_item_count += 1;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    main_total += main_gap * count.saturating_sub(1) as f64;
    if wrapping {
        wrapped_cross_total += line_cross_size;
        wrapped_cross_total += cross_gap * line_count.saturating_sub(1) as f64;
    }
    let (natural_width, natural_height) = if direction == "row" {
        (
            if wrapping { main_available } else { main_total },
            if wrapping {
                wrapped_cross_total
            } else {
                cross_max
            },
        )
    } else {
        (
            if wrapping {
                wrapped_cross_total
            } else {
                cross_max
            },
            if wrapping { main_available } else { main_total },
        )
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
        if matches!(display.as_str(), "block" | "flex" | "flow-root" | "grid") {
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

fn qicut_page_grid_intrinsic_dimensions(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_size: f64,
    depth: usize,
) -> Option<(u32, u32)> {
    let style = styles.get(index)?;
    if !qicut_page_grid_tracks_are_supported(style) {
        return None;
    }
    let children = qicut_page_grid_visible_children(index, nodes, styles);
    if children.is_empty() {
        return None;
    }
    if !qicut_page_grid_uses_single_cell_layout(style, &children, styles) {
        return qicut_page_multicell_grid_intrinsic_dimensions(
            index,
            &children,
            nodes,
            styles,
            viewport,
            font_size,
            depth + 1,
        );
    }
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let mut width = 0.0_f64;
    let mut height = 0.0_f64;
    for child_index in children {
        let child = nodes.get(child_index)?;
        let child_style = &styles[child_index];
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
        let (child_width, child_height) = qicut_page_intrinsic_dimensions_at_depth(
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
        let margin =
            qicut_page_margin(child_style, child_font_size, viewport, containing.0).ok()?;
        width = width.max(f64::from(child_width) + margin[1] + margin[3]);
        height = height.max(f64::from(child_height) + margin[0] + margin[2]);
    }
    let normalize_track = |value: &str| value.to_ascii_lowercase().replace(' ', "");
    match qicut_page_css_value(style, "grid-template-columns").map(normalize_track) {
        Some(track) if matches!(track.as_str(), "minmax(0,1fr)" | "1fr") => {}
        Some(track) if matches!(track.as_str(), "auto" | "none") => {}
        Some(_) => return None,
        None => {}
    }
    if let Some(rows) = qicut_page_css_value(style, "grid-template-rows")
        && !matches!(normalize_track(rows).as_str(), "auto" | "none")
    {
        return None;
    }
    Some((
        width.ceil().clamp(1.0, 16_384.0) as u32,
        height.ceil().clamp(1.0, 16_384.0) as u32,
    ))
}

fn qicut_page_grid_visible_children(
    index: usize,
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
) -> Vec<usize> {
    let mut children = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.parent == Some(index))
        .filter(|(child_index, _)| {
            let style = &styles[*child_index];
            !qicut_page_css_value(style, "display")
                .is_some_and(|value| value.eq_ignore_ascii_case("none"))
                && !qicut_page_css_value(style, "visibility")
                    .is_some_and(|value| value.eq_ignore_ascii_case("hidden"))
                && !qicut_page_css_value(style, "position").is_some_and(|value| {
                    matches!(
                        value.trim().to_ascii_lowercase().as_str(),
                        "absolute" | "fixed"
                    )
                })
        })
        .map(|(child_index, _)| child_index)
        .collect::<Vec<_>>();
    children.sort_by_key(|child_index| {
        qicut_page_css_value(&styles[*child_index], "order")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(0)
    });
    children
}

fn qicut_page_grid_items_share_cell(children: &[usize], styles: &[Vec<(String, String)>]) -> bool {
    if children.len() == 1 {
        let style = &styles[children[0]];
        let has_placement = ["grid-area", "grid-row", "grid-column"]
            .into_iter()
            .any(|property| qicut_page_css_value(style, property).is_some());
        return !has_placement || qicut_page_grid_area_is_single_cell(style);
    }
    children
        .iter()
        .all(|child_index| qicut_page_grid_area_is_single_cell(&styles[*child_index]))
}

fn qicut_page_grid_uses_single_cell_layout(
    style: &[(String, String)],
    children: &[usize],
    styles: &[Vec<(String, String)>],
) -> bool {
    if children.len() == 1
        && ![
            "grid-area",
            "grid-row",
            "grid-column",
            "grid-row-start",
            "grid-row-end",
            "grid-column-start",
            "grid-column-end",
        ]
        .into_iter()
        .any(|property| qicut_page_css_value(&styles[children[0]], property).is_some())
    {
        return false;
    }
    if !qicut_page_grid_items_share_cell(children, styles) {
        return false;
    }
    let normalize = |value: &str| value.to_ascii_lowercase().replace(' ', "");
    let columns = qicut_page_css_value(style, "grid-template-columns").map(normalize);
    let rows = qicut_page_css_value(style, "grid-template-rows").map(normalize);
    matches!(
        columns.as_deref(),
        None | Some("auto" | "none" | "1fr" | "minmax(0,1fr)")
    ) && matches!(rows.as_deref(), None | Some("auto" | "none" | "1fr"))
}

fn qicut_page_grid_area_is_single_cell(style: &[(String, String)]) -> bool {
    let area = qicut_page_css_value(style, "grid-area");
    let row = qicut_page_css_value(style, "grid-row");
    let column = qicut_page_css_value(style, "grid-column");
    if let Some(area) = area {
        return qicut_page_grid_area_value_is_single_cell(area);
    }
    let valid_row = row.is_none_or(|value| value.trim() == "1");
    let valid_column = column.is_none_or(|value| value.trim() == "1");
    valid_row && valid_column && (row.is_some() || column.is_some())
}

fn qicut_page_grid_area_value_is_single_cell(value: &str) -> bool {
    let coordinates = value.split('/').map(str::trim).collect::<Vec<_>>();
    matches!(
        coordinates.as_slice(),
        ["1", "1"] | ["1", "1", "auto", "auto"]
    )
}

fn qicut_page_grid_tracks_are_supported(style: &[(String, String)]) -> bool {
    qicut_page_css_value(style, "grid-template").is_none()
        && qicut_page_css_value(style, "grid-template-areas")
            .is_none_or(qicut_page_grid_template_areas_is_supported)
        && qicut_page_css_value(style, "grid-auto-flow")
            .is_none_or(|value| qicut_page_grid_auto_flow(value).is_some())
        && ["grid-auto-columns", "grid-auto-rows"]
            .into_iter()
            .all(|property| {
                qicut_page_css_value(style, property)
                    .is_none_or(qicut_page_grid_auto_track_list_is_supported)
            })
}

pub(super) fn qicut_page_layout_property_is_supported(property: &str, value: &str) -> bool {
    match property.to_ascii_lowercase().as_str() {
        "flex-direction" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "row" | "row-reverse" | "column" | "column-reverse"
        ),
        "flex-wrap" => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "nowrap" | "wrap" | "wrap-reverse"
        ),
        "flex-flow" => qicut_page_parse_flex_flow(value).is_some(),
        "flex-grow" => value
            .trim()
            .parse::<f64>()
            .is_ok_and(|value| value.is_finite() && value >= 0.0),
        "flex-shrink" => value
            .trim()
            .parse::<f64>()
            .is_ok_and(|value| value.is_finite() && value >= 0.0),
        "flex-basis" => {
            value.trim().eq_ignore_ascii_case("auto")
                || qicut_page_css_length(value, 1_000, (1920, 1080), 32.0)
                    .is_ok_and(|length| length >= 0.0)
        }
        "flex" => qicut_page_parse_flex_shorthand(value).is_some(),
        "min-width" | "min-height" => {
            value.trim().eq_ignore_ascii_case("auto")
                || qicut_page_css_length(value, 1_000, (1920, 1080), 32.0)
                    .is_ok_and(|length| length >= 0.0)
        }
        "max-width" | "max-height" => {
            value.trim().eq_ignore_ascii_case("none")
                || qicut_page_css_length(value, 1_000, (1920, 1080), 32.0)
                    .is_ok_and(|length| length >= 0.0)
        }
        "align-items" | "align-self" => {
            qicut_page_grid_alignment(value).is_some()
                || value.trim().eq_ignore_ascii_case("baseline")
                || value.trim().eq_ignore_ascii_case("auto")
        }
        "justify-items" | "justify-self" => {
            qicut_page_grid_alignment(value).is_some() || value.trim().eq_ignore_ascii_case("auto")
        }
        "align-content" | "justify-content" => {
            qicut_page_grid_alignment(value).is_some()
                || matches!(
                    value.trim().to_ascii_lowercase().as_str(),
                    "space-between" | "space-around" | "space-evenly"
                )
        }
        "order" => value.trim().parse::<i32>().is_ok(),
        "gap" => qicut_page_layout_gap_is_supported(value, true),
        "row-gap" | "column-gap" => qicut_page_layout_gap_is_supported(value, false),
        "grid-template-columns" | "grid-template-rows" => {
            qicut_page_grid_track_list_is_supported(value, 1_000, (1920, 1080), 32.0)
        }
        "grid-auto-columns" | "grid-auto-rows" => {
            qicut_page_grid_auto_track_list_is_supported(value)
        }
        "grid-template-areas" => qicut_page_grid_template_areas_is_supported(value),
        "grid-area" | "grid-row" | "grid-column" | "grid-row-start" | "grid-row-end"
        | "grid-column-start" | "grid-column-end" => {
            qicut_page_grid_placement_is_supported(property, value)
        }
        "grid-auto-flow" => qicut_page_grid_auto_flow(value).is_some(),
        _ => false,
    }
}

pub(super) fn qicut_page_position_declaration_is_supported(
    style: &[(String, String)],
    layout_box_resolved: bool,
    viewport: (u32, u32),
    font_size: f64,
) -> bool {
    match qicut_page_css_value(style, "position")
        .unwrap_or("static")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "static" | "absolute" | "fixed" => true,
        "relative" => {
            layout_box_resolved
                && ["left", "right", "top", "bottom"].into_iter().all(|edge| {
                    qicut_page_position_value(style, edge).is_none_or(|value| {
                        value.eq_ignore_ascii_case("auto")
                            || qicut_page_css_length(
                                &value,
                                if matches!(edge, "left" | "right") {
                                    viewport.0
                                } else {
                                    viewport.1
                                },
                                viewport,
                                font_size,
                            )
                            .is_ok_and(|offset| offset.abs() <= f64::EPSILON)
                    })
                })
        }
        _ => false,
    }
}

pub(super) fn qicut_page_margin_declarations_are_supported(
    style: &[(String, String)],
    layout_box_resolved: bool,
    viewport: (u32, u32),
    font_size: f64,
) -> bool {
    if !layout_box_resolved {
        return false;
    }
    qicut_page_margin(style, font_size, viewport, viewport.0).is_ok()
}

fn qicut_page_layout_gap_is_supported(value: &str, allow_pair: bool) -> bool {
    let tokens = qicut_page_css_space_tokens(value);
    if tokens.is_empty() || tokens.len() > if allow_pair { 2 } else { 1 } {
        return false;
    }
    tokens.iter().all(|token| {
        qicut_page_css_length(token, 1_000, (1920, 1080), 32.0).is_ok_and(|length| length >= 0.0)
    })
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
        .map(qicut_page_css_space_tokens)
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
    font_database: Option<&QiCutOpenFilmPageFontDatabase>,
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
        font_database,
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
        ) || ["left", "right", "top", "bottom", "inset"]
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
        if matches!(display.as_str(), "block" | "flex" | "flow-root" | "grid") {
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

pub(super) fn qicut_page_padding(
    style: &[(String, String)],
    font_size: f64,
    viewport: (u32, u32),
    percentage_reference: u32,
) -> Result<[f64; 4], String> {
    let shorthand = qicut_page_css_value(style, "padding")
        .map(qicut_page_css_space_tokens)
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

pub(super) fn qicut_page_margin(
    style: &[(String, String)],
    font_size: f64,
    viewport: (u32, u32),
    percentage_reference: u32,
) -> Result<[f64; 4], String> {
    let shorthand = qicut_page_css_value(style, "margin")
        .map(qicut_page_css_space_tokens)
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

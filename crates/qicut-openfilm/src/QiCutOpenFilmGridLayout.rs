//! Bounded multi-cell CSS Grid layout for browserless OpenFilm title-page conversion.

use super::{
    QiCutOpenFilmNode, QiCutOpenFilmPageFontDatabase, qicut_page_computed_font_size_px,
    qicut_page_containing_dimensions, qicut_page_css_length, qicut_page_css_space_tokens,
    qicut_page_css_value, qicut_page_flex_gap, qicut_page_grid_alignment,
    qicut_page_grid_item_offset, qicut_page_intrinsic_dimensions_at_depth, qicut_page_margin,
    qicut_page_padding, qicut_page_resolve_layout_box_at_depth,
};

#[derive(Clone, Copy)]
enum QiCutOpenFilmGridTrack {
    Auto,
    Fixed(f64),
    Fraction { weight: f64, minimum: Option<f64> },
    AutoFitFixed(f64),
    AutoFitFraction { weight: f64, minimum: f64 },
}

fn qicut_page_grid_track_minimum(track: QiCutOpenFilmGridTrack) -> f64 {
    match track {
        QiCutOpenFilmGridTrack::Auto => 0.0,
        QiCutOpenFilmGridTrack::Fixed(size) | QiCutOpenFilmGridTrack::AutoFitFixed(size) => size,
        QiCutOpenFilmGridTrack::Fraction { minimum, .. } => minimum.unwrap_or(0.0),
        QiCutOpenFilmGridTrack::AutoFitFraction { minimum, .. } => minimum,
    }
}

fn qicut_page_grid_track_fraction_weight(track: QiCutOpenFilmGridTrack) -> Option<f64> {
    match track {
        QiCutOpenFilmGridTrack::Fraction { weight, .. }
        | QiCutOpenFilmGridTrack::AutoFitFraction { weight, .. } => Some(weight),
        _ => None,
    }
}

fn qicut_page_grid_track_is_auto(track: QiCutOpenFilmGridTrack) -> bool {
    matches!(track, QiCutOpenFilmGridTrack::Auto)
}

fn qicut_page_grid_track_is_auto_fit(track: QiCutOpenFilmGridTrack) -> bool {
    matches!(
        track,
        QiCutOpenFilmGridTrack::AutoFitFixed(_) | QiCutOpenFilmGridTrack::AutoFitFraction { .. }
    )
}

fn qicut_page_grid_track_is_flexible(track: QiCutOpenFilmGridTrack) -> bool {
    qicut_page_grid_track_is_auto(track) || qicut_page_grid_track_fraction_weight(track).is_some()
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmGridAxisPlacement {
    start: Option<usize>,
    span: usize,
}

#[derive(Clone)]
struct QiCutOpenFilmGridNamedLine {
    name: String,
    line: usize,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmGridPlacement {
    row: usize,
    row_span: usize,
    column: usize,
    column_span: usize,
}

struct QiCutOpenFilmGridTemplateAreas {
    row_count: usize,
    column_count: usize,
    areas: Vec<(String, QiCutOpenFilmGridPlacement)>,
}

struct QiCutOpenFilmGridItem {
    node_index: usize,
    placement: QiCutOpenFilmGridPlacement,
    width: u32,
    height: u32,
    margin: [f64; 4],
}

struct QiCutOpenFilmGridMeasureContext<'a> {
    nodes: &'a [QiCutOpenFilmNode],
    styles: &'a [Vec<(String, String)>],
    viewport: (u32, u32),
    font_size: f64,
    containing_width: u32,
    text_override: Option<(usize, &'a str)>,
    depth: usize,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmGridPlacementOptions<'a> {
    template_areas: Option<&'a QiCutOpenFilmGridTemplateAreas>,
    explicit_column_count: usize,
    explicit_row_count: usize,
    implicit_columns: &'a [QiCutOpenFilmGridTrack],
    implicit_rows: &'a [QiCutOpenFilmGridTrack],
    column_line_names: &'a [QiCutOpenFilmGridNamedLine],
    row_line_names: &'a [QiCutOpenFilmGridNamedLine],
    column_auto_flow: bool,
    dense_auto_flow: bool,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutOpenFilmGridResolveContext<'a> {
    pub(super) nodes: &'a [QiCutOpenFilmNode],
    pub(super) styles: &'a [Vec<(String, String)>],
    pub(super) viewport: (u32, u32),
    pub(super) text: Option<&'a str>,
    pub(super) font_database: Option<&'a QiCutOpenFilmPageFontDatabase>,
    pub(super) depth: usize,
}

fn qicut_page_grid_split_top_level(value: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_u32;
    let mut start = 0;
    for (index, character) in value.char_indices() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            character if character == delimiter && depth == 0 => {
                parts.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim());
    parts
}

fn qicut_page_grid_track_tokens(value: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    for (index, character) in value.char_indices() {
        match character {
            '(' => {
                parentheses = parentheses.checked_add(1)?;
                start.get_or_insert(index);
            }
            ')' => {
                parentheses = parentheses.checked_sub(1)?;
            }
            '[' if parentheses == 0 => {
                brackets = brackets.checked_add(1)?;
                start.get_or_insert(index);
            }
            ']' if parentheses == 0 => {
                brackets = brackets.checked_sub(1)?;
            }
            character if character.is_whitespace() && parentheses == 0 && brackets == 0 => {
                if let Some(token_start) = start.take() {
                    tokens.push(&value[token_start..index]);
                }
            }
            _ => {
                start.get_or_insert(index);
            }
        }
    }
    if parentheses != 0 || brackets != 0 {
        return None;
    }
    if let Some(token_start) = start {
        tokens.push(&value[token_start..]);
    }
    Some(tokens)
}

fn qicut_page_grid_line_name_group(token: &str) -> Result<Option<Vec<&str>>, ()> {
    let starts_group = token.starts_with('[');
    let ends_group = token.ends_with(']');
    if !starts_group && !ends_group {
        return Ok(None);
    }
    if !starts_group || !ends_group || token.len() < 3 {
        return Err(());
    }
    let names = token[1..token.len() - 1]
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    if names.is_empty()
        || names
            .iter()
            .any(|name| !qicut_page_grid_area_name_is_valid(name))
    {
        return Err(());
    }
    Ok(Some(names))
}

fn qicut_page_grid_repeat_arguments(token: &str) -> Option<(&str, &str)> {
    let lower = token.to_ascii_lowercase();
    if !lower.starts_with("repeat(") || !lower.ends_with(')') {
        return None;
    }
    let arguments = qicut_page_grid_split_top_level(&token[7..token.len() - 1], ',');
    match arguments.as_slice() {
        [count, pattern] => Some((*count, *pattern)),
        _ => None,
    }
}

fn qicut_page_grid_area_name_is_valid(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty()
        || matches!(
            value.to_ascii_lowercase().as_str(),
            "auto"
                | "span"
                | "inherit"
                | "initial"
                | "unset"
                | "revert"
                | "revert-layer"
                | "default"
        )
    {
        return false;
    }
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first == '_' || first.is_alphabetic() || !first.is_ascii())
        && characters.all(|character| {
            character == '-'
                || character == '_'
                || character.is_alphanumeric()
                || !character.is_ascii()
        })
}

fn qicut_page_grid_template_areas(value: &str) -> Option<QiCutOpenFilmGridTemplateAreas> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(QiCutOpenFilmGridTemplateAreas {
            row_count: 0,
            column_count: 0,
            areas: Vec::new(),
        });
    }
    let mut rows = Vec::new();
    let mut offset = 0usize;
    while offset < value.len() {
        while let Some(character) = value[offset..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            offset += character.len_utf8();
        }
        if offset == value.len() {
            break;
        }
        let quote = value.as_bytes()[offset] as char;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        offset += quote.len_utf8();
        let row_start = offset;
        while let Some(character) = value[offset..].chars().next() {
            if character == quote {
                break;
            }
            if character == '\\' {
                return None;
            }
            offset += character.len_utf8();
        }
        if offset == value.len() {
            return None;
        }
        rows.push(&value[row_start..offset]);
        offset += quote.len_utf8();
        if value[offset..]
            .chars()
            .next()
            .is_some_and(|character| !character.is_whitespace())
        {
            return None;
        }
        if rows.len() > 12 {
            return None;
        }
    }
    if rows.is_empty() {
        return None;
    }
    let row_count = rows.len();
    let mut cells = Vec::with_capacity(rows.len());
    let mut column_count = None;
    for row in rows {
        let row_cells = row
            .split_whitespace()
            .map(|cell| {
                if cell.chars().all(|character| character == '.') {
                    Some(None)
                } else if qicut_page_grid_area_name_is_valid(cell) {
                    Some(Some(cell.to_owned()))
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()?;
        if row_cells.is_empty()
            || row_cells.len() > 12
            || column_count.is_some_and(|expected| expected != row_cells.len())
        {
            return None;
        }
        column_count = Some(row_cells.len());
        cells.push(row_cells);
    }
    let column_count = column_count?;

    let mut area_cells = Vec::<(String, Vec<(usize, usize)>)>::new();
    for (row_index, row) in cells.iter().enumerate() {
        for (column_index, name) in row.iter().enumerate() {
            let Some(name) = name else {
                continue;
            };
            if let Some((_, positions)) = area_cells.iter_mut().find(|(area, _)| area == name) {
                positions.push((row_index, column_index));
            } else {
                area_cells.push((name.clone(), vec![(row_index, column_index)]));
            }
        }
    }
    let mut areas = Vec::with_capacity(area_cells.len());
    for (name, positions) in area_cells {
        let row_start = positions.iter().map(|(row, _)| *row).min()?;
        let row_end = positions
            .iter()
            .map(|(row, _)| *row)
            .max()?
            .checked_add(1)?;
        let column_start = positions.iter().map(|(_, column)| *column).min()?;
        let column_end = positions
            .iter()
            .map(|(_, column)| *column)
            .max()?
            .checked_add(1)?;
        if positions.len() != (row_end - row_start).checked_mul(column_end - column_start)? {
            return None;
        }
        areas.push((
            name,
            QiCutOpenFilmGridPlacement {
                row: row_start,
                row_span: row_end - row_start,
                column: column_start,
                column_span: column_end - column_start,
            },
        ));
    }
    Some(QiCutOpenFilmGridTemplateAreas {
        row_count,
        column_count,
        areas,
    })
}

pub(super) fn qicut_page_grid_template_areas_is_supported(value: &str) -> bool {
    qicut_page_grid_template_areas(value).is_some()
}

fn qicut_page_grid_apply_template_areas(
    style: &[(String, String)],
    template: &QiCutOpenFilmGridTemplateAreas,
    columns: &mut Vec<QiCutOpenFilmGridTrack>,
    rows: &mut Vec<QiCutOpenFilmGridTrack>,
) -> Option<()> {
    if template.row_count == 0 || template.column_count == 0 {
        return Some(());
    }
    if template.row_count > 12 || template.column_count > 12 {
        return None;
    }
    let columns_are_implicit = qicut_page_css_value(style, "grid-template-columns")
        .is_none_or(|value| value.trim().eq_ignore_ascii_case("none"));
    let rows_are_implicit = qicut_page_css_value(style, "grid-template-rows")
        .is_none_or(|value| value.trim().eq_ignore_ascii_case("none"));
    if columns_are_implicit {
        columns.clear();
        columns.resize(template.column_count, QiCutOpenFilmGridTrack::Auto);
    } else if columns.len() != template.column_count {
        return None;
    }
    if rows_are_implicit {
        rows.clear();
        rows.resize(template.row_count, QiCutOpenFilmGridTrack::Auto);
    } else if rows.len() != template.row_count {
        return None;
    }
    Some(())
}

fn qicut_page_grid_track_list(
    value: Option<&str>,
    available: u32,
    gap: f64,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<Vec<QiCutOpenFilmGridTrack>> {
    qicut_page_grid_track_list_with_auto_repeat(value, available, gap, viewport, font_size, true)
}

fn qicut_page_grid_track_list_with_auto_repeat(
    value: Option<&str>,
    available: u32,
    gap: f64,
    viewport: (u32, u32),
    font_size: f64,
    allow_auto_repeat: bool,
) -> Option<Vec<QiCutOpenFilmGridTrack>> {
    let value = value.unwrap_or("auto").trim();
    if value.eq_ignore_ascii_case("none") || value.is_empty() {
        return Some(vec![QiCutOpenFilmGridTrack::Auto]);
    }

    let tokens = qicut_page_grid_track_tokens(value)?;
    let auto_repeats = tokens
        .iter()
        .enumerate()
        .filter_map(|(index, token)| {
            if qicut_page_grid_line_name_group(token)
                .ok()
                .flatten()
                .is_some()
            {
                return None;
            }
            let lower = token.to_ascii_lowercase();
            if !lower.starts_with("repeat(") || !lower.ends_with(')') {
                return None;
            }
            let arguments = qicut_page_grid_split_top_level(&token[7..token.len() - 1], ',');
            if arguments.len() != 2 {
                return None;
            }
            let mode = arguments[0].trim().to_ascii_lowercase();
            matches!(mode.as_str(), "auto-fit" | "auto-fill").then_some((
                index,
                arguments[1],
                mode == "auto-fit",
            ))
        })
        .collect::<Vec<_>>();
    if auto_repeats.len() > 1 || (!allow_auto_repeat && !auto_repeats.is_empty()) {
        return None;
    }

    if let Some((auto_repeat_index, pattern_value, auto_fit)) = auto_repeats.first().copied() {
        let mut pattern = Vec::new();
        for pattern_token in qicut_page_grid_track_tokens(pattern_value)? {
            if qicut_page_grid_line_name_group(pattern_token)
                .ok()
                .flatten()
                .is_some()
            {
                continue;
            }
            let lower = pattern_token.to_ascii_lowercase();
            if lower.starts_with("repeat(") {
                return None;
            }
            let parsed = qicut_page_grid_track_list_with_auto_repeat(
                Some(pattern_token),
                available,
                0.0,
                viewport,
                font_size,
                false,
            )?;
            if parsed.len() != 1 {
                return None;
            }
            pattern.push(parsed[0]);
            if pattern.len() > 12 {
                return None;
            }
        }
        if pattern.is_empty() {
            return None;
        }
        let pattern_minimum = pattern
            .iter()
            .copied()
            .map(|track| match track {
                QiCutOpenFilmGridTrack::Fixed(size) => Some(size),
                QiCutOpenFilmGridTrack::Fraction {
                    minimum: Some(minimum),
                    ..
                } => Some(minimum),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .sum::<f64>();
        if !pattern_minimum.is_finite() || pattern_minimum <= 0.0 || !gap.is_finite() || gap < 0.0 {
            return None;
        }

        let mut explicit_by_token = Vec::with_capacity(tokens.len());
        let mut explicit_track_count = 0usize;
        let mut explicit_minimum = 0.0;
        for (index, token) in tokens.iter().enumerate() {
            if index == auto_repeat_index {
                explicit_by_token.push(None);
                continue;
            }
            if qicut_page_grid_line_name_group(token)
                .ok()
                .flatten()
                .is_some()
            {
                explicit_by_token.push(Some(Vec::new()));
                continue;
            }
            let explicit = qicut_page_grid_track_list_with_auto_repeat(
                Some(token),
                available,
                gap,
                viewport,
                font_size,
                false,
            )?;
            explicit_track_count = explicit_track_count.checked_add(explicit.len())?;
            if explicit_track_count > 12 {
                return None;
            }
            explicit_minimum += explicit
                .iter()
                .copied()
                .map(qicut_page_grid_track_minimum)
                .sum::<f64>();
            explicit_by_token.push(Some(explicit));
        }
        if explicit_track_count >= 12 || !explicit_minimum.is_finite() {
            return None;
        }

        let repeat_minimum = pattern_minimum + gap * pattern.len() as f64;
        if !repeat_minimum.is_finite() || repeat_minimum <= 0.0 {
            return None;
        }
        let explicit_gap_count = if explicit_track_count == 0 {
            -1.0
        } else {
            explicit_track_count.saturating_sub(1) as f64
        };
        let available_for_repeat =
            f64::from(available) - explicit_minimum - gap * explicit_gap_count;
        let repeat_count = ((available_for_repeat / repeat_minimum).floor().max(1.0)) as usize;
        let repeated_track_count = pattern.len().checked_mul(repeat_count)?;
        if repeat_count > 12 || explicit_track_count + repeated_track_count > 12 {
            return None;
        }

        let mut tracks = Vec::with_capacity(explicit_track_count + repeated_track_count);
        for explicit in explicit_by_token {
            if let Some(explicit) = explicit {
                tracks.extend(explicit);
            } else {
                for _ in 0..repeat_count {
                    tracks.extend(pattern.iter().copied().map(|track| {
                        if !auto_fit {
                            return track;
                        }
                        match track {
                            QiCutOpenFilmGridTrack::Fixed(size) => {
                                QiCutOpenFilmGridTrack::AutoFitFixed(size)
                            }
                            QiCutOpenFilmGridTrack::Fraction {
                                weight,
                                minimum: Some(minimum),
                            } => QiCutOpenFilmGridTrack::AutoFitFraction { weight, minimum },
                            _ => track,
                        }
                    }));
                }
            }
        }
        return (!tracks.is_empty()).then_some(tracks);
    }

    let mut tracks = Vec::new();
    for token in tokens {
        if qicut_page_grid_line_name_group(token)
            .ok()
            .flatten()
            .is_some()
        {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        let parsed = if lower.starts_with("repeat(") && lower.ends_with(')') {
            let arguments = qicut_page_grid_split_top_level(&token[7..token.len() - 1], ',');
            if arguments.len() != 2 {
                return None;
            }
            let repeat_mode = arguments[0].trim().to_ascii_lowercase();
            let count = repeat_mode.parse::<usize>().ok()?;
            if count == 0 || count > 12 {
                return None;
            }
            let inner = qicut_page_grid_track_list_with_auto_repeat(
                Some(arguments[1]),
                available,
                0.0,
                viewport,
                font_size,
                false,
            )?;
            if inner.is_empty() || inner.len().checked_mul(count)? > 12 {
                return None;
            }
            for _ in 0..count {
                tracks.extend(inner.iter().copied());
            }
            if tracks.len() > 12 {
                return None;
            }
            continue;
        } else if lower.starts_with("minmax(") && lower.ends_with(')') {
            let bounds = qicut_page_grid_split_top_level(&token[7..token.len() - 1], ',');
            if bounds.len() != 2 {
                return None;
            }
            let minimum = if bounds[0].eq_ignore_ascii_case("auto") {
                None
            } else {
                Some(qicut_page_css_length(bounds[0], available, viewport, font_size).ok()?)
            };
            if minimum.is_some_and(|minimum| !minimum.is_finite() || minimum < 0.0) {
                return None;
            }
            let maximum = bounds[1].trim().to_ascii_lowercase();
            if let Some(weight) = maximum.strip_suffix("fr") {
                let weight = weight.trim().parse::<f64>().ok()?;
                if !weight.is_finite() || weight <= 0.0 {
                    return None;
                }
                QiCutOpenFilmGridTrack::Fraction { weight, minimum }
            } else if maximum == "auto" {
                if minimum.is_some_and(|minimum| minimum > 0.0) {
                    return None;
                }
                QiCutOpenFilmGridTrack::Auto
            } else {
                let size = qicut_page_css_length(bounds[1], available, viewport, font_size).ok()?;
                if minimum.is_some_and(|minimum| minimum > size) {
                    return None;
                }
                QiCutOpenFilmGridTrack::Fixed(size)
            }
        } else if let Some(weight) = lower.strip_suffix("fr") {
            let weight = weight.trim().parse::<f64>().ok()?;
            if !weight.is_finite() || weight <= 0.0 {
                return None;
            }
            QiCutOpenFilmGridTrack::Fraction {
                weight,
                minimum: None,
            }
        } else if lower == "auto" {
            QiCutOpenFilmGridTrack::Auto
        } else {
            let size = qicut_page_css_length(token, available, viewport, font_size).ok()?;
            if size < 0.0 {
                return None;
            }
            QiCutOpenFilmGridTrack::Fixed(size)
        };
        tracks.push(parsed);
        if tracks.len() > 12 {
            return None;
        }
    }
    (!tracks.is_empty()).then_some(tracks)
}

pub(super) fn qicut_page_grid_track_list_is_supported(
    value: &str,
    available: u32,
    viewport: (u32, u32),
    font_size: f64,
) -> bool {
    qicut_page_grid_track_list(
        Some(value),
        available,
        f64::from(available),
        viewport,
        font_size,
    )
    .is_some()
}

fn qicut_page_grid_line_names_from_tokens(
    tokens: &[&str],
    available: u32,
    gap: f64,
    viewport: (u32, u32),
    font_size: f64,
    auto_repeat_track_count: Option<usize>,
    depth: usize,
) -> Option<(Vec<QiCutOpenFilmGridNamedLine>, usize)> {
    if depth > 8 {
        return None;
    }
    let mut line_names = Vec::new();
    let mut track_count = 0usize;
    for token in tokens.iter().copied() {
        if let Some(names) = qicut_page_grid_line_name_group(token).ok()? {
            line_names.extend(names.into_iter().map(|name| QiCutOpenFilmGridNamedLine {
                name: name.to_owned(),
                line: track_count,
            }));
            continue;
        }
        let parsed_track_count =
            if let Some((repeat_count, pattern)) = qicut_page_grid_repeat_arguments(token) {
                let repeat_count = repeat_count.trim();
                if repeat_count.eq_ignore_ascii_case("auto-fill")
                    || repeat_count.eq_ignore_ascii_case("auto-fit")
                {
                    let repeated_track_count = auto_repeat_track_count?;
                    let pattern_tokens = qicut_page_grid_track_tokens(pattern)?;
                    let pattern_track_count = qicut_page_grid_track_list_with_auto_repeat(
                        Some(pattern),
                        available,
                        0.0,
                        viewport,
                        font_size,
                        false,
                    )?
                    .len();
                    if pattern_track_count == 0
                        || repeated_track_count == 0
                        || !repeated_track_count.is_multiple_of(pattern_track_count)
                    {
                        return None;
                    }
                    let repeat_count = repeated_track_count / pattern_track_count;
                    let (pattern_line_names, expanded_pattern_track_count) =
                        qicut_page_grid_line_names_from_tokens(
                            &pattern_tokens,
                            available,
                            0.0,
                            viewport,
                            font_size,
                            None,
                            depth + 1,
                        )?;
                    if expanded_pattern_track_count != pattern_track_count {
                        return None;
                    }
                    for repetition in 0..repeat_count {
                        let line_offset = track_count
                            .checked_add(pattern_track_count.checked_mul(repetition)?)?;
                        line_names.extend(pattern_line_names.iter().map(|line_name| {
                            QiCutOpenFilmGridNamedLine {
                                name: line_name.name.clone(),
                                line: line_offset + line_name.line,
                            }
                        }));
                    }
                    repeated_track_count
                } else {
                    let repeat_count = repeat_count.parse::<usize>().ok()?;
                    if repeat_count == 0 || repeat_count > 12 {
                        return None;
                    }
                    let pattern_tokens = qicut_page_grid_track_tokens(pattern)?;
                    let (pattern_line_names, pattern_track_count) =
                        qicut_page_grid_line_names_from_tokens(
                            &pattern_tokens,
                            available,
                            0.0,
                            viewport,
                            font_size,
                            None,
                            depth + 1,
                        )?;
                    if pattern_track_count == 0 {
                        return None;
                    }
                    let repeated_track_count = pattern_track_count.checked_mul(repeat_count)?;
                    if track_count.checked_add(repeated_track_count)? > 12 {
                        return None;
                    }
                    for repetition in 0..repeat_count {
                        let line_offset = track_count
                            .checked_add(pattern_track_count.checked_mul(repetition)?)?;
                        line_names.extend(pattern_line_names.iter().map(|line_name| {
                            QiCutOpenFilmGridNamedLine {
                                name: line_name.name.clone(),
                                line: line_offset + line_name.line,
                            }
                        }));
                    }
                    repeated_track_count
                }
            } else {
                qicut_page_grid_track_list_with_auto_repeat(
                    Some(token),
                    available,
                    gap,
                    viewport,
                    font_size,
                    false,
                )?
                .len()
            };
        track_count = track_count.checked_add(parsed_track_count)?;
        if track_count > 12 {
            return None;
        }
    }
    Some((line_names, track_count))
}

fn qicut_page_grid_template_line_names(
    value: Option<&str>,
    available: u32,
    gap: f64,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<Vec<QiCutOpenFilmGridNamedLine>> {
    let Some(value) = value
        .filter(|value| !value.trim().is_empty() && !value.trim().eq_ignore_ascii_case("none"))
    else {
        return Some(Vec::new());
    };
    let tokens = qicut_page_grid_track_tokens(value)?;
    let resolved_track_count = qicut_page_grid_track_list_with_auto_repeat(
        Some(value),
        available,
        gap,
        viewport,
        font_size,
        true,
    )?
    .len();
    let auto_repeat_index = tokens.iter().position(|token| {
        qicut_page_grid_repeat_arguments(token).is_some_and(|(count, _)| {
            count.trim().eq_ignore_ascii_case("auto-fill")
                || count.trim().eq_ignore_ascii_case("auto-fit")
        })
    });
    let auto_repeat_track_count = if let Some(auto_repeat_index) = auto_repeat_index {
        let explicit_track_count = tokens
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != auto_repeat_index)
            .try_fold(0usize, |total, (_, token)| {
                if qicut_page_grid_line_name_group(token).ok()?.is_some() {
                    return Some(total);
                }
                let count = qicut_page_grid_track_list_with_auto_repeat(
                    Some(token),
                    available,
                    gap,
                    viewport,
                    font_size,
                    false,
                )?
                .len();
                total.checked_add(count)
            })?;
        Some(resolved_track_count.checked_sub(explicit_track_count)?)
    } else {
        None
    };
    let (mut line_names, track_count) = qicut_page_grid_line_names_from_tokens(
        &tokens,
        available,
        gap,
        viewport,
        font_size,
        auto_repeat_track_count,
        0,
    )?;
    if track_count != resolved_track_count {
        return None;
    }
    line_names.sort_by(|left, right| {
        left.line
            .cmp(&right.line)
            .then_with(|| left.name.cmp(&right.name))
    });
    line_names.dedup_by(|left, right| left.name == right.name && left.line == right.line);
    Some(line_names)
}

fn qicut_page_grid_add_area_line_names(
    line_names: &mut Vec<QiCutOpenFilmGridNamedLine>,
    template_areas: Option<&QiCutOpenFilmGridTemplateAreas>,
    columns: bool,
) -> Option<()> {
    let Some(template_areas) = template_areas else {
        return Some(());
    };
    for (name, placement) in &template_areas.areas {
        let (start, span) = if columns {
            (placement.column, placement.column_span)
        } else {
            (placement.row, placement.row_span)
        };
        let end = start.checked_add(span)?;
        if end > 12 {
            return None;
        }
        line_names.push(QiCutOpenFilmGridNamedLine {
            name: format!("{name}-start"),
            line: start,
        });
        line_names.push(QiCutOpenFilmGridNamedLine {
            name: format!("{name}-end"),
            line: end,
        });
    }
    line_names.sort_by(|left, right| {
        left.line
            .cmp(&right.line)
            .then_with(|| left.name.cmp(&right.name))
    });
    line_names.dedup_by(|left, right| left.name == right.name && left.line == right.line);
    Some(())
}

fn qicut_page_grid_auto_track_list(
    value: Option<&str>,
    available: u32,
    gap: f64,
    viewport: (u32, u32),
    font_size: f64,
) -> Option<Vec<QiCutOpenFilmGridTrack>> {
    let Some(value) = value else {
        return Some(vec![QiCutOpenFilmGridTrack::Auto]);
    };
    let tokens = qicut_page_css_space_tokens(value);
    if tokens.is_empty() || tokens.len() > 12 {
        return None;
    }
    tokens
        .into_iter()
        .map(|token| {
            if token.to_ascii_lowercase().starts_with("repeat(") {
                return None;
            }
            let parsed = qicut_page_grid_track_list_with_auto_repeat(
                Some(token),
                available,
                gap,
                viewport,
                font_size,
                false,
            )?;
            if parsed.len() == 1 {
                Some(parsed[0])
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn qicut_page_grid_auto_track_list_is_supported(value: &str) -> bool {
    qicut_page_grid_auto_track_list(Some(value), 1_000, 0.0, (1920, 1080), 32.0).is_some()
}

fn qicut_page_grid_extend_implicit_tracks(
    tracks: &mut Vec<QiCutOpenFilmGridTrack>,
    required_count: usize,
    explicit_count: usize,
    pattern: &[QiCutOpenFilmGridTrack],
) -> Option<()> {
    if required_count > 12 || explicit_count > tracks.len() || pattern.is_empty() {
        return None;
    }
    for index in explicit_count..tracks.len() {
        tracks[index] = pattern[(index - explicit_count) % pattern.len()];
    }
    while tracks.len() < required_count {
        let implicit_index = tracks.len().checked_sub(explicit_count)?;
        tracks.push(pattern[implicit_index % pattern.len()]);
    }
    Some(())
}

fn qicut_page_grid_explicit_track_count(
    style: &[(String, String)],
    property: &str,
    parsed_track_count: usize,
    template_area_track_count: usize,
) -> usize {
    let has_declared_tracks = qicut_page_css_value(style, property).is_some_and(|value| {
        !value.trim().is_empty() && !value.trim().eq_ignore_ascii_case("none")
    });
    if has_declared_tracks || template_area_track_count > 0 {
        parsed_track_count
    } else {
        0
    }
}

fn qicut_page_grid_axis_line(
    value: &str,
    line_names: &[QiCutOpenFilmGridNamedLine],
    explicit_track_count: usize,
) -> Option<QiCutOpenFilmGridAxisPlacement> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return Some(QiCutOpenFilmGridAxisPlacement {
            start: None,
            span: 1,
        });
    }
    let tokens = value.split_ascii_whitespace().collect::<Vec<_>>();
    if tokens
        .first()
        .is_some_and(|token| token.eq_ignore_ascii_case("span"))
    {
        let [_, span] = tokens.as_slice() else {
            return None;
        };
        let span = span.parse::<usize>().ok()?;
        return (1..=12)
            .contains(&span)
            .then_some(QiCutOpenFilmGridAxisPlacement { start: None, span });
    }
    if let Ok(line) = value.parse::<i32>() {
        let line = if line > 0 {
            let line = usize::try_from(line).ok()?;
            if line > 13 {
                return None;
            }
            line - 1
        } else {
            let distance = usize::try_from(line.unsigned_abs()).ok()?;
            if explicit_track_count == 0 || distance > explicit_track_count + 1 {
                return None;
            }
            explicit_track_count.checked_add(1)?.checked_sub(distance)?
        };
        return (line <= 12).then_some(QiCutOpenFilmGridAxisPlacement {
            start: Some(line),
            span: 1,
        });
    }
    let (name, occurrence) = match tokens.as_slice() {
        [name] => (*name, 1_i32),
        [name, occurrence] => (*name, occurrence.parse::<i32>().ok()?),
        _ => return None,
    };
    let occurrence_count = usize::try_from(occurrence.unsigned_abs()).ok()?;
    if occurrence == 0
        || !(1..=13).contains(&occurrence_count)
        || !qicut_page_grid_area_name_is_valid(name)
    {
        return None;
    }
    let matching_lines = line_names
        .iter()
        .filter(|candidate| candidate.name == name)
        .map(|candidate| candidate.line)
        .collect::<Vec<_>>();
    let line = if occurrence > 0 {
        matching_lines.get(occurrence_count - 1).copied()?
    } else {
        matching_lines
            .iter()
            .rev()
            .nth(occurrence_count - 1)
            .copied()?
    };
    Some(QiCutOpenFilmGridAxisPlacement {
        start: Some(line),
        span: 1,
    })
}

fn qicut_page_grid_axis_pair(
    value: &str,
    line_names: &[QiCutOpenFilmGridNamedLine],
    explicit_track_count: usize,
) -> Option<QiCutOpenFilmGridAxisPlacement> {
    let parts = qicut_page_grid_split_top_level(value, '/');
    if !(1..=2).contains(&parts.len()) {
        return None;
    }
    let start = qicut_page_grid_axis_line(parts[0], line_names, explicit_track_count)?;
    let end = if let Some(value) = parts.get(1) {
        Some(qicut_page_grid_axis_line(
            value,
            line_names,
            explicit_track_count,
        )?)
    } else {
        None
    };
    match (start.start, start.span, end) {
        (
            Some(start),
            _,
            Some(QiCutOpenFilmGridAxisPlacement {
                start: Some(end), ..
            }),
        ) if end > start => Some(QiCutOpenFilmGridAxisPlacement {
            start: Some(start),
            span: end - start,
        }),
        (Some(start), _, Some(QiCutOpenFilmGridAxisPlacement { start: None, span })) => {
            Some(QiCutOpenFilmGridAxisPlacement {
                start: Some(start),
                span,
            })
        }
        (Some(start), span, None) => Some(QiCutOpenFilmGridAxisPlacement {
            start: Some(start),
            span,
        }),
        (None, span, None) => Some(QiCutOpenFilmGridAxisPlacement { start: None, span }),
        (None, _, Some(QiCutOpenFilmGridAxisPlacement { start: None, span })) => {
            Some(QiCutOpenFilmGridAxisPlacement { start: None, span })
        }
        (
            None,
            span,
            Some(QiCutOpenFilmGridAxisPlacement {
                start: Some(end), ..
            }),
        ) if end >= span => Some(QiCutOpenFilmGridAxisPlacement {
            start: Some(end - span),
            span,
        }),
        _ => None,
    }
}

fn qicut_page_grid_axis_placement(
    style: &[(String, String)],
    shorthand_property: &str,
    start_property: &str,
    end_property: &str,
    line_names: &[QiCutOpenFilmGridNamedLine],
    explicit_track_count: usize,
) -> Option<QiCutOpenFilmGridAxisPlacement> {
    if let Some(value) = qicut_page_css_value(style, shorthand_property) {
        return qicut_page_grid_axis_pair(value, line_names, explicit_track_count);
    }
    let start = qicut_page_css_value(style, start_property).unwrap_or("auto");
    let end = qicut_page_css_value(style, end_property);
    if let Some(end) = end {
        return qicut_page_grid_axis_pair(
            &format!("{start} / {end}"),
            line_names,
            explicit_track_count,
        );
    }
    qicut_page_grid_axis_line(start, line_names, explicit_track_count)
}

fn qicut_page_grid_placement(
    style: &[(String, String)],
    template_areas: Option<&QiCutOpenFilmGridTemplateAreas>,
    row_line_names: &[QiCutOpenFilmGridNamedLine],
    column_line_names: &[QiCutOpenFilmGridNamedLine],
    explicit_row_count: usize,
    explicit_column_count: usize,
) -> Option<(
    QiCutOpenFilmGridAxisPlacement,
    QiCutOpenFilmGridAxisPlacement,
)> {
    if let Some(area) = qicut_page_css_value(style, "grid-area") {
        let parts = qicut_page_grid_split_top_level(area, '/');
        if parts.len() == 1 {
            if [
                "grid-row",
                "grid-row-start",
                "grid-row-end",
                "grid-column",
                "grid-column-start",
                "grid-column-end",
            ]
            .into_iter()
            .any(|property| qicut_page_css_value(style, property).is_some())
            {
                return None;
            }
            if parts[0].eq_ignore_ascii_case("auto") {
                return Some((
                    QiCutOpenFilmGridAxisPlacement {
                        start: None,
                        span: 1,
                    },
                    QiCutOpenFilmGridAxisPlacement {
                        start: None,
                        span: 1,
                    },
                ));
            }
            if let Some(placement) = template_areas.and_then(|template| {
                template
                    .areas
                    .iter()
                    .find(|(name, _)| name == parts[0])
                    .map(|(_, placement)| placement)
            }) {
                return Some((
                    QiCutOpenFilmGridAxisPlacement {
                        start: Some(placement.row),
                        span: placement.row_span,
                    },
                    QiCutOpenFilmGridAxisPlacement {
                        start: Some(placement.column),
                        span: placement.column_span,
                    },
                ));
            }
            let row = qicut_page_grid_axis_pair(
                &format!("{}-start / {}-end", parts[0], parts[0]),
                row_line_names,
                explicit_row_count,
            )?;
            let column = qicut_page_grid_axis_pair(
                &format!("{}-start / {}-end", parts[0], parts[0]),
                column_line_names,
                explicit_column_count,
            )?;
            return Some((row, column));
        }
        if parts.len() == 4 {
            let row = qicut_page_grid_axis_pair(
                &format!("{} / {}", parts[0], parts[2]),
                row_line_names,
                explicit_row_count,
            )?;
            let column = qicut_page_grid_axis_pair(
                &format!("{} / {}", parts[1], parts[3]),
                column_line_names,
                explicit_column_count,
            )?;
            return Some((row, column));
        }
        if parts.len() == 2 {
            return Some((
                qicut_page_grid_axis_line(parts[0], row_line_names, explicit_row_count)?,
                qicut_page_grid_axis_line(parts[1], column_line_names, explicit_column_count)?,
            ));
        }
        return None;
    }
    Some((
        qicut_page_grid_axis_placement(
            style,
            "grid-row",
            "grid-row-start",
            "grid-row-end",
            row_line_names,
            explicit_row_count,
        )?,
        qicut_page_grid_axis_placement(
            style,
            "grid-column",
            "grid-column-start",
            "grid-column-end",
            column_line_names,
            explicit_column_count,
        )?,
    ))
}

fn qicut_page_grid_axis_line_is_supported(value: &str) -> bool {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return true;
    }
    let tokens = value.split_ascii_whitespace().collect::<Vec<_>>();
    if tokens
        .first()
        .is_some_and(|token| token.eq_ignore_ascii_case("span"))
    {
        let [_, span] = tokens.as_slice() else {
            return false;
        };
        return span
            .parse::<usize>()
            .is_ok_and(|span| (1..=12).contains(&span));
    }
    if let Ok(line) = value.parse::<i32>()
        && ((1..=13).contains(&line) || (-13..=-1).contains(&line))
    {
        return true;
    }
    let (name, occurrence) = match tokens.as_slice() {
        [name] => (*name, 1),
        [name, occurrence] => {
            let Ok(occurrence) = occurrence.parse::<i32>() else {
                return false;
            };
            (*name, occurrence)
        }
        _ => return false,
    };
    qicut_page_grid_area_name_is_valid(name)
        && occurrence != 0
        && (1..=13).contains(&occurrence.unsigned_abs())
}

fn qicut_page_grid_axis_pair_is_supported(value: &str) -> bool {
    let parts = qicut_page_grid_split_top_level(value, '/');
    (1..=2).contains(&parts.len())
        && parts
            .iter()
            .all(|part| qicut_page_grid_axis_line_is_supported(part))
}

pub(super) fn qicut_page_grid_placement_is_supported(property: &str, value: &str) -> bool {
    if property.eq_ignore_ascii_case("grid-area") {
        let parts = qicut_page_grid_split_top_level(value, '/');
        return match parts.as_slice() {
            [area] => area.eq_ignore_ascii_case("auto") || qicut_page_grid_area_name_is_valid(area),
            [row, column] => {
                qicut_page_grid_axis_line_is_supported(row)
                    && qicut_page_grid_axis_line_is_supported(column)
            }
            [row_start, column_start, row_end, column_end] => {
                qicut_page_grid_axis_line_is_supported(row_start)
                    && qicut_page_grid_axis_line_is_supported(column_start)
                    && qicut_page_grid_axis_line_is_supported(row_end)
                    && qicut_page_grid_axis_line_is_supported(column_end)
            }
            _ => false,
        };
    }
    qicut_page_grid_axis_pair_is_supported(value)
}

pub(super) fn qicut_page_grid_auto_flow(value: &str) -> Option<(bool, bool)> {
    let mut column_auto_flow = false;
    let mut direction_seen = false;
    let mut dense_auto_flow = false;
    let mut dense_seen = false;
    let mut token_seen = false;
    for token in value.split_ascii_whitespace() {
        token_seen = true;
        if token.eq_ignore_ascii_case("row") && !direction_seen {
            direction_seen = true;
        } else if token.eq_ignore_ascii_case("column") && !direction_seen {
            direction_seen = true;
            column_auto_flow = true;
        } else if token.eq_ignore_ascii_case("dense") && !dense_seen {
            dense_seen = true;
            dense_auto_flow = true;
        } else {
            return None;
        }
    }
    token_seen.then_some((column_auto_flow, dense_auto_flow))
}

fn qicut_page_grid_assign_placements(
    children: &[usize],
    styles: &[Vec<(String, String)>],
    columns: &mut Vec<QiCutOpenFilmGridTrack>,
    rows: &mut Vec<QiCutOpenFilmGridTrack>,
    options: QiCutOpenFilmGridPlacementOptions<'_>,
) -> Option<Vec<QiCutOpenFilmGridPlacement>> {
    const MAX_TRACKS: usize = 12;
    if children.is_empty() || children.len() > MAX_TRACKS * MAX_TRACKS {
        return None;
    }
    if columns.is_empty() || rows.is_empty() {
        return None;
    }
    let requested = children
        .iter()
        .map(|child| {
            qicut_page_grid_placement(
                &styles[*child],
                options.template_areas,
                options.row_line_names,
                options.column_line_names,
                options.explicit_row_count,
                options.explicit_column_count,
            )
        })
        .collect::<Option<Vec<_>>>()?;
    qicut_page_grid_extend_implicit_tracks(
        columns,
        columns.len(),
        options.explicit_column_count,
        options.implicit_columns,
    )?;
    qicut_page_grid_extend_implicit_tracks(
        rows,
        rows.len(),
        options.explicit_row_count,
        options.implicit_rows,
    )?;
    let mut placements = vec![None; children.len()];
    for (index, (row, column)) in requested.iter().enumerate() {
        if let Some(row_start) = row.start {
            if row_start + row.span > MAX_TRACKS {
                return None;
            }
            qicut_page_grid_extend_implicit_tracks(
                rows,
                row_start + row.span,
                options.explicit_row_count,
                options.implicit_rows,
            )?;
        }
        if let Some(column_start) = column.start {
            if column_start + column.span > MAX_TRACKS {
                return None;
            }
            qicut_page_grid_extend_implicit_tracks(
                columns,
                column_start + column.span,
                options.explicit_column_count,
                options.implicit_columns,
            )?;
        }
        let (Some(row_start), Some(column_start)) = (row.start, column.start) else {
            continue;
        };
        let placement = QiCutOpenFilmGridPlacement {
            row: row_start,
            row_span: row.span.max(1),
            column: column_start,
            column_span: column.span.max(1),
        };
        if placement.row + placement.row_span > MAX_TRACKS
            || placement.column + placement.column_span > MAX_TRACKS
        {
            return None;
        }
        placements[index] = Some(placement);
        qicut_page_grid_extend_implicit_tracks(
            rows,
            placement.row + placement.row_span,
            options.explicit_row_count,
            options.implicit_rows,
        )?;
        qicut_page_grid_extend_implicit_tracks(
            columns,
            placement.column + placement.column_span,
            options.explicit_column_count,
            options.implicit_columns,
        )?;
    }
    let mut cursor_row = 0usize;
    let mut cursor_column = 0usize;
    for place_axis_locked_items_first in [true, false] {
        for (index, (row, column)) in requested.iter().copied().enumerate() {
            if placements[index].is_some()
                || (row.start.is_some() || column.start.is_some()) != place_axis_locked_items_first
            {
                continue;
            }
            if row.start.is_some_and(|start| start + row.span > MAX_TRACKS)
                || column
                    .start
                    .is_some_and(|start| start + column.span > MAX_TRACKS)
            {
                return None;
            }
            let mut found = None;
            let row_candidates = row.start.map_or_else(
                || {
                    let start = if column.start.is_none() {
                        if options.dense_auto_flow {
                            0
                        } else {
                            cursor_row
                        }
                    } else {
                        0
                    };
                    (start..MAX_TRACKS).collect::<Vec<_>>()
                },
                |row| vec![row],
            );
            let column_candidates = column.start.map_or_else(
                || {
                    let start = if row.start.is_none() && options.column_auto_flow {
                        if options.dense_auto_flow {
                            0
                        } else {
                            cursor_column
                        }
                    } else {
                        0
                    };
                    (start..MAX_TRACKS).collect::<Vec<_>>()
                },
                |column| vec![column],
            );
            if options.column_auto_flow {
                'search_column: for candidate_column in column_candidates {
                    let row_candidates = if row.start.is_some() {
                        vec![row.start?]
                    } else if column.start.is_some() {
                        (0..MAX_TRACKS).collect()
                    } else {
                        let row_limit = rows.len().max(row.span).min(MAX_TRACKS);
                        let start = if options.dense_auto_flow {
                            0
                        } else if candidate_column == cursor_column {
                            cursor_row
                        } else {
                            0
                        };
                        (start.min(row_limit)..row_limit).collect()
                    };
                    for candidate_row in row_candidates {
                        let candidate = QiCutOpenFilmGridPlacement {
                            row: candidate_row,
                            row_span: row.span,
                            column: candidate_column,
                            column_span: column.span,
                        };
                        if candidate.row + candidate.row_span > MAX_TRACKS
                            || candidate.column + candidate.column_span > MAX_TRACKS
                            || placements.iter().flatten().any(|placed| {
                                candidate.row < placed.row + placed.row_span
                                    && placed.row < candidate.row + candidate.row_span
                                    && candidate.column < placed.column + placed.column_span
                                    && placed.column < candidate.column + candidate.column_span
                            })
                        {
                            continue;
                        }
                        found = Some(candidate);
                        break 'search_column;
                    }
                }
            } else {
                'search_row: for candidate_row in row_candidates {
                    let column_candidates = if column.start.is_some() {
                        vec![column.start?]
                    } else {
                        let column_limit = columns.len().max(column.span).min(MAX_TRACKS);
                        let start = if options.dense_auto_flow {
                            0
                        } else if row.start.is_none() && candidate_row == cursor_row {
                            cursor_column
                        } else {
                            0
                        };
                        (start.min(column_limit)..column_limit).collect()
                    };
                    for candidate_column in column_candidates {
                        let candidate = QiCutOpenFilmGridPlacement {
                            row: candidate_row,
                            row_span: row.span,
                            column: candidate_column,
                            column_span: column.span,
                        };
                        if candidate.row + candidate.row_span > MAX_TRACKS
                            || candidate.column + candidate.column_span > MAX_TRACKS
                            || placements.iter().flatten().any(|placed| {
                                candidate.row < placed.row + placed.row_span
                                    && placed.row < candidate.row + candidate.row_span
                                    && candidate.column < placed.column + placed.column_span
                                    && placed.column < candidate.column + candidate.column_span
                            })
                        {
                            continue;
                        }
                        found = Some(candidate);
                        break 'search_row;
                    }
                }
            }
            let placement = found?;
            placements[index] = Some(placement);
            qicut_page_grid_extend_implicit_tracks(
                rows,
                placement.row + placement.row_span,
                options.explicit_row_count,
                options.implicit_rows,
            )?;
            qicut_page_grid_extend_implicit_tracks(
                columns,
                placement.column + placement.column_span,
                options.explicit_column_count,
                options.implicit_columns,
            )?;
            if row.start.is_none() && column.start.is_none() {
                if options.column_auto_flow {
                    cursor_column = placement.column;
                    cursor_row = placement.row + placement.row_span;
                    if cursor_row >= rows.len() {
                        cursor_column += 1;
                        cursor_row = 0;
                    }
                } else {
                    cursor_row = placement.row;
                    cursor_column = placement.column + placement.column_span;
                    if cursor_column >= columns.len() {
                        cursor_row += 1;
                        cursor_column = 0;
                    }
                }
            }
        }
    }
    placements.into_iter().collect()
}

fn qicut_page_grid_measure_items(
    children: &[usize],
    placements: &[QiCutOpenFilmGridPlacement],
    context: &QiCutOpenFilmGridMeasureContext<'_>,
) -> Option<Vec<QiCutOpenFilmGridItem>> {
    if children.len() != placements.len() {
        return None;
    }
    children
        .iter()
        .zip(placements)
        .map(|(child_index, placement)| {
            let child = context.nodes.get(*child_index)?;
            let child_style = context.styles.get(*child_index)?;
            let text = context
                .text_override
                .filter(|(target_index, _)| target_index == child_index)
                .map(|(_, text)| text)
                .or_else(|| {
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
                });
            let (width, height) = qicut_page_intrinsic_dimensions_at_depth(
                *child_index,
                context.nodes,
                context.styles,
                context.viewport,
                text,
                context.depth + 1,
            )?;
            let child_font_size = qicut_page_computed_font_size_px(
                *child_index,
                context.nodes,
                context.styles,
                context.viewport,
            )
            .unwrap_or(context.font_size);
            let margin = qicut_page_margin(
                child_style,
                child_font_size,
                context.viewport,
                context.containing_width,
            )
            .ok()?;
            Some(QiCutOpenFilmGridItem {
                node_index: *child_index,
                placement: *placement,
                width,
                height,
                margin,
            })
        })
        .collect()
}

fn qicut_page_grid_track_intrinsics(
    tracks: &[QiCutOpenFilmGridTrack],
    items: &[QiCutOpenFilmGridItem],
    row_axis: bool,
    intrinsic_mode: bool,
) -> Option<Vec<f64>> {
    let mut sizes = tracks
        .iter()
        .copied()
        .map(qicut_page_grid_track_minimum)
        .collect::<Vec<_>>();
    for item in items {
        let (start, span, size, margin_start, margin_end) = if row_axis {
            (
                item.placement.row,
                item.placement.row_span,
                f64::from(item.height),
                item.margin[0],
                item.margin[2],
            )
        } else {
            (
                item.placement.column,
                item.placement.column_span,
                f64::from(item.width),
                item.margin[3],
                item.margin[1],
            )
        };
        let required = size + margin_start + margin_end;
        if span == 1 {
            if qicut_page_grid_track_is_auto(tracks[start])
                || (intrinsic_mode
                    && qicut_page_grid_track_fraction_weight(tracks[start]).is_some())
                || matches!(
                    tracks[start],
                    QiCutOpenFilmGridTrack::Fraction { minimum: None, .. }
                )
            {
                sizes[start] = sizes[start].max(required);
            }
            continue;
        }
        let end = start.checked_add(span)?;
        let flexible = (start..end)
            .filter(|track_index| qicut_page_grid_track_is_flexible(tracks[*track_index]))
            .collect::<Vec<_>>();
        let occupied = sizes[start..end].iter().sum::<f64>();
        let deficit = (required - occupied).max(0.0);
        if !flexible.is_empty() && deficit > 0.0 {
            let share = deficit / flexible.len() as f64;
            for track_index in flexible {
                sizes[track_index] += share;
            }
        }
    }
    sizes
        .iter()
        .all(|size| size.is_finite() && (0.0..=16_384.0).contains(size))
        .then_some(sizes)
}

fn qicut_page_grid_collapsed_tracks(
    tracks: &[QiCutOpenFilmGridTrack],
    placements: &[QiCutOpenFilmGridPlacement],
    row_axis: bool,
) -> Vec<bool> {
    (0..tracks.len())
        .map(|track_index| {
            qicut_page_grid_track_is_auto_fit(tracks[track_index])
                && !placements.iter().any(|placement| {
                    let (start, span) = if row_axis {
                        (placement.row, placement.row_span)
                    } else {
                        (placement.column, placement.column_span)
                    };
                    start <= track_index && track_index < start + span
                })
        })
        .collect()
}

fn qicut_page_grid_intrinsic_axis_total(
    sizes: &[f64],
    collapsed: &[bool],
    gap: f64,
) -> Option<f64> {
    if sizes.len() != collapsed.len() {
        return None;
    }
    let total_size = sizes
        .iter()
        .zip(collapsed)
        .filter_map(|(size, collapsed)| (!collapsed).then_some(*size))
        .sum::<f64>();
    let gap_count = collapsed
        .windows(2)
        .filter(|pair| !pair[0] && !pair[1])
        .count();
    Some(total_size + gap * gap_count as f64)
}

fn qicut_page_grid_axis_sizes(
    tracks: &[QiCutOpenFilmGridTrack],
    base_sizes: &[f64],
    collapsed: &[bool],
    available: f64,
    gap: f64,
    alignment: &str,
) -> Option<(Vec<f64>, Vec<f64>)> {
    if tracks.len() != base_sizes.len() || tracks.len() != collapsed.len() || tracks.is_empty() {
        return None;
    }
    let mut sizes = base_sizes.to_vec();
    for (index, is_collapsed) in collapsed.iter().enumerate() {
        if *is_collapsed {
            sizes[index] = 0.0;
        }
    }
    let base_total = qicut_page_grid_intrinsic_axis_total(&sizes, collapsed, gap)?;
    let free = (available - base_total).max(0.0);
    let total_fraction = tracks
        .iter()
        .enumerate()
        .filter_map(|(index, track)| {
            (!collapsed[index])
                .then(|| qicut_page_grid_track_fraction_weight(*track))
                .flatten()
        })
        .sum::<f64>();
    if total_fraction > 0.0 {
        for (index, track) in tracks.iter().enumerate() {
            if !collapsed[index]
                && let Some(weight) = qicut_page_grid_track_fraction_weight(*track)
            {
                sizes[index] += free * weight / total_fraction;
            }
        }
    } else if qicut_page_grid_alignment(alignment) == Some("stretch") {
        let auto_count = tracks
            .iter()
            .enumerate()
            .filter(|(index, track)| !collapsed[*index] && qicut_page_grid_track_is_auto(**track))
            .count();
        if auto_count > 0 {
            let share = free / auto_count as f64;
            for (index, track) in tracks.iter().enumerate() {
                if !collapsed[index] && qicut_page_grid_track_is_auto(*track) {
                    sizes[index] += share;
                }
            }
        }
    }
    let used = qicut_page_grid_intrinsic_axis_total(&sizes, collapsed, gap)?;
    let remaining = (available - used).max(0.0);
    let normalized = qicut_page_grid_alignment(alignment)
        .map(str::to_owned)
        .unwrap_or_else(|| alignment.trim().to_ascii_lowercase());
    let visible_count = collapsed
        .iter()
        .filter(|is_collapsed| !**is_collapsed)
        .count();
    let (leading, extra_gap) = match normalized.as_str() {
        "end" | "flex-end" | "right" => (remaining, 0.0),
        "center" => (remaining / 2.0, 0.0),
        "space-between" if visible_count > 1 => (0.0, remaining / (visible_count - 1) as f64),
        "space-around" if visible_count > 0 => (
            remaining / (visible_count as f64 * 2.0),
            remaining / visible_count as f64,
        ),
        "space-evenly" if visible_count > 0 => (
            remaining / (visible_count as f64 + 1.0),
            remaining / (visible_count as f64 + 1.0),
        ),
        _ => (0.0, 0.0),
    };
    let mut offsets = vec![0.0; tracks.len()];
    let mut previous_visible = None;
    for index in 0..tracks.len() {
        if collapsed[index] {
            offsets[index] =
                previous_visible.map_or(leading, |previous| offsets[previous] + sizes[previous]);
            continue;
        }
        offsets[index] = previous_visible.map_or(leading, |previous| {
            let collapsed_between = collapsed[previous + 1..index]
                .iter()
                .any(|is_collapsed| *is_collapsed);
            let track_gap = if collapsed_between { 0.0 } else { gap };
            offsets[previous] + sizes[previous] + track_gap + extra_gap
        });
        previous_visible = Some(index);
    }
    Some((sizes, offsets))
}

pub(super) fn qicut_page_multicell_grid_intrinsic_dimensions(
    index: usize,
    children: &[usize],
    nodes: &[QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    font_size: f64,
    depth: usize,
) -> Option<(u32, u32)> {
    let style = styles.get(index)?;
    let containing = qicut_page_containing_dimensions(index, nodes, styles, viewport);
    let column_gap =
        qicut_page_flex_gap(style, "column-gap", true, containing.0, viewport, font_size)?;
    let row_gap = qicut_page_flex_gap(style, "row-gap", false, containing.0, viewport, font_size)?;
    let mut columns = qicut_page_grid_track_list(
        qicut_page_css_value(style, "grid-template-columns"),
        containing.0,
        column_gap,
        viewport,
        font_size,
    )?;
    let mut rows = qicut_page_grid_track_list(
        qicut_page_css_value(style, "grid-template-rows"),
        containing.1,
        row_gap,
        viewport,
        font_size,
    )?;
    let template_areas = match qicut_page_css_value(style, "grid-template-areas") {
        Some(value) => Some(qicut_page_grid_template_areas(value)?),
        None => None,
    };
    if let Some(template_areas) = &template_areas {
        qicut_page_grid_apply_template_areas(style, template_areas, &mut columns, &mut rows)?;
    }
    let explicit_column_count = qicut_page_grid_explicit_track_count(
        style,
        "grid-template-columns",
        columns.len(),
        template_areas
            .as_ref()
            .map_or(0, |areas| areas.column_count),
    );
    let explicit_row_count = qicut_page_grid_explicit_track_count(
        style,
        "grid-template-rows",
        rows.len(),
        template_areas.as_ref().map_or(0, |areas| areas.row_count),
    );
    let implicit_columns = qicut_page_grid_auto_track_list(
        qicut_page_css_value(style, "grid-auto-columns"),
        containing.0,
        column_gap,
        viewport,
        font_size,
    )?;
    let implicit_rows = qicut_page_grid_auto_track_list(
        qicut_page_css_value(style, "grid-auto-rows"),
        containing.1,
        row_gap,
        viewport,
        font_size,
    )?;
    let mut column_line_names = qicut_page_grid_template_line_names(
        qicut_page_css_value(style, "grid-template-columns"),
        containing.0,
        column_gap,
        viewport,
        font_size,
    )?;
    let mut row_line_names = qicut_page_grid_template_line_names(
        qicut_page_css_value(style, "grid-template-rows"),
        containing.1,
        row_gap,
        viewport,
        font_size,
    )?;
    qicut_page_grid_add_area_line_names(&mut column_line_names, template_areas.as_ref(), true)?;
    qicut_page_grid_add_area_line_names(&mut row_line_names, template_areas.as_ref(), false)?;
    let (column_auto_flow, dense_auto_flow) = qicut_page_css_value(style, "grid-auto-flow")
        .and_then(qicut_page_grid_auto_flow)
        .unwrap_or_default();
    let placement_options = QiCutOpenFilmGridPlacementOptions {
        template_areas: template_areas.as_ref(),
        explicit_column_count,
        explicit_row_count,
        implicit_columns: &implicit_columns,
        implicit_rows: &implicit_rows,
        column_line_names: &column_line_names,
        row_line_names: &row_line_names,
        column_auto_flow,
        dense_auto_flow,
    };
    let placements = qicut_page_grid_assign_placements(
        children,
        styles,
        &mut columns,
        &mut rows,
        placement_options,
    )?;
    let measure_context = QiCutOpenFilmGridMeasureContext {
        nodes,
        styles,
        viewport,
        font_size,
        containing_width: containing.0,
        text_override: None,
        depth: depth + 1,
    };
    let items = qicut_page_grid_measure_items(children, &placements, &measure_context)?;
    let column_sizes = qicut_page_grid_track_intrinsics(&columns, &items, false, true)?;
    let row_sizes = qicut_page_grid_track_intrinsics(&rows, &items, true, true)?;
    let collapsed_columns = qicut_page_grid_collapsed_tracks(&columns, &placements, false);
    let collapsed_rows = qicut_page_grid_collapsed_tracks(&rows, &placements, true);
    let width =
        qicut_page_grid_intrinsic_axis_total(&column_sizes, &collapsed_columns, column_gap)?;
    let height = qicut_page_grid_intrinsic_axis_total(&row_sizes, &collapsed_rows, row_gap)?;
    (width.is_finite()
        && height.is_finite()
        && (1.0..=16_384.0).contains(&width)
        && (1.0..=16_384.0).contains(&height))
    .then_some((width.ceil() as u32, height.ceil() as u32))
}

pub(super) fn qicut_page_resolve_multicell_grid_item_at_depth(
    index: usize,
    children: &[usize],
    context: QiCutOpenFilmGridResolveContext<'_>,
) -> Option<(f64, f64, u32, u32)> {
    if context.depth > 64 {
        return None;
    }
    let node = context.nodes.get(index)?;
    let parent_index = node.parent?;
    let parent_style = context.styles.get(parent_index)?;
    let (parent_x, parent_y, parent_width, parent_height) = qicut_page_resolve_layout_box_at_depth(
        parent_index,
        context.nodes,
        context.styles,
        context.viewport,
        None,
        context.font_database,
        context.depth + 1,
    )?;
    let parent_font_size = qicut_page_computed_font_size_px(
        parent_index,
        context.nodes,
        context.styles,
        context.viewport,
    )
    .unwrap_or(32.0);
    let parent_padding = qicut_page_padding(
        parent_style,
        parent_font_size,
        context.viewport,
        qicut_page_containing_dimensions(
            parent_index,
            context.nodes,
            context.styles,
            context.viewport,
        )
        .0,
    )
    .ok()?;
    let content_width = f64::from(parent_width) - parent_padding[1] - parent_padding[3];
    let content_height = f64::from(parent_height) - parent_padding[0] - parent_padding[2];
    if !(1.0..=16_384.0).contains(&content_width) || !(1.0..=16_384.0).contains(&content_height) {
        return None;
    }
    let column_gap = qicut_page_flex_gap(
        parent_style,
        "column-gap",
        true,
        content_width.round() as u32,
        context.viewport,
        parent_font_size,
    )?;
    let row_gap = qicut_page_flex_gap(
        parent_style,
        "row-gap",
        false,
        content_width.round() as u32,
        context.viewport,
        parent_font_size,
    )?;
    let mut columns = qicut_page_grid_track_list(
        qicut_page_css_value(parent_style, "grid-template-columns"),
        content_width.round() as u32,
        column_gap,
        context.viewport,
        parent_font_size,
    )?;
    let mut rows = qicut_page_grid_track_list(
        qicut_page_css_value(parent_style, "grid-template-rows"),
        content_height.round() as u32,
        row_gap,
        context.viewport,
        parent_font_size,
    )?;
    let template_areas = match qicut_page_css_value(parent_style, "grid-template-areas") {
        Some(value) => Some(qicut_page_grid_template_areas(value)?),
        None => None,
    };
    if let Some(template_areas) = &template_areas {
        qicut_page_grid_apply_template_areas(
            parent_style,
            template_areas,
            &mut columns,
            &mut rows,
        )?;
    }
    let explicit_column_count = qicut_page_grid_explicit_track_count(
        parent_style,
        "grid-template-columns",
        columns.len(),
        template_areas
            .as_ref()
            .map_or(0, |areas| areas.column_count),
    );
    let explicit_row_count = qicut_page_grid_explicit_track_count(
        parent_style,
        "grid-template-rows",
        rows.len(),
        template_areas.as_ref().map_or(0, |areas| areas.row_count),
    );
    let implicit_columns = qicut_page_grid_auto_track_list(
        qicut_page_css_value(parent_style, "grid-auto-columns"),
        content_width.round() as u32,
        column_gap,
        context.viewport,
        parent_font_size,
    )?;
    let implicit_rows = qicut_page_grid_auto_track_list(
        qicut_page_css_value(parent_style, "grid-auto-rows"),
        content_height.round() as u32,
        row_gap,
        context.viewport,
        parent_font_size,
    )?;
    let mut column_line_names = qicut_page_grid_template_line_names(
        qicut_page_css_value(parent_style, "grid-template-columns"),
        content_width.round() as u32,
        column_gap,
        context.viewport,
        parent_font_size,
    )?;
    let mut row_line_names = qicut_page_grid_template_line_names(
        qicut_page_css_value(parent_style, "grid-template-rows"),
        content_height.round() as u32,
        row_gap,
        context.viewport,
        parent_font_size,
    )?;
    qicut_page_grid_add_area_line_names(&mut column_line_names, template_areas.as_ref(), true)?;
    qicut_page_grid_add_area_line_names(&mut row_line_names, template_areas.as_ref(), false)?;
    let (column_auto_flow, dense_auto_flow) = qicut_page_css_value(parent_style, "grid-auto-flow")
        .and_then(qicut_page_grid_auto_flow)
        .unwrap_or_default();
    let placement_options = QiCutOpenFilmGridPlacementOptions {
        template_areas: template_areas.as_ref(),
        explicit_column_count,
        explicit_row_count,
        implicit_columns: &implicit_columns,
        implicit_rows: &implicit_rows,
        column_line_names: &column_line_names,
        row_line_names: &row_line_names,
        column_auto_flow,
        dense_auto_flow,
    };
    let placements = qicut_page_grid_assign_placements(
        children,
        context.styles,
        &mut columns,
        &mut rows,
        placement_options,
    )?;
    let measure_context = QiCutOpenFilmGridMeasureContext {
        nodes: context.nodes,
        styles: context.styles,
        viewport: context.viewport,
        font_size: parent_font_size,
        containing_width: content_width.round() as u32,
        text_override: context.text.map(|text| (index, text)),
        depth: context.depth + 1,
    };
    let items = qicut_page_grid_measure_items(children, &placements, &measure_context)?;
    let column_intrinsics = qicut_page_grid_track_intrinsics(&columns, &items, false, false)?;
    let row_intrinsics = qicut_page_grid_track_intrinsics(&rows, &items, true, false)?;
    let collapsed_columns = qicut_page_grid_collapsed_tracks(&columns, &placements, false);
    let collapsed_rows = qicut_page_grid_collapsed_tracks(&rows, &placements, true);
    let (column_sizes, column_offsets) = qicut_page_grid_axis_sizes(
        &columns,
        &column_intrinsics,
        &collapsed_columns,
        content_width,
        column_gap,
        qicut_page_css_value(parent_style, "justify-content").unwrap_or("stretch"),
    )?;
    let (row_sizes, row_offsets) = qicut_page_grid_axis_sizes(
        &rows,
        &row_intrinsics,
        &collapsed_rows,
        content_height,
        row_gap,
        qicut_page_css_value(parent_style, "align-content").unwrap_or("stretch"),
    )?;
    let item = items.iter().find(|item| item.node_index == index)?;
    let placement = item.placement;
    let last_column = placement.column + placement.column_span - 1;
    let last_row = placement.row + placement.row_span - 1;
    let cell_width =
        column_offsets[last_column] + column_sizes[last_column] - column_offsets[placement.column];
    let cell_height = row_offsets[last_row] + row_sizes[last_row] - row_offsets[placement.row];
    let item_style = context.styles.get(index)?;
    let mut width = item.width;
    let mut height = item.height;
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
        width = (cell_width - item.margin[1] - item.margin[3])
            .max(1.0)
            .round() as u32;
    }
    if align_self == "stretch"
        && qicut_page_css_value(item_style, "height")
            .is_none_or(|value| value.eq_ignore_ascii_case("auto"))
    {
        height = (cell_height - item.margin[0] - item.margin[2])
            .max(1.0)
            .round() as u32;
    }
    let item_x = qicut_page_grid_item_offset(
        justify_self,
        cell_width,
        f64::from(width),
        item.margin[3],
        item.margin[1],
    )?;
    let item_y = qicut_page_grid_item_offset(
        align_self,
        cell_height,
        f64::from(height),
        item.margin[0],
        item.margin[2],
    )?;
    Some((
        parent_x + parent_padding[3] + column_offsets[placement.column] + item_x,
        parent_y + parent_padding[0] + row_offsets[placement.row] + item_y,
        width,
        height,
    ))
}

//! Search and materialize the embedded OpenFilm filter catalog.

use std::{collections::BTreeMap, sync::OnceLock};

use qicut_project::{QiCutEffect, QiCutOpenFilmFilterCurves};
use serde::{Deserialize, Serialize};

const QICUT_OPENFILM_FILTER_MAX_RESULTS: usize = 100;
const QICUT_OPENFILM_FILTER_SAMPLE_COUNT: usize = 17;

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmFilterCatalog {
    items: Vec<QiCutOpenFilmFilterItem>,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmFilterItem {
    id: String,
    group: String,
    kind: String,
    name: BTreeMap<String, String>,
    grade: QiCutOpenFilmFilterGrade,
    #[serde(default)]
    sample: Option<String>,
    #[serde(default)]
    about: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutOpenFilmFilterGrade {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmFilterSearchResult {
    pub id: String,
    pub group: String,
    pub kind: String,
    pub names: BTreeMap<String, String>,
    pub sample_path: Option<String>,
    pub about: Option<String>,
    pub tags: Vec<String>,
    pub relevance_score: u32,
    pub matched_query_terms: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutOpenFilmFilterError {
    InvalidLimit,
    InvalidQuery,
    InvalidAmount,
    InvalidGrade,
    NotFound,
}

impl std::fmt::Display for QiCutOpenFilmFilterError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidLimit => "filter result limit must be from 1 through 100",
            Self::InvalidQuery => "filter search query must contain 1-256 non-control characters",
            Self::InvalidAmount => "filter amount must be finite and from 0 through 1",
            Self::InvalidGrade => "filter grade has unsupported values or dimensions",
            Self::NotFound => "OpenFilm filter preset was not found",
        })
    }
}

impl std::error::Error for QiCutOpenFilmFilterError {}

fn qicut_openfilm_filter_items() -> &'static [QiCutOpenFilmFilterItem] {
    static ITEMS: OnceLock<Vec<QiCutOpenFilmFilterItem>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let catalog = serde_json::from_str::<QiCutOpenFilmFilterCatalog>(include_str!(
            "QiCut-OpenFilm-Filters.json"
        ))
        .expect("QiCut embedded OpenFilm filter catalog must remain valid JSON");
        assert_eq!(
            catalog.items.len(),
            66,
            "QiCut OpenFilm filter catalog count changed"
        );
        catalog.items
    })
}

/// Return all embedded presets for native picker menus and other local catalog surfaces.
pub fn qicut_openfilm_filter_catalog() -> Vec<QiCutOpenFilmFilterSearchResult> {
    qicut_openfilm_filter_items()
        .iter()
        .map(|item| QiCutOpenFilmFilterSearchResult {
            id: item.id.clone(),
            group: item.group.clone(),
            kind: item.kind.clone(),
            names: item.name.clone(),
            sample_path: item.sample.clone(),
            about: item.about.clone(),
            tags: item.tags.clone(),
            relevance_score: 0,
            matched_query_terms: Vec::new(),
        })
        .collect()
}

/// Search all embedded OpenFilm filter presets without network access.
pub fn qicut_search_openfilm_filters(
    query: &str,
    limit: usize,
) -> Result<Vec<QiCutOpenFilmFilterSearchResult>, QiCutOpenFilmFilterError> {
    if !(1..=QICUT_OPENFILM_FILTER_MAX_RESULTS).contains(&limit) {
        return Err(QiCutOpenFilmFilterError::InvalidLimit);
    }
    if query.is_empty() || query.len() > 256 || query.chars().any(char::is_control) {
        return Err(QiCutOpenFilmFilterError::InvalidQuery);
    }
    let terms = query
        .split(|character: char| {
            character.is_whitespace()
                || character.is_ascii_punctuation()
                || matches!(character, '，' | '。' | '！' | '？' | '、' | '；' | '：')
        })
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Err(QiCutOpenFilmFilterError::InvalidQuery);
    }
    let mut results = qicut_openfilm_filter_items()
        .iter()
        .filter_map(|item| {
            let names_text = item.name.values().cloned().collect::<Vec<_>>().join(" ");
            let tags_text = item.tags.join(" ");
            let searchable = format!(
                "{} {} {} {} {} {}",
                item.id,
                names_text,
                item.group,
                item.kind,
                tags_text,
                item.about.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            let names_lower = names_text.to_lowercase();
            let mut score = 0;
            let mut matched_query_terms = Vec::new();
            for term in &terms {
                let matched = if term.chars().any(super::qicut_is_cjk_character)
                    && term.chars().count() > 2
                {
                    let characters = term.chars().collect::<Vec<_>>();
                    let pair_count = characters.len() - 1;
                    let matched_pairs = characters
                        .windows(2)
                        .filter(|pair| searchable.contains(&pair.iter().collect::<String>()))
                        .count();
                    searchable.contains(term.as_str()) || matched_pairs * 2 >= pair_count
                } else {
                    searchable.contains(term.as_str())
                };
                if matched {
                    score += if names_lower.contains(term) {
                        3
                    } else if item.tags.iter().any(|tag| tag.eq_ignore_ascii_case(term)) {
                        2
                    } else {
                        1
                    };
                    matched_query_terms.push(term.clone());
                }
            }
            if matched_query_terms.is_empty() {
                return None;
            }
            Some(QiCutOpenFilmFilterSearchResult {
                id: item.id.clone(),
                group: item.group.clone(),
                kind: item.kind.clone(),
                names: item.name.clone(),
                sample_path: item.sample.clone(),
                about: item.about.clone(),
                tags: item.tags.clone(),
                relevance_score: score,
                matched_query_terms,
            })
        })
        .collect::<Vec<_>>();
    results.sort_by(|left, right| {
        right
            .relevance_score
            .cmp(&left.relevance_score)
            .then_with(|| left.id.cmp(&right.id))
    });
    results.truncate(limit);
    Ok(results)
}

/// Convert a catalog preset into a durable, self-contained clip effect at the requested strength.
pub fn qicut_openfilm_filter_effect(
    id: &str,
    amount: f64,
) -> Result<QiCutEffect, QiCutOpenFilmFilterError> {
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return Err(QiCutOpenFilmFilterError::InvalidAmount);
    }
    let item = qicut_openfilm_filter_items()
        .iter()
        .find(|item| item.id == id)
        .ok_or(QiCutOpenFilmFilterError::NotFound)?;
    qicut_openfilm_filter_effect_from_grade(id, amount, &item.grade)
}

/// Convert a validated OpenFilm community grade into the same durable effect used by built-in looks.
pub fn qicut_openfilm_filter_effect_from_grade(
    id: &str,
    amount: f64,
    grade: &QiCutOpenFilmFilterGrade,
) -> Result<QiCutEffect, QiCutOpenFilmFilterError> {
    if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
        return Err(QiCutOpenFilmFilterError::InvalidAmount);
    }
    if !qicut_openfilm_filter_grade_is_valid(grade) {
        return Err(QiCutOpenFilmFilterError::InvalidGrade);
    }
    let matrix = grade.mix.as_ref().and_then(|values| {
        (values.len() == 12).then(|| {
            values
                .iter()
                .map(|value| qicut_filter_round(*value))
                .collect::<Vec<_>>()
        })
    });
    let saturation = grade.sat.map_or(1.0, qicut_filter_round);
    let has_curves =
        grade.all.is_some() || grade.r.is_some() || grade.g.is_some() || grade.b.is_some();
    let curves = has_curves.then(|| {
        let sample = |channel: Option<&Vec<f64>>| {
            (0..QICUT_OPENFILM_FILTER_SAMPLE_COUNT)
                .map(|index| {
                    let x = index as f64 / (QICUT_OPENFILM_FILTER_SAMPLE_COUNT - 1) as f64;
                    let remapped = qicut_filter_at(grade.all.as_deref(), x);
                    qicut_filter_round(
                        qicut_filter_at(channel.map(Vec::as_slice), remapped).clamp(0.0, 1.0),
                    )
                })
                .collect()
        };
        Box::new(QiCutOpenFilmFilterCurves {
            red: sample(grade.r.as_ref()),
            green: sample(grade.g.as_ref()),
            blue: sample(grade.b.as_ref()),
        })
    });
    Ok(QiCutEffect::OpenFilmFilter {
        filter_id: id.to_owned(),
        amount,
        matrix,
        saturation,
        curves,
    })
}

/// Validate the community grade shape accepted by OpenFilm's catalog decoder.
pub fn qicut_openfilm_filter_grade_is_valid(grade: &QiCutOpenFilmFilterGrade) -> bool {
    let valid_table = |table: &Option<Vec<f64>>, expected: usize, minimum: f64, maximum: f64| {
        table.as_ref().is_none_or(|values| {
            values.len() == expected
                && values
                    .iter()
                    .all(|value| value.is_finite() && (minimum..=maximum).contains(value))
        })
    };
    let has_grade = grade.mix.is_some()
        || grade.sat.is_some()
        || grade.all.is_some()
        || grade.r.is_some()
        || grade.g.is_some()
        || grade.b.is_some();
    has_grade
        && valid_table(&grade.mix, 12, -4.0, 4.0)
        && grade
            .sat
            .is_none_or(|value| value.is_finite() && (0.0..=4.0).contains(&value))
        && valid_table(&grade.all, 17, 0.0, 1.0)
        && valid_table(&grade.r, 17, 0.0, 1.0)
        && valid_table(&grade.g, 17, 0.0, 1.0)
        && valid_table(&grade.b, 17, 0.0, 1.0)
}

fn qicut_filter_at(table: Option<&[f64]>, x: f64) -> f64 {
    let Some(table) = table.filter(|table| !table.is_empty()) else {
        return x;
    };
    if table.len() == 1 {
        return table[0];
    }
    let position = x.clamp(0.0, 1.0) * (table.len() - 1) as f64;
    let index = (position.floor() as usize).min(table.len() - 2);
    let progress = position - index as f64;
    table[index] + (table[index + 1] - table[index]) * progress
}

fn qicut_filter_round(value: f64) -> f64 {
    // JavaScript Math.round is floor(x + 0.5), including negative half ties.
    (value * 1000.0 + 0.5).floor() / 1000.0
}

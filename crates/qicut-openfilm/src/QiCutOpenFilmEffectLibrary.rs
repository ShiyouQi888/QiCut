//! Bundled OpenFilm CC0 visual-effect pages imported as editable native compositions.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;

use super::qicut_openfilm_title_library::{
    QiCutOpenFilmPageTemplateSource, QiCutOpenFilmTitleField, QiCutOpenFilmTitleImport,
    qicut_openfilm_discard_title_template_files, qicut_openfilm_import_bundled_page_template,
};
use qicut_project::QiCutRational;

const QICUT_OPENFILM_EFFECT_LIBRARY_JSON: &str = include_str!("QiCut-OpenFilm-Effect-Library.json");
const QICUT_OPENFILM_EFFECT_MAX_COUNT: usize = 256;
const QICUT_OPENFILM_EFFECT_MAX_JSON_BYTES: usize = 32 << 20;
const QICUT_OPENFILM_EFFECT_MAX_HTML_BYTES: usize = 16 << 20;
const QICUT_OPENFILM_EFFECT_MAX_POSTER_BYTES: usize = 8 << 20;
const QICUT_OPENFILM_EFFECT_MAX_RESOURCE_COUNT: usize = 64;
const QICUT_OPENFILM_EFFECT_MAX_RESOURCE_BYTES: usize = 8 << 20;
const QICUT_OPENFILM_EFFECT_MAX_RESOURCE_TOTAL_BYTES: usize = 16 << 20;

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmEffectLibraryManifest {
    version: u16,
    source: String,
    license: String,
    templates: Vec<QiCutOpenFilmEffectLibraryEntry>,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmEffectLibraryEntry {
    id: String,
    name: String,
    category: String,
    duration_ms: u64,
    source_html: String,
    resources: Vec<QiCutOpenFilmEffectLibraryResource>,
    editable_fields: Vec<QiCutOpenFilmTitleField>,
    html: String,
    poster_jpeg_base64: String,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmEffectLibraryResource {
    path: String,
    base64: String,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmEffectTemplate {
    pub id: String,
    pub name: String,
    pub category: String,
    pub duration_us: u64,
    pub editable_fields: Vec<QiCutOpenFilmTitleField>,
    pub poster_jpeg: Vec<u8>,
    resources: Vec<(PathBuf, Vec<u8>)>,
    source_html: String,
}

static QICUT_OPENFILM_EFFECT_LIBRARY: OnceLock<Result<Vec<QiCutOpenFilmEffectTemplate>, String>> =
    OnceLock::new();

fn qicut_openfilm_effect_templates() -> Result<&'static [QiCutOpenFilmEffectTemplate], String> {
    match QICUT_OPENFILM_EFFECT_LIBRARY.get_or_init(qicut_load_openfilm_effect_library) {
        Ok(templates) => Ok(templates),
        Err(error) => Err(error.clone()),
    }
}

fn qicut_load_openfilm_effect_library() -> Result<Vec<QiCutOpenFilmEffectTemplate>, String> {
    if QICUT_OPENFILM_EFFECT_LIBRARY_JSON.len() > QICUT_OPENFILM_EFFECT_MAX_JSON_BYTES {
        return Err("Bundled QiCut OpenFilm effect catalog exceeds its 32 MiB limit".to_owned());
    }
    let manifest: QiCutOpenFilmEffectLibraryManifest =
        serde_json::from_str(QICUT_OPENFILM_EFFECT_LIBRARY_JSON).map_err(|error| {
            format!("Bundled QiCut OpenFilm effect catalog is invalid: {error}")
        })?;
    if manifest.version != 1
        || manifest.source != "OpenFilm packages/openfilm/library/effects"
        || manifest.license != "CC0-1.0"
        || manifest.templates.is_empty()
        || manifest.templates.len() > QICUT_OPENFILM_EFFECT_MAX_COUNT
    {
        return Err("Bundled QiCut OpenFilm effect catalog metadata is invalid".to_owned());
    }

    let mut ids = HashSet::with_capacity(manifest.templates.len());
    let mut templates = Vec::with_capacity(manifest.templates.len());
    for entry in manifest.templates {
        if entry.id.is_empty()
            || entry.id.len() > 96
            || !entry
                .id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            || !ids.insert(entry.id.clone())
            || entry.name.trim().is_empty()
            || entry.name.chars().count() > 256
            || entry.category.trim().is_empty()
            || entry.category.chars().count() > 64
            || !(100..=3_600_000).contains(&entry.duration_ms)
            || entry.source_html.is_empty()
            || entry.source_html.len() > 128
            || entry.source_html.contains('/')
            || entry.source_html.contains('\\')
            || entry.source_html.contains(':')
            || !matches!(
                Path::new(&entry.source_html)
                    .extension()
                    .and_then(|extension| extension.to_str()),
                Some("html" | "htm")
            )
            || entry.resources.len() > QICUT_OPENFILM_EFFECT_MAX_RESOURCE_COUNT
            || entry.editable_fields.len() > 128
            || entry.html.is_empty()
            || entry.html.len() > QICUT_OPENFILM_EFFECT_MAX_HTML_BYTES
            || entry
                .editable_fields
                .iter()
                .any(|field| !matches!(field.kind.as_str(), "text" | "var"))
        {
            return Err(format!(
                "Bundled QiCut OpenFilm effect entry has invalid metadata: {}",
                entry.id
            ));
        }
        let mut resource_paths = HashSet::with_capacity(entry.resources.len());
        let mut resource_total_bytes = 0_usize;
        let mut resources = Vec::with_capacity(entry.resources.len());
        for resource in entry.resources {
            let path = PathBuf::from(&resource.path);
            if resource.path.is_empty()
                || resource.path.len() > 512
                || !resource_paths.insert(resource.path.clone())
                || path.is_absolute()
                || !path
                    .components()
                    .all(|component| matches!(component, Component::Normal(_)))
            {
                return Err(format!(
                    "Bundled QiCut OpenFilm effect has an unsafe resource path: {}",
                    resource.path
                ));
            }
            let bytes = STANDARD.decode(&resource.base64).map_err(|error| {
                format!(
                    "Bundled QiCut effect resource is invalid ({}): {error}",
                    entry.id
                )
            })?;
            resource_total_bytes = resource_total_bytes
                .checked_add(bytes.len())
                .ok_or_else(|| format!("Bundled QiCut effect resources overflow: {}", entry.id))?;
            if bytes.is_empty() || bytes.len() > QICUT_OPENFILM_EFFECT_MAX_RESOURCE_BYTES {
                return Err(format!(
                    "Bundled QiCut OpenFilm effect resource exceeds its 8 MiB limit: {}",
                    entry.id
                ));
            }
            resources.push((path, bytes));
        }
        if resource_total_bytes > QICUT_OPENFILM_EFFECT_MAX_RESOURCE_TOTAL_BYTES {
            return Err(format!(
                "Bundled QiCut OpenFilm effect resources exceed the aggregate limit: {}",
                entry.id
            ));
        }
        let poster_jpeg = STANDARD
            .decode(&entry.poster_jpeg_base64)
            .map_err(|error| {
                format!(
                    "Bundled QiCut effect poster is invalid ({}): {error}",
                    entry.id
                )
            })?;
        if poster_jpeg.len() < 4
            || poster_jpeg.len() > QICUT_OPENFILM_EFFECT_MAX_POSTER_BYTES
            || poster_jpeg[..3] != [0xff, 0xd8, 0xff]
        {
            return Err(format!(
                "Bundled QiCut OpenFilm effect poster is not a bounded JPEG: {}",
                entry.id
            ));
        }
        for field in &entry.editable_fields {
            if field.name.trim().is_empty()
                || field.name.chars().count() > 128
                || field
                    .selector
                    .as_ref()
                    .is_some_and(|selector| selector.trim().is_empty() || selector.len() > 512)
                || field
                    .css_variable
                    .as_ref()
                    .is_some_and(|variable| !variable.starts_with("--") || variable.len() > 128)
            {
                return Err(format!(
                    "Bundled QiCut OpenFilm effect has invalid control metadata: {}",
                    entry.id
                ));
            }
        }
        templates.push(QiCutOpenFilmEffectTemplate {
            id: entry.id,
            name: entry.name,
            category: entry.category,
            duration_us: entry.duration_ms * 1_000,
            editable_fields: entry.editable_fields,
            poster_jpeg,
            resources,
            source_html: entry.html,
        });
    }
    templates.sort_by(|left, right| {
        left.category
            .cmp(&right.category)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(templates)
}

pub fn qicut_openfilm_effect_template_catalog()
-> Result<&'static [QiCutOpenFilmEffectTemplate], String> {
    qicut_openfilm_effect_templates()
}

pub fn qicut_openfilm_effect_template_info(
    id: &str,
) -> Result<Option<&'static QiCutOpenFilmEffectTemplate>, String> {
    let id = id.trim();
    Ok(qicut_openfilm_effect_templates()?
        .iter()
        .find(|template| template.id == id))
}

pub fn qicut_openfilm_search_effect_templates(
    query: &str,
) -> Result<Vec<&'static QiCutOpenFilmEffectTemplate>, String> {
    let query = query.trim().to_lowercase();
    Ok(qicut_openfilm_effect_templates()?
        .iter()
        .filter(|template| {
            query.is_empty()
                || template.id.to_lowercase().contains(&query)
                || template.name.to_lowercase().contains(&query)
                || template.category.to_lowercase().contains(&query)
                || template.editable_fields.iter().any(|field| {
                    field.name.to_lowercase().contains(&query)
                        || field
                            .css_variable
                            .as_ref()
                            .is_some_and(|variable| variable.to_lowercase().contains(&query))
                })
        })
        .collect())
}

pub fn qicut_openfilm_effect_template_poster(id: &str) -> Result<Option<&'static [u8]>, String> {
    Ok(qicut_openfilm_effect_template_info(id)?.map(|template| template.poster_jpeg.as_slice()))
}

pub async fn qicut_openfilm_import_effect_template(
    id: &str,
    composition_id: &str,
    project_root: &Path,
) -> Result<QiCutOpenFilmTitleImport, String> {
    qicut_openfilm_import_effect_template_at(
        id,
        composition_id,
        project_root,
        QiCutRational {
            numerator: 30,
            denominator: 1,
        },
        0,
    )
    .await
}

pub async fn qicut_openfilm_import_effect_template_at(
    id: &str,
    composition_id: &str,
    project_root: &Path,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
) -> Result<QiCutOpenFilmTitleImport, String> {
    let template = qicut_openfilm_effect_template_info(id)?
        .ok_or_else(|| format!("Unknown bundled OpenFilm effect template: {id}"))?;
    let text_overrides = BTreeMap::new();
    qicut_openfilm_import_bundled_page_template(
        QiCutOpenFilmPageTemplateSource {
            kind: "effect",
            id: &template.id,
            category: &template.category,
            name: &template.name,
            duration_us: template.duration_us,
            source_html: &template.source_html,
            resources: &template.resources,
            editable_fields: &template.editable_fields,
        },
        &text_overrides,
        composition_id,
        project_root,
        frame_rate,
        timeline_start_us,
    )
    .await
}

pub fn qicut_openfilm_discard_effect_template_files(font_files: &[PathBuf]) {
    qicut_openfilm_discard_title_template_files(font_files);
}

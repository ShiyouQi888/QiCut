//! Bundled CC0 OpenFilm title pages converted into editable native compositions.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;

use crate::{QiCutOpenFilmImporter, qicut_scan_openfilm_html};
use qicut_project::{
    QiCutAssetProvenance, QiCutComposition, QiCutDiagnostic, QiCutLayerContent, QiCutProjectFont,
    QiCutRational,
};

const QICUT_OPENFILM_TITLE_LIBRARY_JSON: &str = include_str!("QiCut-OpenFilm-Title-Library.json");
const QICUT_OPENFILM_TITLE_MAX_COUNT: usize = 256;
const QICUT_OPENFILM_TITLE_MAX_JSON_BYTES: usize = 16 << 20;
const QICUT_OPENFILM_TITLE_MAX_HTML_BYTES: usize = 16 << 20;
const QICUT_OPENFILM_TITLE_MAX_POSTER_BYTES: usize = 8 << 20;
const QICUT_OPENFILM_TITLE_MAX_OVERRIDE_CHARS: usize = 1_024;
const QICUT_OPENFILM_TITLE_MAX_OVERRIDE_TOTAL_CHARS: usize = 16_384;
const QICUT_OPENFILM_TITLE_MAX_RESOURCE_COUNT: usize = 64;
const QICUT_OPENFILM_TITLE_MAX_RESOURCE_BYTES: usize = 8 << 20;

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmTitleLibraryManifest {
    version: u16,
    source: String,
    license: String,
    templates: Vec<QiCutOpenFilmTitleLibraryEntry>,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmTitleLibraryEntry {
    id: String,
    name: String,
    category: String,
    duration_ms: u64,
    source_html: String,
    resources: Vec<QiCutOpenFilmTitleLibraryResource>,
    editable_fields: Vec<QiCutOpenFilmTitleField>,
    html: String,
    poster_jpeg_base64: String,
}

#[derive(Clone, Debug, Deserialize)]
struct QiCutOpenFilmTitleLibraryResource {
    path: String,
    base64: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct QiCutOpenFilmTitleField {
    pub name: String,
    pub kind: String,
    pub selector: Option<String>,
    pub css_variable: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmTitleTemplate {
    pub id: String,
    pub name: String,
    pub category: String,
    pub duration_us: u64,
    pub editable_fields: Vec<QiCutOpenFilmTitleField>,
    pub poster_jpeg: Vec<u8>,
    resources: Vec<(PathBuf, Vec<u8>)>,
    source_html: String,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmTitleImport {
    pub composition: QiCutComposition,
    pub fonts: Vec<QiCutProjectFont>,
    pub imported_layer_count: usize,
    pub skipped_element_count: usize,
    pub diagnostics: Vec<QiCutDiagnostic>,
    pub created_font_files: Vec<PathBuf>,
}

pub(crate) struct QiCutOpenFilmPageTemplateSource<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub category: &'a str,
    pub name: &'a str,
    pub duration_us: u64,
    pub source_html: &'a str,
    pub resources: &'a [(PathBuf, Vec<u8>)],
    pub editable_fields: &'a [QiCutOpenFilmTitleField],
}

static QICUT_OPENFILM_TITLE_LIBRARY: OnceLock<Result<Vec<QiCutOpenFilmTitleTemplate>, String>> =
    OnceLock::new();

fn qicut_openfilm_title_templates() -> Result<&'static [QiCutOpenFilmTitleTemplate], String> {
    match QICUT_OPENFILM_TITLE_LIBRARY.get_or_init(qicut_load_openfilm_title_library) {
        Ok(templates) => Ok(templates),
        Err(error) => Err(error.clone()),
    }
}

fn qicut_load_openfilm_title_library() -> Result<Vec<QiCutOpenFilmTitleTemplate>, String> {
    if QICUT_OPENFILM_TITLE_LIBRARY_JSON.len() > QICUT_OPENFILM_TITLE_MAX_JSON_BYTES {
        return Err("Bundled QiCut OpenFilm title catalog exceeds its 16 MiB limit".to_owned());
    }
    let manifest: QiCutOpenFilmTitleLibraryManifest =
        serde_json::from_str(QICUT_OPENFILM_TITLE_LIBRARY_JSON)
            .map_err(|error| format!("Bundled QiCut OpenFilm title catalog is invalid: {error}"))?;
    if manifest.version != 1
        || manifest.source != "OpenFilm packages/openfilm/library/text"
        || manifest.license != "CC0-1.0"
        || manifest.templates.is_empty()
        || manifest.templates.len() > QICUT_OPENFILM_TITLE_MAX_COUNT
    {
        return Err("Bundled QiCut OpenFilm title catalog metadata is invalid".to_owned());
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
                    .and_then(|ext| ext.to_str()),
                Some("html" | "htm")
            )
            || entry.resources.len() > QICUT_OPENFILM_TITLE_MAX_RESOURCE_COUNT
            || entry.editable_fields.len() > 128
            || entry.html.is_empty()
            || entry.html.len() > QICUT_OPENFILM_TITLE_MAX_HTML_BYTES
            || entry
                .editable_fields
                .iter()
                .any(|field| !matches!(field.kind.as_str(), "text" | "var"))
        {
            return Err(format!(
                "Bundled QiCut OpenFilm title entry has invalid metadata: {}",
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
                    "Bundled QiCut OpenFilm title has an unsafe resource path: {}",
                    resource.path
                ));
            }
            let bytes = STANDARD.decode(&resource.base64).map_err(|error| {
                format!(
                    "Bundled QiCut title resource is invalid ({}): {error}",
                    entry.id
                )
            })?;
            resource_total_bytes = resource_total_bytes
                .checked_add(bytes.len())
                .ok_or_else(|| format!("Bundled QiCut title resources overflow: {}", entry.id))?;
            if bytes.is_empty() || bytes.len() > QICUT_OPENFILM_TITLE_MAX_RESOURCE_BYTES {
                return Err(format!(
                    "Bundled QiCut OpenFilm title resource exceeds its 8 MiB limit: {}",
                    entry.id
                ));
            }
            resources.push((path, bytes));
        }
        if resource_total_bytes > QICUT_OPENFILM_TITLE_MAX_HTML_BYTES {
            return Err(format!(
                "Bundled QiCut OpenFilm title resources exceed the aggregate limit: {}",
                entry.id
            ));
        }
        let poster_jpeg = STANDARD
            .decode(&entry.poster_jpeg_base64)
            .map_err(|error| {
                format!(
                    "Bundled QiCut title poster is invalid ({}): {error}",
                    entry.id
                )
            })?;
        if poster_jpeg.len() < 4
            || poster_jpeg.len() > QICUT_OPENFILM_TITLE_MAX_POSTER_BYTES
            || poster_jpeg[..3] != [0xff, 0xd8, 0xff]
        {
            return Err(format!(
                "Bundled QiCut OpenFilm title poster is not a bounded JPEG: {}",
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
                    "Bundled QiCut OpenFilm title has invalid editable-field metadata: {}",
                    entry.id
                ));
            }
        }
        templates.push(QiCutOpenFilmTitleTemplate {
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

pub fn qicut_openfilm_title_template_catalog()
-> Result<&'static [QiCutOpenFilmTitleTemplate], String> {
    qicut_openfilm_title_templates()
}

pub fn qicut_openfilm_title_template_info(
    id: &str,
) -> Result<Option<&'static QiCutOpenFilmTitleTemplate>, String> {
    let id = id.trim();
    Ok(qicut_openfilm_title_templates()?
        .iter()
        .find(|template| template.id == id))
}

pub fn qicut_openfilm_title_template_poster(id: &str) -> Result<Option<&'static [u8]>, String> {
    Ok(qicut_openfilm_title_template_info(id)?.map(|template| template.poster_jpeg.as_slice()))
}

pub fn qicut_openfilm_search_title_templates(
    query: &str,
) -> Result<Vec<&'static QiCutOpenFilmTitleTemplate>, String> {
    let query = query.trim().to_lowercase();
    Ok(qicut_openfilm_title_templates()?
        .iter()
        .filter(|template| {
            query.is_empty()
                || template.id.to_lowercase().contains(&query)
                || template.name.to_lowercase().contains(&query)
                || template.category.to_lowercase().contains(&query)
                || template.editable_fields.iter().any(|field| {
                    field.name.to_lowercase().contains(&query)
                        || field
                            .selector
                            .as_ref()
                            .is_some_and(|selector| selector.to_lowercase().contains(&query))
                        || field
                            .css_variable
                            .as_ref()
                            .is_some_and(|variable| variable.to_lowercase().contains(&query))
                })
        })
        .collect())
}

pub async fn qicut_openfilm_import_title_template(
    id: &str,
    composition_id: &str,
    text_overrides: &BTreeMap<String, String>,
    project_root: &Path,
) -> Result<QiCutOpenFilmTitleImport, String> {
    qicut_openfilm_import_title_template_at(
        id,
        composition_id,
        text_overrides,
        project_root,
        QiCutRational {
            numerator: 30,
            denominator: 1,
        },
        0,
    )
    .await
}

pub async fn qicut_openfilm_import_title_template_at(
    id: &str,
    composition_id: &str,
    text_overrides: &BTreeMap<String, String>,
    project_root: &Path,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
) -> Result<QiCutOpenFilmTitleImport, String> {
    let template = qicut_openfilm_title_template_info(id)?
        .ok_or_else(|| format!("Unknown bundled OpenFilm title template: {id}"))?;
    qicut_openfilm_import_bundled_page_template(
        QiCutOpenFilmPageTemplateSource {
            kind: "title",
            id: &template.id,
            category: &template.category,
            name: &template.name,
            duration_us: template.duration_us,
            source_html: &template.source_html,
            resources: &template.resources,
            editable_fields: &template.editable_fields,
        },
        text_overrides,
        composition_id,
        project_root,
        frame_rate,
        timeline_start_us,
    )
    .await
}

pub(crate) async fn qicut_openfilm_import_bundled_page_template(
    source: QiCutOpenFilmPageTemplateSource<'_>,
    text_overrides: &BTreeMap<String, String>,
    composition_id: &str,
    project_root: &Path,
    frame_rate: QiCutRational,
    timeline_start_us: u64,
) -> Result<QiCutOpenFilmTitleImport, String> {
    let QiCutOpenFilmPageTemplateSource {
        kind,
        id,
        category,
        name,
        duration_us,
        source_html,
        resources,
        editable_fields,
    } = source;
    if !matches!(kind, "title" | "effect") {
        return Err("QiCut bundled page template kind is invalid".to_owned());
    }
    if composition_id.trim().is_empty() || composition_id.len() > 160 {
        return Err(
            "QiCut page-template composition ID must contain 1 through 160 bytes".to_owned(),
        );
    }
    let mut total_override_chars = 0_usize;
    for (field_name, value) in text_overrides {
        if field_name.trim().is_empty() || field_name.chars().count() > 128 {
            return Err(
                "QiCut page-template text override names must contain 1 through 128 characters"
                    .to_owned(),
            );
        }
        if value.trim().is_empty()
            || value.chars().count() > QICUT_OPENFILM_TITLE_MAX_OVERRIDE_CHARS
        {
            return Err(format!(
                "QiCut page-template text override '{field_name}' must contain 1 through {QICUT_OPENFILM_TITLE_MAX_OVERRIDE_CHARS} characters"
            ));
        }
        if value
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
        {
            return Err(format!(
                "QiCut page-template text override '{field_name}' contains a control character"
            ));
        }
        total_override_chars = total_override_chars
            .checked_add(value.chars().count())
            .ok_or_else(|| "QiCut page-template text override size overflowed".to_owned())?;
    }
    if total_override_chars > QICUT_OPENFILM_TITLE_MAX_OVERRIDE_TOTAL_CHARS {
        return Err(format!(
            "QiCut page-template text overrides exceed {} characters in total",
            QICUT_OPENFILM_TITLE_MAX_OVERRIDE_TOTAL_CHARS
        ));
    }
    let text_fields: Vec<_> = editable_fields
        .iter()
        .filter(|field| field.kind == "text")
        .collect();
    for field_name in text_overrides.keys() {
        if !text_fields.iter().any(|field| &field.name == field_name) {
            return Err(format!(
                "Unknown OpenFilm page-template text field '{field_name}' for template '{id}'"
            ));
        }
    }

    let temporary = tempfile::Builder::new()
        .prefix(&format!("QiCut-OpenFilm-{kind}-"))
        .tempdir()
        .map_err(|error| format!("Could not stage QiCut OpenFilm {kind} template: {error}"))?;
    let files_directory = temporary.path().join("files");
    fs::create_dir_all(&files_directory).map_err(|error| {
        format!("Could not create QiCut OpenFilm {kind} staging folder: {error}")
    })?;
    let source_name = format!("QiCut-{kind}-{}.html", id);
    fs::write(files_directory.join(&source_name), source_html)
        .map_err(|error| format!("Could not stage QiCut OpenFilm {kind} source: {error}"))?;
    for (relative_path, bytes) in resources {
        let destination = files_directory.join(relative_path);
        let parent = destination
            .parent()
            .ok_or_else(|| "QiCut page-template resource has no staging directory".to_owned())?;
        fs::create_dir_all(parent).map_err(|error| {
            format!("Could not create QiCut page-template resource folder: {error}")
        })?;
        fs::write(destination, bytes)
            .map_err(|error| format!("Could not stage QiCut page-template resource: {error}"))?;
    }
    let duration_seconds = format!("{:.3}", duration_us as f64 / 1_000_000.0);
    let wrapper = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=1920,height=1080\"></head><body><section><iframe src=\"files/{source_name}#t=0,{duration_seconds}\"></iframe></section></body></html>"
    );
    let film_path = temporary.path().join("film.html");
    fs::write(&film_path, wrapper)
        .map_err(|error| format!("Could not prepare QiCut OpenFilm {kind} wrapper: {error}"))?;
    let importer = QiCutOpenFilmImporter::from_environment()
        .with_sequence_timing(frame_rate, timeline_start_us)
        .map_err(|error| error.to_string())?;
    let imported = importer
        .import_file(
            &film_path,
            format!("qicut_openfilm_{kind}_{id}"),
            format!("OpenFilm {kind}: {name}"),
        )
        .await
        .map_err(|error| {
            format!("Could not convert OpenFilm {kind} '{name}' to native QiCut layers: {error}")
        })?;
    if imported.imported_clip_count != 1 || imported.project.compositions.len() != 1 {
        qicut_remove_title_import_sidecars(
            &imported.created_lut_files,
            &imported.created_font_files,
        );
        return Err(format!(
            "OpenFilm {kind} '{name}' did not convert to exactly one native composition"
        ));
    }
    if !imported.created_lut_files.is_empty()
        || !imported.project.assets.is_empty()
        || !imported.project.luts.is_empty()
    {
        qicut_remove_title_import_sidecars(
            &imported.created_lut_files,
            &imported.created_font_files,
        );
        return Err(format!(
            "OpenFilm {kind} '{name}' requires a media or LUT sidecar outside the self-contained QiCut library"
        ));
    }
    let mut composition = imported
        .project
        .compositions
        .into_iter()
        .next()
        .ok_or_else(|| format!("OpenFilm {kind} '{name}' has no native composition"))?;
    if composition.layers.is_empty() {
        qicut_remove_title_import_sidecars(
            &imported.created_lut_files,
            &imported.created_font_files,
        );
        let layout_diagnostics = imported
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                matches!(
                    diagnostic.code.as_str(),
                    "page_layout_not_imported"
                        | "nested_page_effects_not_imported"
                        | "nested_page_text_not_imported"
                        | "dynamic_page_element_not_imported"
                )
            })
            .take(2)
            .map(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "OpenFilm {kind} '{name}' has no elements supported by the native QiCut renderer ({} skipped; layout diagnostics: {})",
            imported.skipped_element_count,
            if layout_diagnostics.is_empty() {
                "none"
            } else {
                &layout_diagnostics
            },
        ));
    }
    if let Err(error) = qicut_name_and_override_title_layers(
        source_html,
        editable_fields,
        text_overrides,
        &mut composition,
    ) {
        qicut_remove_title_import_sidecars(
            &imported.created_lut_files,
            &imported.created_font_files,
        );
        return Err(error);
    }
    let created_font_files = match qicut_rehome_title_fonts(
        temporary.path(),
        project_root,
        &imported.project.fonts,
        &imported.created_font_files,
    ) {
        Ok(paths) => paths,
        Err(error) => {
            qicut_remove_title_import_sidecars(
                &imported.created_lut_files,
                &imported.created_font_files,
            );
            return Err(error);
        }
    };
    composition.id = composition_id.to_owned();
    composition.name = format!("OpenFilm {category}: {name}");
    composition.duration_us = duration_us;
    composition.source_document_path = None;
    composition.provenance = Some(QiCutAssetProvenance {
        source: format!("qicut://library/openfilm/{kind}/{id}"),
        license: Some("CC0 1.0".to_owned()),
        attribution: Some(format!("OpenFilm built-in {kind} library (CC0 1.0)")),
        generation: None,
    });
    Ok(QiCutOpenFilmTitleImport {
        imported_layer_count: composition.layers.len(),
        composition,
        fonts: imported.project.fonts,
        skipped_element_count: imported.skipped_element_count,
        diagnostics: imported.diagnostics,
        created_font_files,
    })
}
pub fn qicut_openfilm_discard_title_template_files(font_files: &[PathBuf]) {
    for path in font_files {
        let _ = fs::remove_file(path);
    }
}

fn qicut_rehome_title_fonts(
    staging_root: &Path,
    project_root: &Path,
    fonts: &[QiCutProjectFont],
    staging_files: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    if fonts.is_empty() {
        return Ok(Vec::new());
    }
    let staging_root = fs::canonicalize(staging_root)
        .map_err(|error| format!("QiCut title font staging directory is unavailable: {error}"))?;
    let project_root = fs::canonicalize(project_root)
        .map_err(|error| format!("QiCut project directory is unavailable: {error}"))?;
    let mut created_files = Vec::new();
    for font in fonts {
        let result = (|| -> Result<Option<PathBuf>, String> {
            let relative_path = Path::new(&font.relative_path);
            if relative_path.is_absolute()
                || !relative_path
                    .components()
                    .all(|component| matches!(component, Component::Normal(_)))
            {
                return Err("OpenFilm title font has an unsafe project-relative path".to_owned());
            }
            let source = fs::canonicalize(staging_root.join(relative_path)).map_err(|error| {
                format!("QiCut title font staging file is unavailable: {error}")
            })?;
            if !source.starts_with(&staging_root) || !source.is_file() {
                return Err(
                    "OpenFilm title font staging file escaped its temporary directory".to_owned(),
                );
            }
            if !staging_files
                .iter()
                .any(|path| fs::canonicalize(path).is_ok_and(|tracked| tracked == source))
            {
                return Err("OpenFilm title importer returned an untracked font file".to_owned());
            }
            let destination = project_root.join(relative_path);
            let parent = destination
                .parent()
                .ok_or_else(|| "QiCut title font has no project folder".to_owned())?;
            fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create QiCut project font folder: {error}"))?;
            let parent = fs::canonicalize(parent)
                .map_err(|error| format!("QiCut project font folder is unavailable: {error}"))?;
            if !parent.starts_with(&project_root) {
                return Err("QiCut project font folder resolves outside the project".to_owned());
            }
            let filename = destination
                .file_name()
                .ok_or_else(|| "QiCut title font has no project filename".to_owned())?;
            let destination = parent.join(filename);
            let font_bytes = fs::read(&source)
                .map_err(|error| format!("Could not read staged QiCut title font: {error}"))?;
            if destination.exists() {
                let metadata = fs::symlink_metadata(&destination).map_err(|error| {
                    format!("Could not inspect existing QiCut project font: {error}")
                })?;
                if metadata.file_type().is_symlink()
                    || !metadata.is_file()
                    || fs::read(&destination).map_err(|error| error.to_string())? != font_bytes
                {
                    return Err(format!(
                        "QiCut project font path already contains different content: {}",
                        font.relative_path
                    ));
                }
                return Ok(None);
            }
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)
                .map_err(|error| format!("Could not create QiCut project font: {error}"))?;
            if let Err(error) =
                std::io::Write::write_all(&mut file, &font_bytes).and_then(|()| file.sync_all())
            {
                drop(file);
                let _ = fs::remove_file(&destination);
                return Err(format!("Could not commit QiCut project font: {error}"));
            }
            Ok(Some(destination))
        })();
        match result {
            Ok(Some(path)) => created_files.push(path),
            Ok(None) => {}
            Err(error) => {
                qicut_openfilm_discard_title_template_files(&created_files);
                return Err(error);
            }
        }
    }
    Ok(created_files)
}

fn qicut_name_and_override_title_layers(
    html: &str,
    fields: &[QiCutOpenFilmTitleField],
    text_overrides: &BTreeMap<String, String>,
    composition: &mut QiCutComposition,
) -> Result<(), String> {
    let scan = qicut_scan_openfilm_html(html, true);
    let mut used_names = HashSet::new();
    for field in fields.iter().filter(|field| field.kind == "text") {
        let Some(selector) = field.selector.as_deref() else {
            continue;
        };
        let nodes = qicut_title_matching_nodes(&scan.nodes, selector)?;
        let mut matching_layers: Vec<_> = nodes
            .into_iter()
            .flat_map(|node_index| {
                let marker = format!("page_{node_index}_text");
                composition
                    .layers
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, layer)| layer.id.contains(&marker).then_some(index))
            })
            .collect();
        matching_layers.sort_unstable();
        matching_layers.dedup();
        if matching_layers.is_empty() && text_overrides.contains_key(&field.name) {
            return Err(format!(
                "OpenFilm title text field '{}' is not editable in the native conversion",
                field.name
            ));
        }
        for (ordinal, layer_index) in matching_layers.into_iter().enumerate() {
            let layer = &mut composition.layers[layer_index];
            let name = if ordinal == 0 {
                field.name.clone()
            } else {
                format!("{} {}", field.name, ordinal + 1)
            };
            layer.name = name.clone();
            used_names.insert(name);
            if let Some(text) = text_overrides.get(&field.name)
                && let QiCutLayerContent::Text {
                    text: layer_text, ..
                } = &mut layer.content
            {
                *layer_text = text.clone();
            }
        }
    }
    for (index, layer) in composition.layers.iter_mut().enumerate() {
        if matches!(layer.content, QiCutLayerContent::Text { .. })
            && !used_names.contains(&layer.name)
        {
            let original = layer.name.clone();
            if original.trim().is_empty() || original.eq_ignore_ascii_case("div text") {
                layer.name = format!("Text {}", index + 1);
            }
        }
    }
    Ok(())
}

fn qicut_title_matching_nodes(
    nodes: &[super::QiCutOpenFilmNode],
    selector: &str,
) -> Result<Vec<usize>, String> {
    let parts: Vec<_> = selector
        .split('>')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 8 {
        return Err(format!(
            "OpenFilm title selector is not supported: {selector}"
        ));
    }
    let mut matches = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if !qicut_title_compound_matches(&node.element, parts[parts.len() - 1]) {
            continue;
        }
        let mut ancestor = node.parent;
        let mut part_index = parts.len().saturating_sub(1);
        let mut matched_chain = true;
        while part_index > 0 {
            part_index -= 1;
            let Some(parent_index) = ancestor else {
                matched_chain = false;
                break;
            };
            let Some(parent) = nodes.get(parent_index) else {
                matched_chain = false;
                break;
            };
            if !qicut_title_compound_matches(&parent.element, parts[part_index]) {
                matched_chain = false;
                break;
            }
            ancestor = parent.parent;
        }
        if matched_chain {
            matches.push(index);
        }
    }
    Ok(matches)
}

fn qicut_title_compound_matches(element: &super::QiCutOpenFilmElement, selector: &str) -> bool {
    if let Some(class) = selector.strip_prefix('.') {
        return element
            .attrs
            .get("class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|item| item == class));
    }
    if let Some(id) = selector.strip_prefix('#') {
        return element.attrs.get("id").is_some_and(|value| value == id);
    }
    selector == "*" || element.tag.eq_ignore_ascii_case(selector)
}

fn qicut_remove_title_import_sidecars(luts: &[std::path::PathBuf], fonts: &[std::path::PathBuf]) {
    for path in luts.iter().chain(fonts) {
        let _ = fs::remove_file(path);
    }
}

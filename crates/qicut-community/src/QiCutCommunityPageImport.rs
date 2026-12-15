//! Shared static conversion of verified OpenFilm community effects and transitions.

use std::{fmt, fs, path::PathBuf};

use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::{QiCutAssetProvenance, QiCutComposition, QiCutDiagnostic};

use crate::QiCutCommunityPageDownload;

#[derive(Clone, Debug)]
pub struct QiCutCommunityPageImport {
    pub composition: QiCutComposition,
    pub imported_clip_count: usize,
    pub imported_layer_count: usize,
    pub skipped_element_count: usize,
    pub diagnostics: Vec<QiCutDiagnostic>,
}

#[derive(Clone, Debug)]
pub enum QiCutCommunityPageImportError {
    Unsupported(String),
    Invalid(String),
    Staging(String),
    Importer(String),
    Incomplete(String),
}

impl QiCutCommunityPageImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "COMMUNITY_PAGE_UNSUPPORTED",
            Self::Invalid(_) => "COMMUNITY_PAGE_INVALID",
            Self::Staging(_) | Self::Importer(_) => "COMMUNITY_PAGE_IMPORT_FAILED",
            Self::Incomplete(_) => "COMMUNITY_PAGE_IMPORT_INCOMPLETE",
        }
    }
}

impl fmt::Display for QiCutCommunityPageImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Unsupported(message)
            | Self::Invalid(message)
            | Self::Staging(message)
            | Self::Importer(message)
            | Self::Incomplete(message) => message,
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for QiCutCommunityPageImportError {}

/// Convert a downloaded effect or transition with QiCut's bounded static OpenFilm importer.
/// JavaScript is never executed. The caller owns the final timeline transaction.
pub async fn qicut_import_community_page_composition(
    download: &QiCutCommunityPageDownload,
    composition_id: &str,
    allow_partial: bool,
) -> Result<QiCutCommunityPageImport, QiCutCommunityPageImportError> {
    if !matches!(download.category.as_str(), "effect" | "transition") {
        return Err(QiCutCommunityPageImportError::Unsupported(
            "only community effects and transitions can become native compositions".into(),
        ));
    }
    if composition_id.trim().is_empty() || composition_id.len() > 160 {
        return Err(QiCutCommunityPageImportError::Invalid(
            "community composition ID must contain 1 through 160 bytes".into(),
        ));
    }
    if download.duration_ms == 0 || download.duration_ms > 3_600_000 {
        return Err(QiCutCommunityPageImportError::Invalid(
            "community page duration is outside the supported timeline range".into(),
        ));
    }

    let temporary_directory = tempfile::tempdir()
        .map_err(|error| QiCutCommunityPageImportError::Staging(error.to_string()))?;
    let files_directory = temporary_directory.path().join("files");
    fs::create_dir_all(&files_directory)
        .map_err(|error| QiCutCommunityPageImportError::Staging(error.to_string()))?;
    fs::write(files_directory.join("overlay.html"), &download.overlay_html)
        .map_err(|error| QiCutCommunityPageImportError::Staging(error.to_string()))?;
    let duration_seconds = format!("{:.3}", download.duration_ms as f64 / 1_000.0);
    let wrapper_html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=1920,height=1080\"></head><body><section><iframe src=\"files/overlay.html#t=0,{duration_seconds}\"></iframe></section></body></html>"
    );
    let film_path = temporary_directory.path().join("film.html");
    fs::write(&film_path, wrapper_html)
        .map_err(|error| QiCutCommunityPageImportError::Staging(error.to_string()))?;
    let imported = QiCutOpenFilmImporter::from_environment()
        .import_file(
            &film_path,
            "qicut_community_page_import",
            download
                .name
                .get("en")
                .cloned()
                .unwrap_or_else(|| download.source_id.clone()),
        )
        .await
        .map_err(|error| QiCutCommunityPageImportError::Importer(error.to_string()))?;

    let created_lut_files = imported.created_lut_files;
    let created_font_files = imported.created_font_files;
    let imported_project = imported.project;
    let diagnostics = imported.diagnostics;
    let skipped_element_count = imported.skipped_element_count;
    let imported_clip_count = imported.imported_clip_count;
    let mut compositions = imported_project.compositions;
    let imported_layer_count = compositions
        .first()
        .map_or(0, |composition| composition.layers.len());
    let import_is_partial = skipped_element_count > 0 || !diagnostics.is_empty();
    let conversion_error = if imported_clip_count != 1 || compositions.len() != 1 {
        Some("community page did not convert to exactly one native composition".to_owned())
    } else if compositions[0].layers.is_empty() {
        Some("community page has no layers supported by QiCut's native renderer".to_owned())
    } else if !created_lut_files.is_empty() || !created_font_files.is_empty() {
        Some("community page requires managed LUT or font sidecar files outside the static package subset".to_owned())
    } else if !imported_project.assets.is_empty()
        || !imported_project.fonts.is_empty()
        || !imported_project.luts.is_empty()
        || !imported_project.color_grade_layers.is_empty()
    {
        Some(
            "community page requires media, fonts, or color assets outside the static package subset"
                .to_owned(),
        )
    } else if import_is_partial && !allow_partial {
        Some(
            "native page conversion reported unsupported content; inspect diagnostics and retry with allow_partial=true only if the omitted content is acceptable"
                .to_owned(),
        )
    } else {
        None
    };
    if let Some(error) = conversion_error {
        qicut_remove_community_page_sidecars(&created_lut_files, &created_font_files);
        let diagnostics_summary = diagnostics
            .iter()
            .take(24)
            .map(|diagnostic| {
                format!(
                    "{} at {}: {}",
                    diagnostic.code, diagnostic.path, diagnostic.message
                )
            })
            .collect::<Vec<_>>()
            .join(" | ");
        let omitted_diagnostics = diagnostics.len().saturating_sub(24);
        return Err(QiCutCommunityPageImportError::Incomplete(format!(
            "{error}; skipped elements: {skipped_element_count}; diagnostics: {diagnostics_summary}{}",
            if omitted_diagnostics > 0 {
                format!(" | {omitted_diagnostics} more diagnostics omitted")
            } else {
                String::new()
            }
        )));
    }
    let mut composition = compositions
        .pop()
        .expect("one native composition was verified");
    composition.id = composition_id.to_owned();
    composition.name = format!(
        "OpenFilm Community {}: {}",
        download.category,
        download
            .name
            .get("en")
            .or_else(|| download.name.get("zh-CN"))
            .cloned()
            .unwrap_or_else(|| download.source_id.clone())
    );
    composition.source_document_path = None;
    composition.provenance = Some(QiCutAssetProvenance {
        source: format!(
            "qicut://library/openfilm/community/{}@v{}-{}",
            download.source_id, download.version, download.revision
        ),
        license: download.license.clone(),
        attribution: Some(format!("OpenFilm community contributor: {}", download.by)),
        generation: None,
    });
    Ok(QiCutCommunityPageImport {
        composition,
        imported_clip_count,
        imported_layer_count,
        skipped_element_count,
        diagnostics,
    })
}

fn qicut_remove_community_page_sidecars(lut_files: &[PathBuf], font_files: &[PathBuf]) {
    for path in lut_files.iter().chain(font_files) {
        let _ = fs::remove_file(path);
    }
}

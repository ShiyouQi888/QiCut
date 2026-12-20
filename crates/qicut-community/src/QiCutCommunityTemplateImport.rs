//! Shared bounded conversion and transactional import plan for OpenFilm group templates.

use std::{
    collections::{BTreeMap, HashMap},
    fmt, fs,
};

use qicut_core::{
    QiCutCommunityTrackImport, QiCutMediaImportBatchEntry, QiCutMutationResult, QiCutProjectStore,
};
use qicut_openfilm::QiCutOpenFilmImporter;
use qicut_project::{QiCutAssetProvenance, QiCutClipSource, QiCutDiagnostic, QiCutLayerContent};
use sha2::{Digest, Sha256};

use crate::{
    QiCutCommunityPageDownload, QiCutCommunityTemplateWrapper,
    qicut_build_community_template_wrapper,
};

#[derive(Clone, Debug)]
pub enum QiCutCommunityTemplateImportError {
    Invalid(String),
    Staging(String),
    Importer(String),
    Incomplete(String),
}

impl QiCutCommunityTemplateImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "COMMUNITY_TEMPLATE_INVALID",
            Self::Staging(_) | Self::Importer(_) => "COMMUNITY_TEMPLATE_IMPORT_FAILED",
            Self::Incomplete(_) => "COMMUNITY_TEMPLATE_IMPORT_INCOMPLETE",
        }
    }
}

impl fmt::Display for QiCutCommunityTemplateImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Invalid(message)
            | Self::Staging(message)
            | Self::Importer(message)
            | Self::Incomplete(message) => message,
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for QiCutCommunityTemplateImportError {}

/// A validated static template conversion ready for one core-store transaction.
/// The temporary package remains alive until `commit` returns so media is copied from verified files.
pub struct QiCutCommunityTemplateImportPlan {
    pub wrapper: QiCutCommunityTemplateWrapper,
    pub imported_clip_count: usize,
    pub skipped_element_count: usize,
    pub diagnostics: Vec<QiCutDiagnostic>,
    pub inserted_track_ids: Vec<String>,
    pub slot_clip_ids: BTreeMap<u8, String>,
    pub slot_sample_asset_ids: BTreeMap<u8, String>,
    entries: Vec<QiCutMediaImportBatchEntry>,
    import: QiCutCommunityTrackImport,
    temporary_directory: tempfile::TempDir,
}

impl QiCutCommunityTemplateImportPlan {
    pub fn commit(
        self,
        store: &QiCutProjectStore,
        expected_revision: u64,
        operation_id: &str,
    ) -> Result<(Vec<qicut_project::QiCutAsset>, QiCutMutationResult), qicut_core::QiCutCoreError>
    {
        let Self {
            entries,
            import,
            temporary_directory,
            ..
        } = self;
        let result = store.import_media_files_with_community_tracks(
            entries,
            import,
            expected_revision,
            operation_id,
        );
        drop(temporary_directory);
        result
    }
}

/// Convert the verified template package through the bounded static importer and prepare ID maps.
/// No scripts run. Callers commit the returned plan through the project store.
pub async fn qicut_prepare_community_template_import(
    download: &QiCutCommunityPageDownload,
    sequence_id: &str,
    anchor_track_id: &str,
    position_us: u64,
    operation_id: &str,
    canvas: (u32, u32),
    allow_partial: bool,
) -> Result<QiCutCommunityTemplateImportPlan, QiCutCommunityTemplateImportError> {
    if download.category != "template" {
        return Err(QiCutCommunityTemplateImportError::Invalid(
            "selected community item is not a template".to_owned(),
        ));
    }
    if sequence_id.is_empty()
        || sequence_id.len() > 128
        || anchor_track_id.is_empty()
        || anchor_track_id.len() > 128
        || operation_id.is_empty()
        || operation_id.len() > 128
    {
        return Err(QiCutCommunityTemplateImportError::Invalid(
            "community template target IDs and operation ID must contain 1 through 128 bytes"
                .to_owned(),
        ));
    }
    let wrapper = qicut_build_community_template_wrapper(download, canvas)
        .map_err(QiCutCommunityTemplateImportError::Invalid)?;
    let temporary_directory = tempfile::tempdir()
        .map_err(|error| QiCutCommunityTemplateImportError::Staging(error.to_string()))?;
    let files_directory = temporary_directory.path().join("files");
    fs::create_dir_all(&files_directory)
        .map_err(|error| QiCutCommunityTemplateImportError::Staging(error.to_string()))?;
    for (path, bytes) in &download.package_files {
        let Some(file_name) = path.strip_prefix("files/") else {
            return Err(QiCutCommunityTemplateImportError::Invalid(
                "community template contained a file outside its local files directory".to_owned(),
            ));
        };
        if file_name.is_empty()
            || file_name.contains(['/', '\\'])
            || !file_name.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte)
            })
        {
            return Err(QiCutCommunityTemplateImportError::Invalid(
                "community template contains an unsafe local file name".to_owned(),
            ));
        }
        fs::write(files_directory.join(file_name), bytes)
            .map_err(|error| QiCutCommunityTemplateImportError::Staging(error.to_string()))?;
    }
    let film_path = temporary_directory.path().join("film.html");
    fs::write(&film_path, &wrapper.html)
        .map_err(|error| QiCutCommunityTemplateImportError::Staging(error.to_string()))?;
    let template_name = download
        .name
        .get("en")
        .or_else(|| download.name.get("zh-CN"))
        .cloned()
        .unwrap_or_else(|| download.source_id.clone());
    let imported = QiCutOpenFilmImporter::from_environment()
        .import_file(
            &film_path,
            "qicut_community_template_import",
            template_name.clone(),
        )
        .await
        .map_err(|error| QiCutCommunityTemplateImportError::Importer(error.to_string()))?;
    let diagnostics = imported.diagnostics;
    let skipped_element_count = imported.skipped_element_count;
    let imported_clip_count = imported.imported_clip_count;
    let created_lut_files = imported.created_lut_files;
    let created_font_files = imported.created_font_files;
    let mut imported_project = imported.project;
    let temporary_root = match fs::canonicalize(temporary_directory.path()) {
        Ok(root) => root,
        Err(error) => {
            qicut_remove_community_template_sidecars(&created_lut_files, &created_font_files);
            return Err(QiCutCommunityTemplateImportError::Staging(
                error.to_string(),
            ));
        }
    };
    let actual_track_count = imported_project
        .sequences
        .first()
        .map_or(0, |sequence| sequence.tracks.len());
    let has_import_diagnostics = skipped_element_count > 0 || !diagnostics.is_empty();
    let counts_match = imported_clip_count == wrapper.clip_count
        && actual_track_count == wrapper.track_count
        && imported_project.compositions.len() == wrapper.composition_count;
    let counts_exceed_package = imported_clip_count > wrapper.clip_count
        || actual_track_count > wrapper.track_count
        || imported_project.compositions.len() > wrapper.composition_count;
    let conversion_error = if actual_track_count == 0 || imported_clip_count == 0 {
        Some("community group produced no usable native timeline clips".to_owned())
    } else if counts_exceed_package || (!counts_match && !has_import_diagnostics) {
        Some(
            "community group did not convert to its declared native clip, track, and page counts"
                .to_owned(),
        )
    } else if !created_lut_files.is_empty()
        || !created_font_files.is_empty()
        || !imported_project.fonts.is_empty()
        || !imported_project.luts.is_empty()
        || !imported_project.color_grade_layers.is_empty()
    {
        Some("community template requires font, LUT, or color-grade sidecars outside the supported package subset".to_owned())
    } else if has_import_diagnostics && !allow_partial {
        Some("native template conversion reported unsupported content; inspect diagnostics and retry with allow_partial=true only if the omitted content is acceptable".to_owned())
    } else {
        None
    };
    if let Some(error) = conversion_error {
        qicut_remove_community_template_sidecars(&created_lut_files, &created_font_files);
        let details = diagnostics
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
        return Err(QiCutCommunityTemplateImportError::Incomplete(format!(
            "{error}; skipped elements: {skipped_element_count}; diagnostics: {details}"
        )));
    }

    let id_scope = format!(
        "{:x}",
        Sha256::digest(format!("{}:{operation_id}", download.community_asset_id).as_bytes())
    );
    let id_scope = &id_scope[..32];
    let provenance = QiCutAssetProvenance {
        source: format!(
            "qicut://library/openfilm/community/{}@v{}-{}",
            download.source_id, download.version, download.revision
        ),
        license: download.license.clone(),
        attribution: Some(format!("OpenFilm community contributor: {}", download.by)),
        generation: None,
    };
    let mut asset_ids = HashMap::with_capacity(imported_project.assets.len());
    let mut entries = Vec::with_capacity(imported_project.assets.len());
    for (index, asset) in imported_project.assets.iter().enumerate() {
        let Some(relative_name) = asset.relative_path.strip_prefix("files/") else {
            return Err(QiCutCommunityTemplateImportError::Staging(
                "static importer referenced a media file outside the verified template package"
                    .to_owned(),
            ));
        };
        if relative_name.is_empty() || relative_name.contains(['/', '\\']) {
            return Err(QiCutCommunityTemplateImportError::Staging(
                "static importer produced an unsafe package media path".to_owned(),
            ));
        }
        let media_path = match fs::canonicalize(temporary_root.join(&asset.relative_path)) {
            Ok(path) if path.starts_with(&temporary_root) && path.is_file() => path,
            _ => {
                return Err(QiCutCommunityTemplateImportError::Staging(
                    "static importer media could not be resolved inside the verified package"
                        .to_owned(),
                ));
            }
        };
        let asset_id = format!("qicut_community_template_{id_scope}_asset_{index}");
        asset_ids.insert(asset.id.clone(), asset_id.clone());
        entries.push(QiCutMediaImportBatchEntry {
            asset_id,
            source_path: media_path.to_string_lossy().into_owned(),
            kind: asset.kind,
            duration_us: asset.duration_us,
            folder_id: None,
            media_dimensions: asset.media_dimensions,
            media_probe: asset.media_probe.clone(),
            provenance: Some(provenance.clone()),
        });
    }
    let composition_ids = imported_project
        .compositions
        .iter()
        .enumerate()
        .map(|(index, composition)| {
            (
                composition.id.clone(),
                format!("qicut_community_template_{id_scope}_composition_{index}"),
            )
        })
        .collect::<HashMap<_, _>>();
    for composition in &mut imported_project.compositions {
        let Some(composition_id) = composition_ids.get(&composition.id) else {
            return Err(QiCutCommunityTemplateImportError::Staging(
                "composition ID mapping failed".to_owned(),
            ));
        };
        composition.id.clone_from(composition_id);
        composition.source_document_path = None;
        composition.provenance = Some(provenance.clone());
        for layer in &mut composition.layers {
            match &mut layer.content {
                QiCutLayerContent::Asset { asset_id } => {
                    let Some(mapped) = asset_ids.get(asset_id) else {
                        return Err(QiCutCommunityTemplateImportError::Staging(
                            "page image mapping failed".to_owned(),
                        ));
                    };
                    asset_id.clone_from(mapped);
                }
                QiCutLayerContent::Composition { composition_id } => {
                    let Some(mapped) = composition_ids.get(composition_id) else {
                        return Err(QiCutCommunityTemplateImportError::Staging(
                            "nested page mapping failed".to_owned(),
                        ));
                    };
                    composition_id.clone_from(mapped);
                }
                _ => {}
            }
        }
    }
    let mut imported_tracks = imported_project
        .sequences
        .first_mut()
        .map(|sequence| std::mem::take(&mut sequence.tracks))
        .unwrap_or_default();
    let mut slot_clip_ids = BTreeMap::new();
    let mut slot_sample_asset_ids = BTreeMap::new();
    let mut clip_counter = 0usize;
    for (track_index, track) in imported_tracks.iter_mut().enumerate() {
        track.id = format!("qicut_community_template_{id_scope}_track_{track_index}");
        track.name = format!(
            "OpenFilm Template · {template_name} · Track {}",
            track_index + 1
        );
        for clip in &mut track.clips {
            let old_clip_id = clip.id.clone();
            let new_clip_id = format!("qicut_community_template_{id_scope}_clip_{clip_counter}");
            clip_counter += 1;
            if let Some(slot) = wrapper
                .slots
                .iter()
                .find(|slot| slot.source_clip_id == old_clip_id)
            {
                slot_clip_ids.insert(slot.slot, new_clip_id.clone());
                if let QiCutClipSource::Asset { asset_id } = &clip.source
                    && let Some(mapped_asset_id) = asset_ids.get(asset_id)
                {
                    slot_sample_asset_ids.insert(slot.slot, mapped_asset_id.clone());
                }
            }
            clip.id = new_clip_id;
            match &mut clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let Some(mapped) = asset_ids.get(asset_id) else {
                        return Err(QiCutCommunityTemplateImportError::Staging(
                            "timeline image mapping failed".to_owned(),
                        ));
                    };
                    asset_id.clone_from(mapped);
                }
                QiCutClipSource::Composition { composition_id } => {
                    let Some(mapped) = composition_ids.get(composition_id) else {
                        return Err(QiCutCommunityTemplateImportError::Staging(
                            "timeline page mapping failed".to_owned(),
                        ));
                    };
                    composition_id.clone_from(mapped);
                }
            }
        }
    }
    let inserted_track_ids = (0..wrapper.track_count)
        .map(|index| format!("qicut_community_template_{id_scope}_track_{index}"))
        .collect();
    Ok(QiCutCommunityTemplateImportPlan {
        wrapper,
        imported_clip_count,
        skipped_element_count,
        diagnostics,
        inserted_track_ids,
        slot_clip_ids,
        slot_sample_asset_ids,
        entries,
        import: QiCutCommunityTrackImport {
            sequence_id: sequence_id.to_owned(),
            anchor_track_id: anchor_track_id.to_owned(),
            position_us,
            tracks: imported_tracks,
            compositions: imported_project.compositions,
        },
        temporary_directory,
    })
}

fn qicut_remove_community_template_sidecars(
    lut_files: &[std::path::PathBuf],
    font_files: &[std::path::PathBuf],
) {
    for path in lut_files.iter().chain(font_files) {
        let _ = fs::remove_file(path);
    }
}

//! Native desktop orchestration for bounded local vision transforms.

use std::{collections::BTreeMap, fs};

use qicut_core::{QiCutMediaImportRequest, QiCutProjectStore};
use qicut_project::{
    QiCutAsset, QiCutAssetGeneration, QiCutAssetKind, QiCutAssetProvenance, QiCutProject,
};
use tempfile::Builder;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QiCutDesktopVisionCutoutTarget {
    StillImage,
    VideoFast,
    VideoPortrait,
    VideoSubject,
    VideoChromaKey,
    VideoVitMatte,
}

pub(super) struct QiCutDesktopVisionCutoutResult {
    pub(super) project: QiCutProject,
    pub(super) status: String,
}

/// Creates and registers a transparent derivative without modifying its source asset.
/// The caller runs this on a worker thread and supplies the revision-stamped project snapshot.
pub(super) fn qicut_create_background_cutout(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    source_asset: &QiCutAsset,
    target: QiCutDesktopVisionCutoutTarget,
) -> Result<QiCutDesktopVisionCutoutResult, String> {
    let expected_kind = match target {
        QiCutDesktopVisionCutoutTarget::StillImage => QiCutAssetKind::Image,
        QiCutDesktopVisionCutoutTarget::VideoFast
        | QiCutDesktopVisionCutoutTarget::VideoPortrait
        | QiCutDesktopVisionCutoutTarget::VideoSubject
        | QiCutDesktopVisionCutoutTarget::VideoChromaKey
        | QiCutDesktopVisionCutoutTarget::VideoVitMatte => QiCutAssetKind::Video,
    };
    if source_asset.kind != expected_kind
        || !project
            .assets
            .iter()
            .any(|asset| asset.id == source_asset.id && asset.kind == expected_kind)
    {
        return Err(
            "The selected asset is not available for this background-removal mode".to_owned(),
        );
    }

    let source_path = store
        .resolve_asset_path(&source_asset.relative_path)
        .map_err(|error| error.to_string())?;
    let source_metadata = fs::symlink_metadata(&source_path)
        .map_err(|error| format!("Could not inspect the selected media asset: {error}"))?;
    if !source_metadata.is_file() || source_metadata.file_type().is_symlink() {
        return Err("The selected media asset must resolve to a regular local file".to_owned());
    }

    let token = qicut_vision_operation_token()?;
    let temporary_directory = Builder::new()
        .prefix("QiCut-Vision-Cutout-")
        .tempdir()
        .map_err(|error| format!("Could not create a temporary cutout directory: {error}"))?;
    let output_path = match target {
        QiCutDesktopVisionCutoutTarget::StillImage => temporary_directory
            .path()
            .join(format!("QiCut-Cutout-{token}.png")),
        QiCutDesktopVisionCutoutTarget::VideoFast
        | QiCutDesktopVisionCutoutTarget::VideoPortrait
        | QiCutDesktopVisionCutoutTarget::VideoSubject
        | QiCutDesktopVisionCutoutTarget::VideoChromaKey
        | QiCutDesktopVisionCutoutTarget::VideoVitMatte => temporary_directory
            .path()
            .join(format!("QiCut-Video-Cutout-{token}.mov")),
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Could not create the local vision runtime: {error}"))?;
    let mut parameters = BTreeMap::new();
    parameters.insert("source_asset_id".to_owned(), source_asset.id.clone());
    parameters.insert(
        "operation_id".to_owned(),
        format!("desktop_vision_cutout_{token}"),
    );
    let (
        asset_kind,
        duration_us,
        media_dimensions,
        provenance_source,
        model_name,
        model_hash,
        model_license,
        model_attribution,
        status,
    ) = match target {
        QiCutDesktopVisionCutoutTarget::StillImage => {
            let cutout = runtime
                .block_on(qicut_vision::qicut_cutout_image(&source_path, &output_path))
                .map_err(|error| format!("Local image background removal failed: {error}"))?;
            parameters.insert("task".to_owned(), "background_removal".to_owned());
            parameters.insert("width".to_owned(), cutout.width.to_string());
            parameters.insert("height".to_owned(), cutout.height.to_string());
            parameters.insert(
                "foreground_coverage".to_owned(),
                format!("{:.3}", cutout.foreground_coverage),
            );
            (
                QiCutAssetKind::Image,
                None,
                Some(qicut_project::QiCutAssetDimensions {
                    width: cutout.width,
                    height: cutout.height,
                }),
                "qicut.vision.cutout",
                "BiRefNet Lite 512",
                Some("cdcc278ab17011c8507c83f368935527a7cde826dec4dff7f3dc6e18474f4a81".to_owned()),
                Some("MIT".to_owned()),
                None,
                format!(
                    "Created transparent image asset ({}×{}, {:.1}% foreground)",
                    cutout.width,
                    cutout.height,
                    cutout.foreground_coverage * 100.0
                ),
            )
        }
        QiCutDesktopVisionCutoutTarget::VideoFast
        | QiCutDesktopVisionCutoutTarget::VideoPortrait
        | QiCutDesktopVisionCutoutTarget::VideoSubject
        | QiCutDesktopVisionCutoutTarget::VideoChromaKey
        | QiCutDesktopVisionCutoutTarget::VideoVitMatte => {
            let model = match target {
                QiCutDesktopVisionCutoutTarget::VideoFast => {
                    qicut_vision::QiCutVisionVideoModel::PersonFast
                }
                QiCutDesktopVisionCutoutTarget::VideoPortrait => {
                    qicut_vision::QiCutVisionVideoModel::Portrait
                }
                QiCutDesktopVisionCutoutTarget::VideoSubject => {
                    qicut_vision::QiCutVisionVideoModel::Subject
                }
                QiCutDesktopVisionCutoutTarget::VideoChromaKey => {
                    qicut_vision::QiCutVisionVideoModel::ChromaKey
                }
                QiCutDesktopVisionCutoutTarget::VideoVitMatte => {
                    qicut_vision::QiCutVisionVideoModel::VitMatte
                }
                QiCutDesktopVisionCutoutTarget::StillImage => unreachable!(),
            };
            let mut mask_options = qicut_vision::QiCutVisionMaskOptions::default();
            if matches!(
                model,
                qicut_vision::QiCutVisionVideoModel::PersonFast
                    | qicut_vision::QiCutVisionVideoModel::ChromaKey
            ) {
                if model == qicut_vision::QiCutVisionVideoModel::PersonFast {
                    mask_options.edge = 0.0;
                }
                mask_options.temporal_stability = 0.0;
            }
            let cutout = runtime
                .block_on(qicut_vision::qicut_cutout_video(
                    &source_path,
                    &output_path,
                    model,
                    mask_options,
                ))
                .map_err(|error| format!("Local video background removal failed: {error}"))?;
            parameters.insert("task".to_owned(), "video_background_removal".to_owned());
            parameters.insert("mode".to_owned(), model.id().to_owned());
            parameters.insert("width".to_owned(), cutout.width.to_string());
            parameters.insert("height".to_owned(), cutout.height.to_string());
            parameters.insert("frame_rate".to_owned(), cutout.frame_rate.clone());
            parameters.insert("frame_count".to_owned(), cutout.frame_count.to_string());
            parameters.insert("duration_us".to_owned(), cutout.duration_us.to_string());
            parameters.insert("mask_edge".to_owned(), format!("{:.2}", mask_options.edge));
            parameters.insert(
                "mask_shrink".to_owned(),
                format!("{:.2}", mask_options.shrink),
            );
            parameters.insert(
                "mask_temporal_stability".to_owned(),
                format!("{:.2}", mask_options.temporal_stability),
            );
            parameters.insert("key_color".to_owned(), "#00ff00".to_owned());
            parameters.insert("key_tolerance".to_owned(), "0.250000".to_owned());
            parameters.insert("key_softness".to_owned(), "0.150000".to_owned());
            parameters.insert("despill".to_owned(), "0.350000".to_owned());
            if let Some(version) = model.runtime_version() {
                parameters.insert("vision_runtime_version".to_owned(), version.to_owned());
            }
            parameters.insert(
                "foreground_coverage".to_owned(),
                format!("{:.3}", cutout.foreground_coverage),
            );
            (
                QiCutAssetKind::Video,
                Some(cutout.duration_us),
                Some(qicut_project::QiCutAssetDimensions {
                    width: cutout.width,
                    height: cutout.height,
                }),
                "qicut.vision.video_cutout",
                model.display_name(),
                model.sha256().map(str::to_owned),
                model.license().map(str::to_owned),
                match model {
                    qicut_vision::QiCutVisionVideoModel::PersonFast => Some(
                        "Google MediaPipe Selfie Segmenter landscape float16 v1 model, bundled from the pinned OpenFilm model manifest; inference uses the local MediaPipe Tasks C API CPU delegate"
                            .to_owned(),
                    ),
                    qicut_vision::QiCutVisionVideoModel::ChromaKey => Some(
                        "Built-in QiCut chroma-key implementation, algorithm revision qicut-chroma-key-v1"
                            .to_owned(),
                    ),
                    qicut_vision::QiCutVisionVideoModel::VitMatte => Some(
                        "ViTMatte Small Composition 1K weights by Xenova, pinned upstream revision 6bc1297f6140f055a227b6d2cfe8c093281f35d2; coarse matte uses the QiCut-bundled MODNet Portrait model"
                            .to_owned(),
                    ),
                    qicut_vision::QiCutVisionVideoModel::Portrait
                    | qicut_vision::QiCutVisionVideoModel::Subject => None,
                },
                format!(
                    "Created alpha MOV ({}×{}, {} frames, {:.1}% foreground)",
                    cutout.width,
                    cutout.height,
                    cutout.frame_count,
                    cutout.foreground_coverage * 100.0
                ),
            )
        }
    };

    if let Some(model_hash) = model_hash {
        parameters.insert("model_sha256".to_owned(), model_hash);
    } else if matches!(target, QiCutDesktopVisionCutoutTarget::VideoChromaKey) {
        parameters.insert(
            "algorithm_revision".to_owned(),
            "qicut-chroma-key-v1".to_owned(),
        );
    }
    if let Some(hash) = match target {
        QiCutDesktopVisionCutoutTarget::VideoVitMatte => {
            qicut_vision::QiCutVisionVideoModel::VitMatte.auxiliary_sha256()
        }
        _ => None,
    } {
        parameters.insert("coarse_model_sha256".to_owned(), hash.to_owned());
    }

    let output_metadata = fs::symlink_metadata(&output_path)
        .map_err(|error| format!("The local vision engine did not create its output: {error}"))?;
    if !output_metadata.is_file() || output_metadata.file_type().is_symlink() {
        return Err("The local vision output must be a regular file".to_owned());
    }

    let operation_id = format!("desktop_vision_cutout_{token}");
    let request = QiCutMediaImportRequest {
        media_dimensions,
        media_probe: None,
        asset_id: format!("vision_cutout_asset_{token}"),
        kind: asset_kind,
        duration_us,
        expected_revision: project.revision,
        operation_id,
        provenance: Some(QiCutAssetProvenance {
            source: provenance_source.to_owned(),
            license: model_license,
            attribution: model_attribution,
            generation: Some(QiCutAssetGeneration {
                provider: "QiCut Local Vision".to_owned(),
                model: Some(model_name.to_owned()),
                prompt: None,
                parameters,
            }),
        }),
    };
    let (asset, _) = store
        .import_media_file_with_provenance(&output_path, request)
        .map_err(|error| error.to_string())?;
    let updated_project = store.snapshot().map_err(|error| error.to_string())?;

    Ok(QiCutDesktopVisionCutoutResult {
        project: updated_project,
        status: format!("{status}: {}", asset.relative_path),
    })
}

fn qicut_vision_operation_token() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("Could not create a unique vision operation ID: {error}"))?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut token = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        token.push(HEX[usize::from(byte >> 4)] as char);
        token.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    Ok(token)
}

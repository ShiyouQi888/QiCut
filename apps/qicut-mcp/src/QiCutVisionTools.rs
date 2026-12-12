//! MCP orchestration for the native local image-vision pipeline.

use std::{collections::BTreeMap, fs, path::PathBuf};

use qicut_core::{QiCutMediaImportRequest, QiCutProjectStore};
use qicut_project::{QiCutAssetGeneration, QiCutAssetKind, QiCutAssetProvenance, QiCutProject};
use serde_json::{Value, json};
use tempfile::Builder;

use super::QiCutVisionCutoutInput;
use super::QiCutVisionVideoCutoutInput;
use super::QiCutVisionVideoPreviewInput;

pub(super) async fn qicut_cutout_registered_image(
    store: QiCutProjectStore,
    project: QiCutProject,
    input: QiCutVisionCutoutInput,
) -> Result<Value, (String, String)> {
    if input.operation_id.is_empty() || input.operation_id.len() > 128 {
        return Err((
            "INVALID_OPERATION".to_owned(),
            "operation_id must contain 1-128 characters".to_owned(),
        ));
    }
    let source_asset = project
        .assets
        .iter()
        .find(|asset| asset.id == input.source_asset_id)
        .ok_or_else(|| {
            (
                "NOT_FOUND".to_owned(),
                "source_asset_id is not registered in this project".to_owned(),
            )
        })?;
    if source_asset.kind != QiCutAssetKind::Image {
        return Err((
            "INVALID_ASSET_KIND".to_owned(),
            "media.cutout_background requires a registered image asset".to_owned(),
        ));
    }
    if let Some(existing_asset) = project
        .assets
        .iter()
        .find(|asset| asset.id == input.output_asset_id)
    {
        let replay_parameters = existing_asset
            .provenance
            .as_ref()
            .filter(|provenance| provenance.source == "qicut.vision.cutout")
            .and_then(|provenance| provenance.generation.as_ref())
            .filter(|generation| {
                generation.provider == "QiCut Local Vision"
                    && generation.model.as_deref() == Some("BiRefNet Lite 512")
                    && generation
                        .parameters
                        .get("task")
                        .is_some_and(|task| task == "background_removal")
                    && generation
                        .parameters
                        .get("source_asset_id")
                        .is_some_and(|asset_id| asset_id == &input.source_asset_id)
                    && generation
                        .parameters
                        .get("operation_id")
                        .is_some_and(|operation_id| operation_id == &input.operation_id)
                    && generation
                        .parameters
                        .get("model_sha256")
                        .is_some_and(|hash| {
                            hash == "cdcc278ab17011c8507c83f368935527a7cde826dec4dff7f3dc6e18474f4a81"
                        })
            })
            .map(|generation| &generation.parameters);
        if let Some(parameters) = replay_parameters {
            let width = parameters
                .get("width")
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| {
                    (
                        "ASSET_PROVENANCE_INVALID".to_owned(),
                        "the previous cutout asset has invalid width provenance".to_owned(),
                    )
                })?;
            let height = parameters
                .get("height")
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| {
                    (
                        "ASSET_PROVENANCE_INVALID".to_owned(),
                        "the previous cutout asset has invalid height provenance".to_owned(),
                    )
                })?;
            let foreground_coverage = parameters
                .get("foreground_coverage")
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
                .ok_or_else(|| {
                    (
                        "ASSET_PROVENANCE_INVALID".to_owned(),
                        "the previous cutout asset has invalid mask provenance".to_owned(),
                    )
                })?;
            return Ok(json!({
                "asset": existing_asset,
                "mutation": {
                    "operation_id": input.operation_id,
                    "current_revision": project.revision,
                    "replayed": true
                },
                "image": {
                    "width": width,
                    "height": height,
                    "foreground_coverage": foreground_coverage
                },
                "replayed": true
            }));
        }
        return Err((
            "ASSET_ID_CONFLICT".to_owned(),
            "output_asset_id is already registered by another operation".to_owned(),
        ));
    }
    if project.revision != input.expected_revision {
        return Err((
            "REVISION_CONFLICT".to_owned(),
            format!(
                "expected project revision {}, current revision is {}",
                input.expected_revision, project.revision
            ),
        ));
    }
    let source_path = store
        .resolve_asset_path(&source_asset.relative_path)
        .map_err(|error| (error.code().to_owned(), error.to_string()))?;
    let source_metadata = fs::symlink_metadata(&source_path)
        .map_err(|error| ("ASSET_READ_FAILED".to_owned(), error.to_string()))?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
        return Err((
            "INVALID_ASSET_PATH".to_owned(),
            "the registered image must resolve to a regular non-symlink file".to_owned(),
        ));
    }

    let temporary_directory = Builder::new()
        .prefix("QiCut-Vision-Cutout-")
        .tempdir()
        .map_err(|error| ("TEMPORARY_FILE_FAILED".to_owned(), error.to_string()))?;
    let output_path: PathBuf = temporary_directory.path().join("QiCut-cutout.png");
    let cutout = qicut_vision::qicut_cutout_image(&source_path, &output_path)
        .await
        .map_err(|error| ("VISION_CUTOUT_FAILED".to_owned(), error.to_string()))?;

    let mut parameters = BTreeMap::new();
    parameters.insert("task".to_owned(), "background_removal".to_owned());
    parameters.insert("source_asset_id".to_owned(), input.source_asset_id);
    parameters.insert("operation_id".to_owned(), input.operation_id.clone());
    parameters.insert("width".to_owned(), cutout.width.to_string());
    parameters.insert("height".to_owned(), cutout.height.to_string());
    parameters.insert(
        "foreground_coverage".to_owned(),
        format!("{:.3}", cutout.foreground_coverage),
    );
    parameters.insert(
        "model_sha256".to_owned(),
        "cdcc278ab17011c8507c83f368935527a7cde826dec4dff7f3dc6e18474f4a81".to_owned(),
    );
    let import_request = QiCutMediaImportRequest {
        media_dimensions: Some(qicut_project::QiCutAssetDimensions {
            width: cutout.width,
            height: cutout.height,
        }),
        media_probe: None,
        asset_id: input.output_asset_id,
        kind: QiCutAssetKind::Image,
        duration_us: None,
        expected_revision: input.expected_revision,
        operation_id: input.operation_id,
        provenance: Some(QiCutAssetProvenance {
            source: "qicut.vision.cutout".to_owned(),
            license: None,
            attribution: None,
            generation: Some(QiCutAssetGeneration {
                provider: "QiCut Local Vision".to_owned(),
                model: Some("BiRefNet Lite 512".to_owned()),
                prompt: None,
                parameters,
            }),
        }),
    };
    let import_store = store.clone();
    let import_path = cutout.output_path.clone();
    let (asset, mutation) = tokio::task::spawn_blocking(move || {
        import_store.import_media_file_with_provenance(import_path, import_request)
    })
    .await
    .map_err(|error| ("INTERNAL".to_owned(), error.to_string()))?
    .map_err(|error| (error.code().to_owned(), error.to_string()))?;

    Ok(json!({
        "asset": asset,
        "mutation": mutation,
        "image": {
            "width": cutout.width,
            "height": cutout.height,
            "foreground_coverage": cutout.foreground_coverage
        }
    }))
}

pub(super) async fn qicut_cutout_registered_video(
    store: QiCutProjectStore,
    project: QiCutProject,
    input: QiCutVisionVideoCutoutInput,
) -> Result<Value, (String, String)> {
    let mode_id = input.mode.unwrap_or(1);
    let model = match mode_id {
        0 => qicut_vision::QiCutVisionVideoModel::PersonFast,
        1 => qicut_vision::QiCutVisionVideoModel::Portrait,
        2 => qicut_vision::QiCutVisionVideoModel::Subject,
        3 => qicut_vision::QiCutVisionVideoModel::ChromaKey,
        4 => qicut_vision::QiCutVisionVideoModel::VitMatte,
        _ => {
            return Err((
                "INVALID_VISION_OPTION".to_owned(),
                "mode must be 0 (MediaPipe fast person), 1 (portrait), 2 (subject), 3 (chroma key), or 4 (ViTMatte refinement)".to_owned(),
            ));
        }
    };
    let mode_text = mode_id.to_string();
    let chroma_options_supplied = input.key_color.is_some()
        || input.key_tolerance.is_some()
        || input.key_softness.is_some()
        || input.despill.is_some();
    if model != qicut_vision::QiCutVisionVideoModel::ChromaKey && chroma_options_supplied {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "key_color, key_tolerance, key_softness, and despill are available only for mode 3"
                .to_owned(),
        ));
    }
    let edge = input.edge.unwrap_or(
        if model == qicut_vision::QiCutVisionVideoModel::PersonFast {
            0.0
        } else {
            0.25
        },
    );
    let shrink = input.shrink.unwrap_or(0.0);
    let default_chroma = qicut_vision::QiCutVisionChromaKeySettings::default();
    let temporal_stability = input.temporal_stability.unwrap_or_else(|| {
        if matches!(
            model,
            qicut_vision::QiCutVisionVideoModel::PersonFast
                | qicut_vision::QiCutVisionVideoModel::ChromaKey
        ) {
            0.0
        } else {
            f64::from(qicut_vision::QiCutVisionMaskOptions::default().temporal_stability)
        }
    });
    let (key_color_rgb, key_color_text) = qicut_parse_chroma_key_color(input.key_color.as_deref())?;
    let key_tolerance = input
        .key_tolerance
        .unwrap_or(f64::from(default_chroma.tolerance));
    let key_softness = input
        .key_softness
        .unwrap_or(f64::from(default_chroma.softness));
    let despill = input.despill.unwrap_or(f64::from(default_chroma.despill));
    if !edge.is_finite() || !(0.0..=1.0).contains(&edge) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "edge must be finite and within 0..=1".to_owned(),
        ));
    }
    if !shrink.is_finite() || !(-1.0..=1.0).contains(&shrink) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "shrink must be finite and within -1..=1".to_owned(),
        ));
    }
    if !temporal_stability.is_finite() || !(0.0..=1.0).contains(&temporal_stability) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "temporal_stability must be finite and within 0..=1".to_owned(),
        ));
    }
    for (name, value) in [
        ("key_tolerance", key_tolerance),
        ("key_softness", key_softness),
        ("despill", despill),
    ] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err((
                "INVALID_VISION_OPTION".to_owned(),
                format!("{name} must be finite and within 0..=1"),
            ));
        }
    }
    let edge_text = format!("{edge:.6}");
    let shrink_text = format!("{shrink:.6}");
    let temporal_stability_text = format!("{temporal_stability:.6}");
    let key_tolerance_text = format!("{key_tolerance:.6}");
    let key_softness_text = format!("{key_softness:.6}");
    let despill_text = format!("{despill:.6}");
    let algorithm_provenance = model
        .sha256()
        .map_or(("algorithm_revision", "qicut-chroma-key-v1"), |hash| {
            ("model_sha256", hash)
        });
    if input.operation_id.is_empty() || input.operation_id.len() > 128 {
        return Err((
            "INVALID_OPERATION".to_owned(),
            "operation_id must contain 1-128 characters".to_owned(),
        ));
    }
    let source_asset = project
        .assets
        .iter()
        .find(|asset| asset.id == input.source_asset_id)
        .ok_or_else(|| {
            (
                "NOT_FOUND".to_owned(),
                "source_asset_id is not registered in this project".to_owned(),
            )
        })?;
    if source_asset.kind != QiCutAssetKind::Video {
        return Err((
            "INVALID_ASSET_KIND".to_owned(),
            "media.cutout_video_background requires a registered video asset".to_owned(),
        ));
    }
    if let Some(existing_asset) = project
        .assets
        .iter()
        .find(|asset| asset.id == input.output_asset_id)
    {
        let replay_parameters = existing_asset
            .provenance
            .as_ref()
            .filter(|provenance| provenance.source == "qicut.vision.video_cutout")
            .and_then(|provenance| provenance.generation.as_ref())
            .filter(|generation| {
                generation.provider == "QiCut Local Vision"
                    && generation.model.as_deref() == Some(model.display_name())
                    && generation
                        .parameters
                        .get("task")
                        .is_some_and(|task| task == "video_background_removal")
                    && generation
                        .parameters
                        .get("source_asset_id")
                        .is_some_and(|asset_id| asset_id == &input.source_asset_id)
                    && generation
                        .parameters
                        .get("operation_id")
                        .is_some_and(|operation_id| operation_id == &input.operation_id)
                    && generation
                        .parameters
                        .get(algorithm_provenance.0)
                        .is_some_and(|saved| saved == algorithm_provenance.1)
                    && generation
                        .parameters
                        .get("mode")
                        .is_some_and(|saved| saved == &mode_text)
                    && generation
                        .parameters
                        .get("mask_edge")
                        .is_some_and(|saved| saved == &edge_text)
                    && generation
                        .parameters
                        .get("mask_shrink")
                        .is_some_and(|saved| saved == &shrink_text)
                    && generation
                        .parameters
                        .get("mask_temporal_stability")
                        .is_some_and(|saved| saved == &temporal_stability_text)
                    && (model != qicut_vision::QiCutVisionVideoModel::ChromaKey
                        || (generation
                            .parameters
                            .get("key_color")
                            .is_some_and(|saved| saved == &key_color_text)
                            && generation
                                .parameters
                                .get("key_tolerance")
                                .is_some_and(|saved| saved == &key_tolerance_text)
                            && generation
                                .parameters
                                .get("key_softness")
                                .is_some_and(|saved| saved == &key_softness_text)
                            && generation
                                .parameters
                                .get("despill")
                                .is_some_and(|saved| saved == &despill_text)))
                    && model.auxiliary_sha256().is_none_or(|hash| {
                        generation
                            .parameters
                            .get("coarse_model_sha256")
                            .is_some_and(|saved| saved == hash)
                    })
                    && model.face_model_sha256().is_none_or(|hash| {
                        generation
                            .parameters
                            .get("face_landmarker_model_sha256")
                            .is_some_and(|saved| saved == hash)
                    })
                    && model.face_runtime_version().is_none_or(|version| {
                        generation
                            .parameters
                            .get("face_landmarker_runtime_version")
                            .is_some_and(|saved| saved == version)
                    })
                    && model.runtime_version().is_none_or(|version| {
                        generation
                            .parameters
                            .get("vision_runtime_version")
                            .is_some_and(|saved| saved == version)
                    })
            })
            .map(|generation| &generation.parameters);
        if let Some(parameters) = replay_parameters {
            let width = qicut_required_provenance_u32(parameters, "width")?;
            let height = qicut_required_provenance_u32(parameters, "height")?;
            let frame_count = parameters
                .get("frame_count")
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|value| (1..=600).contains(value))
                .ok_or_else(|| {
                    (
                        "ASSET_PROVENANCE_INVALID".to_owned(),
                        "the previous video cutout has invalid frame-count provenance".to_owned(),
                    )
                })?;
            let foreground_coverage = parameters
                .get("foreground_coverage")
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && (0.0..=1.0).contains(value))
                .ok_or_else(|| {
                    (
                        "ASSET_PROVENANCE_INVALID".to_owned(),
                        "the previous video cutout has invalid mask provenance".to_owned(),
                    )
                })?;
            let frame_rate = parameters.get("frame_rate").cloned().ok_or_else(|| {
                (
                    "ASSET_PROVENANCE_INVALID".to_owned(),
                    "the previous video cutout has no frame-rate provenance".to_owned(),
                )
            })?;
            let duration_us = existing_asset.duration_us.ok_or_else(|| {
                (
                    "ASSET_PROVENANCE_INVALID".to_owned(),
                    "the previous video cutout has no duration".to_owned(),
                )
            })?;
            return Ok(json!({
                "asset": existing_asset,
                "mutation": {
                    "operation_id": input.operation_id,
                    "current_revision": project.revision,
                    "replayed": true
                },
                "video": {
                    "width": width,
                    "height": height,
                    "frame_rate": frame_rate,
                    "frame_count": frame_count,
                    "duration_us": duration_us,
                    "foreground_coverage": foreground_coverage,
                    "mode": mode_id,
                    "model": model.id(),
                    "edge": edge,
                    "shrink": shrink,
                    "temporal_stability": temporal_stability,
                    "key_color": key_color_text,
                    "key_tolerance": key_tolerance,
                    "key_softness": key_softness,
                    "despill": despill
                },
                "replayed": true
            }));
        }
        return Err((
            "ASSET_ID_CONFLICT".to_owned(),
            "output_asset_id is already registered by another operation".to_owned(),
        ));
    }
    if project.revision != input.expected_revision {
        return Err((
            "REVISION_CONFLICT".to_owned(),
            format!(
                "expected project revision {}, current revision is {}",
                input.expected_revision, project.revision
            ),
        ));
    }
    let source_path = store
        .resolve_asset_path(&source_asset.relative_path)
        .map_err(|error| (error.code().to_owned(), error.to_string()))?;
    let source_metadata = fs::symlink_metadata(&source_path)
        .map_err(|error| ("ASSET_READ_FAILED".to_owned(), error.to_string()))?;
    if source_metadata.file_type().is_symlink() || !source_metadata.is_file() {
        return Err((
            "INVALID_ASSET_PATH".to_owned(),
            "the registered video must resolve to a regular non-symlink file".to_owned(),
        ));
    }

    let temporary_directory = Builder::new()
        .prefix("QiCut-Vision-Video-Cutout-")
        .tempdir()
        .map_err(|error| ("TEMPORARY_FILE_FAILED".to_owned(), error.to_string()))?;
    let output_path: PathBuf = temporary_directory.path().join("QiCut-video-cutout.mov");
    let edge_value = edge_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("edge could not be represented for local inference: {error}"),
        )
    })?;
    let shrink_value = shrink_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("shrink could not be represented for local inference: {error}"),
        )
    })?;
    let temporal_stability_value = temporal_stability_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("temporal_stability could not be represented for local inference: {error}"),
        )
    })?;
    let key_tolerance_value = key_tolerance_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("key_tolerance could not be represented for local processing: {error}"),
        )
    })?;
    let key_softness_value = key_softness_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("key_softness could not be represented for local processing: {error}"),
        )
    })?;
    let despill_value = despill_text.parse::<f32>().map_err(|error| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            format!("despill could not be represented for local processing: {error}"),
        )
    })?;
    let cutout = qicut_vision::qicut_cutout_video(
        &source_path,
        &output_path,
        model,
        qicut_vision::QiCutVisionMaskOptions {
            edge: edge_value,
            shrink: shrink_value,
            temporal_stability: temporal_stability_value,
            chroma_key: qicut_vision::QiCutVisionChromaKeySettings {
                key_color_rgb,
                tolerance: key_tolerance_value,
                softness: key_softness_value,
                despill: despill_value,
            },
        },
    )
    .await
    .map_err(|error| ("VISION_CUTOUT_FAILED".to_owned(), error.to_string()))?;

    let mut parameters = BTreeMap::new();
    parameters.insert("task".to_owned(), "video_background_removal".to_owned());
    parameters.insert("mode".to_owned(), mode_text);
    parameters.insert("source_asset_id".to_owned(), input.source_asset_id);
    parameters.insert("operation_id".to_owned(), input.operation_id.clone());
    parameters.insert("width".to_owned(), cutout.width.to_string());
    parameters.insert("height".to_owned(), cutout.height.to_string());
    parameters.insert("frame_rate".to_owned(), cutout.frame_rate.clone());
    parameters.insert("frame_count".to_owned(), cutout.frame_count.to_string());
    parameters.insert("duration_us".to_owned(), cutout.duration_us.to_string());
    parameters.insert("mask_edge".to_owned(), edge_text);
    parameters.insert("mask_shrink".to_owned(), shrink_text);
    parameters.insert(
        "mask_temporal_stability".to_owned(),
        temporal_stability_text,
    );
    parameters.insert("key_color".to_owned(), key_color_text.clone());
    parameters.insert("key_tolerance".to_owned(), key_tolerance_text);
    parameters.insert("key_softness".to_owned(), key_softness_text);
    parameters.insert("despill".to_owned(), despill_text);
    parameters.insert(
        "foreground_coverage".to_owned(),
        format!("{:.3}", cutout.foreground_coverage),
    );
    parameters.insert(
        algorithm_provenance.0.to_owned(),
        algorithm_provenance.1.to_owned(),
    );
    if let Some(hash) = cutout.model.auxiliary_sha256() {
        parameters.insert("coarse_model_sha256".to_owned(), hash.to_owned());
    }
    if let Some(hash) = cutout.model.face_model_sha256() {
        parameters.insert("face_landmarker_model_sha256".to_owned(), hash.to_owned());
    }
    if let Some(version) = cutout.model.face_runtime_version() {
        parameters.insert(
            "face_landmarker_runtime_version".to_owned(),
            version.to_owned(),
        );
    }
    if let Some(version) = cutout.model.runtime_version() {
        parameters.insert("vision_runtime_version".to_owned(), version.to_owned());
    }
    let attribution = match cutout.model {
        qicut_vision::QiCutVisionVideoModel::PersonFast => {
            "Google MediaPipe Selfie Segmenter landscape float16 v1, pinned OpenFilm model SHA-256; MediaPipe Tasks C API CPU delegate"
        }
        qicut_vision::QiCutVisionVideoModel::Portrait => {
            "MODNet Portrait weights by Xenova, pinned upstream revision fa2fa546052fba4c08921230a26cc69a333fca12"
        }
        qicut_vision::QiCutVisionVideoModel::Subject => {
            "BiRefNet Lite 512 ONNX weights, pinned upstream revision 962e67969ec6acec9c19fab76acee4f5e22e990c"
        }
        qicut_vision::QiCutVisionVideoModel::ChromaKey => {
            "Built-in QiCut chroma-key implementation, algorithm revision qicut-chroma-key-v1"
        }
        qicut_vision::QiCutVisionVideoModel::VitMatte => {
            "ViTMatte Small Composition 1K weights by Xenova, pinned upstream revision 6bc1297f6140f055a227b6d2cfe8c093281f35d2; coarse matte uses the QiCut-bundled MODNet Portrait model; face components and facial interior are protected with the QiCut-bundled MediaPipe Face Landmarker model"
        }
    };
    let import_request = QiCutMediaImportRequest {
        media_dimensions: Some(qicut_project::QiCutAssetDimensions {
            width: cutout.width,
            height: cutout.height,
        }),
        media_probe: None,
        asset_id: input.output_asset_id,
        kind: QiCutAssetKind::Video,
        duration_us: Some(cutout.duration_us),
        expected_revision: input.expected_revision,
        operation_id: input.operation_id,
        provenance: Some(QiCutAssetProvenance {
            source: "qicut.vision.video_cutout".to_owned(),
            license: cutout.model.license().map(str::to_owned),
            attribution: Some(attribution.to_owned()),
            generation: Some(QiCutAssetGeneration {
                provider: "QiCut Local Vision".to_owned(),
                model: Some(cutout.model.display_name().to_owned()),
                prompt: None,
                parameters,
            }),
        }),
    };
    let import_store = store.clone();
    let import_path = cutout.output_path.clone();
    let (asset, mutation) = tokio::task::spawn_blocking(move || {
        import_store.import_media_file_with_provenance(import_path, import_request)
    })
    .await
    .map_err(|error| ("INTERNAL".to_owned(), error.to_string()))?
    .map_err(|error| (error.code().to_owned(), error.to_string()))?;

    Ok(json!({
        "asset": asset,
        "mutation": mutation,
        "video": {
            "width": cutout.width,
            "height": cutout.height,
            "frame_rate": cutout.frame_rate,
            "frame_count": cutout.frame_count,
            "duration_us": cutout.duration_us,
            "foreground_coverage": cutout.foreground_coverage,
            "mode": mode_id,
            "model": cutout.model.id(),
            "edge": cutout.edge,
            "shrink": cutout.shrink,
            "temporal_stability": cutout.temporal_stability,
            "key_color": key_color_text,
            "key_tolerance": cutout.chroma_key.tolerance,
            "key_softness": cutout.chroma_key.softness,
            "despill": cutout.chroma_key.despill
        }
    }))
}

pub(super) async fn qicut_preview_registered_video_frame(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    input: &QiCutVisionVideoPreviewInput,
) -> Result<qicut_vision::QiCutVisionVideoFramePreview, (String, String)> {
    if project.revision != input.expected_revision {
        return Err((
            "REVISION_CONFLICT".to_owned(),
            format!(
                "expected project revision {}, current revision is {}",
                input.expected_revision, project.revision
            ),
        ));
    }
    let mode_id = input.mode.unwrap_or(1);
    let model = match mode_id {
        0 => qicut_vision::QiCutVisionVideoModel::PersonFast,
        1 => qicut_vision::QiCutVisionVideoModel::Portrait,
        2 => qicut_vision::QiCutVisionVideoModel::Subject,
        3 => qicut_vision::QiCutVisionVideoModel::ChromaKey,
        4 => qicut_vision::QiCutVisionVideoModel::VitMatte,
        _ => {
            return Err((
                "INVALID_VISION_OPTION".to_owned(),
                "mode must be 0 (MediaPipe fast person), 1 (portrait), 2 (subject), 3 (chroma key), or 4 (ViTMatte refinement)".to_owned(),
            ));
        }
    };
    let chroma_options_supplied = input.key_color.is_some()
        || input.key_tolerance.is_some()
        || input.key_softness.is_some()
        || input.despill.is_some();
    if model != qicut_vision::QiCutVisionVideoModel::ChromaKey && chroma_options_supplied {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "key_color, key_tolerance, key_softness, and despill are available only for mode 3"
                .to_owned(),
        ));
    }
    let edge = input.edge.unwrap_or(
        if model == qicut_vision::QiCutVisionVideoModel::PersonFast {
            0.0
        } else {
            0.25
        },
    );
    let shrink = input.shrink.unwrap_or(0.0);
    let temporal_stability = input.temporal_stability.unwrap_or_else(|| {
        if matches!(
            model,
            qicut_vision::QiCutVisionVideoModel::PersonFast
                | qicut_vision::QiCutVisionVideoModel::ChromaKey
        ) {
            0.0
        } else {
            f64::from(qicut_vision::QiCutVisionMaskOptions::default().temporal_stability)
        }
    });
    if !edge.is_finite() || !(0.0..=1.0).contains(&edge) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "edge must be finite and within 0..=1".to_owned(),
        ));
    }
    if !shrink.is_finite() || !(-1.0..=1.0).contains(&shrink) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "shrink must be finite and within -1..=1".to_owned(),
        ));
    }
    if !temporal_stability.is_finite() || !(0.0..=1.0).contains(&temporal_stability) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "temporal_stability must be finite and within 0..=1".to_owned(),
        ));
    }
    let default_chroma = qicut_vision::QiCutVisionChromaKeySettings::default();
    let (key_color_rgb, _) = qicut_parse_chroma_key_color(input.key_color.as_deref())?;
    let key_tolerance = input
        .key_tolerance
        .unwrap_or(f64::from(default_chroma.tolerance));
    let key_softness = input
        .key_softness
        .unwrap_or(f64::from(default_chroma.softness));
    let despill = input.despill.unwrap_or(f64::from(default_chroma.despill));
    for (name, value) in [
        ("key_tolerance", key_tolerance),
        ("key_softness", key_softness),
        ("despill", despill),
    ] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err((
                "INVALID_VISION_OPTION".to_owned(),
                format!("{name} must be finite and within 0..=1"),
            ));
        }
    }

    let source_asset = project
        .assets
        .iter()
        .find(|asset| asset.id == input.asset_id)
        .ok_or_else(|| {
            (
                "NOT_FOUND".to_owned(),
                "asset_id is not registered in this project".to_owned(),
            )
        })?;
    if source_asset.kind != QiCutAssetKind::Video {
        return Err((
            "INVALID_ASSET_KIND".to_owned(),
            "media.cutout_video_preview requires a registered video asset".to_owned(),
        ));
    }
    let source_path = store
        .resolve_asset_path(&source_asset.relative_path)
        .map_err(|error| (error.code().to_owned(), error.to_string()))?;
    let metadata = fs::symlink_metadata(&source_path)
        .map_err(|error| ("ASSET_READ_FAILED".to_owned(), error.to_string()))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err((
            "INVALID_ASSET_PATH".to_owned(),
            "the registered video must resolve to a regular non-symlink file".to_owned(),
        ));
    }
    let preview = qicut_vision::qicut_preview_video_cutout_frame(
        source_path,
        input.time_us,
        model,
        qicut_vision::QiCutVisionMaskOptions {
            edge: edge as f32,
            shrink: shrink as f32,
            temporal_stability: temporal_stability as f32,
            chroma_key: qicut_vision::QiCutVisionChromaKeySettings {
                key_color_rgb,
                tolerance: key_tolerance as f32,
                softness: key_softness as f32,
                despill: despill as f32,
            },
        },
        input.max_edge.unwrap_or(960),
    )
    .await
    .map_err(|error| ("VISION_PREVIEW_FAILED".to_owned(), error.to_string()))?;
    Ok(preview)
}

fn qicut_parse_chroma_key_color(
    value: Option<&str>,
) -> Result<([u8; 3], String), (String, String)> {
    let Some(value) = value else {
        return Ok(([0, 255, 0], "#00ff00".to_owned()));
    };
    let digits = value.trim().strip_prefix('#').ok_or_else(|| {
        (
            "INVALID_VISION_OPTION".to_owned(),
            "key_color must be a CSS-style #RGB, #RRGGBB, or #RRGGBBAA value".to_owned(),
        )
    })?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err((
            "INVALID_VISION_OPTION".to_owned(),
            "key_color contains a non-hexadecimal channel".to_owned(),
        ));
    }
    let expanded = match digits.len() {
        3 => digits
            .chars()
            .flat_map(|digit| [digit, digit])
            .collect::<String>(),
        6 | 8 => digits[..6].to_owned(),
        _ => {
            return Err((
                "INVALID_VISION_OPTION".to_owned(),
                "key_color must be a CSS-style #RGB, #RRGGBB, or #RRGGBBAA value".to_owned(),
            ));
        }
    };
    let mut rgb = [0_u8; 3];
    for (index, channel) in rgb.iter_mut().enumerate() {
        *channel =
            u8::from_str_radix(&expanded[index * 2..index * 2 + 2], 16).map_err(|error| {
                (
                    "INVALID_VISION_OPTION".to_owned(),
                    format!("key_color channel is invalid: {error}"),
                )
            })?;
    }
    Ok((rgb, format!("#{expanded}").to_ascii_lowercase()))
}

fn qicut_required_provenance_u32(
    parameters: &BTreeMap<String, String>,
    key: &str,
) -> Result<u32, (String, String)> {
    parameters
        .get(key)
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            (
                "ASSET_PROVENANCE_INVALID".to_owned(),
                format!("the previous video cutout has invalid {key} provenance"),
            )
        })
}

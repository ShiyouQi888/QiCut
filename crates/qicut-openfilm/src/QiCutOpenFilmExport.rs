//! Deterministic export of the portable media-and-caption subset to OpenFilm `film.html`.

use std::collections::{BTreeMap, BTreeSet};

use qicut_project::{
    QiCutAnimatedProperty, QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutCustomMaskCss,
    QiCutEffect, QiCutLutInterpolation, QiCutObjectFit, QiCutProject, QiCutTrack, QiCutTrackKind,
    QiCutTransformProjection, QiCutValue, QiCutWebVttDocument, qicut_format_webvtt_document,
    qicut_parse_cube_lut,
};

use super::qicut_openfilm_adjust_export::{
    qicut_openfilm_clip_adjust_path, qicut_openfilm_clip_color_grade_ctf,
    qicut_openfilm_insert_clip_adjust, qicut_openfilm_shared_color_grade_ctf,
    qicut_openfilm_shared_color_grade_path,
};
use super::qicut_openfilm_animation_export::{
    QICUT_OPENFILM_LOCAL_PERSPECTIVE_TRANSFORM_CSS, qicut_serialize_openfilm_clip_animations,
};
use super::qicut_openfilm_composition_export::{
    qicut_openfilm_static_composition_asset_ids, qicut_openfilm_static_composition_page,
    qicut_openfilm_static_composition_page_estimated_bytes,
};
use super::qicut_openfilm_markers::qicut_export_openfilm_markers;
use super::qicut_openfilm_mask_export::{
    qicut_openfilm_mask_clip_path, qicut_openfilm_mask_css, qicut_openfilm_mask_fade_css,
    qicut_openfilm_mask_stroke_css,
};

const QICUT_OPENFILM_EXPORT_MAX_CSS_BYTES: usize = 1024 * 1024;
const QICUT_OPENFILM_EXPORT_MAX_ANIMATION_RULES: usize = 1_024;
const QICUT_OPENFILM_EXPORT_MAX_PAGE_BYTES: usize = 64 * 1024 * 1024;
const QICUT_OPENFILM_EXPORT_MAX_LUTS: usize = 128;
const QICUT_OPENFILM_EXPORT_MAX_SHARED_COLOR_GRADE_LAYERS: usize = 256;
const QICUT_OPENFILM_ROLE_LUT_PATH_KEY_INPUT: &str = "qicut-role-input:";
const QICUT_OPENFILM_ROLE_LUT_PATH_KEY_OUTPUT: &str = "qicut-role-output:";

pub fn qicut_openfilm_clip_input_transform_path_key(lut_id: &str) -> String {
    format!("{QICUT_OPENFILM_ROLE_LUT_PATH_KEY_INPUT}{lut_id}")
}

pub fn qicut_openfilm_clip_output_transform_path_key(lut_id: &str) -> String {
    format!("{QICUT_OPENFILM_ROLE_LUT_PATH_KEY_OUTPUT}{lut_id}")
}

/// Convert a validated `.cube` into an OpenFilm-readable CTF wrapper with the same table values.
/// CTF stores blue as the fastest 3D axis while `.cube` stores red as the fastest axis.
pub fn qicut_openfilm_export_role_lut_ctf(cube_text: &str) -> Result<String, String> {
    qicut_openfilm_export_role_lut_ctf_with_interpolation(
        cube_text,
        QiCutLutInterpolation::Tetrahedral,
    )
}

pub fn qicut_openfilm_export_role_lut_ctf_with_interpolation(
    cube_text: &str,
    interpolation: QiCutLutInterpolation,
) -> Result<String, String> {
    let cube_text = cube_text.strip_prefix('\u{feff}').unwrap_or(cube_text);
    let metadata = qicut_parse_cube_lut(cube_text)?;
    let edge = usize::try_from(metadata.size)
        .map_err(|_| "managed LUT size does not fit this platform".to_owned())?;
    let entry_count = edge
        .checked_mul(edge)
        .and_then(|count| count.checked_mul(edge))
        .ok_or_else(|| "managed LUT entry count overflowed".to_owned())?;
    let mut domain_min = [0.0_f64; 3];
    let mut domain_max = [1.0_f64; 3];
    let mut entries = Vec::with_capacity(entry_count);
    for (line_index, raw_line) in cube_text.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let directive = words.next().unwrap_or_default();
        match directive.to_ascii_uppercase().as_str() {
            "TITLE" | "LUT_3D_SIZE" => {}
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                let coordinates = words
                    .map(|value| value.parse::<f64>())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| format!("invalid cube domain on line {}", line_index + 1))?;
                let coordinates: [f64; 3] = coordinates.try_into().map_err(|_| {
                    format!(
                        "cube domain on line {} must contain three values",
                        line_index + 1
                    )
                })?;
                if coordinates.iter().any(|value| !value.is_finite()) {
                    return Err(format!(
                        "cube domain on line {} is non-finite",
                        line_index + 1
                    ));
                }
                if directive.eq_ignore_ascii_case("DOMAIN_MIN") {
                    domain_min = coordinates;
                } else {
                    domain_max = coordinates;
                }
            }
            _ => {
                let values = std::iter::once(directive).chain(words).collect::<Vec<_>>();
                let values: [&str; 3] = values.try_into().map_err(|_| {
                    format!(
                        "cube table row on line {} must contain three values",
                        line_index + 1
                    )
                })?;
                entries.push(values);
            }
        }
    }
    if entries.len() != entry_count {
        return Err(format!(
            "cube table contains {} rows, expected {entry_count}",
            entries.len()
        ));
    }

    let mut ctf = String::with_capacity(cube_text.len().saturating_add(1024));
    ctf.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ProcessList version=\"2.5\" id=\"qicut-role-lut\">\n    <Description>QiCut role-preserving 3D LUT</Description>\n",
    );
    let non_default_domain = domain_min != [0.0; 3] || domain_max != [1.0; 3];
    if non_default_domain {
        let mut matrix = [[0.0_f64; 4]; 3];
        for channel in 0..3 {
            let span = domain_max[channel] - domain_min[channel];
            if !span.is_finite() || span.abs() < 1e-12 {
                return Err("cube input domain has a zero or invalid channel span".to_owned());
            }
            let scale = 1.0 / span;
            let offset = -domain_min[channel] * scale;
            if !scale.is_finite() || !offset.is_finite() {
                return Err(
                    "cube input domain cannot be represented as a finite CTF matrix".to_owned(),
                );
            }
            matrix[channel][channel] = scale;
            matrix[channel][3] = offset;
        }
        ctf.push_str("    <Matrix inBitDepth=\"32f\" outBitDepth=\"32f\">\n        <Array dim=\"3 4\">\n            ");
        for (row_index, row) in matrix.iter().enumerate() {
            for (index, value) in row.iter().enumerate() {
                if index > 0 {
                    ctf.push(' ');
                }
                ctf.push_str(&value.to_string());
            }
            ctf.push('\n');
            if row_index < 2 {
                ctf.push_str("            ");
            }
        }
        ctf.push_str("        </Array>\n    </Matrix>\n");
    }
    ctf.push_str(&format!(
        "    <LUT3D inBitDepth=\"32f\" outBitDepth=\"32f\" interpolation=\"{}\">\n        <Array dim=\"{edge} {edge} {edge} 3\">\n",
        interpolation.ffmpeg_name()
    ));
    for red in 0..edge {
        for green in 0..edge {
            for blue in 0..edge {
                let index = red + edge * green + edge * edge * blue;
                let row = entries[index];
                ctf.push_str("            ");
                ctf.push_str(row[0]);
                ctf.push(' ');
                ctf.push_str(row[1]);
                ctf.push(' ');
                ctf.push_str(row[2]);
                ctf.push('\n');
            }
        }
    }
    ctf.push_str("        </Array>\n    </LUT3D>\n</ProcessList>\n");
    Ok(ctf)
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmCompanionFile {
    pub relative_path: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct QiCutOpenFilmExportDraft {
    pub film_html: String,
    pub companion_files: Vec<QiCutOpenFilmCompanionFile>,
    pub asset_ids: Vec<String>,
    pub track_count: usize,
    pub clip_count: usize,
    pub caption_track_count: usize,
    pub diagnostics: Vec<String>,
}

struct QiCutOpenFilmClipStyleColorContext<'a> {
    asset_paths: &'a BTreeMap<String, String>,
    lut_paths: &'a BTreeMap<String, String>,
    output_transform_lut_id: Option<&'a str>,
    clip_color_grade_path: Option<&'a str>,
    shared_color_grade_paths: &'a BTreeMap<String, String>,
}

/// Return sequence media plus images referenced by editable compositions and mask keyframes.
pub fn qicut_openfilm_export_asset_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let mut asset_ids = BTreeSet::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            if let QiCutClipSource::Asset { asset_id } = &clip.source {
                asset_ids.insert(asset_id.clone());
            }
            if let Some(mask) = &clip.visual.custom_mask_css {
                asset_ids.extend(mask.image_asset_ids.iter().cloned());
            }
            for track in &clip.animations {
                if track.property != QiCutAnimatedProperty::CustomMaskCss {
                    continue;
                }
                for keyframe in &track.keyframes {
                    if let QiCutValue::CustomMaskCss { value: Some(mask) } = &keyframe.value {
                        asset_ids.extend(mask.image_asset_ids.iter().cloned());
                    }
                }
            }
        }
    }
    for composition_id in qicut_openfilm_export_editable_composition_ids(project, sequence_id)? {
        if let Some(layer_assets) =
            qicut_openfilm_static_composition_asset_ids(project, &composition_id)
        {
            asset_ids.extend(layer_assets);
        }
    }
    Ok(asset_ids.into_iter().collect())
}

/// Return unique LUT dependencies used by timeline clips and editable static compositions.
pub fn qicut_openfilm_export_lut_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let mut lut_ids = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .flat_map(|clip| &clip.visual.effects)
        .filter_map(|effect| match effect {
            QiCutEffect::Lut3d { lut_id }
            | QiCutEffect::ColorInputTransform { lut_id }
            | QiCutEffect::ColorOutputTransform { lut_id } => Some(lut_id.clone()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let has_video_asset = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .any(|clip| {
            matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video))
        });
    if has_video_asset
        && let Some(lut_id) = project.color_management.output_transform_lut_id.as_ref()
    {
        lut_ids.insert(lut_id.clone());
    }
    for composition_id in qicut_openfilm_export_editable_composition_ids(project, sequence_id)? {
        if let Some(composition) = project
            .compositions
            .iter()
            .find(|composition| composition.id == composition_id)
        {
            lut_ids.extend(composition.layers.iter().flat_map(|layer| {
                layer
                    .visual
                    .effects
                    .iter()
                    .filter_map(|effect| match effect {
                        QiCutEffect::Lut3d { lut_id } => Some(lut_id.clone()),
                        _ => None,
                    })
            }));
        }
    }
    if lut_ids.len() > QICUT_OPENFILM_EXPORT_MAX_LUTS {
        return Err(format!(
            "OpenFilm export uses {} distinct 3D LUTs, exceeding the {} LUT package limit",
            lut_ids.len(),
            QICUT_OPENFILM_EXPORT_MAX_LUTS
        ));
    }
    Ok(lut_ids.into_iter().collect())
}

/// Return composition dependencies referenced by the selected sequence in stable ID order.
pub fn qicut_openfilm_export_composition_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;
    let mut composition_ids = BTreeSet::new();
    for track in &sequence.tracks {
        for clip in &track.clips {
            if let QiCutClipSource::Composition { composition_id } = &clip.source {
                composition_ids.insert(composition_id.clone());
            }
        }
    }
    Ok(composition_ids.into_iter().collect())
}

/// Return referenced compositions whose static text, shape, and image layers remain editable in HTML.
pub fn qicut_openfilm_export_editable_composition_ids(
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<Vec<String>, String> {
    let mut editable_ids = Vec::new();
    let mut estimated_package_bytes = 0_usize;
    for composition_id in qicut_openfilm_export_composition_ids(project, sequence_id)? {
        let Some(page_bytes) =
            qicut_openfilm_static_composition_page_estimated_bytes(project, &composition_id)
        else {
            continue;
        };
        let next_package_bytes = estimated_package_bytes.saturating_add(page_bytes);
        if next_package_bytes > QICUT_OPENFILM_EXPORT_MAX_PAGE_BYTES {
            continue;
        }
        estimated_package_bytes = next_package_bytes;
        editable_ids.push(composition_id);
    }
    Ok(editable_ids)
}

/// Serialize an editable OpenFilm film from media clips and native caption tracks.
/// Unsupported QiCut state is reported so the caller can require explicit lossy-export consent.
pub fn qicut_export_openfilm_sequence(
    project: &QiCutProject,
    sequence_id: &str,
    asset_paths: &BTreeMap<String, String>,
) -> Result<QiCutOpenFilmExportDraft, String> {
    qicut_export_openfilm_sequence_with_dimensions(
        project,
        sequence_id,
        asset_paths,
        &BTreeMap::new(),
    )
}

/// Serialize with probed source dimensions so mask strokes retain OpenFilm's shorter-side basis.
pub fn qicut_export_openfilm_sequence_with_dimensions(
    project: &QiCutProject,
    sequence_id: &str,
    asset_paths: &BTreeMap<String, String>,
    asset_dimensions: &BTreeMap<String, (u32, u32)>,
) -> Result<QiCutOpenFilmExportDraft, String> {
    qicut_export_openfilm_sequence_with_compositions(
        project,
        sequence_id,
        asset_paths,
        asset_dimensions,
        &BTreeMap::new(),
    )
}

/// Serialize with resolved static composition page paths and probed asset dimensions.
pub fn qicut_export_openfilm_sequence_with_compositions(
    project: &QiCutProject,
    sequence_id: &str,
    asset_paths: &BTreeMap<String, String>,
    asset_dimensions: &BTreeMap<String, (u32, u32)>,
    composition_paths: &BTreeMap<String, String>,
) -> Result<QiCutOpenFilmExportDraft, String> {
    qicut_export_openfilm_sequence_with_compositions_and_luts(
        project,
        sequence_id,
        asset_paths,
        asset_dimensions,
        composition_paths,
        &BTreeMap::new(),
    )
}

/// Serialize with editable composition paths, probed dimensions, and managed LUT URLs.
pub fn qicut_export_openfilm_sequence_with_compositions_and_luts(
    project: &QiCutProject,
    sequence_id: &str,
    asset_paths: &BTreeMap<String, String>,
    asset_dimensions: &BTreeMap<String, (u32, u32)>,
    composition_paths: &BTreeMap<String, String>,
    lut_paths: &BTreeMap<String, String>,
) -> Result<QiCutOpenFilmExportDraft, String> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| format!("Sequence '{sequence_id}' was not found"))?;

    let mut html = String::new();
    let mut companion_files = Vec::new();
    let mut diagnostics = Vec::new();
    if let Some(marker_export) = qicut_export_openfilm_markers(&sequence.markers)? {
        diagnostics.extend(marker_export.diagnostics);
        companion_files.push(QiCutOpenFilmCompanionFile {
            relative_path: ".film/markers.json".to_owned(),
            contents: marker_export.contents,
        });
    }
    if let Some(lut_id) = project.color_management.output_transform_lut_id.as_deref() {
        let has_video_asset = sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| {
                matches!(&clip.source, QiCutClipSource::Asset { asset_id }
                    if project.assets.iter().any(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Video))
            });
        if has_video_asset {
            diagnostics.push(format!(
                "Project output transform '{lut_id}' runs after the fully composited QiCut frame. OpenFilm only supports per-clip --of-lut, so this export approximates it before compositing on video assets and cannot preserve its effect on stills, compositions, captions, transparency, or blend interactions."
            ));
        } else {
            diagnostics.push(format!(
                "Project output transform '{lut_id}' runs after the fully composited QiCut frame, but this sequence has no video asset on which OpenFilm's per-clip --of-lut can approximate it; the transform is omitted."
            ));
        }
    }
    let mut editable_composition_paths = BTreeMap::new();
    let mut total_page_bytes = 0_usize;
    for composition_id in qicut_openfilm_export_composition_ids(project, sequence_id)? {
        if composition_paths.contains_key(&composition_id) {
            continue;
        }
        let Some(composition) = project
            .compositions
            .iter()
            .find(|composition| composition.id == composition_id)
        else {
            diagnostics.push(format!(
                "Composition '{composition_id}' is missing; its OpenFilm page is omitted."
            ));
            continue;
        };
        diagnostics.push(format!(
            "Composition '{}' is outside the editable static OpenFilm page subset or the package page-size bound; its page is omitted.",
            composition.id
        ));
    }
    for (composition_id, relative_path) in composition_paths {
        let Some(composition) = project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)
        else {
            diagnostics.push(format!(
                "Composition '{composition_id}' is missing; its OpenFilm page is omitted."
            ));
            continue;
        };
        let Some(page) =
            qicut_openfilm_static_composition_page(project, composition, asset_paths, lut_paths)
        else {
            diagnostics.push(format!(
                "Composition '{}' contains a nested timeline, unsupported layers, or content outside the static editable OpenFilm page subset; its page is omitted.",
                composition.id
            ));
            continue;
        };
        if total_page_bytes.saturating_add(page.len()) > QICUT_OPENFILM_EXPORT_MAX_PAGE_BYTES {
            diagnostics.push(format!(
                "Static composition pages exceed the {} MiB package bound; composition '{}' is omitted.",
                QICUT_OPENFILM_EXPORT_MAX_PAGE_BYTES / (1024 * 1024), composition.id
            ));
            continue;
        }
        total_page_bytes = total_page_bytes.saturating_add(page.len());
        companion_files.push(QiCutOpenFilmCompanionFile {
            relative_path: relative_path.clone(),
            contents: page.into_bytes(),
        });
        editable_composition_paths.insert(composition_id.clone(), relative_path.clone());
    }
    let clip_color_grade_candidates = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| {
            clip.visual.color_adjust != Default::default()
                || *clip.visual.color_wheels != Default::default()
        })
        .filter(|clip| match &clip.source {
            QiCutClipSource::Asset { asset_id } => project
                .assets
                .iter()
                .find(|asset| asset.id == *asset_id)
                .is_some_and(|asset| asset.kind != QiCutAssetKind::Audio),
            QiCutClipSource::Composition { composition_id } => {
                editable_composition_paths.contains_key(composition_id)
            }
        })
        .filter_map(|clip| qicut_openfilm_clip_adjust_path(&clip.id).map(|path| (clip, path)))
        .collect::<Vec<_>>();
    let mut clip_color_grade_path_counts = BTreeMap::<String, usize>::new();
    for (_, path) in &clip_color_grade_candidates {
        *clip_color_grade_path_counts
            .entry(path.clone())
            .or_default() += 1;
    }
    let mut clip_color_grade_paths = BTreeMap::new();
    for (clip, path) in clip_color_grade_candidates {
        if clip_color_grade_path_counts.get(&path) != Some(&1) {
            diagnostics.push(format!(
                "Clip '{}' has a native clip color grade, but its OpenFilm shot CTF filename collides with another clip after OpenFilm ID sanitization; the grade is omitted.",
                clip.id
            ));
            continue;
        }
        let Some(contents) = qicut_openfilm_clip_color_grade_ctf(
            &clip.visual.color_adjust,
            &clip.visual.color_wheels,
        ) else {
            continue;
        };
        companion_files.push(QiCutOpenFilmCompanionFile {
            relative_path: path.clone(),
            contents: contents.into_bytes(),
        });
        clip_color_grade_paths.insert(clip.id.clone(), path);
    }
    let shared_color_grade_ids = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .flat_map(|clip| &clip.visual.color_grade_layer_ids)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut shared_color_grade_paths = BTreeMap::new();
    for layer_id in shared_color_grade_ids {
        if shared_color_grade_paths.len() >= QICUT_OPENFILM_EXPORT_MAX_SHARED_COLOR_GRADE_LAYERS {
            diagnostics.push(format!(
                "OpenFilm export exceeds the {} shared color-grade layer package limit; layer '{layer_id}' and any references to it are omitted.",
                QICUT_OPENFILM_EXPORT_MAX_SHARED_COLOR_GRADE_LAYERS
            ));
            continue;
        }
        let Some(layer) = project
            .color_grade_layers
            .iter()
            .find(|layer| layer.id == layer_id)
        else {
            diagnostics.push(format!(
                "Shared color-grade layer '{layer_id}' is missing from the project and cannot be exported."
            ));
            continue;
        };
        let Some(path) = qicut_openfilm_shared_color_grade_path(&layer.id) else {
            diagnostics.push(format!(
                "Shared color-grade layer '{}' has an ID that cannot be represented safely as an OpenFilm group CTF path.",
                layer.id
            ));
            continue;
        };
        let unsupported_effects = layer
            .grade
            .color_effects
            .iter()
            .filter(|effect| {
                !matches!(
                    effect,
                    QiCutEffect::RgbCurves { .. }
                        | QiCutEffect::HueCurves { .. }
                        | QiCutEffect::OpenFilmFilter { .. }
                )
            })
            .count();
        if unsupported_effects > 0 {
            diagnostics.push(format!(
                "Shared color-grade layer '{}' exports its basic controls, wheels, ordered RGB/Hue curves, and OpenFilm library filters; {unsupported_effects} other color effects are omitted.",
                layer.id
            ));
        }
        let Some(contents) = qicut_openfilm_shared_color_grade_ctf(&layer.grade) else {
            diagnostics.push(format!(
                "Shared color-grade layer '{}' has no grade operations supported by the OpenFilm CTF exporter and is omitted.",
                layer.id
            ));
            continue;
        };
        companion_files.push(QiCutOpenFilmCompanionFile {
            relative_path: path.clone(),
            contents: contents.into_bytes(),
        });
        shared_color_grade_paths.insert(layer.id.clone(), path);
    }
    let mut clip_count = 0;
    let mut caption_track_count = 0;
    let mut animation_css = String::new();
    let mut animation_shorthands = BTreeMap::new();
    let mut animated_mask_clips = BTreeSet::new();
    let mut animation_clip_index = 0_usize;
    let mut animation_rule_count = 0_usize;
    let has_perspective_3d = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .any(|clip| {
            clip.visual.transform_3d.projection == QiCutTransformProjection::Perspective
                && (clip.visual.transform_3d.translate_z_px.abs() > f64::EPSILON
                    || clip.visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON
                    || clip.visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON
                    || clip.animations.iter().any(|animation| {
                        matches!(
                            animation.property,
                            QiCutAnimatedProperty::DepthPx
                                | QiCutAnimatedProperty::RotationXDeg
                                | QiCutAnimatedProperty::RotationYDeg
                        )
                    }))
        });
    let has_orthographic_3d = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .any(|clip| {
            clip.visual.transform_3d.projection == QiCutTransformProjection::Orthographic
                && (clip.visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON
                    || clip.visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON
                    || clip.animations.iter().any(|animation| {
                        matches!(
                            animation.property,
                            QiCutAnimatedProperty::RotationXDeg
                                | QiCutAnimatedProperty::RotationYDeg
                        )
                    }))
        });
    if has_perspective_3d && has_orthographic_3d {
        diagnostics.push(
            "This sequence mixes perspective and orthographic 3D transforms. OpenFilm enables one project-wide camera when any --fx-z/--fx-rx/--fx-ry channel is present, so the exported orthographic rotations may appear perspective; QiCut cannot preserve mixed projection modes in an OpenFilm film.".to_owned(),
        );
    }
    for track in &sequence.tracks {
        if track.kind == QiCutTrackKind::Captions {
            continue;
        }
        for clip in &track.clips {
            let (asset_kind, source_dimensions) = match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let asset_kind = project
                        .assets
                        .iter()
                        .find(|asset| asset.id == *asset_id)
                        .map(|asset| asset.kind);
                    (asset_kind, asset_dimensions.get(asset_id).copied())
                }
                QiCutClipSource::Composition { composition_id }
                    if editable_composition_paths.contains_key(composition_id) =>
                {
                    let composition = project
                        .compositions
                        .iter()
                        .find(|composition| composition.id == *composition_id);
                    (
                        Some(QiCutAssetKind::Image),
                        composition.map(|composition| (composition.width, composition.height)),
                    )
                }
                QiCutClipSource::Composition { .. } => {
                    animation_clip_index = animation_clip_index.saturating_add(1);
                    continue;
                }
            };
            if asset_kind == Some(QiCutAssetKind::Audio) {
                if !clip.animations.is_empty() {
                    diagnostics.push(format!(
                        "Audio clip '{}' has visual keyframe animations that OpenFilm audio elements do not represent.",
                        clip.id
                    ));
                }
                animation_clip_index = animation_clip_index.saturating_add(1);
                continue;
            }
            let box_dimensions = qicut_openfilm_clip_box_dimensions(clip, source_dimensions);
            let serialized = qicut_serialize_openfilm_clip_animations(
                clip,
                animation_clip_index,
                box_dimensions,
                sequence.frame_rate,
                asset_paths,
            );
            diagnostics.extend(serialized.diagnostics);
            let added_bytes = serialized
                .keyframes
                .iter()
                .fold(0_usize, |total, block| total.saturating_add(block.len()));
            let added_rules = serialized.keyframes.len();
            if !serialized.keyframes.is_empty()
                && (animation_css
                    .len()
                    .saturating_add(added_bytes)
                    .saturating_add(1)
                    > QICUT_OPENFILM_EXPORT_MAX_CSS_BYTES
                    || animation_rule_count.saturating_add(added_rules)
                        > QICUT_OPENFILM_EXPORT_MAX_ANIMATION_RULES)
            {
                diagnostics.push(format!(
                    "Clip '{}' native keyframes exceed the OpenFilm CSS byte or animation-rule limit; all animations on this clip are omitted.",
                    clip.id
                ));
            } else {
                animation_rule_count = animation_rule_count.saturating_add(added_rules);
                for block in serialized.keyframes {
                    animation_css.push_str(&block);
                }
                if let Some(shorthand) = serialized.shorthand {
                    animation_shorthands.insert(clip.id.clone(), shorthand);
                }
                if serialized.mask_animation {
                    animated_mask_clips.insert(clip.id.clone());
                }
            }
            animation_clip_index = animation_clip_index.saturating_add(1);
        }
    }
    html.push_str("<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str(&format!(
        "<meta name=\"viewport\" content=\"width={}, height={}\">\n",
        sequence.width, sequence.height
    ));
    if !animation_css.is_empty() {
        html.push_str("<style>\n");
        html.push_str(&animation_css);
        html.push_str("</style>\n");
    }
    html.push_str("</head>\n<body>\n");

    for track in &sequence.tracks {
        if track.kind == QiCutTrackKind::Captions {
            caption_track_count += 1;
            if !track.clips.is_empty() {
                return Err(format!(
                    "Captions track '{}' contains media clips and cannot be represented as OpenFilm captions",
                    track.id
                ));
            }
            let relative_path = format!("captions/track-{:04}.vtt", caption_track_count);
            let document = QiCutWebVttDocument {
                header: track.caption_header.clone(),
                notes: track.caption_notes.clone(),
                regions: track.caption_regions.clone(),
                styles: track.caption_styles.clone(),
                cues: track.captions.clone(),
            };
            for cue in &track.captions {
                if cue.start_us % 1_000 != 0 || cue.end_us % 1_000 != 0 {
                    diagnostics.push(format!(
                        "Caption cue '{}' has sub-millisecond timing; WebVTT export rounds cue times to milliseconds.",
                        cue.id
                    ));
                }
            }
            let webvtt = qicut_format_webvtt_document(&document);
            companion_files.push(QiCutOpenFilmCompanionFile {
                relative_path: relative_path.clone(),
                contents: webvtt.into_bytes(),
            });
            html.push_str(&qicut_openfilm_section_start(track));
            html.push_str("  <track kind=\"captions\" src=\"");
            html.push_str(&qicut_openfilm_escape_attribute(&relative_path));
            html.push('"');
            if let Some(language) = &track.caption_language {
                html.push_str(" srclang=\"");
                html.push_str(&qicut_openfilm_escape_attribute(language));
                html.push('"');
            }
            if let Some(label) = &track.caption_label {
                html.push_str(" label=\"");
                html.push_str(&qicut_openfilm_escape_attribute(label));
                html.push('"');
            }
            html.push_str("></track>\n</section>\n");
            continue;
        }

        html.push_str(&qicut_openfilm_section_start(track));
        for clip in &track.clips {
            clip_count += 1;
            if [clip.start_us, clip.source_in_us, clip.source_out_us]
                .into_iter()
                .any(|time| time % 1_000 != 0)
                || [
                    clip.audio_fade_in_us,
                    clip.audio_fade_out_us,
                    clip.visual_fade_in_us,
                    clip.visual_fade_out_us,
                ]
                .into_iter()
                .any(|time| time % 1_000 != 0)
            {
                diagnostics.push(format!(
                    "Clip '{}' has sub-millisecond timing; OpenFilm timeline and fade times are represented to milliseconds.",
                    clip.id
                ));
            }
            let (asset_id, asset_kind, relative_path, is_composition_page) = match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let asset = project
                        .assets
                        .iter()
                        .find(|asset| asset.id == *asset_id)
                        .ok_or_else(|| {
                            format!("Clip '{}' references missing asset '{asset_id}'", clip.id)
                        })?;
                    let relative_path = asset_paths
                        .get(asset_id)
                        .ok_or_else(|| format!("Asset '{asset_id}' has no exported media path"))?;
                    (asset_id.as_str(), asset.kind, relative_path.as_str(), false)
                }
                QiCutClipSource::Composition { composition_id } => {
                    let Some(relative_path) = editable_composition_paths.get(composition_id) else {
                        diagnostics.push(format!(
                            "Clip '{}' references composition '{}', whose layers or nested timeline cannot be serialized as an editable OpenFilm page; render it to media after explicit lossy-export consent.",
                            clip.id, composition_id
                        ));
                        continue;
                    };
                    (
                        composition_id.as_str(),
                        QiCutAssetKind::Image,
                        relative_path.as_str(),
                        true,
                    )
                }
            };
            let tag = if is_composition_page {
                "iframe"
            } else {
                match asset_kind {
                    QiCutAssetKind::Video => "video",
                    QiCutAssetKind::Audio => "audio",
                    QiCutAssetKind::Image => "img",
                }
            };
            if !qicut_openfilm_asset_matches_track(asset_kind, track.kind) {
                diagnostics.push(format!(
                    "Clip '{}' is a {:?} asset on a {:?} track; OpenFilm uses untyped tracks, so visual/audio routing may differ.",
                    clip.id, asset_kind, track.kind
                ));
            }
            let box_dimensions =
                qicut_openfilm_clip_box_dimensions(clip, asset_dimensions.get(asset_id).copied());
            let output_transform_lut_id = (asset_kind == QiCutAssetKind::Video)
                .then_some(project.color_management.output_transform_lut_id.as_deref())
                .flatten();
            qicut_openfilm_collect_clip_losses(
                clip,
                asset_kind,
                box_dimensions,
                lut_paths,
                output_transform_lut_id,
                clip_color_grade_paths.get(&clip.id).map(String::as_str),
                &mut diagnostics,
            );
            if is_composition_page
                && ((clip.audio_gain - 1.0).abs() > f64::EPSILON
                    || clip.audio_pan.abs() > f64::EPSILON
                    || clip.audio_fade_in_us > 0
                    || clip.audio_fade_out_us > 0)
            {
                diagnostics.push(format!(
                    "Composition clip '{}' has audio state, but editable OpenFilm pages contain no audio stream.",
                    clip.id
                ));
            }
            html.push_str("  <");
            html.push_str(tag);
            html.push_str(" id=\"");
            html.push_str(&qicut_openfilm_escape_attribute(&clip.id));
            html.push('"');
            if let Some(link_group_id) = &clip.link_group_id {
                if !link_group_id.trim().is_empty()
                    && link_group_id.chars().count() <= 128
                    && !link_group_id.chars().any(char::is_control)
                {
                    html.push_str(" data-link=\"");
                    html.push_str(&qicut_openfilm_escape_attribute(link_group_id));
                    html.push('"');
                } else {
                    diagnostics.push(format!(
                        "Clip '{}' has an invalid data-link group ID; the link group is omitted.",
                        clip.id
                    ));
                }
            }
            html.push_str(" src=\"");
            html.push_str(&qicut_openfilm_escape_attribute(relative_path));
            html.push_str("#t=");
            html.push_str(&qicut_openfilm_seconds(clip.source_in_us));
            html.push(',');
            html.push_str(&qicut_openfilm_seconds(clip.source_out_us));
            html.push_str("\" at=\"");
            html.push_str(&qicut_openfilm_seconds(clip.start_us));
            html.push('"');
            if (is_composition_page
                || matches!(asset_kind, QiCutAssetKind::Video | QiCutAssetKind::Audio))
                && (clip.playback_rate.numerator != clip.playback_rate.denominator)
            {
                html.push_str(" speed=\"");
                html.push_str(&qicut_openfilm_number(
                    clip.playback_rate.numerator as f64 / clip.playback_rate.denominator as f64,
                ));
                html.push('"');
            }
            if !is_composition_page
                && matches!(asset_kind, QiCutAssetKind::Video | QiCutAssetKind::Audio)
            {
                if clip.audio_gain == 0.0 {
                    html.push_str(" muted");
                } else if (clip.audio_gain - 1.0).abs() > f64::EPSILON {
                    html.push_str(" volume=\"");
                    html.push_str(&qicut_openfilm_number(clip.audio_gain));
                    html.push('"');
                }
            }
            if !clip.enabled {
                html.push_str(" disabled");
            }
            if is_composition_page
                || matches!(asset_kind, QiCutAssetKind::Video | QiCutAssetKind::Image)
            {
                if clip.visual.transform_3d.projection == QiCutTransformProjection::Orthographic
                    && (clip.visual.transform_3d.rotate_x_deg.abs() > f64::EPSILON
                        || clip.visual.transform_3d.rotate_y_deg.abs() > f64::EPSILON)
                {
                    diagnostics.push(format!(
                        "Clip '{}' has a static orthographic 3D rotation, which OpenFilm CSS export does not yet represent; its static X/Y rotation is omitted.",
                        clip.id
                    ));
                }
                let mut style = qicut_openfilm_clip_style(
                    clip,
                    animation_shorthands.get(&clip.id).map(String::as_str),
                    animated_mask_clips.contains(&clip.id),
                    asset_kind == QiCutAssetKind::Video && !is_composition_page,
                    box_dimensions,
                    QiCutOpenFilmClipStyleColorContext {
                        asset_paths,
                        lut_paths,
                        output_transform_lut_id,
                        clip_color_grade_path: clip_color_grade_paths
                            .get(&clip.id)
                            .map(String::as_str),
                        shared_color_grade_paths: &shared_color_grade_paths,
                    },
                );
                if is_composition_page && let Some((width, height)) = box_dimensions {
                    let mut dimensions = Vec::new();
                    if clip.visual.width_px.is_none() {
                        dimensions.push(format!("width: {}px", qicut_openfilm_number(width)));
                    }
                    if clip.visual.height_px.is_none() {
                        dimensions.push(format!("height: {}px", qicut_openfilm_number(height)));
                    }
                    if !dimensions.is_empty() {
                        if !style.is_empty() {
                            style.push_str("; ");
                        }
                        style.push_str(&dimensions.join("; "));
                    }
                }
                if !style.is_empty() {
                    html.push_str(" style=\"");
                    html.push_str(&qicut_openfilm_escape_attribute(&style));
                    html.push('"');
                }
            }
            if let Some(overrides) = qicut_openfilm_clip_fade_overrides(clip, asset_kind) {
                html.push_str(" overrides=\"");
                html.push_str(&qicut_openfilm_escape_attribute(&overrides));
                html.push('"');
            }
            if tag != "img" {
                html.push_str("></");
                html.push_str(tag);
                html.push_str(">\n");
            } else {
                html.push_str(">\n");
            }
        }
        html.push_str("</section>\n");
    }
    html.push_str("</body>\n</html>\n");

    Ok(QiCutOpenFilmExportDraft {
        film_html: html,
        companion_files,
        asset_ids: qicut_openfilm_export_asset_ids(project, sequence_id)?,
        track_count: sequence.tracks.len(),
        clip_count,
        caption_track_count,
        diagnostics,
    })
}

fn qicut_openfilm_section_start(track: &QiCutTrack) -> String {
    let mut output = String::from("<section id=\"");
    output.push_str(&qicut_openfilm_escape_attribute(&track.id));
    output.push_str("\" title=\"");
    output.push_str(&qicut_openfilm_escape_attribute(&track.name));
    output.push('"');
    if !track.enabled {
        output.push_str(" hidden");
    }
    if track.muted {
        output.push_str(" muted");
    }
    if track.locked {
        output.push_str(" locked");
    }
    output.push_str(">\n");
    output
}

fn qicut_openfilm_asset_matches_track(kind: QiCutAssetKind, track_kind: QiCutTrackKind) -> bool {
    match track_kind {
        QiCutTrackKind::Video | QiCutTrackKind::Overlay => kind != QiCutAssetKind::Audio,
        QiCutTrackKind::Audio => kind == QiCutAssetKind::Audio,
        QiCutTrackKind::Captions => false,
    }
}

fn qicut_openfilm_collect_clip_losses(
    clip: &QiCutClip,
    kind: QiCutAssetKind,
    box_dimensions: Option<(f64, f64)>,
    lut_paths: &BTreeMap<String, String>,
    output_transform_lut_id: Option<&str>,
    clip_color_grade_path: Option<&str>,
    diagnostics: &mut Vec<String>,
) {
    if clip.audio_pan.abs() > f64::EPSILON {
        diagnostics.push(format!(
            "Clip '{}' has stereo pan, which OpenFilm film.html does not represent.",
            clip.id
        ));
    }
    let visual = &clip.visual;
    if kind == QiCutAssetKind::Audio {
        if visual != &Default::default() {
            diagnostics.push(format!(
                "Audio clip '{}' has visual styling that OpenFilm audio clips do not represent.",
                clip.id
            ));
        }
        return;
    }
    let crop_is_empty = qicut_openfilm_crop_is_empty(visual.crop);
    if visual.custom_mask_css.is_none()
        && visual.mask.as_ref().is_some_and(|mask| {
            qicut_openfilm_mask_css(mask, visual.mask_fade.as_ref(), box_dimensions).is_none()
                && (!crop_is_empty || qicut_openfilm_mask_clip_path(mask).is_none())
        })
    {
        diagnostics.push(format!(
            "Clip '{}' has a native geometry mask outside the supported OpenFilm static mask subset; the mask is omitted.",
            clip.id
        ));
    }
    if visual.custom_mask_css.is_none()
        && visual
            .mask_fade
            .as_ref()
            .is_some_and(|fade| qicut_openfilm_mask_fade_css(fade).is_none())
    {
        diagnostics.push(format!(
            "Clip '{}' has a native mask edge fade that is not serialized to OpenFilm CSS.",
            clip.id
        ));
    }
    let stroke_is_serializable = qicut_openfilm_mask_stroke_is_serializable(clip, box_dimensions);
    if visual.custom_mask_css.is_none() && visual.mask_stroke.is_some() && !stroke_is_serializable {
        diagnostics.push(format!(
            "Clip '{}' has a native mask stroke outside the supported OpenFilm static mask subset or without reliable rendered media dimensions; the stroke is omitted.",
            clip.id
        ));
    }
    let mut effects = visual.effects.clone();
    if let Some(lut_id) = output_transform_lut_id {
        effects.push(QiCutEffect::Lut3d {
            lut_id: lut_id.to_owned(),
        });
    }
    let allow_video_vision =
        kind == QiCutAssetKind::Video && matches!(&clip.source, QiCutClipSource::Asset { .. });
    let (_, _, has_omitted_effects, lut_order_changes) =
        qicut_openfilm_filter_chain(&effects, &clip.animations, lut_paths, allow_video_vision);
    if allow_video_vision {
        for effect in &effects {
            if let QiCutEffect::VideoCutout {
                model,
                edge,
                shrink,
                temporal_stability,
            } = effect
            {
                if *temporal_stability > 0.0 {
                    diagnostics.push(format!(
                        "Clip '{}' exports its AI VideoCutout as OpenFilm mode {}; QiCut temporal_stability={:.3} has no OpenFilm CSS equivalent.",
                        clip.id,
                        qicut_openfilm_video_cutout_mode(*model),
                        temporal_stability,
                    ));
                }
                diagnostics.push(format!(
                    "Clip '{}' exports its AI VideoCutout as OpenFilm mode {} with edge={edge:.3} and shrink={shrink:.3}; OpenFilm may use different model runtimes and alpha values.",
                    clip.id,
                    qicut_openfilm_video_cutout_mode(*model),
                ));
                continue;
            }
            if matches!(effect, QiCutEffect::FaceRetouch { .. }) {
                diagnostics.push(format!(
                    "Clip '{}' exports its implemented FaceRetouch controls to OpenFilm CSS; QiCut's landmark mask, local smoothing, and approximate geometric warps differ from OpenFilm's semantic masks and WebGL shader.",
                    clip.id
                ));
                continue;
            }
            let QiCutEffect::ChromaKey {
                algorithm,
                edge,
                shrink,
                ..
            } = effect
            else {
                continue;
            };
            let message = match algorithm {
                qicut_project::QiCutChromaKeyAlgorithm::FfmpegYuv => {
                    "uses FFmpeg's YUV color distance rather than OpenFilm's RGB-derived chroma axes"
                }
                qicut_project::QiCutChromaKeyAlgorithm::OpenFilmRgb => {
                    "renders OpenFilm's RGB-derived chroma threshold, guided edge matte, shrink/expand, neighboring-background decontamination, and green spill suppression; FFmpeg's 8-bit RGBA intermediate can differ in edge coverage and foreground-color values from OpenFilm's floating-point shader"
                }
            };
            diagnostics.push(format!(
                "Clip '{}' exports its ChromaKey as OpenFilm mode 3. QiCut {message}; edge={edge:.3} and shrink={shrink:.3} are serialized in CSS.",
                clip.id
            ));
        }
    }
    if has_omitted_effects {
        diagnostics.push(format!(
            "Clip '{}' has typed effects without an OpenFilm CSS filter equivalent; those effects are omitted.",
            clip.id
        ));
    }
    if lut_order_changes {
        diagnostics.push(format!(
            "Clip '{}' places a 3D LUT after a CSS filter; OpenFilm applies its ordered --of-lut chain before CSS filters, so effect order changes.",
            clip.id
        ));
    }
    if (visual.color_adjust != Default::default() || *visual.color_wheels != Default::default())
        && clip_color_grade_path.is_none()
    {
        diagnostics.push(format!(
            "Clip '{}' has a native clip color grade, but its OpenFilm shot CTF filename cannot be represented safely and the grade is omitted.",
            clip.id
        ));
    }
    let max_openfilm_tone_slider = (0.8 / 0.9) * 100.0;
    if visual.color_adjust.highlights.abs() > max_openfilm_tone_slider
        || visual.color_adjust.shadows.abs() > max_openfilm_tone_slider
    {
        diagnostics.push(format!(
            "Clip '{}' has basic highlight/shadow values outside OpenFilm GradingTone's validated 0.2–1.8 master range; those values are clipped at {:.3}.",
            clip.id, max_openfilm_tone_slider
        ));
    }
    if (visual.color_adjust.highlights != 0.0 || visual.color_adjust.shadows != 0.0)
        && *visual.color_wheels != Default::default()
    {
        diagnostics.push(format!(
            "Clip '{}' keeps basic highlight/shadow values in a separate QiCut CTF operation because OpenFilm shares that master with its native color wheels; the extra operation renders but is not exposed by OpenFilm ColorDesk controls.",
            clip.id
        ));
    }
    if clip.audio_fade_origin_duration_us > 0
        || clip.audio_fade_offset_us > 0
        || clip.visual_fade_origin_duration_us > 0
        || clip.visual_fade_offset_us > 0
    {
        diagnostics.push(format!(
            "Clip '{}' contains split-preserved fade offsets that cannot be represented by a single OpenFilm clip fade.",
            clip.id
        ));
    }
    let audio_fades = (clip.audio_fade_in_us, clip.audio_fade_out_us);
    let visual_fades = (clip.visual_fade_in_us, clip.visual_fade_out_us);
    if kind == QiCutAssetKind::Video && audio_fades != visual_fades {
        diagnostics.push(format!(
            "Video clip '{}' has separate picture and audio fades; OpenFilm clip overrides use one shared fade pair.",
            clip.id
        ));
    }
}

fn qicut_openfilm_mask_stroke_is_serializable(
    clip: &QiCutClip,
    box_dimensions: Option<(f64, f64)>,
) -> bool {
    let Some(stroke) = clip.visual.mask_stroke.as_ref() else {
        return true;
    };
    clip.visual
        .mask
        .as_ref()
        .zip(box_dimensions)
        .is_some_and(|(mask, (width, height))| {
            qicut_openfilm_mask_stroke_css(
                mask,
                clip.visual.mask_fade.as_ref(),
                stroke,
                width,
                height,
            )
            .is_some()
        })
}

fn qicut_openfilm_clip_box_dimensions(
    clip: &QiCutClip,
    source_dimensions: Option<(u32, u32)>,
) -> Option<(f64, f64)> {
    let valid_size = |value: f64| value.is_finite() && value > 0.0 && value <= 1_000_000.0;
    let width = clip.visual.width_px.map(f64::from);
    let height = clip.visual.height_px.map(f64::from);
    if width.is_some_and(|value| !valid_size(value))
        || height.is_some_and(|value| !valid_size(value))
    {
        return None;
    }
    let source_dimensions = source_dimensions
        .filter(|(width, height)| *width > 0 && *height > 0)
        .map(|(width, height)| (f64::from(width), f64::from(height)));
    match (width, height, source_dimensions) {
        (Some(width), Some(height), _) => Some((width, height)),
        (Some(width), None, Some((source_width, source_height))) => {
            Some((width, width * source_height / source_width))
        }
        (None, Some(height), Some((source_width, source_height))) => {
            Some((height * source_width / source_height, height))
        }
        (None, None, Some(dimensions)) => Some(dimensions),
        _ => None,
    }
    .filter(|(width, height)| valid_size(*width) && valid_size(*height))
}

fn qicut_openfilm_clip_fade_overrides(clip: &QiCutClip, kind: QiCutAssetKind) -> Option<String> {
    let (fade_in, fade_out) = match kind {
        QiCutAssetKind::Video => (clip.visual_fade_in_us, clip.visual_fade_out_us),
        QiCutAssetKind::Image => (clip.visual_fade_in_us, clip.visual_fade_out_us),
        QiCutAssetKind::Audio => (clip.audio_fade_in_us, clip.audio_fade_out_us),
    };
    if fade_in == 0 && fade_out == 0 {
        return None;
    }
    let encoded = serde_json::json!({
        "fade": [fade_in as f64 / 1_000_000.0, fade_out as f64 / 1_000_000.0]
    });
    Some(format!("[{}]", encoded))
}

fn qicut_openfilm_clip_style(
    clip: &QiCutClip,
    animation: Option<&str>,
    has_animated_mask: bool,
    allow_video_vision: bool,
    box_dimensions: Option<(f64, f64)>,
    color_context: QiCutOpenFilmClipStyleColorContext<'_>,
) -> String {
    let QiCutOpenFilmClipStyleColorContext {
        asset_paths,
        lut_paths,
        output_transform_lut_id,
        clip_color_grade_path,
        shared_color_grade_paths,
    } = color_context;
    let visual = &clip.visual;
    let crop_is_empty = qicut_openfilm_crop_is_empty(visual.crop);
    let mask_stroke_css = visual
        .mask
        .as_ref()
        .zip(visual.mask_stroke.as_ref())
        .zip(box_dimensions)
        .and_then(|((mask, stroke), (width, height))| {
            qicut_openfilm_mask_stroke_css(mask, visual.mask_fade.as_ref(), stroke, width, height)
        });
    let mut declarations = Vec::new();
    if visual.x_px.abs() > f64::EPSILON {
        declarations.push(format!("left: {}px", qicut_openfilm_number(visual.x_px)));
    }
    if visual.y_px.abs() > f64::EPSILON {
        declarations.push(format!("top: {}px", qicut_openfilm_number(visual.y_px)));
    }
    if let Some(width) = visual.width_px {
        declarations.push(format!("width: {width}px"));
    }
    if let Some(height) = visual.height_px {
        declarations.push(format!("height: {height}px"));
    }
    if visual.rotation_deg.abs() > f64::EPSILON {
        declarations.push(format!(
            "rotate: {}deg",
            qicut_openfilm_number(visual.rotation_deg)
        ));
    }
    if visual.transform_3d.perspective_strength > f64::EPSILON
        || clip
            .animations
            .iter()
            .any(|track| track.property == QiCutAnimatedProperty::PerspectiveStrength)
    {
        let transform = visual.transform_3d;
        if transform.perspective_strength > f64::EPSILON {
            declarations.push(format!(
                "--fx-perspective-strength: {}",
                qicut_openfilm_number(-transform.perspective_strength)
            ));
        }
        if transform.translate_z_px.abs() > f64::EPSILON {
            declarations.push(format!(
                "--fx-z: {}px",
                qicut_openfilm_number(transform.translate_z_px)
            ));
        }
        if transform.rotate_x_deg.abs() > f64::EPSILON {
            declarations.push(format!(
                "--fx-rx: {}deg",
                qicut_openfilm_number(transform.rotate_x_deg)
            ));
        }
        if transform.rotate_y_deg.abs() > f64::EPSILON {
            declarations.push(format!(
                "--fx-ry: {}deg",
                qicut_openfilm_number(transform.rotate_y_deg)
            ));
        }
        declarations.push(format!(
            "transform: {QICUT_OPENFILM_LOCAL_PERSPECTIVE_TRANSFORM_CSS}"
        ));
    }
    if visual.opacity < 1.0 {
        declarations.push(format!(
            "opacity: {}",
            qicut_openfilm_number(visual.opacity)
        ));
    }
    if visual.fit != QiCutObjectFit::Contain {
        declarations.push(format!(
            "object-fit: {}",
            match visual.fit {
                QiCutObjectFit::Contain => "contain",
                QiCutObjectFit::Cover => "cover",
                QiCutObjectFit::Fill => "fill",
            }
        ));
    }
    if visual.object_position != Default::default() {
        declarations.push(format!(
            "object-position: {}% {}%",
            qicut_openfilm_number(visual.object_position.x_percent),
            qicut_openfilm_number(visual.object_position.y_percent)
        ));
    }
    if visual.blend_mode != Default::default() {
        declarations.push(format!(
            "mix-blend-mode: {}",
            visual.blend_mode.as_css_str()
        ));
    }
    let crop = visual.crop;
    if !crop_is_empty {
        declarations.push(format!(
            "clip-path: inset({}% {}% {}% {}%)",
            qicut_openfilm_number(crop.top_percent),
            qicut_openfilm_number(crop.right_percent),
            qicut_openfilm_number(crop.bottom_percent),
            qicut_openfilm_number(crop.left_percent)
        ));
    }
    if let Some(custom_mask_css) = visual.custom_mask_css.as_ref() {
        qicut_openfilm_append_custom_mask_css(&mut declarations, custom_mask_css, asset_paths);
    } else if let Some(mask_stroke) = &mask_stroke_css {
        declarations.push(format!("mask-image: {}", mask_stroke.mask_image));
        if let Some(composite) = &mask_stroke.mask_composite {
            declarations.push(format!("mask-composite: {composite}"));
        }
    } else if let Some(mask) = visual.mask.as_ref() {
        let mask_css = qicut_openfilm_mask_css(mask, visual.mask_fade.as_ref(), box_dimensions);
        let can_use_clip_path = !has_animated_mask
            && crop_is_empty
            && visual.mask_fade.is_none()
            && visual.mask_stroke.is_none()
            && qicut_openfilm_mask_clip_path(mask).is_some();
        if can_use_clip_path {
            if let Some(mask_clip_path) = qicut_openfilm_mask_clip_path(mask) {
                declarations.push(format!("clip-path: {mask_clip_path}"));
            }
        } else if let Some(mask_css) = mask_css {
            declarations.push(format!("mask-image: {}", mask_css.mask_image));
            if let Some(composite) = mask_css.mask_composite {
                declarations.push(format!("mask-composite: {composite}"));
            }
        } else if crop_is_empty {
            if let Some(mask_clip_path) = qicut_openfilm_mask_clip_path(mask) {
                declarations.push(format!("clip-path: {mask_clip_path}"));
            }
            if let Some(mask_fade) = visual
                .mask_fade
                .as_ref()
                .and_then(qicut_openfilm_mask_fade_css)
            {
                declarations.push(format!("mask-image: {}", mask_fade.mask_image));
                if let Some(composite) = mask_fade.mask_composite {
                    declarations.push(format!("mask-composite: {composite}"));
                }
            }
        }
    } else if let Some(mask_fade) = visual
        .mask_fade
        .as_ref()
        .and_then(qicut_openfilm_mask_fade_css)
    {
        declarations.push(format!("mask-image: {}", mask_fade.mask_image));
        if let Some(composite) = mask_fade.mask_composite {
            declarations.push(format!("mask-composite: {composite}"));
        }
    }
    if let Some(radii) = visual.border_radius_percent {
        let x = [
            radii.top_left.x_percent,
            radii.top_right.x_percent,
            radii.bottom_right.x_percent,
            radii.bottom_left.x_percent,
        ];
        let y = [
            radii.top_left.y_percent,
            radii.top_right.y_percent,
            radii.bottom_right.y_percent,
            radii.bottom_left.y_percent,
        ];
        declarations.push(format!(
            "border-radius: {}% {}% {}% {}% / {}% {}% {}% {}%",
            qicut_openfilm_number(x[0]),
            qicut_openfilm_number(x[1]),
            qicut_openfilm_number(x[2]),
            qicut_openfilm_number(x[3]),
            qicut_openfilm_number(y[0]),
            qicut_openfilm_number(y[1]),
            qicut_openfilm_number(y[2]),
            qicut_openfilm_number(y[3])
        ));
    }
    let anchor = visual.anchor;
    if anchor.x_offset_px.abs() > f64::EPSILON {
        declarations.push(format!(
            "--fx-ax: {}px",
            qicut_openfilm_number(anchor.x_offset_px)
        ));
    }
    if anchor.y_offset_px.abs() > f64::EPSILON {
        declarations.push(format!(
            "--fx-ay: {}px",
            qicut_openfilm_number(anchor.y_offset_px)
        ));
    }
    let transform_3d = visual.transform_3d;
    if transform_3d.projection == QiCutTransformProjection::Perspective
        && transform_3d.translate_z_px.abs() > f64::EPSILON
    {
        declarations.push(format!(
            "--fx-z: {}px",
            qicut_openfilm_number(transform_3d.translate_z_px)
        ));
    }
    if transform_3d.projection == QiCutTransformProjection::Perspective
        && transform_3d.rotate_x_deg.abs() > f64::EPSILON
    {
        declarations.push(format!(
            "--fx-rx: {}deg",
            qicut_openfilm_number(transform_3d.rotate_x_deg)
        ));
    }
    if transform_3d.projection == QiCutTransformProjection::Perspective
        && transform_3d.rotate_y_deg.abs() > f64::EPSILON
    {
        declarations.push(format!(
            "--fx-ry: {}deg",
            qicut_openfilm_number(transform_3d.rotate_y_deg)
        ));
    }
    let mut effects = visual.effects.clone();
    if let Some(lut_id) = output_transform_lut_id {
        effects.push(QiCutEffect::Lut3d {
            lut_id: lut_id.to_owned(),
        });
    }
    let (mut filter_chain, mut lut_chain, _, _) =
        qicut_openfilm_filter_chain(&effects, &clip.animations, lut_paths, allow_video_vision);
    declarations.extend(qicut_openfilm_video_cutout_css(
        &effects,
        allow_video_vision,
    ));
    let shared_paths = visual
        .color_grade_layer_ids
        .iter()
        .filter_map(|layer_id| shared_color_grade_paths.get(layer_id))
        .cloned()
        .collect::<Vec<_>>();
    if !shared_paths.is_empty() || clip_color_grade_path.is_some() {
        let output_transform_path =
            output_transform_lut_id.and_then(|lut_id| lut_paths.get(lut_id).map(String::as_str));
        lut_chain = qicut_openfilm_insert_clip_adjust(
            &lut_chain,
            &shared_paths,
            clip_color_grade_path,
            output_transform_path,
        );
    }
    if !lut_chain.is_empty() {
        declarations.push(format!("--of-lut: {lut_chain}"));
    }
    if let Some(stroke_filter) = mask_stroke_css.and_then(|stroke| stroke.filter) {
        if !filter_chain.is_empty() {
            filter_chain.push(' ');
        }
        filter_chain.push_str(&stroke_filter);
    }
    if !filter_chain.is_empty() {
        declarations.push(format!("filter: {filter_chain}"));
    }
    if let Some(box_shadow) = qicut_openfilm_css_box_shadow(&effects, &clip.animations) {
        declarations.push(format!("box-shadow: {box_shadow}"));
    }
    if let Some(animation) = animation {
        declarations.push(format!("animation: {animation}"));
    }
    declarations.join("; ")
}

pub(super) fn qicut_openfilm_append_custom_mask_css(
    declarations: &mut Vec<String>,
    mask: &QiCutCustomMaskCss,
    asset_paths: &BTreeMap<String, String>,
) {
    let image = qicut_openfilm_custom_mask_image_url(mask, asset_paths)
        .unwrap_or_else(|| mask.image.clone());
    declarations.push(format!("mask-image: {image}"));
    for (property, value) in [
        ("mask-composite", mask.composite.as_deref()),
        ("mask-mode", mask.mode.as_deref()),
        ("mask-size", mask.size.as_deref()),
        ("mask-position", mask.position.as_deref()),
        ("mask-repeat", mask.repeat.as_deref()),
        ("mask-origin", mask.origin.as_deref()),
        ("mask-clip", mask.clip.as_deref()),
    ] {
        if let Some(value) = value {
            declarations.push(format!("{property}: {value}"));
        }
    }
}

pub(super) fn qicut_openfilm_custom_mask_image_url(
    mask: &QiCutCustomMaskCss,
    asset_paths: &BTreeMap<String, String>,
) -> Option<String> {
    let mut asset_ids = mask.image_asset_ids.iter();
    let mut layers = Vec::new();
    for layer in super::qicut_css_split_top_level(&mask.image, ',') {
        let source = match super::qicut_parse_static_css_url(layer.trim()) {
            Ok(source) => source,
            Err(_) => return None,
        };
        if source.as_deref().is_some_and(|source| {
            source
                .get(..5)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
        }) {
            let source = source.as_deref()?;
            super::qicut_decode_css_svg_data_url(source)
                .ok()
                .flatten()?;
            layers.push(layer.trim().to_owned());
            continue;
        }
        if source.is_some() {
            let asset_id = asset_ids.next()?;
            let path = asset_paths.get(asset_id)?;
            let escaped = path.replace('\\', "\\\\").replace('"', "\\\"");
            layers.push(format!("url(\"{escaped}\")"));
        } else {
            layers.push(layer.trim().to_owned());
        }
    }
    asset_ids.next().is_none().then(|| layers.join(", "))
}

fn qicut_openfilm_crop_is_empty(crop: qicut_project::QiCutCrop) -> bool {
    [
        crop.top_percent,
        crop.right_percent,
        crop.bottom_percent,
        crop.left_percent,
    ]
    .into_iter()
    .all(|value| value.abs() <= f64::EPSILON)
}

fn qicut_openfilm_filter_chain(
    effects: &[QiCutEffect],
    animations: &[qicut_project::QiCutAnimationTrack],
    lut_paths: &BTreeMap<String, String>,
    allow_video_vision: bool,
) -> (String, String, bool, bool) {
    let mut filters = Vec::new();
    let mut lut_urls = Vec::new();
    let mut has_omitted_effects = false;
    let mut lut_order_changes = false;
    let mut animated_used = [false; 9];
    let mut video_cutout_seen = false;
    let mut face_retouch_seen = false;
    let uses_box_shadow = qicut_openfilm_has_box_shadow_spread(effects, animations);
    for effect in effects {
        if uses_box_shadow && matches!(effect, QiCutEffect::CssDropShadow { .. }) {
            continue;
        }
        if let QiCutEffect::ChromaKey { .. } = effect {
            if allow_video_vision && !video_cutout_seen {
                video_cutout_seen = true;
            } else {
                has_omitted_effects = true;
            }
            continue;
        }
        if let QiCutEffect::VideoCutout { .. } = effect {
            if allow_video_vision && !video_cutout_seen {
                video_cutout_seen = true;
            } else {
                has_omitted_effects = true;
            }
            continue;
        }
        if let QiCutEffect::FaceRetouch { .. } = effect {
            if allow_video_vision && !face_retouch_seen {
                face_retouch_seen = true;
            } else {
                has_omitted_effects = true;
            }
            continue;
        }
        if let QiCutEffect::Lut3d { lut_id }
        | QiCutEffect::ColorInputTransform { lut_id }
        | QiCutEffect::ColorOutputTransform { lut_id } = effect
        {
            if !filters.is_empty() {
                lut_order_changes = true;
            }
            let role_path_key = match effect {
                QiCutEffect::ColorInputTransform { .. } => {
                    Some(qicut_openfilm_clip_input_transform_path_key(lut_id))
                }
                QiCutEffect::ColorOutputTransform { .. } => {
                    Some(qicut_openfilm_clip_output_transform_path_key(lut_id))
                }
                _ => None,
            };
            match role_path_key
                .as_deref()
                .and_then(|key| lut_paths.get(key))
                .or_else(|| lut_paths.get(lut_id))
                .filter(|path| qicut_openfilm_lut_path_is_safe(path))
            {
                Some(path) => lut_urls.push(format!("url(\"{path}\")")),
                None => has_omitted_effects = true,
            }
            continue;
        }
        let animated_effect = qicut_openfilm_effect_animation_value(effect);
        let filter = if let Some((property, fallback)) = animated_effect
            .filter(|(property, _)| qicut_openfilm_track_has_property(animations, *property))
        {
            let index = qicut_openfilm_filter_animation_index(property)
                .expect("filter animation properties have an index");
            if animated_used[index] {
                qicut_openfilm_static_filter(effect, &mut has_omitted_effects)
            } else {
                animated_used[index] = true;
                Some(qicut_openfilm_filter_animation_function(property, fallback))
            }
        } else {
            qicut_openfilm_static_filter(effect, &mut has_omitted_effects)
        };
        if let Some(filter) = filter {
            filters.push(filter);
        }
    }
    for property in [
        QiCutAnimatedProperty::FilterBrightness,
        QiCutAnimatedProperty::FilterContrast,
        QiCutAnimatedProperty::FilterSaturation,
        QiCutAnimatedProperty::FilterHueDeg,
        QiCutAnimatedProperty::FilterGrayscale,
        QiCutAnimatedProperty::FilterSepia,
        QiCutAnimatedProperty::FilterInvert,
        QiCutAnimatedProperty::FilterBlurPx,
        QiCutAnimatedProperty::FilterGlowPx,
    ] {
        let index = qicut_openfilm_filter_animation_index(property)
            .expect("listed filter animation properties have an index");
        if !animated_used[index] && qicut_openfilm_track_has_property(animations, property) {
            let fallback = match property {
                QiCutAnimatedProperty::FilterBrightness
                | QiCutAnimatedProperty::FilterContrast
                | QiCutAnimatedProperty::FilterSaturation => 1.0,
                _ => 0.0,
            };
            filters.push(qicut_openfilm_filter_animation_function(property, fallback));
            animated_used[index] = true;
        }
    }
    (
        filters.join(" "),
        lut_urls.join(" "),
        has_omitted_effects,
        lut_order_changes,
    )
}

fn qicut_openfilm_video_cutout_css(effects: &[QiCutEffect], enabled: bool) -> Vec<String> {
    if !enabled {
        return Vec::new();
    }
    let mut declarations = Vec::new();
    if let Some((
        smooth,
        light,
        warm,
        rosy,
        detail,
        even,
        blemish,
        highlights,
        dark_circles,
        eye_bright,
        teeth,
        slim,
        jaw,
        chin,
        eyes,
        nose,
        lip,
        blush,
        shadow,
        quality,
        protect_glasses,
        lip_color,
        blush_color,
        shadow_color,
        texture_retention,
    )) = effects.iter().find_map(|effect| match effect {
        QiCutEffect::FaceRetouch {
            smooth,
            light,
            warm,
            rosy,
            detail,
            even,
            blemish,
            highlights,
            dark_circles,
            eye_bright,
            teeth,
            slim,
            jaw,
            chin,
            eyes,
            nose,
            lip,
            blush,
            shadow,
            quality,
            protect_glasses,
            lip_color,
            blush_color,
            shadow_color,
            texture_retention,
        } => Some((
            smooth,
            light,
            warm,
            rosy,
            detail,
            even,
            blemish,
            highlights,
            dark_circles,
            eye_bright,
            teeth,
            slim,
            jaw,
            chin,
            eyes,
            nose,
            lip,
            blush,
            shadow,
            quality,
            protect_glasses,
            lip_color,
            blush_color,
            shadow_color,
            texture_retention,
        )),
        _ => None,
    }) {
        declarations.extend([
            format!("--of-beauty-smooth: {}", qicut_openfilm_number(*smooth)),
            format!("--of-beauty-light: {}", qicut_openfilm_number(*light)),
            format!("--of-beauty-warm: {}", qicut_openfilm_number(*warm)),
            format!("--of-beauty-rosy: {}", qicut_openfilm_number(*rosy)),
            format!("--of-beauty-detail: {}", qicut_openfilm_number(*detail)),
            format!("--of-beauty-even: {}", qicut_openfilm_number(*even)),
            format!("--of-beauty-blemish: {}", qicut_openfilm_number(*blemish)),
            format!(
                "--of-beauty-dark-circles: {}",
                qicut_openfilm_number(*dark_circles)
            ),
            format!(
                "--of-beauty-eye-bright: {}",
                qicut_openfilm_number(*eye_bright)
            ),
            format!("--of-beauty-teeth: {}", qicut_openfilm_number(*teeth)),
            format!("--of-beauty-slim: {}", qicut_openfilm_number(*slim)),
            format!("--of-beauty-jaw: {}", qicut_openfilm_number(*jaw)),
            format!("--of-beauty-chin: {}", qicut_openfilm_number(*chin)),
            format!("--of-beauty-eyes: {}", qicut_openfilm_number(*eyes)),
            format!("--of-beauty-nose: {}", qicut_openfilm_number(*nose)),
            format!("--of-beauty-lip: {}", qicut_openfilm_number(*lip)),
            format!("--of-beauty-blush: {}", qicut_openfilm_number(*blush)),
            format!("--of-beauty-shadow: {}", qicut_openfilm_number(*shadow)),
            format!("--of-beauty-quality: {}", qicut_openfilm_number(*quality)),
            format!(
                "--of-beauty-protect-glasses: {}",
                qicut_openfilm_number(*protect_glasses)
            ),
            format!("--of-beauty-lip-color: {lip_color}"),
            format!("--of-beauty-blush-color: {blush_color}"),
            format!("--of-beauty-shadow-color: {shadow_color}"),
            format!(
                "--of-beauty-highlights: {}",
                qicut_openfilm_number(*highlights)
            ),
            format!(
                "--of-beauty-texture: {}",
                qicut_openfilm_number(*texture_retention)
            ),
        ]);
    }
    if let Some((model, edge, shrink)) = effects.iter().find_map(|effect| match effect {
        QiCutEffect::VideoCutout {
            model,
            edge,
            shrink,
            ..
        } => Some((*model, *edge, *shrink)),
        _ => None,
    }) {
        declarations.extend([
            "--of-cutout: 1".to_owned(),
            format!(
                "--of-cutout-mode: {}",
                qicut_openfilm_video_cutout_mode(model)
            ),
            format!("--of-cutout-edge: {}", qicut_openfilm_number(edge)),
            format!("--of-cutout-shrink: {}", qicut_openfilm_number(shrink)),
        ]);
        return declarations;
    }
    let Some((color, similarity, blend, edge, shrink, despill)) =
        effects.iter().find_map(|effect| match effect {
            QiCutEffect::ChromaKey {
                color,
                similarity,
                blend,
                edge,
                shrink,
                despill,
                ..
            } => Some((color, similarity, blend, edge, shrink, despill)),
            _ => None,
        })
    else {
        return declarations;
    };
    declarations.extend([
        "--of-cutout: 1".to_owned(),
        "--of-cutout-mode: 3".to_owned(),
        format!("--of-cutout-color: #{color}"),
        format!(
            "--of-cutout-key-tolerance: {}",
            qicut_openfilm_number(*similarity)
        ),
        format!(
            "--of-cutout-key-softness: {}",
            qicut_openfilm_number(*blend)
        ),
        format!("--of-cutout-edge: {}", qicut_openfilm_number(*edge)),
        format!("--of-cutout-shrink: {}", qicut_openfilm_number(*shrink)),
        format!("--of-cutout-despill: {}", qicut_openfilm_number(*despill)),
    ]);
    declarations
}

fn qicut_openfilm_video_cutout_mode(model: qicut_project::QiCutVideoCutoutModel) -> u8 {
    match model {
        qicut_project::QiCutVideoCutoutModel::PersonFast => 0,
        qicut_project::QiCutVideoCutoutModel::Portrait => 1,
        qicut_project::QiCutVideoCutoutModel::Subject => 2,
        qicut_project::QiCutVideoCutoutModel::VitMatte => 4,
    }
}

fn qicut_openfilm_lut_path_is_safe(path: &str) -> bool {
    path.ends_with(".cube")
        && path.split('/').all(|component| {
            !component.is_empty()
                && !matches!(component, "." | "..")
                && component
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        })
}

fn qicut_openfilm_static_filter(
    effect: &QiCutEffect,
    has_omitted_effects: &mut bool,
) -> Option<String> {
    match effect {
        QiCutEffect::GaussianBlur { sigma_px } if *sigma_px > 0.0 => {
            Some(format!("blur({}px)", qicut_openfilm_number(*sigma_px)))
        }
        QiCutEffect::CssGlow { sigma_px } if *sigma_px > 0.0 => Some(format!(
            "drop-shadow(0px 0px {}px rgba(255, 255, 255, 0.85))",
            qicut_openfilm_number(*sigma_px)
        )),
        QiCutEffect::CssDropShadow { inset: true, .. } => None,
        QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            inset: false,
            color,
            alpha,
        } => match qicut_openfilm_hex_rgb(color) {
            Some((red, green, blue)) if spread_px.abs() <= f64::EPSILON => Some(format!(
                "drop-shadow({}px {}px {}px rgba({red}, {green}, {blue}, {}))",
                qicut_openfilm_number(*offset_x_px),
                qicut_openfilm_number(*offset_y_px),
                qicut_openfilm_number(*sigma_px),
                qicut_openfilm_number(*alpha)
            )),
            Some(_) => {
                *has_omitted_effects = true;
                None
            }
            None => {
                *has_omitted_effects = true;
                None
            }
        },
        QiCutEffect::Hue { degrees } if degrees.abs() > f64::EPSILON => Some(format!(
            "hue-rotate({}deg)",
            qicut_openfilm_number(*degrees)
        )),
        QiCutEffect::FilterBrightness { factor } if (*factor - 1.0).abs() > f64::EPSILON => Some(
            format!("brightness({}%)", qicut_openfilm_number(*factor * 100.0)),
        ),
        QiCutEffect::FilterContrast { factor } if (*factor - 1.0).abs() > f64::EPSILON => Some(
            format!("contrast({}%)", qicut_openfilm_number(*factor * 100.0)),
        ),
        QiCutEffect::FilterSaturation { factor } if (*factor - 1.0).abs() > f64::EPSILON => Some(
            format!("saturate({}%)", qicut_openfilm_number(*factor * 100.0)),
        ),
        QiCutEffect::FilterGrayscale { amount } if amount.abs() > f64::EPSILON => Some(format!(
            "grayscale({}%)",
            qicut_openfilm_number(*amount * 100.0)
        )),
        QiCutEffect::FilterSepia { amount } if amount.abs() > f64::EPSILON => Some(format!(
            "sepia({}%)",
            qicut_openfilm_number(*amount * 100.0)
        )),
        QiCutEffect::FilterInvert { amount } if amount.abs() > f64::EPSILON => Some(format!(
            "invert({}%)",
            qicut_openfilm_number(*amount * 100.0)
        )),
        QiCutEffect::GaussianBlur { .. }
        | QiCutEffect::CssGlow { .. }
        | QiCutEffect::Hue { .. }
        | QiCutEffect::FilterBrightness { .. }
        | QiCutEffect::FilterContrast { .. }
        | QiCutEffect::FilterSaturation { .. }
        | QiCutEffect::FilterGrayscale { .. }
        | QiCutEffect::FilterSepia { .. }
        | QiCutEffect::FilterInvert { .. } => None,
        _ => {
            *has_omitted_effects = true;
            None
        }
    }
}

fn qicut_openfilm_has_box_shadow_spread(
    effects: &[QiCutEffect],
    animations: &[qicut_project::QiCutAnimationTrack],
) -> bool {
    effects.iter().any(|effect| {
        matches!(effect, QiCutEffect::CssDropShadow { spread_px, inset, .. } if *inset || spread_px.abs() > f64::EPSILON)
    }) || animations.iter().any(|track| {
        track.property.is_drop_shadow()
            && track.keyframes.iter().any(|keyframe| {
                matches!(&keyframe.value, qicut_project::QiCutValue::DropShadow { spread_px, .. } if spread_px.abs() > f64::EPSILON)
            })
    })
}

fn qicut_openfilm_css_box_shadow(
    effects: &[QiCutEffect],
    animations: &[qicut_project::QiCutAnimationTrack],
) -> Option<String> {
    if !qicut_openfilm_has_box_shadow_spread(effects, animations) {
        return None;
    }
    effects
        .iter()
        .filter_map(|effect| match effect {
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                spread_px,
                inset,
                color,
                alpha,
            } => qicut_openfilm_hex_rgb(color).map(|(red, green, blue)| {
                let inset_prefix = if *inset { "inset " } else { "" };
                format!(
                    "{inset_prefix}{}px {}px {}px {}px rgba({red}, {green}, {blue}, {})",
                    qicut_openfilm_number(*offset_x_px),
                    qicut_openfilm_number(*offset_y_px),
                    qicut_openfilm_number(*sigma_px * 2.0),
                    qicut_openfilm_number(*spread_px),
                    qicut_openfilm_number(*alpha)
                )
            }),
            _ => None,
        })
        .collect::<Vec<_>>()
        .into_iter()
        .reduce(|left, right| format!("{left}, {right}"))
}

fn qicut_openfilm_track_has_property(
    animations: &[qicut_project::QiCutAnimationTrack],
    property: QiCutAnimatedProperty,
) -> bool {
    animations.iter().any(|track| track.property == property)
}

fn qicut_openfilm_filter_animation_index(property: QiCutAnimatedProperty) -> Option<usize> {
    Some(match property {
        QiCutAnimatedProperty::FilterBrightness => 0,
        QiCutAnimatedProperty::FilterContrast => 1,
        QiCutAnimatedProperty::FilterSaturation => 2,
        QiCutAnimatedProperty::FilterHueDeg => 3,
        QiCutAnimatedProperty::FilterGrayscale => 4,
        QiCutAnimatedProperty::FilterInvert => 5,
        QiCutAnimatedProperty::FilterBlurPx => 6,
        QiCutAnimatedProperty::FilterGlowPx => 7,
        QiCutAnimatedProperty::FilterSepia => 8,
        _ => return None,
    })
}

fn qicut_openfilm_effect_animation_value(
    effect: &QiCutEffect,
) -> Option<(QiCutAnimatedProperty, f64)> {
    Some(match effect {
        QiCutEffect::GaussianBlur { sigma_px } => (QiCutAnimatedProperty::FilterBlurPx, *sigma_px),
        QiCutEffect::CssGlow { sigma_px } => (QiCutAnimatedProperty::FilterGlowPx, *sigma_px),
        QiCutEffect::Hue { degrees } => (QiCutAnimatedProperty::FilterHueDeg, *degrees),
        QiCutEffect::FilterBrightness { factor } => {
            (QiCutAnimatedProperty::FilterBrightness, *factor)
        }
        QiCutEffect::FilterContrast { factor } => (QiCutAnimatedProperty::FilterContrast, *factor),
        QiCutEffect::FilterSaturation { factor } => {
            (QiCutAnimatedProperty::FilterSaturation, *factor)
        }
        QiCutEffect::FilterGrayscale { amount } => {
            (QiCutAnimatedProperty::FilterGrayscale, *amount)
        }
        QiCutEffect::FilterSepia { amount } => (QiCutAnimatedProperty::FilterSepia, *amount),
        QiCutEffect::FilterInvert { amount } => (QiCutAnimatedProperty::FilterInvert, *amount),
        _ => return None,
    })
}

fn qicut_openfilm_filter_animation_function(
    property: QiCutAnimatedProperty,
    fallback: f64,
) -> String {
    let number = qicut_openfilm_number(fallback);
    match property {
        QiCutAnimatedProperty::FilterBrightness => {
            format!(
                "brightness(var(--fx-brightness, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterContrast => {
            format!(
                "contrast(var(--fx-contrast, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterSaturation => {
            format!(
                "saturate(var(--fx-saturate, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterHueDeg => {
            format!("hue-rotate(var(--fx-hue, {number}deg))")
        }
        QiCutAnimatedProperty::FilterGrayscale => {
            format!(
                "grayscale(var(--fx-grayscale, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterSepia => {
            format!(
                "sepia(var(--fx-sepia, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterInvert => {
            format!(
                "invert(var(--fx-invert, {}%))",
                qicut_openfilm_number(fallback * 100.0)
            )
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            format!("blur(var(--fx-blur, {number}px))")
        }
        QiCutAnimatedProperty::FilterGlowPx => {
            format!("drop-shadow(0px 0px var(--fx-glow, {number}px) rgba(255, 255, 255, 0.85))")
        }
        _ => String::new(),
    }
}

fn qicut_openfilm_hex_rgb(color: &str) -> Option<(u8, u8, u8)> {
    let hex = color.strip_prefix('#').unwrap_or(color);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        u8::from_str_radix(hex.get(..2)?, 16).ok()?,
        u8::from_str_radix(hex.get(2..4)?, 16).ok()?,
        u8::from_str_radix(hex.get(4..6)?, 16).ok()?,
    ))
}

fn qicut_openfilm_seconds(microseconds: u64) -> String {
    qicut_openfilm_number(microseconds as f64 / 1_000_000.0)
}

pub(super) fn qicut_openfilm_number(value: f64) -> String {
    let mut value = format!("{value:.6}");
    while value.contains('.') && value.ends_with('0') {
        value.pop();
    }
    if value.ends_with('.') {
        value.pop();
    }
    if value == "-0" { "0".to_owned() } else { value }
}

fn qicut_openfilm_escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

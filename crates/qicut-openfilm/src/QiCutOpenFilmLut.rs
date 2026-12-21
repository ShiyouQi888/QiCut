//! Bounded import of ordered OpenFilm `--of-lut` chains into QiCut-managed LUTs.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use qicut_media::qicut_openfilm_filter_effect;
use qicut_project::{
    QiCutColorGradeLayer, QiCutColorTransformChainEntry, QiCutColorTransformChainRole,
    QiCutColorTransformChainTarget, QiCutEffect, QiCutLut, QiCutLutInterpolation,
    QiCutLutSourceFormat, QiCutOpenFilmFilterCtf, qicut_convert_ctf_lut_to_cube,
    qicut_convert_openfilm_lut_chain_to_cube, qicut_ctf_direct_lut3d_interpolation,
    qicut_openfilm_filter_interpolate, qicut_parse_cube_lut, qicut_parse_openfilm_filter_ctf,
};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

const QICUT_OPENFILM_LUT_MAX_CHAIN: usize = 64;
const QICUT_OPENFILM_LUT_MAX_FILES: usize = 256;
const QICUT_OPENFILM_LUT_MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct QiCutOpenFilmLutFiles {
    created: Vec<PathBuf>,
    committed: bool,
}

pub(super) struct QiCutOpenFilmLutImport<'a> {
    pub(super) project_root: &'a Path,
    pub(super) target: QiCutOpenFilmLutTarget,
    pub(super) project_luts: &'a mut Vec<QiCutLut>,
    pub(super) project_color_grade_layers: &'a mut Vec<QiCutColorGradeLayer>,
    pub(super) used_ids: &'a mut BTreeSet<String>,
    pub(super) created_files: &'a mut QiCutOpenFilmLutFiles,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QiCutOpenFilmLutTarget {
    Video,
    ScreenPicture,
}

pub(super) struct QiCutOpenFilmLutChainOptions<'a> {
    pub(super) target: QiCutOpenFilmLutTarget,
    pub(super) excluded_relative_paths: &'a [PathBuf],
    pub(super) available_effect_slots: usize,
}

pub(super) struct QiCutOpenFilmNativeClipGrade {
    pub(super) relative_path: PathBuf,
    pub(super) clip_grade: qicut_project::QiCutClipColorGrade,
}

pub(super) struct QiCutOpenFilmSharedColorGrade {
    pub(super) relative_path: PathBuf,
    pub(super) layer_id: String,
}

pub(super) struct QiCutOpenFilmLibraryFilterChain {
    pub(super) remaining_lut_chain: String,
    pub(super) relative_paths: Vec<PathBuf>,
    pub(super) effects: Vec<QiCutEffect>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum QiCutOpenFilmLutRole {
    Input,
    Layer,
    Output,
    Screen,
}

#[derive(Clone, Copy)]
enum QiCutOpenFilmPreparedLutRole {
    Input,
    Layer,
    Output,
}

impl QiCutOpenFilmLutFiles {
    pub(super) fn rollback_to(&mut self, keep_count: usize) {
        while self.created.len() > keep_count {
            if let Some(path) = self.created.pop() {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub(super) fn commit(mut self) -> Vec<PathBuf> {
        self.committed = true;
        std::mem::take(&mut self.created)
    }
}

impl Drop for QiCutOpenFilmLutFiles {
    fn drop(&mut self) {
        if !self.committed {
            self.rollback_to(0);
        }
    }
}

pub(super) fn qicut_openfilm_import_lut_chain(
    project_root: &Path,
    value: &str,
    options: QiCutOpenFilmLutChainOptions<'_>,
    luts: &mut Vec<QiCutLut>,
    used_ids: &mut BTreeSet<String>,
    files: &mut QiCutOpenFilmLutFiles,
) -> Result<Vec<QiCutEffect>, String> {
    let urls = qicut_openfilm_lut_urls(value)?;
    if urls.len() > QICUT_OPENFILM_LUT_MAX_CHAIN {
        return Err(format!(
            "OpenFilm LUT chain exceeds the {QICUT_OPENFILM_LUT_MAX_CHAIN} entry limit"
        ));
    }
    let active_urls = urls
        .iter()
        .map(|url| qicut_openfilm_local_lut_path(url).map(|relative| (url.as_str(), relative)))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|(_, relative)| {
            options
                .excluded_relative_paths
                .iter()
                .all(|excluded| relative != excluded)
                && (options.target == QiCutOpenFilmLutTarget::Video
                    || !matches!(
                        qicut_openfilm_lut_role(relative),
                        QiCutOpenFilmLutRole::Input | QiCutOpenFilmLutRole::Output
                    ))
        })
        .collect::<Vec<_>>();
    if active_urls.is_empty() {
        return Ok(Vec::new());
    }
    let input_transform_count = usize::from(
        options.target == QiCutOpenFilmLutTarget::Video
            && active_urls.first().is_some_and(|(_, relative)| {
                qicut_openfilm_lut_role(relative) == QiCutOpenFilmLutRole::Input
            }),
    );
    let output_transform_index = (options.target == QiCutOpenFilmLutTarget::Video)
        .then(|| {
            active_urls
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, (_, relative))| {
                    (index >= input_transform_count
                        && qicut_openfilm_lut_role(relative) == QiCutOpenFilmLutRole::Output)
                        .then_some(index)
                })
        })
        .flatten();
    let output_boundary = output_transform_index.unwrap_or(active_urls.len());
    let input_transform_urls = &active_urls[..input_transform_count];
    let look_urls = &active_urls[input_transform_count..output_boundary];
    let output_transform_urls = output_transform_index
        .map(|index| &active_urls[index..index + 1])
        .unwrap_or_default();
    let after_output_urls = output_transform_index
        .map(|index| &active_urls[index + 1..])
        .unwrap_or_default();
    let effect_count = usize::from(input_transform_count > 0)
        + usize::from(output_transform_index.is_some())
        + qicut_openfilm_lut_segment_effect_count(look_urls)
        + qicut_openfilm_lut_segment_effect_count(after_output_urls);
    if effect_count > options.available_effect_slots {
        return Err(format!(
            "OpenFilm LUT chain needs {effect_count} applicable LUT effects; the current clip can accept at most {}",
            options.available_effect_slots
        ));
    }
    if luts.len().saturating_add(effect_count) > QICUT_OPENFILM_LUT_MAX_FILES {
        return Err(format!(
            "OpenFilm import would exceed the {QICUT_OPENFILM_LUT_MAX_FILES} managed LUT limit"
        ));
    }

    let project_root = fs::canonicalize(project_root)
        .map_err(|error| format!("could not resolve the OpenFilm project directory: {error}"))?;
    let mut prepared = Vec::with_capacity(effect_count);
    if !input_transform_urls.is_empty() {
        prepared.push((
            qicut_openfilm_prepare_lut(&project_root, &input_transform_urls[0].1)?,
            QiCutOpenFilmPreparedLutRole::Input,
        ));
    }
    prepared.extend(
        qicut_openfilm_prepare_lut_segment(&project_root, look_urls, options.target)?
            .into_iter()
            .map(|item| (item, QiCutOpenFilmPreparedLutRole::Layer)),
    );
    if !output_transform_urls.is_empty() {
        prepared.push((
            qicut_openfilm_prepare_lut(&project_root, &output_transform_urls[0].1)?,
            QiCutOpenFilmPreparedLutRole::Output,
        ));
    }
    prepared.extend(
        qicut_openfilm_prepare_lut_segment(&project_root, after_output_urls, options.target)?
            .into_iter()
            .map(|item| (item, QiCutOpenFilmPreparedLutRole::Layer)),
    );

    let guard_start = files.created.len();
    let import_result = (|| {
        let requested_directory = project_root.join("media").join("luts");
        fs::create_dir_all(&requested_directory)
            .map_err(|error| format!("could not create the QiCut LUT folder: {error}"))?;
        let lut_directory = fs::canonicalize(&requested_directory)
            .map_err(|error| format!("could not resolve the QiCut LUT folder: {error}"))?;
        if !lut_directory.starts_with(&project_root) || !lut_directory.is_dir() {
            return Err("QiCut LUT folder resolves outside the project directory".to_owned());
        }

        let mut new_luts = Vec::new();
        let mut effects = Vec::with_capacity(prepared.len());
        for (item, role) in &prepared {
            let lut_id = item.lut.id.as_str();
            if let Some(existing) = luts.iter().find(|lut| lut.id == lut_id) {
                if existing.relative_path != item.lut.relative_path
                    || existing.size != item.lut.size
                {
                    return Err(format!(
                        "managed LUT metadata conflicts for content ID {lut_id}"
                    ));
                }
            } else {
                if used_ids.contains(lut_id) {
                    return Err(format!(
                        "managed LUT ID conflicts with another project object: {lut_id}"
                    ));
                }
                qicut_openfilm_write_managed_lut(&lut_directory, item, files)?;
                if !new_luts.iter().any(|lut: &QiCutLut| lut.id == lut_id) {
                    new_luts.push(item.lut.clone());
                }
            }
            effects.push(match role {
                QiCutOpenFilmPreparedLutRole::Input => QiCutEffect::ColorInputTransform {
                    lut_id: lut_id.to_owned(),
                },
                QiCutOpenFilmPreparedLutRole::Layer => QiCutEffect::Lut3d {
                    lut_id: lut_id.to_owned(),
                },
                QiCutOpenFilmPreparedLutRole::Output => QiCutEffect::ColorOutputTransform {
                    lut_id: lut_id.to_owned(),
                },
            });
        }
        for lut in new_luts {
            used_ids.insert(lut.id.clone());
            luts.push(lut);
        }
        Ok(effects)
    })();

    if import_result.is_err() {
        files.rollback_to(guard_start);
    }
    import_result
}

pub(super) fn qicut_openfilm_read_native_clip_grade(
    project_root: &Path,
    lut_chain: &str,
    clip_id: &str,
) -> Result<Option<QiCutOpenFilmNativeClipGrade>, String> {
    let Some(relative) =
        super::qicut_openfilm_adjust_export::qicut_openfilm_clip_adjust_path(clip_id)
    else {
        return Ok(None);
    };
    let relative_path = PathBuf::from(relative);
    let Ok(urls) = qicut_openfilm_lut_urls(lut_chain) else {
        return Ok(None);
    };
    let has_matching_url = urls.iter().any(|url| {
        qicut_openfilm_local_lut_path(url).is_ok_and(|url_path| url_path == relative_path)
    });
    if !has_matching_url {
        return Ok(None);
    }
    let project_root = fs::canonicalize(project_root)
        .map_err(|error| format!("could not resolve the OpenFilm project directory: {error}"))?;
    let (extension, source_text) =
        qicut_openfilm_read_lut_source(&project_root, &relative_path, 64 * 1024)?;
    if extension != "ctf" {
        return Ok(None);
    }
    let Some(grade) = qicut_project::qicut_parse_openfilm_clip_color_grade_ctf(&source_text)?
    else {
        return Ok(None);
    };
    Ok(Some(QiCutOpenFilmNativeClipGrade {
        relative_path,
        clip_grade: grade,
    }))
}

pub(super) fn qicut_openfilm_extract_trailing_library_filters(
    project_root: &Path,
    lut_chain: &str,
    available_effect_slots: usize,
) -> Option<QiCutOpenFilmLibraryFilterChain> {
    if available_effect_slots == 0 {
        return None;
    }
    let urls = qicut_openfilm_lut_urls(lut_chain).ok()?;
    let mut first_filter_index = urls.len();
    let mut relative_paths = Vec::new();
    let mut effects = Vec::new();
    while first_filter_index > 0 {
        let relative_path = qicut_openfilm_local_lut_path(&urls[first_filter_index - 1]).ok()?;
        let Some(effect) = qicut_openfilm_read_library_filter_effect(project_root, &relative_path)
        else {
            break;
        };
        relative_paths.push(relative_path);
        effects.push(effect);
        first_filter_index -= 1;
    }
    if effects.is_empty() || effects.len() > available_effect_slots {
        return None;
    }
    relative_paths.reverse();
    effects.reverse();
    let remaining_lut_chain = urls[..first_filter_index]
        .iter()
        .map(|url| format!("url(\"{url}\")"))
        .collect::<Vec<_>>()
        .join(" ");
    Some(QiCutOpenFilmLibraryFilterChain {
        remaining_lut_chain,
        relative_paths,
        effects,
    })
}

fn qicut_openfilm_read_library_filter_effect(
    project_root: &Path,
    relative_path: &Path,
) -> Option<QiCutEffect> {
    let file_name = relative_path.file_name()?.to_str()?;
    let parent = relative_path.parent()?;
    if parent != Path::new("looks") {
        return None;
    }
    let stem = file_name.strip_suffix(".ctf")?;
    let filter_and_amount = stem.strip_prefix("filter-")?;
    let (slug, amount_percent) = filter_and_amount.rsplit_once('-')?;
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    if amount_percent.is_empty() || !amount_percent.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let amount_percent = amount_percent
        .parse::<u8>()
        .ok()
        .filter(|amount| *amount <= 100)?;
    let (extension, source_text) =
        qicut_openfilm_read_lut_source(project_root, relative_path, 64 * 1024).ok()?;
    if extension != "ctf" {
        return None;
    }
    let parsed = qicut_parse_openfilm_filter_ctf(&source_text).ok()??;
    let catalog_slug = parsed.filter_id.strip_prefix("filters/")?;
    if catalog_slug != slug || parsed.amount * 100.0 != f64::from(amount_percent) {
        return None;
    }
    let effect = qicut_openfilm_filter_effect(&parsed.filter_id, parsed.amount).ok()?;
    qicut_openfilm_filter_ctf_matches_effect(&parsed, &effect).then_some(effect)
}

fn qicut_openfilm_filter_ctf_matches_effect(
    parsed: &QiCutOpenFilmFilterCtf,
    effect: &QiCutEffect,
) -> bool {
    let QiCutEffect::OpenFilmFilter {
        filter_id,
        amount,
        matrix,
        saturation,
        curves,
    } = effect
    else {
        return false;
    };
    if parsed.filter_id != *filter_id || parsed.amount != *amount {
        return false;
    }
    let expected_matrix = matrix.as_ref().map(|values| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let neutral = if matches!(index, 0 | 5 | 10) {
                    1.0
                } else {
                    0.0
                };
                qicut_openfilm_filter_interpolate(neutral, *value, *amount)
            })
            .collect::<Vec<_>>()
    });
    if !qicut_openfilm_optional_filter_values_match(
        parsed.matrix.as_deref(),
        expected_matrix.as_deref(),
    ) || (parsed.saturation - qicut_openfilm_filter_interpolate(1.0, *saturation, *amount)).abs()
        > 0.000_001
    {
        return false;
    }
    match (&parsed.curves, curves.as_deref()) {
        (None, None) => true,
        (Some(actual), Some(expected)) => (0..17).all(|index| {
            let input = index as f64 / 16.0;
            let expected_at = |channel: &[f64]| {
                qicut_openfilm_filter_interpolate(input, channel[index], *amount).clamp(0.0, 1.0)
            };
            (actual.red[index] - expected_at(&expected.red)).abs() <= 0.000_001
                && (actual.green[index] - expected_at(&expected.green)).abs() <= 0.000_001
                && (actual.blue[index] - expected_at(&expected.blue)).abs() <= 0.000_001
        }),
        _ => false,
    }
}

fn qicut_openfilm_optional_filter_values_match(
    actual: Option<&[f64]>,
    expected: Option<&[f64]>,
) -> bool {
    match (actual, expected) {
        (None, None) => true,
        (Some(actual), Some(expected)) => {
            actual.len() == expected.len()
                && actual
                    .iter()
                    .zip(expected)
                    .all(|(actual, expected)| (actual - expected).abs() <= 0.000_001)
        }
        _ => false,
    }
}

pub(super) fn qicut_openfilm_read_shared_color_grades(
    project_root: &Path,
    lut_chain: &str,
    project_color_grade_layers: &mut Vec<QiCutColorGradeLayer>,
    used_ids: &mut BTreeSet<String>,
) -> Vec<QiCutOpenFilmSharedColorGrade> {
    let Ok(urls) = qicut_openfilm_lut_urls(lut_chain) else {
        return Vec::new();
    };
    let mut imported = Vec::new();
    for url in urls {
        let Ok(relative_path) = qicut_openfilm_local_lut_path(&url) else {
            continue;
        };
        if !qicut_openfilm_is_group_grade_path(&relative_path)
            || imported
                .iter()
                .any(|entry: &QiCutOpenFilmSharedColorGrade| entry.relative_path == relative_path)
        {
            continue;
        }
        let Ok((extension, source_text)) =
            qicut_openfilm_read_lut_source(project_root, &relative_path, 64 * 1024)
        else {
            continue;
        };
        if extension != "ctf" {
            continue;
        }
        let Ok(Some(grade)) =
            qicut_project::qicut_parse_openfilm_clip_color_grade_ctf(&source_text)
        else {
            continue;
        };
        let path_key = relative_path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let path_digest = Sha256::digest(path_key.as_bytes());
        let digest = format!("{path_digest:x}");
        let base_id = format!("of_grade_{}", &digest[..24]);
        let mut layer_id = base_id.clone();
        let mut suffix = 1_u32;
        while used_ids.contains(&layer_id)
            && !project_color_grade_layers
                .iter()
                .any(|layer| layer.id == layer_id)
        {
            layer_id = format!("{base_id}_{suffix}");
            suffix = suffix.saturating_add(1);
        }
        if !project_color_grade_layers
            .iter()
            .any(|layer| layer.id == layer_id)
        {
            let name = relative_path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("OpenFilm shared grade")
                .chars()
                .take(128)
                .collect::<String>();
            project_color_grade_layers.push(QiCutColorGradeLayer {
                id: layer_id.clone(),
                name,
                grade,
            });
            used_ids.insert(layer_id.clone());
        }
        imported.push(QiCutOpenFilmSharedColorGrade {
            relative_path,
            layer_id,
        });
    }
    imported
}

fn qicut_openfilm_is_group_grade_path(relative_path: &Path) -> bool {
    relative_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.to_ascii_lowercase().starts_with("group-"))
        && relative_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ctf"))
}

struct QiCutOpenFilmPreparedLut {
    lut: QiCutLut,
    cube_text: String,
}

fn qicut_openfilm_prepare_lut(
    project_root: &Path,
    relative: &Path,
) -> Result<QiCutOpenFilmPreparedLut, String> {
    let (extension, source_text) = qicut_openfilm_read_lut_source(
        project_root,
        relative,
        QICUT_OPENFILM_LUT_MAX_SOURCE_BYTES,
    )?;
    let (source_format, cube_text, interpolation) = match extension.as_str() {
        "cube" => (
            QiCutLutSourceFormat::Cube,
            source_text,
            QiCutLutInterpolation::Tetrahedral,
        ),
        "ctf" | "clf" => {
            let interpolation = qicut_ctf_direct_lut3d_interpolation(&source_text, &extension)
                .map_err(|message| {
                    format!("could not inspect '{}': {message}", relative.display())
                })?;
            let cube =
                qicut_convert_ctf_lut_to_cube(&source_text, &extension).map_err(|message| {
                    format!("could not convert '{}': {message}", relative.display())
                })?;
            let source_format = if extension == "ctf" {
                QiCutLutSourceFormat::Ctf
            } else {
                QiCutLutSourceFormat::Clf
            };
            (source_format, cube, interpolation)
        }
        _ => {
            return Err(format!(
                "OpenFilm LUT '{}' must end in .cube, .ctf, or .clf",
                relative.display()
            ));
        }
    };
    let fallback_title = relative
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.chars().take(128).collect());
    qicut_openfilm_prepared_lut_from_cube(
        &cube_text,
        Some(source_format),
        interpolation,
        fallback_title,
    )
}

fn qicut_openfilm_lut_segment_can_compose(sources: &[(&str, PathBuf)]) -> bool {
    !sources.is_empty()
        && sources.iter().all(|(_, relative)| {
            matches!(
                relative.extension().and_then(|extension| extension.to_str()),
                Some(extension)
                    if extension.eq_ignore_ascii_case("cube")
                        || extension.eq_ignore_ascii_case("ctf")
                        || extension.eq_ignore_ascii_case("clf")
            )
        })
}

fn qicut_openfilm_lut_segment_effect_count(sources: &[(&str, PathBuf)]) -> usize {
    if sources.is_empty() {
        0
    } else if qicut_openfilm_lut_segment_can_compose(sources) {
        1
    } else {
        sources.len()
    }
}

fn qicut_openfilm_prepare_lut_segment(
    project_root: &Path,
    sources: &[(&str, PathBuf)],
    target: QiCutOpenFilmLutTarget,
) -> Result<Vec<QiCutOpenFilmPreparedLut>, String> {
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    if qicut_openfilm_lut_segment_can_compose(sources) {
        Ok(vec![qicut_openfilm_prepare_lut_chain(
            project_root,
            sources,
            target,
        )?])
    } else {
        sources
            .iter()
            .map(|(_, relative)| qicut_openfilm_prepare_lut(project_root, relative))
            .collect()
    }
}

fn qicut_openfilm_prepare_lut_chain(
    project_root: &Path,
    sources: &[(&str, PathBuf)],
    target: QiCutOpenFilmLutTarget,
) -> Result<QiCutOpenFilmPreparedLut, String> {
    let mut source_texts = Vec::with_capacity(sources.len());
    let mut remaining_source_bytes = QICUT_OPENFILM_LUT_MAX_SOURCE_BYTES;
    for (_, relative) in sources {
        let (extension, source_text) =
            qicut_openfilm_read_lut_source(project_root, relative, remaining_source_bytes)?;
        remaining_source_bytes -= source_text.len() as u64;
        source_texts.push((extension, source_text));
    }
    let entries = sources
        .iter()
        .zip(&source_texts)
        .map(|((_, relative), (extension, source_text))| {
            let role = match qicut_openfilm_lut_role(relative) {
                QiCutOpenFilmLutRole::Input => QiCutColorTransformChainRole::Input,
                QiCutOpenFilmLutRole::Layer => QiCutColorTransformChainRole::Layer,
                QiCutOpenFilmLutRole::Output => QiCutColorTransformChainRole::Output,
                QiCutOpenFilmLutRole::Screen => QiCutColorTransformChainRole::Screen,
            };
            QiCutColorTransformChainEntry {
                input: source_text,
                source_format: extension,
                role,
            }
        })
        .collect::<Vec<_>>();
    let target = match target {
        QiCutOpenFilmLutTarget::Video => QiCutColorTransformChainTarget::Video,
        QiCutOpenFilmLutTarget::ScreenPicture => QiCutColorTransformChainTarget::ScreenPicture,
    };
    let cube_text = qicut_convert_openfilm_lut_chain_to_cube(&entries, target)
        .map_err(|message| format!("could not compose OpenFilm LUT chain: {message}"))?;
    let title = format!("OpenFilm color chain ({} transforms)", sources.len());
    qicut_openfilm_prepared_lut_from_cube(
        &cube_text,
        None,
        QiCutLutInterpolation::Tetrahedral,
        Some(title),
    )
}

fn qicut_openfilm_read_lut_source(
    project_root: &Path,
    relative: &Path,
    byte_budget: u64,
) -> Result<(String, String), String> {
    let requested_source = project_root.join(relative);
    let source = fs::canonicalize(&requested_source).map_err(|error| {
        format!(
            "could not resolve local LUT '{}': {error}",
            relative.display()
        )
    })?;
    if !source.starts_with(project_root) || !source.is_file() {
        return Err(format!(
            "OpenFilm LUT '{}' must be a file inside the project directory",
            relative.display()
        ));
    }
    let metadata = fs::metadata(&source).map_err(|error| {
        format!(
            "could not inspect local LUT '{}': {error}",
            relative.display()
        )
    })?;
    if metadata.len() > byte_budget {
        return Err(format!(
            "OpenFilm LUT '{}' exceeds the remaining {byte_budget} byte import budget",
            relative.display(),
        ));
    }
    let mut source_bytes = Vec::with_capacity(metadata.len() as usize);
    File::open(&source)
        .and_then(|file| file.take(byte_budget + 1).read_to_end(&mut source_bytes))
        .map_err(|error| format!("could not read local LUT '{}': {error}", relative.display()))?;
    if source_bytes.len() as u64 > byte_budget {
        return Err(format!(
            "OpenFilm LUT '{}' exceeds the remaining {byte_budget} byte import budget",
            relative.display(),
        ));
    }
    let source_text = String::from_utf8(source_bytes)
        .map_err(|_| format!("OpenFilm LUT '{}' must be UTF-8 text", relative.display()))?;
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "cube" | "ctf" | "clf") {
        return Err(format!(
            "OpenFilm LUT '{}' must end in .cube, .ctf, or .clf",
            relative.display()
        ));
    }
    Ok((extension, source_text))
}

fn qicut_openfilm_prepared_lut_from_cube(
    cube_text: &str,
    source_format: Option<QiCutLutSourceFormat>,
    interpolation: QiCutLutInterpolation,
    fallback_title: Option<String>,
) -> Result<QiCutOpenFilmPreparedLut, String> {
    let metadata = qicut_parse_cube_lut(cube_text)
        .map_err(|message| format!("invalid generated LUT: {message}"))?;
    let digest = if interpolation == QiCutLutInterpolation::Tetrahedral {
        Sha256::digest(cube_text.as_bytes())
    } else {
        let mut digest = Sha256::new();
        digest.update(cube_text.as_bytes());
        digest.update(b"\0trilinear");
        digest.finalize()
    };
    let id = format!("lut_openfilm_{digest:x}");
    let file_name = format!("{id}.cube");
    let relative_path = format!("media/luts/{file_name}");
    let title = metadata.title.or(fallback_title);
    Ok(QiCutOpenFilmPreparedLut {
        lut: QiCutLut {
            id,
            title,
            source_format,
            interpolation,
            relative_path,
            size: metadata.size,
        },
        cube_text: cube_text.to_owned(),
    })
}

fn qicut_openfilm_lut_role(path: &Path) -> QiCutOpenFilmLutRole {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return QiCutOpenFilmLutRole::Layer;
    };
    let file_name = file_name.to_ascii_lowercase();
    let Some(stem) = file_name.strip_suffix(".ctf") else {
        return QiCutOpenFilmLutRole::Layer;
    };
    let Some((prefix, suffix)) = stem.split_once('-') else {
        return QiCutOpenFilmLutRole::Layer;
    };
    if !suffix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
    {
        return QiCutOpenFilmLutRole::Layer;
    }
    match prefix {
        "in" => QiCutOpenFilmLutRole::Input,
        "out" => QiCutOpenFilmLutRole::Output,
        "filter" => QiCutOpenFilmLutRole::Screen,
        _ => QiCutOpenFilmLutRole::Layer,
    }
}

fn qicut_openfilm_write_managed_lut(
    lut_directory: &Path,
    prepared: &QiCutOpenFilmPreparedLut,
    files: &mut QiCutOpenFilmLutFiles,
) -> Result<(), String> {
    let file_name = format!("{}.cube", prepared.lut.id);
    let destination = lut_directory.join(file_name);
    if destination.exists() {
        let existing = fs::canonicalize(&destination)
            .map_err(|error| format!("could not resolve managed LUT file: {error}"))?;
        if !existing.starts_with(lut_directory)
            || !existing.is_file()
            || fs::read_to_string(existing).map_err(|error| error.to_string())?
                != prepared.cube_text
        {
            return Err(format!(
                "managed LUT file already contains different content: {}",
                prepared.lut.relative_path
            ));
        }
        return Ok(());
    }

    let mut temporary = NamedTempFile::new_in(lut_directory)
        .map_err(|error| format!("could not prepare managed LUT file: {error}"))?;
    temporary
        .write_all(prepared.cube_text.as_bytes())
        .map_err(|error| format!("could not write managed LUT file: {error}"))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| format!("could not flush managed LUT file: {error}"))?;
    match temporary.persist_noclobber(&destination) {
        Ok(_) => {
            files.created.push(destination);
            Ok(())
        }
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = fs::canonicalize(&destination)
                .map_err(|error| format!("could not resolve managed LUT file: {error}"))?;
            if !existing.starts_with(lut_directory)
                || !existing.is_file()
                || fs::read_to_string(existing).map_err(|error| error.to_string())?
                    != prepared.cube_text
            {
                return Err(format!(
                    "managed LUT file already contains different content: {}",
                    prepared.lut.relative_path
                ));
            }
            Ok(())
        }
        Err(error) => Err(format!(
            "could not commit managed LUT file: {}",
            error.error
        )),
    }
}

fn qicut_openfilm_lut_urls(value: &str) -> Result<Vec<String>, String> {
    let mut urls = Vec::new();
    let mut cursor = 0;
    while cursor < value.len() {
        let rest = &value[cursor..];
        let leading = rest.len() - rest.trim_start().len();
        cursor += leading;
        if cursor == value.len() {
            break;
        }
        if !value[cursor..]
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
        {
            return Err("--of-lut must contain only ordered url(...) entries".to_owned());
        }
        cursor += 4;
        let content_start = cursor;
        let mut quote = None;
        let mut close = None;
        for (offset, character) in value[cursor..].char_indices() {
            if let Some(active) = quote {
                if character == active {
                    quote = None;
                }
            } else {
                match character {
                    '\'' | '"' => quote = Some(character),
                    '(' | '\\' => {
                        return Err(
                            "--of-lut URL entries cannot contain nested functions or escapes"
                                .to_owned(),
                        );
                    }
                    ')' => {
                        close = Some(cursor + offset);
                        break;
                    }
                    _ => {}
                }
            }
        }
        let Some(close) = close else {
            return Err("--of-lut contains an unterminated url(...) entry".to_owned());
        };
        let raw_url = value[content_start..close].trim();
        let url = if raw_url.starts_with('\'') || raw_url.starts_with('"') {
            let quote = raw_url.chars().next().unwrap_or_default();
            if raw_url.len() < 2 || !raw_url.ends_with(quote) {
                return Err("--of-lut contains an invalid quoted URL".to_owned());
            }
            &raw_url[quote.len_utf8()..raw_url.len() - quote.len_utf8()]
        } else {
            raw_url
        };
        if url.is_empty() || url.chars().any(char::is_whitespace) {
            return Err("--of-lut URL entries must have a non-empty local path".to_owned());
        }
        urls.push(url.to_owned());
        cursor = close + 1;
        if urls.len() > QICUT_OPENFILM_LUT_MAX_CHAIN {
            return Err(format!(
                "--of-lut exceeds the {QICUT_OPENFILM_LUT_MAX_CHAIN} entry limit"
            ));
        }
    }
    if urls.is_empty() {
        return Err("--of-lut does not contain any url(...) entries".to_owned());
    }
    Ok(urls)
}

fn qicut_openfilm_local_lut_path(url: &str) -> Result<PathBuf, String> {
    let path_part = url.split(['?', '#']).next().unwrap_or_default();
    if path_part.is_empty()
        || path_part.starts_with('/')
        || path_part.starts_with('\\')
        || path_part.contains(':')
        || path_part.contains('\\')
    {
        return Err("--of-lut accepts project-relative local files only".to_owned());
    }
    let mut decoded = Vec::with_capacity(path_part.len());
    let bytes = path_part.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes
                .get(index + 1)
                .and_then(|byte| qicut_openfilm_hex(*byte))
                .ok_or_else(|| "--of-lut contains an invalid percent escape".to_owned())?;
            let low = bytes
                .get(index + 2)
                .and_then(|byte| qicut_openfilm_hex(*byte))
                .ok_or_else(|| "--of-lut contains an invalid percent escape".to_owned())?;
            let byte = (high << 4) | low;
            if matches!(byte, b'/' | b'\\' | 0) {
                return Err("--of-lut encoded paths cannot contain separators or NUL".to_owned());
            }
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let decoded = String::from_utf8(decoded)
        .map_err(|_| "--of-lut URL path is not valid UTF-8".to_owned())?;
    let path = PathBuf::from(decoded);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err("--of-lut path must stay inside the project directory".to_owned());
    }
    if !matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "cube" | "ctf" | "clf"
    ) {
        return Err("--of-lut supports local .cube, .ctf, and .clf files".to_owned());
    }
    Ok(path)
}

fn qicut_openfilm_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

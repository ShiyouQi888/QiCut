//! Bake a clip's static color pipeline to a portable 65-cubed `.cube` table.

use std::{fs, path::Path, process::Stdio};

use qicut_core::QiCutProjectStore;
use qicut_project::{
    QiCutAnimatedProperty, QiCutClip, QiCutEffect, QiCutHueCurves, QiCutProject, QiCutTrackKind,
    qicut_color_adjust_acescct_luts, qicut_hue_curves_acescct_cube, qicut_rgb_curves_acescct_cube,
};
use tempfile::Builder;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

use super::{
    QiCutRenderEngine, QiCutRenderError, qicut_color_wheels_acescct_cube, qicut_color_wheels_cube,
    qicut_css_saturation_filter, qicut_decimal, qicut_escape_filter_option, qicut_filter_animation,
    qicut_filter_property_for_effect, qicut_geq_rgb_filter, qicut_hue_curves_cube,
    qicut_openfilm_filter_curve_cube, qicut_openfilm_filter_interpolate, qicut_parse_cube_lut,
    qicut_rgb_curves_cube,
};

const QICUT_COLOR_LUT_EDGE: usize = 65;
const QICUT_COLOR_LUT_BYTES_MAX: usize =
    QICUT_COLOR_LUT_EDGE * QICUT_COLOR_LUT_EDGE * QICUT_COLOR_LUT_EDGE * 3;
const QICUT_COLOR_LUT_STDERR_MAX_BYTES: usize = 64 * 1024;

impl QiCutRenderEngine {
    /// Bake one clip's content-independent color effects through the same FFmpeg filters used by
    /// QiCut's renderer. Spatial effects and animated color effects are rejected because a single
    /// 3D LUT cannot represent them faithfully.
    pub async fn export_clip_color_lut_text(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        clip_id: &str,
    ) -> Result<String, QiCutRenderError> {
        let (track_kind, clip) = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (track.kind, clip))
            })
            .ok_or_else(|| QiCutRenderError::ColorScopeClipNotFound(clip_id.to_owned()))?;
        if !matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err(QiCutRenderError::Media(
                "color LUT export requires a video or overlay clip".to_owned(),
            ));
        }
        let staging = Builder::new().prefix("QiCut-color-lut-bake-").tempdir()?;
        let filters = qicut_clip_color_lut_filters(store, project, clip, staging.path())?;
        let mut raw_input = Vec::with_capacity(QICUT_COLOR_LUT_BYTES_MAX);
        for blue in 0..QICUT_COLOR_LUT_EDGE {
            for green in 0..QICUT_COLOR_LUT_EDGE {
                for red in 0..QICUT_COLOR_LUT_EDGE {
                    raw_input.extend_from_slice(&[
                        qicut_color_lut_sample(red),
                        qicut_color_lut_sample(green),
                        qicut_color_lut_sample(blue),
                    ]);
                }
            }
        }

        let filter_graph = if filters.is_empty() {
            "format=gbrap,format=rgb24".to_owned()
        } else {
            format!("format=gbrap,{},format=rgb24", filters.join(","))
        };
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-threads", "1"])
            .args(["-f", "rawvideo", "-pixel_format", "rgb24", "-video_size"])
            .arg(format!("{}x{}", QICUT_COLOR_LUT_EDGE, QICUT_COLOR_LUT_EDGE))
            .args(["-framerate", "1", "-i", "pipe:0", "-vf"])
            .arg(filter_graph)
            .args([
                "-frames:v",
                "65",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn()?;
        let mut stdin = child.stdin.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg color LUT input pipe is unavailable".to_owned())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg color LUT output pipe is unavailable".to_owned())
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            QiCutRenderError::Media("FFmpeg color LUT diagnostic pipe is unavailable".to_owned())
        })?;

        let output = timeout(self.timeout, async {
            let mut output = Vec::with_capacity(QICUT_COLOR_LUT_BYTES_MAX);
            let mut stderr_output = Vec::new();
            let input_write = stdin.write_all(&raw_input);
            let mut bounded_stdout = stdout.take((QICUT_COLOR_LUT_BYTES_MAX + 1) as u64);
            let mut bounded_stderr = stderr.take(QICUT_COLOR_LUT_STDERR_MAX_BYTES as u64);
            let output_read = bounded_stdout.read_to_end(&mut output);
            let stderr_read = bounded_stderr.read_to_end(&mut stderr_output);
            let (input_result, output_result, stderr_result) =
                tokio::join!(input_write, output_read, stderr_read);
            input_result.map_err(QiCutRenderError::Io)?;
            output_result.map_err(QiCutRenderError::Io)?;
            stderr_result.map_err(QiCutRenderError::Io)?;
            let status = child.wait().await?;
            if !status.success() {
                return Err(QiCutRenderError::Media(format!(
                    "FFmpeg could not bake the clip color LUT: {}",
                    String::from_utf8_lossy(&stderr_output).trim()
                )));
            }
            if output.len() != QICUT_COLOR_LUT_BYTES_MAX {
                return Err(QiCutRenderError::Media(format!(
                    "FFmpeg color LUT bake returned {} RGB bytes; expected {}",
                    output.len(),
                    QICUT_COLOR_LUT_BYTES_MAX
                )));
            }
            Ok(output)
        })
        .await
        .map_err(|_| QiCutRenderError::Media("FFmpeg color LUT bake timed out".to_owned()))??;

        Ok(qicut_format_color_lut(clip_id, &output))
    }
}

fn qicut_clip_color_lut_filters(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    clip: &QiCutClip,
    staging_directory: &Path,
) -> Result<Vec<String>, QiCutRenderError> {
    let mut filters = Vec::new();
    let mut color_effect_seen = false;
    if !clip.visual.color_grade_layer_ids.is_empty() {
        return Err(qicut_color_lut_effect_error(
            clip,
            "shared project color grade layers cannot be baked into a clip-only LUT yet",
        ));
    }
    let acescct_working_space =
        super::qicut_visual_uses_acescct_working_space(&clip.visual, &project.color_grade_layers);
    let has_explicit_input_transform = super::qicut_visual_has_input_transform(&clip.visual);
    let has_explicit_output_transform = super::qicut_visual_has_output_transform(&clip.visual);
    let use_default_output_transform = acescct_working_space
        && !has_explicit_output_transform
        && project.color_management.output_transform_lut_id.is_none();

    if acescct_working_space && !has_explicit_input_transform {
        let profile = super::qicut_builtin_input_transform("rec709").ok_or_else(|| {
            qicut_color_lut_effect_error(clip, "built-in Rec.709 input transform is unavailable")
        })?;
        let cube = super::qicut_convert_ctf_lut_to_cube(profile.ctf, "ctf")
            .map_err(QiCutRenderError::Media)?;
        filters.push(qicut_staged_lut_filter(
            staging_directory,
            "QiCut-default-in-rec709",
            &cube,
            true,
        )?);
        color_effect_seen = true;
    }

    // QiCut applies source transforms before clip grading, independent of their stored effect
    // positions. Keep that ordering aligned with `qicut_visual_geometry`.
    for effect in &clip.visual.effects {
        if let QiCutEffect::ColorInputTransform { lut_id } = effect {
            filters.push(qicut_lut3d_filter(store, project, lut_id)?);
            color_effect_seen = true;
        }
    }

    if clip.visual.color_adjust != Default::default() {
        if acescct_working_space {
            let stages = qicut_color_adjust_acescct_luts(&clip.visual.color_adjust)
                .map_err(QiCutRenderError::Media)?;
            if let Some(cube) = stages.primary_cube {
                filters.push(qicut_staged_lut_filter(
                    staging_directory,
                    "basic-primary",
                    &cube,
                    false,
                )?);
            }
            if (stages.saturation - 1.0).abs() > f64::EPSILON {
                filters.push(qicut_css_saturation_filter(&qicut_decimal(
                    stages.saturation,
                )));
            }
            if let Some(cube) = stages.tone_cube {
                filters.push(qicut_staged_lut_filter(
                    staging_directory,
                    "basic-tone",
                    &cube,
                    false,
                )?);
            }
        } else {
            filters.extend(super::qicut_color_adjust_filters(&clip.visual.color_adjust));
        }
        color_effect_seen = true;
    }
    if *clip.visual.color_wheels != Default::default() {
        let wheels = &clip.visual.color_wheels;
        let wheel_values = [
            [
                wheels.shadows.red,
                wheels.shadows.green,
                wheels.shadows.blue,
                wheels.shadows.master,
            ],
            [
                wheels.midtones.red,
                wheels.midtones.green,
                wheels.midtones.blue,
                wheels.midtones.master,
            ],
            [
                wheels.highlights.red,
                wheels.highlights.green,
                wheels.highlights.blue,
                wheels.highlights.master,
            ],
        ];
        let cube = if acescct_working_space {
            qicut_color_wheels_acescct_cube(wheel_values)
        } else {
            qicut_color_wheels_cube(wheel_values)
        };
        filters.push(qicut_staged_lut_filter(
            staging_directory,
            "wheels",
            &cube,
            false,
        )?);
        color_effect_seen = true;
    }

    let mut ordered_effects = clip.visual.effects.iter().enumerate().collect::<Vec<_>>();
    if use_default_output_transform {
        ordered_effects.sort_by_key(|(_, effect)| !super::qicut_effect_is_acescct_grade(effect));
    }
    let mut default_output_transform_inserted = false;
    for (index, effect) in ordered_effects {
        if use_default_output_transform
            && !default_output_transform_inserted
            && !super::qicut_effect_is_acescct_grade(effect)
        {
            qicut_append_default_rec709_output_lut(staging_directory, clip, &mut filters)?;
            default_output_transform_inserted = true;
        }
        if matches!(effect, QiCutEffect::ColorInputTransform { .. }) {
            continue;
        }
        if let Some(property) = qicut_filter_property_for_effect(effect)
            && clip
                .animations
                .iter()
                .any(|track| track.property == property)
        {
            return Err(qicut_color_lut_effect_error(
                clip,
                "animated color filters cannot be baked into one static LUT",
            ));
        }

        let filter = match effect {
            QiCutEffect::Brightness { value } => {
                Some(format!("eq=brightness={}", qicut_decimal(*value)))
            }
            QiCutEffect::Contrast { value } => {
                Some(format!("eq=contrast={}", qicut_decimal(*value)))
            }
            QiCutEffect::Saturation { value } => {
                Some(format!("eq=saturation={}", qicut_decimal(*value)))
            }
            QiCutEffect::Gamma { value } => Some(format!("eq=gamma={}", qicut_decimal(*value))),
            QiCutEffect::Hue { degrees } => Some(format!("hue=h={}", qicut_decimal(*degrees))),
            QiCutEffect::FilterBrightness { factor } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterBrightness,
                &qicut_decimal(*factor),
            )),
            QiCutEffect::FilterContrast { factor } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterContrast,
                &qicut_decimal(*factor),
            )),
            QiCutEffect::FilterSaturation { factor } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterSaturation,
                &qicut_decimal(*factor),
            )),
            QiCutEffect::FilterGrayscale { amount } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterGrayscale,
                &qicut_decimal(*amount),
            )),
            QiCutEffect::FilterSepia { amount } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterSepia,
                &qicut_decimal(*amount),
            )),
            QiCutEffect::FilterInvert { amount } => Some(qicut_filter_animation(
                QiCutAnimatedProperty::FilterInvert,
                &qicut_decimal(*amount),
            )),
            QiCutEffect::RgbCurves {
                master,
                red,
                green,
                blue,
            } => {
                let cube = if acescct_working_space {
                    qicut_rgb_curves_acescct_cube(master, red, green, blue)
                } else {
                    qicut_rgb_curves_cube(master, red, green, blue)
                }
                .map_err(QiCutRenderError::Media)?;
                Some(qicut_staged_lut_filter(
                    staging_directory,
                    &format!("rgb-curves-{index}"),
                    &cube,
                    false,
                )?)
            }
            QiCutEffect::HueCurves { curves } if curves.as_ref() == &QiCutHueCurves::default() => {
                None
            }
            QiCutEffect::HueCurves { curves } => {
                let cube = if acescct_working_space {
                    qicut_hue_curves_acescct_cube(curves)
                } else {
                    qicut_hue_curves_cube(curves)
                }
                .map_err(QiCutRenderError::Media)?;
                Some(qicut_staged_lut_filter(
                    staging_directory,
                    &format!("hue-curves-{index}"),
                    &cube,
                    true,
                )?)
            }
            QiCutEffect::ColorMatch { slope, offset, .. } => {
                let channel = |input: &str, channel_index: usize| {
                    format!(
                        "clip({input}*{}+255*{},0,255)",
                        qicut_decimal(slope[channel_index]),
                        qicut_decimal(offset[channel_index]),
                    )
                };
                Some(qicut_geq_rgb_filter(
                    &channel("r(X,Y)", 0),
                    &channel("g(X,Y)", 1),
                    &channel("b(X,Y)", 2),
                ))
            }
            QiCutEffect::Lut3d { lut_id } | QiCutEffect::ColorOutputTransform { lut_id } => {
                Some(qicut_lut3d_filter(store, project, lut_id)?)
            }
            QiCutEffect::OpenFilmFilter {
                amount,
                matrix,
                saturation,
                curves,
                ..
            } => {
                let mut subfilters = Vec::new();
                if let Some(matrix) = matrix {
                    let matrix_component = |row: &[f64], diagonal: usize| {
                        let coefficient = |column: usize| {
                            let neutral = if column == diagonal { 1.0 } else { 0.0 };
                            qicut_decimal(qicut_openfilm_filter_interpolate(
                                neutral,
                                row[column],
                                *amount,
                            ))
                        };
                        format!(
                            "clip(r(X,Y)*{}+g(X,Y)*{}+b(X,Y)*{}+255*{},0,255)",
                            coefficient(0),
                            coefficient(1),
                            coefficient(2),
                            qicut_decimal(qicut_openfilm_filter_interpolate(0.0, row[3], *amount)),
                        )
                    };
                    subfilters.push(qicut_geq_rgb_filter(
                        &matrix_component(&matrix[0..4], 0),
                        &matrix_component(&matrix[4..8], 1),
                        &matrix_component(&matrix[8..12], 2),
                    ));
                }
                let saturation = qicut_openfilm_filter_interpolate(1.0, *saturation, *amount);
                if saturation != 1.0 {
                    subfilters.push(qicut_css_saturation_filter(&qicut_decimal(saturation)));
                }
                if let Some(curves) = curves {
                    let cube = qicut_openfilm_filter_curve_cube(curves, *amount);
                    subfilters.push(qicut_staged_lut_filter(
                        staging_directory,
                        &format!("openfilm-curves-{index}"),
                        &cube,
                        false,
                    )?);
                }
                if subfilters.is_empty() {
                    None
                } else {
                    Some(subfilters.join(","))
                }
            }
            QiCutEffect::ColorInputTransform { .. } => None,
            other => {
                return Err(qicut_color_lut_effect_error(
                    clip,
                    &format!("effect {other:?} is not a static color transform"),
                ));
            }
        };
        if let Some(filter) = filter {
            filters.push(filter);
            color_effect_seen = true;
        }
    }

    if use_default_output_transform && !default_output_transform_inserted {
        qicut_append_default_rec709_output_lut(staging_directory, clip, &mut filters)?;
        color_effect_seen = true;
    }

    if !color_effect_seen {
        return Err(qicut_color_lut_effect_error(
            clip,
            "the selected clip has no color grade to export",
        ));
    }
    Ok(filters)
}

fn qicut_append_default_rec709_output_lut(
    staging_directory: &Path,
    clip: &QiCutClip,
    filters: &mut Vec<String>,
) -> Result<(), QiCutRenderError> {
    let profile = super::qicut_builtin_output_transform("rec709").ok_or_else(|| {
        qicut_color_lut_effect_error(clip, "built-in Rec.709 output transform is unavailable")
    })?;
    let cube = super::qicut_convert_ctf_lut_to_cube(profile.ctf, "ctf")
        .map_err(QiCutRenderError::Media)?;
    filters.push(qicut_staged_lut_filter(
        staging_directory,
        "QiCut-default-out-rec709",
        &cube,
        true,
    )?);
    Ok(())
}

fn qicut_lut3d_filter(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    lut_id: &str,
) -> Result<String, QiCutRenderError> {
    let lut = project
        .luts
        .iter()
        .find(|lut| lut.id == lut_id)
        .ok_or_else(|| QiCutRenderError::AssetNotFound(lut_id.to_owned()))?;
    let path = store.resolve_asset_path(&lut.relative_path)?;
    let cube = fs::read_to_string(&path).map_err(QiCutRenderError::Io)?;
    let metadata = qicut_parse_cube_lut(&cube).map_err(QiCutRenderError::Media)?;
    if metadata.size != lut.size {
        return Err(QiCutRenderError::Media(format!(
            "3D LUT {lut_id} changed after it was imported"
        )));
    }
    Ok(format!(
        "lut3d=file='{}':interp=tetrahedral",
        qicut_escape_filter_option(&path.to_string_lossy())
    ))
}

fn qicut_staged_lut_filter(
    staging_directory: &Path,
    file_stem: &str,
    cube: &str,
    is_3d: bool,
) -> Result<String, QiCutRenderError> {
    let path = staging_directory.join(format!("{file_stem}.cube"));
    fs::write(&path, cube).map_err(QiCutRenderError::Io)?;
    let (filter, interpolation) = if is_3d {
        ("lut3d", "tetrahedral")
    } else {
        ("lut1d", "linear")
    };
    Ok(format!(
        "{filter}=file='{}':interp={interpolation}",
        qicut_escape_filter_option(&path.to_string_lossy())
    ))
}

fn qicut_color_lut_sample(index: usize) -> u8 {
    ((index * 255 + (QICUT_COLOR_LUT_EDGE - 1) / 2) / (QICUT_COLOR_LUT_EDGE - 1)) as u8
}

fn qicut_format_color_lut(clip_id: &str, rgb: &[u8]) -> String {
    let mut title = String::with_capacity(clip_id.len());
    for character in clip_id.chars().take(96) {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            title.push(character);
        } else {
            title.push('_');
        }
    }
    let mut cube = String::with_capacity(rgb.len() * 12);
    cube.push_str(&format!(
        "TITLE \"QiCut static grade {title}\"\nLUT_3D_SIZE {QICUT_COLOR_LUT_EDGE}\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n"
    ));
    for sample in rgb.as_chunks::<3>().0 {
        cube.push_str(&format!(
            "{:.9} {:.9} {:.9}\n",
            f64::from(sample[0]) / 255.0,
            f64::from(sample[1]) / 255.0,
            f64::from(sample[2]) / 255.0
        ));
    }
    cube
}

fn qicut_color_lut_effect_error(clip: &QiCutClip, message: &str) -> QiCutRenderError {
    QiCutRenderError::InvalidEffect {
        clip_id: clip.id.clone(),
        message: format!("color LUT export: {message}"),
    }
}

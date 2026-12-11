//! Animated GIF exports built directly from the shared QiCut sequence render graph.

use std::process::Stdio;

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use serde::{Deserialize, Serialize};
use tempfile::Builder;
use tokio::{process::Command, time::timeout};

use super::{
    QiCutRenderEngine, QiCutRenderError, QiCutRenderOptions, qicut_prepare_filter_graph,
    qicut_process_error, qicut_render_range_input_is_valid, qicut_seconds,
};

const QICUT_GIF_DEFAULT_WIDTH: f64 = 640.0;
const QICUT_GIF_MIN_WIDTH: f64 = 64.0;
const QICUT_GIF_MAX_WIDTH: f64 = 1920.0;
const QICUT_GIF_DEFAULT_FPS: f64 = 15.0;
const QICUT_GIF_MAX_FPS: f64 = 50.0;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutGifFill {
    #[default]
    Contain,
    Cover,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct QiCutGifExportOptions {
    /// Optional delivery ratio such as 16:9; defaults to native sequence framing.
    pub frame: Option<String>,
    /// Fit the sequence inside the frame or fill and crop it.
    pub fill: QiCutGifFill,
    /// Requested long edge in pixels. OpenFilm defaults to 640.
    pub width: Option<f64>,
    /// Output frames per second. OpenFilm defaults to 15.
    pub fps: Option<f64>,
    /// Inclusive timeline range start in microseconds; requires to_us.
    pub from_us: Option<u64>,
    /// Exclusive timeline range end in microseconds; requires from_us.
    pub to_us: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutGifExportResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub start_us: u64,
    pub duration_us: u64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frame: String,
    pub fill: QiCutGifFill,
    pub loop_count: u32,
}

impl QiCutRenderEngine {
    pub async fn export_sequence_gif(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        options: QiCutGifExportOptions,
    ) -> Result<QiCutGifExportResult, QiCutRenderError> {
        if !qicut_valid_gif_output(output_relative_path) {
            return Err(QiCutRenderError::InvalidGifOutput);
        }
        if !qicut_render_range_input_is_valid(options.from_us, options.to_us) {
            return Err(QiCutRenderError::InvalidRenderRange);
        }
        let width = options.width.unwrap_or(QICUT_GIF_DEFAULT_WIDTH);
        if !width.is_finite() || !(QICUT_GIF_MIN_WIDTH..=QICUT_GIF_MAX_WIDTH).contains(&width) {
            return Err(QiCutRenderError::InvalidGifWidth);
        }
        let fps = options.fps.unwrap_or(QICUT_GIF_DEFAULT_FPS);
        if !fps.is_finite() || !(1.0..=QICUT_GIF_MAX_FPS).contains(&fps) {
            return Err(QiCutRenderError::InvalidGifFrameRate);
        }

        let plan = self
            .qicut_build_plan(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    from_us: options.from_us,
                    to_us: options.to_us,
                    ..QiCutRenderOptions::default()
                },
                false,
            )
            .await?;
        let source_ratio = f64::from(plan.output_width) / f64::from(plan.output_height.max(1));
        let (frame_name, frame_ratio) =
            qicut_gif_frame_ratio(options.frame.as_deref(), source_ratio)?;
        let (output_width, output_height) = qicut_gif_dimensions(width, frame_ratio)?;
        let frame_filter = qicut_gif_frame_filter(
            plan.output_width,
            plan.output_height,
            output_width,
            output_height,
            frame_ratio,
            options.fill,
            frame_name == "native",
        )?;
        let output = store.resolve_export_path(output_relative_path)?;
        if output.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(output.display().to_string()));
        }
        let output_parent = output.parent().ok_or(QiCutRenderError::InvalidGifOutput)?;
        let output_temp = Builder::new()
            .prefix("QiCut-gif-export-")
            .suffix(".gif")
            .tempfile_in(output_parent)?
            .into_temp_path();
        let graph = format!(
            "{};[vout]fps={fps},{frame_filter},split[qicut_gif_source][qicut_gif_palette_source];[qicut_gif_palette_source]palettegen=stats_mode=diff[qicut_gif_palette];[qicut_gif_source][qicut_gif_palette]paletteuse=dither=sierra2_4a:diff_mode=rectangle[qicut_gif]",
            plan.video_filter_graph.trim_end_matches(';'),
        );
        let (caption_files, filter_file) =
            qicut_prepare_filter_graph(&plan.caption_ass, graph, output_parent)?;

        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(&plan.input_args)
            .arg("-filter_complex_script")
            .arg(filter_file.path())
            .args(["-map", "[qicut_gif]", "-an", "-t"])
            .arg(qicut_seconds(plan.render_duration_us))
            .args(["-loop", "0", "-f", "gif"]);
        if !caption_files.is_empty() {
            command.current_dir(std::env::temp_dir());
        }
        let output_result = timeout(self.timeout, {
            command
                .arg(&output_temp)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .output()
        })
        .await
        .map_err(|_| QiCutRenderError::Timeout {
            timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
        })??;
        if !output_result.status.success() {
            return Err(qicut_process_error(
                output_result.status,
                &output_result.stderr,
            ));
        }
        if std::fs::metadata(&output_temp)?.len() == 0 {
            return Err(QiCutRenderError::Media(
                "FFmpeg produced an empty GIF".to_owned(),
            ));
        }
        if overwrite {
            output_temp
                .persist(&output)
                .map_err(|error| QiCutRenderError::Io(error.error))?;
        } else {
            output_temp.persist_noclobber(&output).map_err(|error| {
                if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    QiCutRenderError::OutputExists(output.display().to_string())
                } else {
                    QiCutRenderError::Io(error.error)
                }
            })?;
        }

        Ok(QiCutGifExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id,
            output_relative_path: output_relative_path.to_owned(),
            start_us: plan.render_start_us,
            duration_us: plan.render_duration_us,
            width: output_width,
            height: output_height,
            fps,
            frame: frame_name.to_owned(),
            fill: options.fill,
            loop_count: 0,
        })
    }
}

fn qicut_valid_gif_output(output_relative_path: &str) -> bool {
    output_relative_path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("gif"))
}

fn qicut_gif_frame_ratio(
    frame: Option<&str>,
    native_ratio: f64,
) -> Result<(&str, f64), QiCutRenderError> {
    let Some(frame) = frame.filter(|frame| *frame != "native") else {
        return Ok(("native", native_ratio));
    };
    let Some((width, height)) = frame.split_once(':') else {
        return Err(QiCutRenderError::InvalidGifFrame);
    };
    if frame.matches(':').count() != 1 {
        return Err(QiCutRenderError::InvalidGifFrame);
    }
    let Some(width) = qicut_gif_ratio_component(width) else {
        return Err(QiCutRenderError::InvalidGifFrame);
    };
    let Some(height) = qicut_gif_ratio_component(height) else {
        return Err(QiCutRenderError::InvalidGifFrame);
    };
    let ratio = width / height;
    if !(0.25..=4.0).contains(&ratio) {
        return Err(QiCutRenderError::InvalidGifFrame);
    }
    Ok((frame, ratio))
}

fn qicut_gif_ratio_component(value: &str) -> Option<f64> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let valid_integer =
        !whole.is_empty() && whole.len() <= 4 && whole.bytes().all(|byte| byte.is_ascii_digit());
    let valid_fraction = if value.contains('.') {
        !fraction.is_empty()
            && fraction.len() <= 3
            && fraction.bytes().all(|byte| byte.is_ascii_digit())
    } else {
        true
    };
    if !valid_integer || !valid_fraction {
        return None;
    }
    value.parse::<f64>().ok().filter(|number| *number > 0.0)
}

fn qicut_gif_dimensions(
    requested_long_edge: f64,
    ratio: f64,
) -> Result<(u32, u32), QiCutRenderError> {
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(QiCutRenderError::InvalidGifFrame);
    }
    if ratio >= 1.0 {
        Ok((
            qicut_even_gif_dimension(requested_long_edge),
            qicut_even_gif_dimension(requested_long_edge / ratio),
        ))
    } else {
        Ok((
            qicut_even_gif_dimension(requested_long_edge * ratio),
            qicut_even_gif_dimension(requested_long_edge),
        ))
    }
}

fn qicut_even_gif_dimension(value: f64) -> u32 {
    ((value / 2.0).round() * 2.0).clamp(2.0, f64::from(u32::MAX)) as u32
}

fn qicut_gif_frame_filter(
    source_width: u32,
    source_height: u32,
    output_width: u32,
    output_height: u32,
    frame_ratio: f64,
    fill: QiCutGifFill,
    native_frame: bool,
) -> Result<String, QiCutRenderError> {
    if source_width == 0 || source_height == 0 {
        return Err(QiCutRenderError::VideoDimensionsMissing(
            "sequence".to_owned(),
        ));
    }
    let source_ratio = f64::from(source_width) / f64::from(source_height);
    let output_ratio = f64::from(output_width) / f64::from(output_height);
    if native_frame || (source_ratio - output_ratio).abs() < 0.01 {
        return Ok(format!(
            "scale={output_width}:{output_height}:flags=lanczos"
        ));
    }

    let (box_width, box_height) =
        if f64::from(source_width) / frame_ratio >= f64::from(source_height) {
            (
                f64::from(source_width),
                f64::from(source_width) / frame_ratio,
            )
        } else {
            (
                f64::from(source_height) * frame_ratio,
                f64::from(source_height),
            )
        };
    let box_width = qicut_even_gif_dimension(box_width);
    let box_height = qicut_even_gif_dimension(box_height);
    let frame_scale = match fill {
        QiCutGifFill::Contain => (f64::from(box_width) / f64::from(source_width))
            .min(f64::from(box_height) / f64::from(source_height)),
        QiCutGifFill::Cover => (f64::from(box_width) / f64::from(source_width))
            .max(f64::from(box_height) / f64::from(source_height)),
    };
    let scale = f64::from(output_width) / f64::from(box_width) * frame_scale;
    let scaled_width = (f64::from(source_width) * scale).round().max(2.0) as u32;
    let scaled_height = (f64::from(source_height) * scale).round().max(2.0) as u32;

    match fill {
        QiCutGifFill::Contain => {
            let scaled_width = scaled_width.min(output_width);
            let scaled_height = scaled_height.min(output_height);
            Ok(format!(
                "scale={scaled_width}:{scaled_height}:flags=lanczos,pad={output_width}:{output_height}:(ow-iw)/2:(oh-ih)/2:color=black"
            ))
        }
        QiCutGifFill::Cover => {
            let scaled_width = scaled_width.max(output_width);
            let scaled_height = scaled_height.max(output_height);
            Ok(format!(
                "scale={scaled_width}:{scaled_height}:flags=lanczos,crop={output_width}:{output_height}"
            ))
        }
    }
}

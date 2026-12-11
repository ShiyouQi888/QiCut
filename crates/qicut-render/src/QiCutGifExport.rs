//! Animated GIF exports built directly from the shared QiCut sequence render graph.

use std::process::Stdio;

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use serde::{Deserialize, Serialize};
use tempfile::Builder;
use tokio::{process::Command, time::timeout};

use super::{
    QiCutFrameFill, QiCutRenderEngine, QiCutRenderError, QiCutRenderOptions,
    qicut_delivery_frame_filter, qicut_delivery_long_edge_dimensions, qicut_parse_delivery_frame,
    qicut_prepare_filter_graph, qicut_process_error, qicut_render_range_input_is_valid,
    qicut_seconds,
};

const QICUT_GIF_DEFAULT_WIDTH: f64 = 640.0;
const QICUT_GIF_MIN_WIDTH: f64 = 64.0;
const QICUT_GIF_MAX_WIDTH: f64 = 1920.0;
const QICUT_GIF_DEFAULT_FPS: f64 = 15.0;
const QICUT_GIF_MAX_FPS: f64 = 50.0;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct QiCutGifExportOptions {
    /// Optional delivery ratio such as 16:9; defaults to native sequence framing.
    pub frame: Option<String>,
    /// Fit the sequence inside the frame or fill and crop it.
    pub fill: QiCutFrameFill,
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
    pub fill: QiCutFrameFill,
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
            qicut_parse_delivery_frame(options.frame.as_deref(), source_ratio)?;
        let (output_width, output_height) =
            qicut_delivery_long_edge_dimensions(width, frame_ratio)?;
        let frame_filter = qicut_delivery_frame_filter(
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

//! Atomic full-quality PNG/JPEG still exports from the shared QiCut timeline graph.

use std::process::Stdio;

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use serde::{Deserialize, Serialize};
use tempfile::Builder;
use tokio::{process::Command, time::timeout};

use super::{
    QiCutFrameFill, QiCutRenderEngine, QiCutRenderError, QiCutRenderOptions,
    QiCutRenderPassOptions, qicut_delivery_frame_filter, qicut_delivery_short_edge_dimensions,
    qicut_parse_delivery_frame, qicut_process_error,
};

const QICUT_STILL_MIN_SHORT_EDGE: f64 = 64.0;
const QICUT_STILL_MAX_SHORT_EDGE: f64 = 4096.0;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutStillFormat {
    Png,
    Jpg,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct QiCutStillExportOptions {
    /// Requested microsecond in the sequence; defaults to its midpoint.
    pub at_us: Option<u64>,
    /// Requested short edge in pixels (64-4096); defaults to the frame's native short edge.
    pub short_edge: Option<f64>,
    /// Optional delivery ratio such as 16:9; defaults to the sequence aspect ratio.
    pub frame: Option<String>,
    /// Fit with centered bars or crop to fill.
    pub fill: QiCutFrameFill,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutStillExportResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_path: String,
    pub at_us: u64,
    pub width: u32,
    pub height: u32,
    pub frame: String,
    pub fill: QiCutFrameFill,
    pub format: QiCutStillFormat,
}

impl QiCutRenderEngine {
    pub async fn export_sequence_still(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        options: QiCutStillExportOptions,
    ) -> Result<QiCutStillExportResult, QiCutRenderError> {
        let format =
            qicut_still_format(output_relative_path).ok_or(QiCutRenderError::InvalidStillOutput)?;
        if options.short_edge.is_some_and(|edge| {
            !edge.is_finite()
                || !(QICUT_STILL_MIN_SHORT_EDGE..=QICUT_STILL_MAX_SHORT_EDGE).contains(&edge)
        }) {
            return Err(QiCutRenderError::InvalidStillShortEdge);
        }
        let plan = self
            .qicut_build_plan(
                store,
                project,
                sequence_id,
                QiCutRenderOptions::default(),
                false,
            )
            .await?;
        if plan.duration_us == 0 {
            return Err(QiCutRenderError::EmptySequence);
        }
        let at_us = options.at_us.unwrap_or_else(|| {
            plan.render_start_us
                .saturating_add(plan.render_duration_us / 2)
        });
        if at_us >= plan.duration_us {
            return Err(QiCutRenderError::PreviewOutOfRange {
                requested_us: at_us,
                duration_us: plan.duration_us,
            });
        }
        let source_ratio = f64::from(plan.output_width) / f64::from(plan.output_height.max(1));
        let (frame_name, frame_ratio) =
            qicut_parse_delivery_frame(options.frame.as_deref(), source_ratio)?;
        let (width, height) = qicut_delivery_short_edge_dimensions(
            plan.output_width,
            plan.output_height,
            frame_ratio,
            options.short_edge,
        )?;
        let frame_filter = qicut_delivery_frame_filter(
            plan.output_width,
            plan.output_height,
            width,
            height,
            frame_ratio,
            options.fill,
            frame_name == "native",
        )?;

        let output = store.resolve_export_path(output_relative_path)?;
        if output.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(output.display().to_string()));
        }
        let output_parent = output
            .parent()
            .ok_or(QiCutRenderError::InvalidStillOutput)?;
        let frame_source = Builder::new()
            .prefix("QiCut-still-frame-")
            .suffix(".png")
            .tempfile_in(output_parent)?
            .into_temp_path();
        let frame_source_path = frame_source.to_path_buf();
        self.qicut_run_internal(
            &plan,
            &frame_source_path,
            true,
            Some(at_us),
            None,
            QiCutRenderPassOptions {
                video_only: true,
                progress_range: (0, 100),
                frame_limit: Some(1),
            },
        )
        .await?;

        let output_temp = Builder::new()
            .prefix("QiCut-still-export-")
            .suffix(match format {
                QiCutStillFormat::Png => ".png",
                QiCutStillFormat::Jpg => ".jpg",
            })
            .tempfile_in(output_parent)?
            .into_temp_path();
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&frame_source_path)
            .args(["-vf"])
            .arg(&frame_filter)
            .args(["-frames:v", "1"]);
        match format {
            QiCutStillFormat::Png => {
                command.args(["-c:v", "png", "-f", "image2"]);
            }
            QiCutStillFormat::Jpg => {
                command.args(["-c:v", "mjpeg", "-q:v", "2", "-f", "image2"]);
            }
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
                "FFmpeg produced an empty still image".to_owned(),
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

        Ok(QiCutStillExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id,
            output_relative_path: output_relative_path.to_owned(),
            at_us,
            width,
            height,
            frame: frame_name,
            fill: options.fill,
            format,
        })
    }
}

fn qicut_still_format(output_relative_path: &str) -> Option<QiCutStillFormat> {
    match output_relative_path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => Some(QiCutStillFormat::Png),
        Some("jpg") => Some(QiCutStillFormat::Jpg),
        _ => None,
    }
}

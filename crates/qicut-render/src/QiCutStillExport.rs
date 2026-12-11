//! Atomic full-quality PNG/JPEG still exports from the shared QiCut timeline graph.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::copy,
    path::{Path, PathBuf},
    process::Stdio,
};

use qicut_core::QiCutProjectStore;
use qicut_project::{
    QiCutProject, QiCutSequence, QiCutTrackKind, qicut_timeline_marker_position_us,
};
use serde::{Deserialize, Serialize};
use tempfile::{Builder, TempPath};
use tokio::{process::Command, time::timeout};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    QiCutFrameFill, QiCutRenderEngine, QiCutRenderError, QiCutRenderOptions,
    QiCutRenderPassOptions, QiCutRenderPlan, qicut_delivery_frame_filter,
    qicut_delivery_short_edge_dimensions, qicut_parse_delivery_frame, qicut_process_error,
    qicut_still_documents,
};

const QICUT_STILL_MIN_SHORT_EDGE: f64 = 64.0;
const QICUT_STILL_MAX_SHORT_EDGE: f64 = 4096.0;
const QICUT_STILL_BATCH_MAX_MOMENTS: usize = 500;
const QICUT_STILL_DEFAULT_SCENE_LIMIT: usize = 120;
const QICUT_STILL_SCENE_DEDUP_WINDOW_US: u64 = 400_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutStillMomentSuggestionSource {
    Scenes,
    Markers,
    EverySeconds(u8),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutStillFormat {
    #[default]
    Png,
    Jpg,
}

impl QiCutStillFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutStillSetDelivery {
    #[default]
    Zip,
    Files,
    Pdf,
    Pptx,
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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutStillBatchExportOptions {
    /// Explicit sequence timestamps; an empty list selects scene midpoints automatically.
    pub at_us: Vec<u64>,
    pub short_edge: Option<f64>,
    pub frame: Option<String>,
    pub fill: QiCutFrameFill,
    pub format: QiCutStillFormat,
    pub delivery: QiCutStillSetDelivery,
}

impl Default for QiCutStillBatchExportOptions {
    fn default() -> Self {
        Self {
            at_us: Vec::new(),
            short_edge: None,
            frame: None,
            fill: QiCutFrameFill::Contain,
            format: QiCutStillFormat::Png,
            delivery: QiCutStillSetDelivery::Zip,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutStillBatchExportResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub output_relative_paths: Vec<String>,
    pub at_us: Vec<u64>,
    pub width: u32,
    pub height: u32,
    pub frame: String,
    pub fill: QiCutFrameFill,
    pub format: QiCutStillFormat,
    pub delivery: QiCutStillSetDelivery,
}

#[derive(Clone, Debug)]
struct QiCutStillFrameGeometry {
    width: u32,
    height: u32,
    frame: String,
    filter: String,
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
        qicut_validate_still_short_edge(options.short_edge)?;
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
        let geometry = qicut_still_frame_geometry(&plan, &options)?;
        let output = store.resolve_export_path(output_relative_path)?;
        if output.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(output.display().to_string()));
        }
        let output_parent = output
            .parent()
            .ok_or(QiCutRenderError::InvalidStillOutput)?;
        let output_temp = qicut_temp_still(output_parent, format).map_err(QiCutRenderError::Io)?;
        self.qicut_render_still_to_path(&plan, &output_temp, at_us, format, &geometry)
            .await?;
        qicut_commit_still(output_temp, &output, overwrite)?;

        Ok(QiCutStillExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id,
            output_relative_path: output_relative_path.to_owned(),
            at_us,
            width: geometry.width,
            height: geometry.height,
            frame: geometry.frame,
            fill: options.fill,
            format,
        })
    }

    pub async fn export_sequence_stills(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_name: &str,
        options: QiCutStillBatchExportOptions,
    ) -> Result<QiCutStillBatchExportResult, QiCutRenderError> {
        if !qicut_still_batch_name_is_valid(output_name) {
            return Err(QiCutRenderError::InvalidStillBatchName);
        }
        if matches!(
            options.delivery,
            QiCutStillSetDelivery::Pdf | QiCutStillSetDelivery::Pptx
        ) && options.at_us.len() > 200
        {
            return Err(QiCutRenderError::InvalidStillDocumentCount);
        }
        if options.at_us.len() > QICUT_STILL_BATCH_MAX_MOMENTS {
            return Err(QiCutRenderError::InvalidStillBatchCount);
        }
        qicut_validate_still_short_edge(options.short_edge)?;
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
        let at_us = qicut_clean_still_moments(&plan, &options.at_us);
        if at_us.is_empty() {
            return Err(QiCutRenderError::EmptySequence);
        }
        let geometry = qicut_still_frame_geometry(
            &plan,
            &QiCutStillExportOptions {
                at_us: None,
                short_edge: options.short_edge,
                frame: options.frame.clone(),
                fill: options.fill,
            },
        )?;
        let document_format = matches!(
            options.delivery,
            QiCutStillSetDelivery::Pdf | QiCutStillSetDelivery::Pptx
        );
        let render_format = if document_format {
            QiCutStillFormat::Jpg
        } else {
            options.format
        };
        let extension = render_format.extension();
        let output_relative_paths = match options.delivery {
            QiCutStillSetDelivery::Zip => vec![format!("exports/{output_name}.zip")],
            QiCutStillSetDelivery::Files => (1..=at_us.len())
                .map(|index| format!("exports/{output_name}-{index:03}.{extension}"))
                .collect(),
            QiCutStillSetDelivery::Pdf => vec![format!("exports/{output_name}.pdf")],
            QiCutStillSetDelivery::Pptx => vec![format!("exports/{output_name}.pptx")],
        };
        let output_paths: Vec<PathBuf> = output_relative_paths
            .iter()
            .map(|path| store.resolve_export_path(path))
            .collect::<Result<_, _>>()?;
        if let Some(existing) = output_paths.iter().find(|path| path.exists()) {
            return Err(QiCutRenderError::OutputExists(
                existing.display().to_string(),
            ));
        }
        let output_parent = output_paths
            .first()
            .and_then(|path| path.parent())
            .ok_or(QiCutRenderError::InvalidStillBatchName)?;

        let mut staged_stills = Vec::with_capacity(at_us.len());
        for &moment_us in &at_us {
            let output_temp = qicut_temp_still(output_parent, render_format)?;
            self.qicut_render_still_to_path(
                &plan,
                &output_temp,
                moment_us,
                render_format,
                &geometry,
            )
            .await?;
            staged_stills.push(output_temp);
        }

        match options.delivery {
            QiCutStillSetDelivery::Zip => {
                let archive_temp = Builder::new()
                    .prefix("QiCut-still-set-")
                    .suffix(".zip")
                    .tempfile_in(output_parent)?;
                let archive_path = archive_temp.path().to_path_buf();
                {
                    let file = archive_temp.reopen()?;
                    let mut archive = ZipWriter::new(file);
                    let entry_options =
                        SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
                    for (index, still) in staged_stills.iter().enumerate() {
                        let entry_name = format!("{:03}.{extension}", index + 1);
                        archive
                            .start_file(&entry_name, entry_options)
                            .map_err(|error| QiCutRenderError::StillArchive(error.to_string()))?;
                        let mut source = File::open(still)?;
                        copy(&mut source, &mut archive)?;
                    }
                    archive
                        .finish()
                        .map_err(|error| QiCutRenderError::StillArchive(error.to_string()))?;
                }
                if fs::metadata(&archive_path)?.len() == 0 {
                    return Err(QiCutRenderError::StillArchive(
                        "ZIP writer produced an empty archive".to_owned(),
                    ));
                }
                let archive_temp = archive_temp.into_temp_path();
                qicut_commit_still(archive_temp, &output_paths[0], false)?;
            }
            QiCutStillSetDelivery::Files => {
                let mut committed = Vec::with_capacity(staged_stills.len());
                for (staged, destination) in staged_stills.into_iter().zip(&output_paths) {
                    if let Err(error) = staged.persist_noclobber(destination) {
                        let commit_error =
                            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                                QiCutRenderError::OutputExists(destination.display().to_string())
                            } else {
                                QiCutRenderError::Io(error.error)
                            };
                        let rollback_errors: Vec<String> = committed
                            .iter()
                            .filter_map(|path: &PathBuf| {
                                fs::remove_file(path)
                                    .err()
                                    .map(|error| format!("{}: {error}", path.display()))
                            })
                            .collect();
                        if rollback_errors.is_empty() {
                            return Err(commit_error);
                        }
                        return Err(QiCutRenderError::Media(format!(
                            "still set commit failed ({commit_error}); rollback failed for {}",
                            rollback_errors.join(", ")
                        )));
                    }
                    committed.push(destination.clone());
                }
            }
            QiCutStillSetDelivery::Pdf | QiCutStillSetDelivery::Pptx => {
                let document_temp = Builder::new()
                    .prefix("QiCut-slide-export-")
                    .suffix(if options.delivery == QiCutStillSetDelivery::Pdf {
                        ".pdf"
                    } else {
                        ".pptx"
                    })
                    .tempfile_in(output_parent)?
                    .into_temp_path();
                let document_pages: Vec<(PathBuf, u64)> = staged_stills
                    .iter()
                    .zip(&at_us)
                    .map(|(path, &moment)| (path.to_path_buf(), moment))
                    .collect();
                match options.delivery {
                    QiCutStillSetDelivery::Pdf => qicut_still_documents::qicut_write_pdf(
                        &document_temp,
                        &document_pages,
                        geometry.width,
                        geometry.height,
                        output_name,
                    )?,
                    QiCutStillSetDelivery::Pptx => qicut_still_documents::qicut_write_pptx(
                        &document_temp,
                        &document_pages,
                        geometry.width,
                        geometry.height,
                        output_name,
                    )?,
                    QiCutStillSetDelivery::Zip | QiCutStillSetDelivery::Files => unreachable!(),
                }
                if fs::metadata(&document_temp)?.len() == 0 {
                    return Err(QiCutRenderError::StillArchive(
                        "slide document writer produced an empty file".to_owned(),
                    ));
                }
                qicut_commit_still(document_temp, &output_paths[0], false)?;
            }
        }

        Ok(QiCutStillBatchExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id,
            output_relative_paths,
            at_us,
            width: geometry.width,
            height: geometry.height,
            frame: geometry.frame,
            fill: options.fill,
            format: render_format,
            delivery: options.delivery,
        })
    }

    async fn qicut_render_still_to_path(
        &self,
        plan: &QiCutRenderPlan,
        output_path: &Path,
        at_us: u64,
        format: QiCutStillFormat,
        geometry: &QiCutStillFrameGeometry,
    ) -> Result<(), QiCutRenderError> {
        let output_parent = output_path
            .parent()
            .ok_or(QiCutRenderError::InvalidStillOutput)?;
        let frame_source = Builder::new()
            .prefix("QiCut-still-frame-")
            .suffix(".png")
            .tempfile_in(output_parent)?
            .into_temp_path();
        let frame_source_path = frame_source.to_path_buf();
        self.qicut_run_internal(
            plan,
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

        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&frame_source_path)
            .args(["-vf"])
            .arg(&geometry.filter)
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
                .arg(output_path)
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
        if fs::metadata(output_path)?.len() == 0 {
            return Err(QiCutRenderError::Media(
                "FFmpeg produced an empty still image".to_owned(),
            ));
        }
        Ok(())
    }
}

fn qicut_still_frame_geometry(
    plan: &QiCutRenderPlan,
    options: &QiCutStillExportOptions,
) -> Result<QiCutStillFrameGeometry, QiCutRenderError> {
    let source_ratio = f64::from(plan.output_width) / f64::from(plan.output_height.max(1));
    let (frame, frame_ratio) = qicut_parse_delivery_frame(options.frame.as_deref(), source_ratio)?;
    let (width, height) = qicut_delivery_short_edge_dimensions(
        plan.output_width,
        plan.output_height,
        frame_ratio,
        options.short_edge,
    )?;
    let filter = qicut_delivery_frame_filter(
        plan.output_width,
        plan.output_height,
        width,
        height,
        frame_ratio,
        options.fill,
        frame == "native",
    )?;
    Ok(QiCutStillFrameGeometry {
        width,
        height,
        frame,
        filter,
    })
}

fn qicut_temp_still(parent: &Path, format: QiCutStillFormat) -> Result<TempPath, std::io::Error> {
    Builder::new()
        .prefix("QiCut-still-export-")
        .suffix(&format!(".{}", format.extension()))
        .tempfile_in(parent)
        .map(tempfile::NamedTempFile::into_temp_path)
}

fn qicut_commit_still(
    output_temp: TempPath,
    output: &Path,
    overwrite: bool,
) -> Result<(), QiCutRenderError> {
    if overwrite {
        output_temp
            .persist(output)
            .map_err(|error| QiCutRenderError::Io(error.error))?;
    } else {
        output_temp.persist_noclobber(output).map_err(|error| {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                QiCutRenderError::OutputExists(output.display().to_string())
            } else {
                QiCutRenderError::Io(error.error)
            }
        })?;
    }
    Ok(())
}

fn qicut_validate_still_short_edge(short_edge: Option<f64>) -> Result<(), QiCutRenderError> {
    if short_edge.is_some_and(|edge| {
        !edge.is_finite()
            || !(QICUT_STILL_MIN_SHORT_EDGE..=QICUT_STILL_MAX_SHORT_EDGE).contains(&edge)
    }) {
        return Err(QiCutRenderError::InvalidStillShortEdge);
    }
    Ok(())
}

fn qicut_clean_still_moments(plan: &QiCutRenderPlan, requested: &[u64]) -> Vec<u64> {
    qicut_normalize_still_moments(
        &plan.sequence,
        plan.duration_us,
        requested,
        QICUT_STILL_BATCH_MAX_MOMENTS,
    )
}

/// Clamp, align, sort, and deduplicate still moments on a sequence's rational frame grid.
pub fn qicut_normalize_still_moments(
    sequence: &QiCutSequence,
    duration_us: u64,
    requested: &[u64],
    max_moments: usize,
) -> Vec<u64> {
    if duration_us == 0 || max_moments == 0 {
        return Vec::new();
    }
    let max_moments = max_moments.min(QICUT_STILL_BATCH_MAX_MOMENTS);
    let raw = if requested.is_empty() {
        qicut_still_scene_middles(sequence, duration_us)
    } else {
        requested
            .iter()
            .take(QICUT_STILL_BATCH_MAX_MOMENTS)
            .copied()
            .collect()
    };
    let frame_rate = sequence.frame_rate;
    let frame_numerator = u128::from(frame_rate.numerator);
    let frame_denominator = u128::from(frame_rate.denominator) * 1_000_000;
    let last_time_us = duration_us.saturating_sub(1);
    let last_frame = u128::from(last_time_us) * frame_numerator / frame_denominator;
    raw.into_iter()
        .map(|time_us| {
            let time_us = time_us.min(last_time_us);
            let nearest_frame = ((u128::from(time_us) * frame_numerator + frame_denominator / 2)
                / frame_denominator)
                .min(last_frame);
            let snapped_us =
                (nearest_frame * frame_denominator + frame_numerator / 2) / frame_numerator;
            u64::try_from(snapped_us)
                .unwrap_or(last_time_us)
                .min(last_time_us)
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(max_moments)
        .collect()
}

/// Pick scene midpoints using the same enabled visual clips and 400 ms cut de-duplication as still export.
pub fn qicut_still_scene_middles(sequence: &QiCutSequence, duration_us: u64) -> Vec<u64> {
    let mut scenes: Vec<(u64, u64)> = sequence
        .tracks
        .iter()
        .filter(|track| {
            track.enabled && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
        })
        .flat_map(|track| {
            track
                .clips
                .iter()
                .filter(|clip| clip.enabled)
                .filter_map(|clip| {
                    let length_us = clip.timeline_duration_us()?;
                    let end_us = clip.start_us.checked_add(length_us)?;
                    Some((clip.start_us, end_us))
                })
        })
        .filter(|(start_us, end_us)| start_us < end_us && *start_us < duration_us)
        .collect();
    scenes.sort_by_key(|(start_us, _)| *start_us);

    let mut moments = Vec::new();
    let mut last_scene_start = None;
    for (start_us, end_us) in scenes {
        if last_scene_start.is_some_and(|last: u64| {
            start_us.saturating_sub(last) < QICUT_STILL_SCENE_DEDUP_WINDOW_US
        }) {
            continue;
        }
        last_scene_start = Some(start_us);
        let clipped_end = end_us.min(duration_us);
        moments.push(start_us + (clipped_end - start_us) / 2);
        if moments.len() == QICUT_STILL_DEFAULT_SCENE_LIMIT {
            break;
        }
    }
    if moments.is_empty() && duration_us > 0 {
        moments.push(duration_us / 2);
    }
    moments
}

/// Pick one moment halfway through each `step_us` interval, falling back to the sequence midpoint.
pub fn qicut_still_every_moments(duration_us: u64, step_us: u64, max_moments: usize) -> Vec<u64> {
    if duration_us == 0 || step_us == 0 || max_moments == 0 {
        return Vec::new();
    }
    let mut moments = Vec::with_capacity(max_moments.min(QICUT_STILL_BATCH_MAX_MOMENTS));
    let mut at_us = step_us / 2;
    while at_us < duration_us && moments.len() < max_moments.min(QICUT_STILL_BATCH_MAX_MOMENTS) {
        moments.push(at_us);
        let Some(next) = at_us.checked_add(step_us) else {
            break;
        };
        at_us = next;
    }
    if moments.is_empty() {
        moments.push(duration_us / 2);
    }
    moments
}

/// Generate OpenFilm quick-pick moments and normalize them to the sequence frame grid.
/// Empty marker sets remain empty so callers can distinguish them from automatic scene picks.
pub fn qicut_still_moment_suggestions(
    sequence: &QiCutSequence,
    duration_us: u64,
    source: QiCutStillMomentSuggestionSource,
    max_moments: usize,
) -> Result<Vec<u64>, &'static str> {
    if duration_us == 0 || max_moments == 0 {
        return Ok(Vec::new());
    }
    let raw = match source {
        QiCutStillMomentSuggestionSource::Scenes => {
            qicut_still_scene_middles(sequence, duration_us)
        }
        QiCutStillMomentSuggestionSource::Markers => {
            let mut moments = sequence
                .markers
                .iter()
                .filter_map(|marker| qicut_timeline_marker_position_us(sequence, marker))
                .collect::<Vec<_>>();
            moments.sort_unstable();
            moments
        }
        QiCutStillMomentSuggestionSource::EverySeconds(seconds) => {
            if ![1, 2, 3, 5, 10, 15, 30, 60].contains(&seconds) {
                return Err("every-seconds interval must be 1, 2, 3, 5, 10, 15, 30, or 60");
            }
            qicut_still_every_moments(duration_us, u64::from(seconds) * 1_000_000, max_moments)
        }
    };
    if raw.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(qicut_normalize_still_moments(
            sequence,
            duration_us,
            &raw,
            max_moments,
        ))
    }
}

fn qicut_still_batch_name_is_valid(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 160
        || name.trim() != name
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.rsplit_once('.').is_some_and(|(_, extension)| {
            ["png", "jpg", "zip"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
        || name.chars().any(|character| {
            character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'
                )
        })
    {
        return false;
    }
    let device_stem = name.split('.').next().unwrap_or_default();
    !matches!(
        device_stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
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

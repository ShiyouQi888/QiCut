//! Standalone exports of the shared QiCut sequence audio mix.

use std::{path::Path, process::Stdio};

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use tempfile::{Builder, TempPath};
use tokio::{process::Command, time::timeout};

use super::{
    QICUT_LOUDNESS_SAMPLE_RATE, QiCutAudioExportFormat, QiCutAudioExportOptions,
    QiCutAudioExportResult, QiCutLoudnessMeasurement, QiCutRenderEngine, QiCutRenderError,
    QiCutRenderLoudness, QiCutRenderOptions, qicut_loudness_measurement_meets_target,
    qicut_process_error, qicut_process_f32le_file, qicut_render_range_input_is_valid,
    qicut_seconds,
};

impl QiCutRenderEngine {
    pub async fn export_sequence_audio(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_relative_path: &str,
        overwrite: bool,
        options: QiCutAudioExportOptions,
    ) -> Result<QiCutAudioExportResult, QiCutRenderError> {
        let QiCutAudioExportOptions {
            from_us,
            to_us,
            loudness_lufs,
        } = options;
        let format = qicut_audio_export_format(output_relative_path)
            .ok_or(QiCutRenderError::InvalidAudioOutput)?;
        if !qicut_render_range_input_is_valid(from_us, to_us) {
            return Err(QiCutRenderError::InvalidRenderRange);
        }
        if loudness_lufs
            .is_some_and(|target| !target.is_finite() || !(-70.0..=-5.0).contains(&target))
        {
            return Err(QiCutRenderError::InvalidLoudnessTarget);
        }
        let plan = self
            .qicut_build_plan(
                store,
                project,
                sequence_id,
                QiCutRenderOptions {
                    from_us,
                    to_us,
                    loudness_lufs,
                    ..QiCutRenderOptions::default()
                },
                false,
            )
            .await?;
        let output = store.resolve_export_path(output_relative_path)?;
        if output.exists() && !overwrite {
            return Err(QiCutRenderError::OutputExists(output.display().to_string()));
        }
        let parent = output
            .parent()
            .ok_or(QiCutRenderError::InvalidAudioOutput)?;
        let raw_mix = self.qicut_render_audio_graph_to_raw(&plan).await?;
        let requested_target = plan.loudness_target_lufs;
        let before = if requested_target.is_some() {
            Some(self.qicut_measure_raw_audio_file(raw_mix.as_ref()).await?)
        } else {
            None
        };
        let mut gain_db = requested_target
            .zip(before.and_then(|measurement| measurement.integrated_lufs))
            .map_or(0.0, |(target, integrated)| target - integrated);
        let mut ceiling_db = -2.0;
        let pass_count = if requested_target.is_some() { 3 } else { 1 };
        let mut encoded_output = None;
        let mut after = None;

        for pass in 0..pass_count {
            let processed_audio = Builder::new()
                .prefix("QiCut-audio-limited-")
                .suffix(".f32le")
                .tempfile()?
                .into_temp_path();
            let raw_mix_path = raw_mix.to_path_buf();
            let processed_audio_path = processed_audio.to_path_buf();
            tokio::task::spawn_blocking(move || {
                qicut_process_f32le_file(&raw_mix_path, &processed_audio_path, gain_db, ceiling_db)
            })
            .await
            .map_err(|error| QiCutRenderError::Media(error.to_string()))??;

            let (staged, measurement) = self
                .qicut_encode_audio_export(
                    &processed_audio,
                    parent,
                    format,
                    plan.render_duration_us,
                    requested_target.is_some(),
                )
                .await?;
            after = measurement;
            encoded_output = Some(staged);
            let Some(target) = requested_target else {
                break;
            };
            let before_measurement = before.ok_or_else(|| {
                QiCutRenderError::Media(
                    "audio loudness export did not measure its source mix".to_owned(),
                )
            })?;
            let encoded_measurement = after.ok_or_else(|| {
                QiCutRenderError::Media(
                    "audio loudness export did not measure its encoded output".to_owned(),
                )
            })?;
            if before_measurement.integrated_lufs.is_none()
                || qicut_loudness_measurement_meets_target(encoded_measurement, target)
                || pass + 1 == pass_count
            {
                break;
            }
            if let Some(integrated_lufs) = encoded_measurement.integrated_lufs {
                gain_db += target - integrated_lufs;
            }
            if let Some(true_peak_dbfs) = encoded_measurement.true_peak_dbfs
                && true_peak_dbfs > -1.0
            {
                ceiling_db -= true_peak_dbfs + 1.1;
            }
        }

        let staged = encoded_output.ok_or_else(|| {
            QiCutRenderError::Media("audio export did not produce an output file".to_owned())
        })?;
        let loudness = match (requested_target, before, after) {
            (Some(target), Some(before), Some(after)) => Some(QiCutRenderLoudness {
                target_lufs: target,
                before,
                after,
                within_target: qicut_loudness_measurement_meets_target(after, target),
            }),
            (Some(_), _, _) => {
                return Err(QiCutRenderError::Media(
                    "audio loudness export completed without an encoded measurement".to_owned(),
                ));
            }
            (None, _, _) => None,
        };
        if overwrite {
            staged
                .persist(&output)
                .map_err(|error| QiCutRenderError::Io(error.error))?;
        } else {
            staged.persist_noclobber(&output).map_err(|error| {
                if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    QiCutRenderError::OutputExists(output.display().to_string())
                } else {
                    QiCutRenderError::Io(error.error)
                }
            })?;
        }

        Ok(QiCutAudioExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: plan.sequence.id.clone(),
            output_relative_path: output_relative_path.to_owned(),
            format,
            start_us: plan.render_start_us,
            duration_us: plan.render_duration_us,
            sample_rate_hz: QICUT_LOUDNESS_SAMPLE_RATE,
            channels: 2,
            loudness,
        })
    }

    async fn qicut_encode_audio_export(
        &self,
        pcm_path: &Path,
        output_parent: &Path,
        format: QiCutAudioExportFormat,
        duration_us: u64,
        measure_loudness: bool,
    ) -> Result<(TempPath, Option<QiCutLoudnessMeasurement>), QiCutRenderError> {
        let extension = match format {
            QiCutAudioExportFormat::Wav => "wav",
            QiCutAudioExportFormat::M4a => "m4a",
            QiCutAudioExportFormat::Mp3 => "mp3",
        };
        let output_temp = Builder::new()
            .prefix("QiCut-audio-export-")
            .suffix(&format!(".{extension}"))
            .tempfile_in(output_parent)?;
        let output_temp_path = output_temp.into_temp_path();
        let mut command = Command::new(&self.ffmpeg_executable);
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "f32le",
                "-ar",
            ])
            .arg(QICUT_LOUDNESS_SAMPLE_RATE.to_string())
            .args(["-ac", "2", "-i"])
            .arg(pcm_path)
            .args(["-map", "0:a:0", "-vn", "-ar"])
            .arg(QICUT_LOUDNESS_SAMPLE_RATE.to_string())
            .args(["-ac", "2"]);
        match format {
            QiCutAudioExportFormat::Wav => {
                command.args(["-c:a", "pcm_s24le"]);
            }
            QiCutAudioExportFormat::M4a => {
                command.args(["-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart"]);
            }
            QiCutAudioExportFormat::Mp3 => {
                command.args(["-c:a", "libmp3lame", "-b:a", "320k"]);
            }
        }
        command
            .args(["-t"])
            .arg(qicut_seconds(duration_us))
            .arg(&output_temp_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let result = timeout(self.timeout, command.output())
            .await
            .map_err(|_| QiCutRenderError::Timeout {
                timeout_ms: self.timeout.as_millis().try_into().unwrap_or(u64::MAX),
            })??;
        if !result.status.success() {
            return Err(qicut_process_error(result.status, &result.stderr));
        }
        let measurement = if measure_loudness {
            Some(self.qicut_measure_loudness_file(&output_temp_path).await?)
        } else {
            None
        };
        Ok((output_temp_path, measurement))
    }
}

fn qicut_audio_export_format(output_relative_path: &str) -> Option<QiCutAudioExportFormat> {
    match Path::new(output_relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("wav") => Some(QiCutAudioExportFormat::Wav),
        Some("m4a") => Some(QiCutAudioExportFormat::M4a),
        Some("mp3") => Some(QiCutAudioExportFormat::Mp3),
        _ => None,
    }
}

//! Standalone exports of the shared QiCut sequence audio mix.

use std::{path::Path, process::Stdio};

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use serde::{Deserialize, Serialize};
use tempfile::{Builder, TempPath};
use tokio::{process::Command, time::timeout};

use super::{
    QICUT_LOUDNESS_SAMPLE_RATE, QiCutAssetKind, QiCutAudioExportFormat, QiCutAudioExportOptions,
    QiCutAudioExportResult, QiCutClip, QiCutClipSource, QiCutLoudnessMeasurement,
    QiCutRenderEngine, QiCutRenderError, QiCutRenderLoudness, QiCutRenderOptions, QiCutTrackKind,
    qicut_loudness_measurement_meets_target, qicut_process_error, qicut_process_f32le_file,
    qicut_render_range_input_is_valid, qicut_seconds,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutAudioStemRole {
    Voice,
    Music,
    Sfx,
    Footage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QiCutAudioStemGrouping {
    Role,
    Track,
}

#[derive(Clone, Copy, Debug)]
pub struct QiCutAudioStemExportOptions {
    pub from_us: Option<u64>,
    pub to_us: Option<u64>,
    pub grouping: QiCutAudioStemGrouping,
}

#[derive(Clone, Debug)]
enum QiCutAudioStemExportGroup {
    Role(QiCutAudioStemRole),
    Track {
        track_id: String,
        track_name: String,
    },
}

impl QiCutAudioStemRole {
    fn id(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Music => "music",
            Self::Sfx => "sfx",
            Self::Footage => "footage",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutAudioStemExportFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<QiCutAudioStemRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_name: Option<String>,
    pub output_relative_path: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutAudioStemExportResult {
    pub project_id: String,
    pub project_revision: u64,
    pub sequence_id: String,
    pub format: QiCutAudioExportFormat,
    pub start_us: u64,
    pub duration_us: u64,
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub files: Vec<QiCutAudioStemExportFile>,
}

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
                    false,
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

    pub async fn export_sequence_audio_stems(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_base_name: &str,
        from_us: Option<u64>,
        to_us: Option<u64>,
    ) -> Result<QiCutAudioStemExportResult, QiCutRenderError> {
        self.export_sequence_audio_stems_grouped(
            store,
            project,
            sequence_id,
            output_base_name,
            QiCutAudioStemExportOptions {
                from_us,
                to_us,
                grouping: QiCutAudioStemGrouping::Role,
            },
        )
        .await
    }

    pub async fn export_sequence_audio_stems_grouped(
        &self,
        store: &QiCutProjectStore,
        project: &QiCutProject,
        sequence_id: &str,
        output_base_name: &str,
        options: QiCutAudioStemExportOptions,
    ) -> Result<QiCutAudioStemExportResult, QiCutRenderError> {
        let QiCutAudioStemExportOptions {
            from_us,
            to_us,
            grouping,
        } = options;
        let base_path = Path::new(output_base_name);
        let base_is_plain_file = base_path.file_name().and_then(|name| name.to_str())
            == Some(output_base_name)
            && !output_base_name
                .bytes()
                .any(|byte| byte.is_ascii_control() || b"/\\<>:\"|?*".contains(&byte))
            && !output_base_name.trim().is_empty()
            && output_base_name.len() <= 128;
        if !base_is_plain_file {
            return Err(QiCutRenderError::InvalidAudioOutput);
        }
        if output_base_name.trim() != output_base_name
            || matches!(
                output_base_name,
                ".wav" | ".m4a" | ".mp3" | "..wav" | "..m4a" | "..mp3"
            )
        {
            return Err(QiCutRenderError::InvalidAudioOutput);
        }
        let format = qicut_audio_export_format(output_base_name)
            .ok_or(QiCutRenderError::InvalidAudioOutput)?;
        if !qicut_render_range_input_is_valid(from_us, to_us) {
            return Err(QiCutRenderError::InvalidRenderRange);
        }
        let base_output = store.resolve_export_path(&format!("exports/{output_base_name}"))?;
        let parent = base_output
            .parent()
            .ok_or(QiCutRenderError::InvalidAudioOutput)?;
        let base_stem = base_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .ok_or(QiCutRenderError::InvalidAudioOutput)?;
        let extension = match format {
            QiCutAudioExportFormat::Wav => "wav",
            QiCutAudioExportFormat::M4a => "m4a",
            QiCutAudioExportFormat::Mp3 => "mp3",
        };
        let original_sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
        let mut staged_files = Vec::new();
        let mut result_files = Vec::new();
        let mut rendered_start_us = None;
        let mut rendered_duration_us = None;
        let groups = match grouping {
            QiCutAudioStemGrouping::Role => [
                QiCutAudioStemRole::Voice,
                QiCutAudioStemRole::Music,
                QiCutAudioStemRole::Sfx,
                QiCutAudioStemRole::Footage,
            ]
            .into_iter()
            .map(QiCutAudioStemExportGroup::Role)
            .collect::<Vec<_>>(),
            QiCutAudioStemGrouping::Track => original_sequence
                .tracks
                .iter()
                .filter(|track| track.kind != QiCutTrackKind::Captions && !track.clips.is_empty())
                .map(|track| QiCutAudioStemExportGroup::Track {
                    track_id: track.id.clone(),
                    track_name: track.name.clone(),
                })
                .collect(),
        };

        for group in groups {
            let mut stem_project = project.clone();
            let filtered_sequence = stem_project
                .sequences
                .iter_mut()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| QiCutRenderError::SequenceNotFound(sequence_id.to_owned()))?;
            for (source_track, filtered_track) in original_sequence
                .tracks
                .iter()
                .zip(&mut filtered_sequence.tracks)
            {
                for (source_clip, filtered_clip) in
                    source_track.clips.iter().zip(&mut filtered_track.clips)
                {
                    let matches_group = match &group {
                        QiCutAudioStemExportGroup::Role(role) => {
                            qicut_audio_stem_role_for_clip(project, source_track, source_clip)
                                == Some(*role)
                        }
                        QiCutAudioStemExportGroup::Track { track_id, .. } => {
                            source_track.id == *track_id
                        }
                    };
                    let belongs_to_stem = source_clip.enabled
                        && source_track.enabled
                        && !source_track.muted
                        && matches_group;
                    if !belongs_to_stem {
                        filtered_clip.enabled = false;
                    }
                }
            }
            let plan = self
                .qicut_build_plan(
                    store,
                    &stem_project,
                    sequence_id,
                    QiCutRenderOptions {
                        from_us,
                        to_us,
                        ..QiCutRenderOptions::default()
                    },
                    false,
                )
                .await?;
            rendered_start_us.get_or_insert(plan.render_start_us);
            rendered_duration_us.get_or_insert(plan.render_duration_us);
            if plan.audio_filter_graph.starts_with("anullsrc=r=") {
                continue;
            }
            let (file_component, role, track_id, track_name) = match group {
                QiCutAudioStemExportGroup::Role(role) => {
                    (role.id().to_owned(), Some(role), None, None)
                }
                QiCutAudioStemExportGroup::Track {
                    track_id,
                    track_name,
                } => {
                    let component = format!(
                        "track-{}-{}",
                        qicut_audio_stem_file_slug(&track_name),
                        qicut_audio_stem_file_slug(&track_id)
                    );
                    (component, None, Some(track_id), Some(track_name))
                }
            };
            let file_name = format!("{base_stem} - {file_component}.{extension}");
            let relative_path = format!("exports/{file_name}");
            let output = store.resolve_export_path(&relative_path)?;
            if output.exists()
                || result_files.iter().any(|file: &QiCutAudioStemExportFile| {
                    file.output_relative_path == relative_path
                })
            {
                return Err(QiCutRenderError::OutputExists(output.display().to_string()));
            }
            let raw_mix = self.qicut_render_audio_graph_to_raw(&plan).await?;
            let (staged, _) = self
                .qicut_encode_audio_export(
                    raw_mix.as_ref(),
                    parent,
                    format,
                    plan.render_duration_us,
                    false,
                    true,
                )
                .await?;
            staged_files.push((staged, output));
            result_files.push(QiCutAudioStemExportFile {
                role,
                track_id,
                track_name,
                output_relative_path: relative_path,
            });
        }

        if staged_files.is_empty() {
            return Err(QiCutRenderError::Media(
                "sequence has no audible clips for the requested audio stem grouping".to_owned(),
            ));
        }
        let mut committed_paths = Vec::with_capacity(staged_files.len());
        for (staged, output) in staged_files {
            if let Err(error) = staged.persist_noclobber(&output) {
                for committed_path in &committed_paths {
                    let _ = std::fs::remove_file(committed_path);
                }
                return Err(if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    QiCutRenderError::OutputExists(output.display().to_string())
                } else {
                    QiCutRenderError::Io(error.error)
                });
            }
            committed_paths.push(output);
        }
        Ok(QiCutAudioStemExportResult {
            project_id: project.project_id.clone(),
            project_revision: project.revision,
            sequence_id: sequence_id.to_owned(),
            format,
            start_us: rendered_start_us.ok_or_else(|| {
                QiCutRenderError::Media(
                    "audio stem plans did not produce a timeline range".to_owned(),
                )
            })?,
            duration_us: rendered_duration_us.ok_or_else(|| {
                QiCutRenderError::Media(
                    "audio stem plans did not produce a timeline duration".to_owned(),
                )
            })?,
            sample_rate_hz: QICUT_LOUDNESS_SAMPLE_RATE,
            channels: 2,
            files: result_files,
        })
    }

    async fn qicut_encode_audio_export(
        &self,
        pcm_path: &Path,
        output_parent: &Path,
        format: QiCutAudioExportFormat,
        duration_us: u64,
        measure_loudness: bool,
        float_wav: bool,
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
                command.args(["-c:a", if float_wav { "pcm_f32le" } else { "pcm_s24le" }]);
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

fn qicut_audio_stem_file_slug(value: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            if slug.len() >= 48 {
                break;
            }
            slug.push(character.to_ascii_lowercase());
            separator = false;
        } else if !slug.is_empty() && !separator && slug.len() < 48 {
            slug.push('-');
            separator = true;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "item".to_owned()
    } else {
        slug.to_owned()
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

fn qicut_audio_stem_role_for_clip(
    project: &QiCutProject,
    track: &qicut_project::QiCutTrack,
    clip: &QiCutClip,
) -> Option<QiCutAudioStemRole> {
    if let Some(role) = track.audio_role_override {
        return Some(match role {
            qicut_project::QiCutAudioRole::Voice => QiCutAudioStemRole::Voice,
            qicut_project::QiCutAudioRole::Music => QiCutAudioStemRole::Music,
            qicut_project::QiCutAudioRole::Sfx => QiCutAudioStemRole::Sfx,
            qicut_project::QiCutAudioRole::Footage => QiCutAudioStemRole::Footage,
        });
    }
    let QiCutClipSource::Asset { asset_id } = &clip.source else {
        return None;
    };
    let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
    if asset.kind == QiCutAssetKind::Video {
        return Some(QiCutAudioStemRole::Footage);
    }
    if asset.kind != QiCutAssetKind::Audio {
        return None;
    }
    if let Some(role) = asset
        .linked_source_path
        .as_deref()
        .and_then(qicut_audio_stem_folder_role)
    {
        return Some(role);
    }
    for tag in &asset.metadata.tags {
        if let Some(role) = qicut_audio_stem_explicit_role(tag) {
            return Some(role);
        }
    }
    let provenance = asset
        .provenance
        .as_ref()
        .and_then(|provenance| qicut_audio_stem_name_role(&provenance.source));
    provenance
        .or_else(|| {
            asset
                .metadata
                .display_name
                .as_deref()
                .or(asset.linked_source_path.as_deref())
                .or(Some(asset.relative_path.as_str()))
                .and_then(qicut_audio_stem_name_role)
        })
        .or(Some(QiCutAudioStemRole::Voice))
}

fn qicut_audio_stem_folder_role(path: &str) -> Option<QiCutAudioStemRole> {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let mut folders = normalized.split('/').collect::<Vec<_>>();
    folders.pop();
    folders.into_iter().rev().find_map(|folder| match folder {
        "sfx" | "fx" | "effect" | "effects" | "sound-effect" | "sound-effects" => {
            Some(QiCutAudioStemRole::Sfx)
        }
        "music" | "bgm" => Some(QiCutAudioStemRole::Music),
        "vo" | "voice" | "voices" | "voice-over" | "voiceover" | "narration" => {
            Some(QiCutAudioStemRole::Voice)
        }
        _ => None,
    })
}

fn qicut_audio_stem_explicit_role(value: &str) -> Option<QiCutAudioStemRole> {
    match value.trim().to_ascii_lowercase().as_str() {
        "voice" | "voices" | "vo" | "voice-over" | "voiceover" | "narration" => {
            Some(QiCutAudioStemRole::Voice)
        }
        "music" | "bgm" => Some(QiCutAudioStemRole::Music),
        "sfx" | "fx" | "effect" | "effects" | "sound-effect" | "sound-effects" => {
            Some(QiCutAudioStemRole::Sfx)
        }
        _ => None,
    }
}

fn qicut_audio_stem_name_role(value: &str) -> Option<QiCutAudioStemRole> {
    let basename = value.rsplit(['/', '\\']).next().unwrap_or(value);
    let stem = basename.rsplit_once('.').map_or(basename, |(stem, _)| stem);
    let tokens = stem
        .split(|character: char| !character.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    if [
        "bed",
        "music",
        "song",
        "soundtrack",
        "score",
        "theme",
        "loop",
        "ambient",
        "ambience",
        "beat",
    ]
    .iter()
    .any(|token| tokens.iter().any(|candidate| candidate == token))
    {
        Some(QiCutAudioStemRole::Music)
    } else if [
        "sfx", "fx", "hit", "whoosh", "swoosh", "riser", "impact", "ding", "chime",
    ]
    .iter()
    .any(|token| tokens.iter().any(|candidate| candidate == token))
    {
        Some(QiCutAudioStemRole::Sfx)
    } else {
        None
    }
}

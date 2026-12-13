//! Per-user defaults for the native QiCut video export dialog.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

const QICUT_VIDEO_EXPORT_SETTINGS_SCHEMA_VERSION: u32 = 1;
const QICUT_VIDEO_EXPORT_SETTINGS_FILE_NAME: &str = "QiCut-Video-Export-Settings.json";
const QICUT_VIDEO_EXPORT_SETTINGS_LOCK_NAME: &str = "QiCut-Video-Export-Settings.lock";
const QICUT_VIDEO_EXPORT_SETTINGS_FILE_LIMIT: u64 = 16 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutVideoExportRange {
    FullSequence,
    SelectedClip,
    MarkedRange,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutVideoExportCodec {
    #[default]
    H264,
    H265,
    Vp9,
    Png,
    #[serde(rename = "prores422hq")]
    Prores422Hq,
    #[serde(rename = "prores4444")]
    Prores4444,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutVideoExportQuality {
    Standard,
    High,
    Master,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutVideoExportSettings {
    pub short_edge: Option<u32>,
    pub range: QiCutVideoExportRange,
    pub motion_blur_samples: Option<u32>,
    pub loudness_lufs: Option<f64>,
    pub burn_captions: bool,
    #[serde(default)]
    pub video_codec: QiCutVideoExportCodec,
    #[serde(default)]
    pub quality: Option<QiCutVideoExportQuality>,
    #[serde(default)]
    pub bitrate_bps: Option<u64>,
    #[serde(default = "qicut_default_include_audio")]
    pub include_audio: bool,
}

impl Default for QiCutVideoExportSettings {
    fn default() -> Self {
        Self {
            short_edge: None,
            range: QiCutVideoExportRange::FullSequence,
            motion_blur_samples: None,
            loudness_lufs: None,
            burn_captions: true,
            video_codec: QiCutVideoExportCodec::default(),
            quality: Some(QiCutVideoExportQuality::High),
            bitrate_bps: None,
            include_audio: true,
        }
    }
}

fn qicut_default_include_audio() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutVideoExportSettingsDocument {
    schema_version: u32,
    settings: QiCutVideoExportSettings,
}

#[derive(Clone, Debug)]
pub struct QiCutVideoExportSettingsStore {
    settings_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutVideoExportSettingsStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            settings_path: config_directory.join(QICUT_VIDEO_EXPORT_SETTINGS_FILE_NAME),
            lock_path: config_directory.join(QICUT_VIDEO_EXPORT_SETTINGS_LOCK_NAME),
        })
    }

    pub fn load(&self) -> Result<QiCutVideoExportSettings, QiCutPreferencesError> {
        let _lock = self.lock()?;
        let file = match File::open(&self.settings_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutVideoExportSettings::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_VIDEO_EXPORT_SETTINGS_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_VIDEO_EXPORT_SETTINGS_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidVideoExportSettings(
                "settings document exceeds its 16 KiB limit".to_owned(),
            ));
        }
        let document: QiCutVideoExportSettingsDocument = serde_json::from_slice(&raw)?;
        if document.schema_version != QICUT_VIDEO_EXPORT_SETTINGS_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidVideoExportSettings(format!(
                "unsupported schema version {}",
                document.schema_version
            )));
        }
        qicut_validate_video_export_settings(&document.settings)?;
        Ok(document.settings)
    }

    pub fn save(&self, settings: &QiCutVideoExportSettings) -> Result<(), QiCutPreferencesError> {
        qicut_validate_video_export_settings(settings)?;
        let _lock = self.lock()?;
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable(
                "video export settings path has no parent".to_owned(),
            )
        })?;
        let document = QiCutVideoExportSettingsDocument {
            schema_version: QICUT_VIDEO_EXPORT_SETTINGS_SCHEMA_VERSION,
            settings: *settings,
        };
        let encoded = serde_json::to_vec_pretty(&document)?;
        if encoded.len() as u64 > QICUT_VIDEO_EXPORT_SETTINGS_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidVideoExportSettings(
                "settings document exceeds its 16 KiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix(".QiCut-video-export-settings-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.settings_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable(
                "video export settings path has no parent".to_owned(),
            )
        })?;
        fs::create_dir_all(parent)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock_path)?;
        lock.lock()?;
        Ok(lock)
    }
}

fn qicut_validate_video_export_settings(
    settings: &QiCutVideoExportSettings,
) -> Result<(), QiCutPreferencesError> {
    if settings
        .short_edge
        .is_some_and(|short_edge| ![480, 720, 1080, 1440, 2160].contains(&short_edge))
    {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "short_edge must be one of 480, 720, 1080, 1440, or 2160".to_owned(),
        ));
    }
    if settings
        .motion_blur_samples
        .is_some_and(|samples| ![4, 8, 16, 32, 64].contains(&samples))
    {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "motion_blur_samples must be 4, 8, 16, 32, or 64".to_owned(),
        ));
    }
    if settings
        .loudness_lufs
        .is_some_and(|target| ![-14.0, -16.0, -23.0].contains(&target))
    {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "loudness_lufs must be -14, -16, -23, or absent".to_owned(),
        ));
    }
    if settings.quality.is_some() && settings.bitrate_bps.is_some() {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "choose a quality or bitrate, not both".to_owned(),
        ));
    }
    if settings
        .bitrate_bps
        .is_some_and(|bitrate| !(100_000..=200_000_000).contains(&bitrate))
    {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "bitrate_bps must be 100000 through 200000000".to_owned(),
        ));
    }
    if !settings.include_audio && settings.loudness_lufs.is_some() {
        return Err(QiCutPreferencesError::InvalidVideoExportSettings(
            "loudness normalization requires included audio".to_owned(),
        ));
    }
    Ok(())
}

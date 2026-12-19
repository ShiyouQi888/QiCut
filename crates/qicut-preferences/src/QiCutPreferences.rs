//! Per-user QiCut preferences, independent of any one project manifest.

use std::{env, path::PathBuf};

use thiserror::Error;

#[path = "QiCutCaptionLooks.rs"]
mod qicut_caption_looks;
pub use qicut_caption_looks::{
    QICUT_SAVED_CAPTION_LOOK_LIMIT, QiCutCaptionLookStore, QiCutSavedCaptionLook,
};

#[path = "QiCutStillMoments.rs"]
mod qicut_still_moments;
pub use qicut_still_moments::{
    QICUT_SAVED_STILL_MOMENT_LIMIT, QiCutSavedStillMoments, QiCutStillMomentStore,
};

#[path = "QiCutCanvasTemplateStore.rs"]
mod qicut_canvas_template_store;
pub use qicut_canvas_template_store::{
    QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT, QICUT_INSTALLED_CANVAS_TEMPLATE_LIMIT,
    QiCutCanvasTemplateHistoryEvent, QiCutCanvasTemplateHistoryKind, QiCutCanvasTemplateStore,
    QiCutInstalledCanvasTemplate,
};

#[path = "QiCutCanvasMaterialStore.rs"]
mod qicut_canvas_material_store;
pub use qicut_canvas_material_store::{
    QICUT_CANVAS_MATERIAL_FAVORITE_LIMIT, QICUT_CANVAS_MATERIAL_RECENT_LIMIT,
    QiCutCanvasMaterialStore,
};

#[path = "QiCutRecentFonts.rs"]
mod qicut_recent_fonts;
pub use qicut_recent_fonts::{QICUT_RECENT_FONT_LIMIT, QiCutRecentFontStore};

#[path = "QiCutRecentProjects.rs"]
mod qicut_recent_projects;
pub use qicut_recent_projects::{
    QICUT_RECENT_PROJECT_LIMIT, QiCutRecentProject, QiCutRecentProjectStore,
};

#[path = "QiCutTimelineSkimming.rs"]
mod qicut_timeline_skimming;
pub use qicut_timeline_skimming::QiCutTimelineSkimmingStore;

#[path = "QiCutTimelineMagnet.rs"]
mod qicut_timeline_magnet;
pub use qicut_timeline_magnet::QiCutTimelineMagnetStore;

#[path = "QiCutTimelineLinkage.rs"]
mod qicut_timeline_linkage;
pub use qicut_timeline_linkage::QiCutTimelineLinkageStore;

#[path = "QiCutWorkspaceLayoutPreferences.rs"]
mod qicut_workspace_layout_preferences;
pub use qicut_workspace_layout_preferences::{
    QiCutWorkspaceLayoutPreferences, QiCutWorkspaceLayoutStore,
};

#[path = "QiCutVideoExportSettings.rs"]
mod qicut_video_export_settings;
pub use qicut_video_export_settings::{
    QiCutVideoExportCodec, QiCutVideoExportQuality, QiCutVideoExportRange,
    QiCutVideoExportSettings, QiCutVideoExportSettingsStore,
};

#[derive(Debug, Error)]
pub enum QiCutPreferencesError {
    #[error("QiCut preferences are unavailable: {0}")]
    Unavailable(String),
    #[error("QiCut preferences I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("QiCut preferences JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid saved QiCut caption look: {0}")]
    InvalidCaptionLook(String),
    #[error("saved QiCut caption look was not found: {0}")]
    CaptionLookNotFound(String),
    #[error("invalid saved QiCut still moments: {0}")]
    InvalidStillMoments(String),
    #[error("invalid saved QiCut video export settings: {0}")]
    InvalidVideoExportSettings(String),
    #[error("invalid recent QiCut font registry: {0}")]
    InvalidRecentFonts(String),
    #[error("invalid recent QiCut project registry: {0}")]
    InvalidRecentProjects(String),
    #[error("invalid QiCut timeline skimming preference: {0}")]
    InvalidTimelineSkimming(String),
    #[error("invalid QiCut timeline magnet preference: {0}")]
    InvalidTimelineMagnet(String),
    #[error("invalid QiCut timeline linkage preference: {0}")]
    InvalidTimelineLinkage(String),
    #[error("invalid QiCut Canvas template library: {0}")]
    InvalidCanvasTemplates(String),
    #[error("invalid QiCut Canvas material library: {0}")]
    InvalidCanvasMaterials(String),
    #[error("installed QiCut Canvas template was not found: {0}")]
    CanvasTemplateNotFound(String),
    #[error("invalid QiCut workspace layout preference: {0}")]
    InvalidWorkspaceLayout(String),
}

pub fn qicut_user_config_directory() -> Result<PathBuf, QiCutPreferencesError> {
    if let Some(app_data) = env::var_os("APPDATA") {
        return Ok(PathBuf::from(app_data).join("QiCut"));
    }
    if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(config_home).join("qicut"));
    }
    if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        return Ok(PathBuf::from(home).join(".config").join("qicut"));
    }
    Err(QiCutPreferencesError::Unavailable(
        "neither APPDATA nor a user home directory is available".to_owned(),
    ))
}

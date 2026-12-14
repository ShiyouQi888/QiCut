//! Cross-project personal caption looks, persisted atomically in the QiCut user profile.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::{QiCutCaptionVisualStyle, qicut_update_caption_visual_styles};
use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_SAVED_CAPTION_LOOK_LIMIT: usize = 24;
const QICUT_SAVED_CAPTION_LOOK_SCHEMA_VERSION: u32 = 1;
const QICUT_SAVED_CAPTION_LOOK_FILE_NAME: &str = "QiCut-Caption-Looks.json";
const QICUT_SAVED_CAPTION_LOOK_LOCK_NAME: &str = "QiCut-Caption-Looks.lock";
const QICUT_SAVED_CAPTION_LOOK_FILE_LIMIT: u64 = 256 * 1024;
static QICUT_SAVED_CAPTION_LOOK_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutSavedCaptionLook {
    pub id: String,
    pub name: String,
    pub style: QiCutCaptionVisualStyle,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutSavedCaptionLookRegistry {
    schema_version: u32,
    looks: Vec<QiCutSavedCaptionLook>,
}

impl Default for QiCutSavedCaptionLookRegistry {
    fn default() -> Self {
        Self {
            schema_version: QICUT_SAVED_CAPTION_LOOK_SCHEMA_VERSION,
            looks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutCaptionLookStore {
    looks_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutCaptionLookStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            looks_path: config_directory.join(QICUT_SAVED_CAPTION_LOOK_FILE_NAME),
            lock_path: config_directory.join(QICUT_SAVED_CAPTION_LOOK_LOCK_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutSavedCaptionLook>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        Ok(self.load_registry()?.looks)
    }

    pub fn get(&self, id: &str) -> Result<QiCutSavedCaptionLook, QiCutPreferencesError> {
        self.list()?
            .into_iter()
            .find(|look| look.id == id)
            .ok_or_else(|| QiCutPreferencesError::CaptionLookNotFound(id.to_owned()))
    }

    /// Save a typed visual look and keep the most recent 24, as OpenFilm does in localStorage.
    pub fn save(
        &self,
        name: &str,
        style: QiCutCaptionVisualStyle,
    ) -> Result<QiCutSavedCaptionLook, QiCutPreferencesError> {
        let name = qicut_clean_caption_look_name(name)?;
        let style = qicut_normalize_caption_look_style(style);
        qicut_validate_caption_look_style(&style)?;

        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let id = qicut_new_caption_look_id(&registry.looks);
        let look = QiCutSavedCaptionLook { id, name, style };
        registry.looks.insert(0, look.clone());
        registry.looks.truncate(QICUT_SAVED_CAPTION_LOOK_LIMIT);
        self.save_registry(&registry)?;
        Ok(look)
    }

    pub fn delete(&self, id: &str) -> Result<(), QiCutPreferencesError> {
        if !qicut_saved_caption_look_id_is_valid(id) {
            return Err(QiCutPreferencesError::CaptionLookNotFound(id.to_owned()));
        }
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let Some(index) = registry.looks.iter().position(|look| look.id == id) else {
            return Err(QiCutPreferencesError::CaptionLookNotFound(id.to_owned()));
        };
        registry.looks.remove(index);
        self.save_registry(&registry)
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.looks_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("caption-look path has no parent".to_owned())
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

    fn load_registry(&self) -> Result<QiCutSavedCaptionLookRegistry, QiCutPreferencesError> {
        let file = match File::open(&self.looks_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutSavedCaptionLookRegistry::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_SAVED_CAPTION_LOOK_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_SAVED_CAPTION_LOOK_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCaptionLook(
                "saved look file exceeds its 256 KiB limit".to_owned(),
            ));
        }
        let registry: QiCutSavedCaptionLookRegistry = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_SAVED_CAPTION_LOOK_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidCaptionLook(format!(
                "unsupported saved look schema version {}",
                registry.schema_version
            )));
        }
        if registry.looks.len() > QICUT_SAVED_CAPTION_LOOK_LIMIT {
            return Err(QiCutPreferencesError::InvalidCaptionLook(format!(
                "registry has more than {QICUT_SAVED_CAPTION_LOOK_LIMIT} looks"
            )));
        }
        let mut ids = std::collections::BTreeSet::new();
        for look in &registry.looks {
            if !qicut_saved_caption_look_id_is_valid(&look.id)
                || !ids.insert(look.id.as_str())
                || qicut_clean_caption_look_name(&look.name).is_err()
            {
                return Err(QiCutPreferencesError::InvalidCaptionLook(
                    "saved look contains an invalid or duplicate ID or name".to_owned(),
                ));
            }
            qicut_validate_caption_look_style(&look.style)?;
        }
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutSavedCaptionLookRegistry,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.looks_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("caption-look path has no parent".to_owned())
        })?;
        let encoded = serde_json::to_vec_pretty(registry)?;
        if encoded.len() as u64 > QICUT_SAVED_CAPTION_LOOK_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCaptionLook(
                "saved look registry exceeds its 256 KiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Caption-Looks-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.looks_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_clean_caption_look_name(name: &str) -> Result<String, QiCutPreferencesError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 48 || name.chars().any(char::is_control) {
        return Err(QiCutPreferencesError::InvalidCaptionLook(
            "look name must be 1 to 48 characters without control characters".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

fn qicut_normalize_caption_look_style(
    mut style: QiCutCaptionVisualStyle,
) -> QiCutCaptionVisualStyle {
    // OpenFilm saves LOOK_VARS, which intentionally leave caption size and placement unchanged.
    style.font_size_px = None;
    style.opacity_percent = None;
    style.underline = None;
    style.strike = None;
    style
        .font_family
        .get_or_insert_with(|| "sans-serif".to_owned());
    style.font_weight.get_or_insert(400);
    style.font_stretch_percent.get_or_insert(100);
    style.text_color.get_or_insert_with(|| "#ffffff".to_owned());
    style
        .background_color
        .get_or_insert_with(|| "#000000cc".to_owned());
    if style.letter_spacing_px.is_none() && style.letter_spacing_em.is_none() {
        style.letter_spacing_px = Some(0.0);
    }
    if style.outline_width_px.is_none() && style.outline_width_em.is_none() {
        style.outline_width_px = Some(0);
    }
    style
        .outline_color
        .get_or_insert_with(|| "#000000".to_owned());
    if style.shadow_offset_x_px.is_none() && style.shadow_offset_x_em.is_none() {
        style.shadow_offset_x_px = Some(0);
    }
    if style.shadow_offset_y_px.is_none() && style.shadow_offset_y_em.is_none() {
        style.shadow_offset_y_px = Some(0);
    }
    if style.shadow_blur_px.is_none() && style.shadow_blur_em.is_none() {
        style.shadow_blur_px = Some(0);
    }
    style
        .shadow_color
        .get_or_insert_with(|| "#000000".to_owned());
    style.italic.get_or_insert(false);
    style
}

fn qicut_validate_caption_look_style(
    style: &QiCutCaptionVisualStyle,
) -> Result<(), QiCutPreferencesError> {
    qicut_update_caption_visual_styles(&[], style)
        .map(|_| ())
        .map_err(QiCutPreferencesError::InvalidCaptionLook)
}

fn qicut_saved_caption_look_id_is_valid(id: &str) -> bool {
    id.starts_with("qicutlook_")
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn qicut_new_caption_look_id(looks: &[QiCutSavedCaptionLook]) -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = QICUT_SAVED_CAPTION_LOOK_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let base_id = format!("qicutlook_{timestamp:x}_{sequence:x}");
    let mut id = base_id.clone();
    let mut suffix = 0_u32;
    while looks.iter().any(|look| look.id == id) {
        suffix = suffix.saturating_add(1);
        id = format!("{base_id}_{suffix}");
    }
    id
}

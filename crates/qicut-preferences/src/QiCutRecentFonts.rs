//! Cross-project recent font families, persisted atomically in the QiCut user profile.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_RECENT_FONT_LIMIT: usize = 8;
const QICUT_RECENT_FONT_SCHEMA_VERSION: u32 = 1;
const QICUT_RECENT_FONT_FILE_NAME: &str = "QiCut-Recent-Fonts.json";
const QICUT_RECENT_FONT_LOCK_NAME: &str = "QiCut-Recent-Fonts.lock";
const QICUT_RECENT_FONT_FILE_LIMIT: u64 = 8 * 1024;
const QICUT_RECENT_FONT_NAME_LIMIT: usize = 256;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutRecentFontDocument {
    schema_version: u32,
    families: Vec<String>,
}

impl Default for QiCutRecentFontDocument {
    fn default() -> Self {
        Self {
            schema_version: QICUT_RECENT_FONT_SCHEMA_VERSION,
            families: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutRecentFontStore {
    fonts_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutRecentFontStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            fonts_path: config_directory.join(QICUT_RECENT_FONT_FILE_NAME),
            lock_path: config_directory.join(QICUT_RECENT_FONT_LOCK_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<String>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        Ok(self.load_document()?.families)
    }

    /// Move a concrete family to the front, matching OpenFilm's eight-item recent list.
    pub fn record(&self, family: &str) -> Result<Vec<String>, QiCutPreferencesError> {
        let family = qicut_clean_recent_font_family(family)?;
        let _lock = self.lock()?;
        let mut document = self.load_document()?;
        if qicut_recent_font_is_generic(&family) {
            return Ok(document.families);
        }
        document
            .families
            .retain(|existing| !existing.eq_ignore_ascii_case(&family));
        document.families.insert(0, family);
        document.families.truncate(QICUT_RECENT_FONT_LIMIT);
        self.save_document(&document)?;
        Ok(document.families)
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.fonts_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("recent-font path has no parent".to_owned())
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

    fn load_document(&self) -> Result<QiCutRecentFontDocument, QiCutPreferencesError> {
        let file = match File::open(&self.fonts_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutRecentFontDocument::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_RECENT_FONT_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_RECENT_FONT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidRecentFonts(
                "recent-font file exceeds its 8 KiB limit".to_owned(),
            ));
        }
        let document: QiCutRecentFontDocument = serde_json::from_slice(&raw)?;
        if document.schema_version != QICUT_RECENT_FONT_SCHEMA_VERSION
            || document.families.len() > QICUT_RECENT_FONT_LIMIT
        {
            return Err(QiCutPreferencesError::InvalidRecentFonts(
                "unsupported schema version or too many recent families".to_owned(),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for family in &document.families {
            let cleaned = qicut_clean_recent_font_family(family)?;
            if cleaned != *family
                || qicut_recent_font_is_generic(family)
                || !seen.insert(family.to_lowercase())
            {
                return Err(QiCutPreferencesError::InvalidRecentFonts(
                    "registry contains an invalid, generic, or duplicate family".to_owned(),
                ));
            }
        }
        Ok(document)
    }

    fn save_document(
        &self,
        document: &QiCutRecentFontDocument,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.fonts_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("recent-font path has no parent".to_owned())
        })?;
        let encoded = serde_json::to_vec_pretty(document)?;
        if encoded.len() as u64 > QICUT_RECENT_FONT_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidRecentFonts(
                "recent-font registry exceeds its 8 KiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Recent-Fonts-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.fonts_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_clean_recent_font_family(family: &str) -> Result<String, QiCutPreferencesError> {
    let family = family.trim();
    if family.is_empty()
        || family.chars().count() > QICUT_RECENT_FONT_NAME_LIMIT
        || family.chars().any(char::is_control)
    {
        return Err(QiCutPreferencesError::InvalidRecentFonts(
            "font family must contain 1 to 256 non-control characters".to_owned(),
        ));
    }
    Ok(family.to_owned())
}

fn qicut_recent_font_is_generic(family: &str) -> bool {
    matches!(
        family.trim().to_ascii_lowercase().as_str(),
        "serif"
            | "sans-serif"
            | "monospace"
            | "cursive"
            | "fantasy"
            | "system-ui"
            | "ui-serif"
            | "ui-sans-serif"
            | "ui-monospace"
            | "ui-rounded"
            | "emoji"
            | "math"
            | "fangsong"
            | "-apple-system"
            | "blinkmacsystemfont"
            | "inherit"
            | "initial"
            | "unset"
            | "revert"
            | "revert-layer"
    )
}

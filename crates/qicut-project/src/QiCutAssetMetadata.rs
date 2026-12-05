//! QiCut asset metadata shared by the native editor, project store, and MCP API.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Human-authored library metadata that is independent from a media file's path.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(default)]
pub struct QiCutAssetMetadata {
    /// Optional library label; an absent value displays the underlying file name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Optional production note, such as a take or usage note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// User-defined searchable labels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl QiCutAssetMetadata {
    /// Reject unbounded or ambiguous library labels before persisting them.
    pub fn validate(&self) -> Result<(), String> {
        if self.display_name.as_ref().is_some_and(|value| {
            let trimmed = value.trim();
            trimmed.is_empty()
                || trimmed.chars().count() > 256
                || trimmed.chars().any(char::is_control)
        }) {
            return Err("asset display_name must contain 1-256 printable characters".to_owned());
        }
        if self.notes.as_ref().is_some_and(|value| {
            value.chars().count() > 4096
                || value.chars().any(|character| {
                    character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                })
        }) {
            return Err("asset notes must contain at most 4096 printable characters".to_owned());
        }
        if self.tags.len() > 32 {
            return Err("asset metadata may contain at most 32 tags".to_owned());
        }
        let mut normalized_tags = std::collections::HashSet::with_capacity(self.tags.len());
        for tag in &self.tags {
            let normalized = tag.trim().to_lowercase();
            if normalized.is_empty()
                || tag.chars().count() > 64
                || tag.chars().any(char::is_control)
                || !normalized_tags.insert(normalized)
            {
                return Err(
                    "asset tags must be unique and contain 1-64 printable characters".to_owned(),
                );
            }
        }
        Ok(())
    }
}

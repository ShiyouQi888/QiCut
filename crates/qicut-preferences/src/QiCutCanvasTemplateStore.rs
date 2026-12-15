//! Persistent, validated user templates for QiCut Canvas workflows.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::{
    QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES, QiCutCanvasTemplatePackage,
    qicut_sanitize_canvas_template_package,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_INSTALLED_CANVAS_TEMPLATE_LIMIT: usize = 32;
pub const QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT: usize = 256;
const QICUT_CANVAS_TEMPLATE_STORE_SCHEMA_VERSION: u32 = 1;
const QICUT_CANVAS_TEMPLATE_STORE_FILE_NAME: &str = "QiCut-Canvas-Template-Library.json";
const QICUT_CANVAS_TEMPLATE_STORE_LOCK_NAME: &str = "QiCut-Canvas-Template-Library.lock";
const QICUT_CANVAS_TEMPLATE_STORE_FILE_LIMIT: u64 = 52 * 1024 * 1024;
const QICUT_CANVAS_TEMPLATE_ID_PREFIX: &str = "community:";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QiCutInstalledCanvasTemplate {
    /// Content-addressed ID. Reinstalling the same package is idempotent.
    pub id: String,
    pub sha256: String,
    pub installed_at_unix_ms: u64,
    pub package: QiCutCanvasTemplatePackage,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutCanvasTemplateHistoryKind {
    Installed,
    Removed,
    Applied,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QiCutCanvasTemplateHistoryEvent {
    pub project_id: String,
    pub template_id: String,
    pub template_name: String,
    pub action: QiCutCanvasTemplateHistoryKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_id: Option<String>,
    pub at_unix_ms: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutCanvasTemplateRegistry {
    schema_version: u32,
    templates: Vec<QiCutInstalledCanvasTemplate>,
    history: Vec<QiCutCanvasTemplateHistoryEvent>,
}

impl Default for QiCutCanvasTemplateRegistry {
    fn default() -> Self {
        Self {
            schema_version: QICUT_CANVAS_TEMPLATE_STORE_SCHEMA_VERSION,
            templates: Vec::new(),
            history: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutCanvasTemplateStore {
    templates_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutCanvasTemplateStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            templates_path: config_directory.join(QICUT_CANVAS_TEMPLATE_STORE_FILE_NAME),
            lock_path: config_directory.join(QICUT_CANVAS_TEMPLATE_STORE_LOCK_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutInstalledCanvasTemplate>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        Ok(self.load_registry()?.templates)
    }

    pub fn get(
        &self,
        template_id: &str,
    ) -> Result<QiCutInstalledCanvasTemplate, QiCutPreferencesError> {
        qicut_validate_canvas_template_id(template_id)?;
        let _lock = self.lock()?;
        self.load_registry()?
            .templates
            .into_iter()
            .find(|template| template.id == template_id)
            .ok_or_else(|| QiCutPreferencesError::CanvasTemplateNotFound(template_id.to_owned()))
    }

    /// Install an untrusted portable package after strict project-model validation.
    pub fn install(
        &self,
        package: QiCutCanvasTemplatePackage,
    ) -> Result<(QiCutInstalledCanvasTemplate, bool), QiCutPreferencesError> {
        let package = qicut_sanitize_canvas_template_package(&package)
            .map_err(QiCutPreferencesError::InvalidCanvasTemplates)?;
        let digest = qicut_canvas_template_package_digest(&package)?;
        let template_id = format!("{QICUT_CANVAS_TEMPLATE_ID_PREFIX}{digest}");
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        if let Some(existing) = registry
            .templates
            .iter()
            .find(|template| template.id == template_id)
        {
            return Ok((existing.clone(), false));
        }
        if registry.templates.len() >= QICUT_INSTALLED_CANVAS_TEMPLATE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasTemplates(format!(
                "library is limited to {QICUT_INSTALLED_CANVAS_TEMPLATE_LIMIT} installed templates"
            )));
        }
        let template = QiCutInstalledCanvasTemplate {
            id: template_id.clone(),
            sha256: digest,
            installed_at_unix_ms: qicut_canvas_template_now_unix_ms(),
            package,
        };
        registry.templates.insert(0, template.clone());
        registry.history.insert(
            0,
            QiCutCanvasTemplateHistoryEvent {
                project_id: "*".to_owned(),
                template_id,
                template_name: template.package.name.clone(),
                action: QiCutCanvasTemplateHistoryKind::Installed,
                board_id: None,
                at_unix_ms: template.installed_at_unix_ms,
            },
        );
        registry
            .history
            .truncate(QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT);
        self.save_registry(&registry)?;
        Ok((template, true))
    }

    pub fn remove(
        &self,
        template_id: &str,
    ) -> Result<QiCutInstalledCanvasTemplate, QiCutPreferencesError> {
        qicut_validate_canvas_template_id(template_id)?;
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let index = registry
            .templates
            .iter()
            .position(|template| template.id == template_id)
            .ok_or_else(|| QiCutPreferencesError::CanvasTemplateNotFound(template_id.to_owned()))?;
        let removed = registry.templates.remove(index);
        registry.history.insert(
            0,
            QiCutCanvasTemplateHistoryEvent {
                project_id: "*".to_owned(),
                template_id: removed.id.clone(),
                template_name: removed.package.name.clone(),
                action: QiCutCanvasTemplateHistoryKind::Removed,
                board_id: None,
                at_unix_ms: qicut_canvas_template_now_unix_ms(),
            },
        );
        registry
            .history
            .truncate(QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT);
        self.save_registry(&registry)?;
        Ok(removed)
    }

    pub fn record_applied(
        &self,
        project_id: &str,
        template_id: &str,
        template_name: &str,
        board_id: &str,
    ) -> Result<QiCutCanvasTemplateHistoryEvent, QiCutPreferencesError> {
        qicut_validate_canvas_history_key(project_id, "project_id", 160)?;
        qicut_validate_canvas_template_id(template_id)?;
        qicut_validate_canvas_history_key(template_name, "template_name", 1024)?;
        qicut_validate_canvas_history_key(board_id, "board_id", 96)?;
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let event = QiCutCanvasTemplateHistoryEvent {
            project_id: project_id.to_owned(),
            template_id: template_id.to_owned(),
            template_name: template_name.to_owned(),
            action: QiCutCanvasTemplateHistoryKind::Applied,
            board_id: Some(board_id.to_owned()),
            at_unix_ms: qicut_canvas_template_now_unix_ms(),
        };
        registry.history.insert(0, event.clone());
        registry
            .history
            .truncate(QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT);
        self.save_registry(&registry)?;
        Ok(event)
    }

    pub fn history(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<QiCutCanvasTemplateHistoryEvent>, QiCutPreferencesError> {
        qicut_validate_canvas_history_key(project_id, "project_id", 160)?;
        let _lock = self.lock()?;
        Ok(self
            .load_registry()?
            .history
            .into_iter()
            .filter(|event| event.project_id == project_id || event.project_id == "*")
            .take(limit.clamp(1, 100))
            .collect())
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.templates_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("Canvas template library path has no parent".into())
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

    fn load_registry(&self) -> Result<QiCutCanvasTemplateRegistry, QiCutPreferencesError> {
        let file = match File::open(&self.templates_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutCanvasTemplateRegistry::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_CANVAS_TEMPLATE_STORE_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_CANVAS_TEMPLATE_STORE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                "library exceeds its 52 MiB limit".to_owned(),
            ));
        }
        let registry: QiCutCanvasTemplateRegistry = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_CANVAS_TEMPLATE_STORE_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidCanvasTemplates(format!(
                "unsupported library schema version {}",
                registry.schema_version
            )));
        }
        if registry.templates.len() > QICUT_INSTALLED_CANVAS_TEMPLATE_LIMIT
            || registry.history.len() > QICUT_CANVAS_TEMPLATE_HISTORY_LIMIT
        {
            return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                "library exceeds its template or history count limit".to_owned(),
            ));
        }
        for (index, template) in registry.templates.iter().enumerate() {
            let sanitized = qicut_sanitize_canvas_template_package(&template.package)
                .map_err(QiCutPreferencesError::InvalidCanvasTemplates)?;
            if sanitized != template.package {
                return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                    "library contains package data that is not project-neutral".to_owned(),
                ));
            }
            let digest = qicut_canvas_template_package_digest(&template.package)?;
            if template.sha256 != digest
                || template.id != format!("{QICUT_CANVAS_TEMPLATE_ID_PREFIX}{digest}")
                || registry.templates[..index]
                    .iter()
                    .any(|previous| previous.id == template.id)
            {
                return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                    "library has a mismatched digest or duplicate template ID".to_owned(),
                ));
            }
        }
        for event in &registry.history {
            if event.project_id == "*" {
                if event.action == QiCutCanvasTemplateHistoryKind::Applied {
                    return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                        "global history cannot contain an applied event".to_owned(),
                    ));
                }
            } else {
                qicut_validate_canvas_history_key(&event.project_id, "project_id", 160)?;
            }
            qicut_validate_canvas_template_id(&event.template_id)?;
            qicut_validate_canvas_history_key(&event.template_name, "template_name", 1024)?;
            if let Some(board_id) = event.board_id.as_deref() {
                qicut_validate_canvas_history_key(board_id, "board_id", 96)?;
            }
            if (event.action == QiCutCanvasTemplateHistoryKind::Applied) != event.board_id.is_some()
            {
                return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                    "history event board ID does not match its action".to_owned(),
                ));
            }
        }
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutCanvasTemplateRegistry,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.templates_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("Canvas template library path has no parent".into())
        })?;
        let encoded = serde_json::to_vec_pretty(registry)?;
        if encoded.len() as u64 > QICUT_CANVAS_TEMPLATE_STORE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasTemplates(
                "library exceeds its 52 MiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Canvas-Template-Library-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.templates_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_canvas_template_package_digest(
    package: &QiCutCanvasTemplatePackage,
) -> Result<String, QiCutPreferencesError> {
    let encoded = serde_json::to_vec(package)?;
    if encoded.len() > QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES {
        return Err(QiCutPreferencesError::InvalidCanvasTemplates(format!(
            "template package exceeds its {QICUT_CANVAS_TEMPLATE_PACKAGE_MAX_BYTES}-byte limit"
        )));
    }
    let digest = Sha256::digest(encoded);
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn qicut_validate_canvas_template_id(template_id: &str) -> Result<(), QiCutPreferencesError> {
    let digest = template_id.strip_prefix(QICUT_CANVAS_TEMPLATE_ID_PREFIX);
    if digest.is_none_or(|digest| {
        digest.len() != 64
            || !digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }) {
        return Err(QiCutPreferencesError::InvalidCanvasTemplates(
            "template_id must be a content-addressed community:<sha256> ID".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_canvas_history_key(
    value: &str,
    name: &str,
    max_bytes: usize,
) -> Result<(), QiCutPreferencesError> {
    if value.trim().is_empty() || value.len() > max_bytes || value.chars().any(char::is_control) {
        return Err(QiCutPreferencesError::InvalidCanvasTemplates(format!(
            "{name} must be non-empty, at most {max_bytes} UTF-8 bytes, and contain no control characters"
        )));
    }
    Ok(())
}

fn qicut_canvas_template_now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

//! Persistent per-user favorites and recents for the QiCut Canvas material library.

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use qicut_project::{QiCutCanvasMaterialKind, qicut_canvas_material};
use serde::{Deserialize, Serialize};
use tempfile::Builder;

use super::{QiCutPreferencesError, qicut_user_config_directory};

pub const QICUT_CANVAS_MATERIAL_RECENT_LIMIT: usize = 24;
pub const QICUT_CANVAS_MATERIAL_FAVORITE_LIMIT: usize = 63;
const QICUT_CANVAS_MATERIAL_STORE_SCHEMA_VERSION: u32 = 1;
const QICUT_CANVAS_MATERIAL_STORE_FILE_NAME: &str = "QiCut-Canvas-Material-Library.json";
const QICUT_CANVAS_MATERIAL_STORE_LOCK_NAME: &str = "QiCut-Canvas-Material-Library.lock";
const QICUT_CANVAS_MATERIAL_STORE_FILE_LIMIT: u64 = 16 * 1024;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutCanvasMaterialKeepSet {
    favorites: Vec<String>,
    recent: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutCanvasMaterialRegistry {
    schema_version: u32,
    styles: QiCutCanvasMaterialKeepSet,
    effects: QiCutCanvasMaterialKeepSet,
}

impl Default for QiCutCanvasMaterialRegistry {
    fn default() -> Self {
        Self {
            schema_version: QICUT_CANVAS_MATERIAL_STORE_SCHEMA_VERSION,
            styles: QiCutCanvasMaterialKeepSet::default(),
            effects: QiCutCanvasMaterialKeepSet::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutCanvasMaterialStore {
    registry_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutCanvasMaterialStore {
    pub fn for_current_user() -> Result<Self, QiCutPreferencesError> {
        let config_directory = qicut_user_config_directory()?;
        Ok(Self {
            registry_path: config_directory.join(QICUT_CANVAS_MATERIAL_STORE_FILE_NAME),
            lock_path: config_directory.join(QICUT_CANVAS_MATERIAL_STORE_LOCK_NAME),
        })
    }

    pub fn favorites(
        &self,
        kind: QiCutCanvasMaterialKind,
    ) -> Result<Vec<String>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        let registry = self.load_registry()?;
        Ok(qicut_canvas_material_keep_set(&registry, kind)
            .favorites
            .clone())
    }

    pub fn recent(
        &self,
        kind: QiCutCanvasMaterialKind,
    ) -> Result<Vec<String>, QiCutPreferencesError> {
        let _lock = self.lock()?;
        let registry = self.load_registry()?;
        Ok(qicut_canvas_material_keep_set(&registry, kind)
            .recent
            .clone())
    }

    pub fn record_use(
        &self,
        kind: QiCutCanvasMaterialKind,
        id: &str,
    ) -> Result<(), QiCutPreferencesError> {
        qicut_validate_canvas_material_id(kind, id)?;
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let keep_set = qicut_canvas_material_keep_set_mut(&mut registry, kind);
        keep_set.recent.retain(|existing| existing != id);
        keep_set.recent.insert(0, id.to_owned());
        keep_set.recent.truncate(QICUT_CANVAS_MATERIAL_RECENT_LIMIT);
        self.save_registry(&registry)
    }

    pub fn toggle_favorite(
        &self,
        kind: QiCutCanvasMaterialKind,
        id: &str,
    ) -> Result<bool, QiCutPreferencesError> {
        qicut_validate_canvas_material_id(kind, id)?;
        let _lock = self.lock()?;
        let mut registry = self.load_registry()?;
        let favorites = &mut qicut_canvas_material_keep_set_mut(&mut registry, kind).favorites;
        if let Some(index) = favorites.iter().position(|existing| existing == id) {
            favorites.remove(index);
            self.save_registry(&registry)?;
            return Ok(false);
        }
        if favorites.len() >= QICUT_CANVAS_MATERIAL_FAVORITE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasMaterials(format!(
                "favorites exceed the {}-item limit",
                QICUT_CANVAS_MATERIAL_FAVORITE_LIMIT
            )));
        }
        favorites.insert(0, id.to_owned());
        self.save_registry(&registry)?;
        Ok(true)
    }

    fn lock(&self) -> Result<File, QiCutPreferencesError> {
        let parent = self.registry_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("Canvas material path has no parent".to_owned())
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

    fn load_registry(&self) -> Result<QiCutCanvasMaterialRegistry, QiCutPreferencesError> {
        let file = match File::open(&self.registry_path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutCanvasMaterialRegistry::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut raw = Vec::new();
        file.take(QICUT_CANVAS_MATERIAL_STORE_FILE_LIMIT + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > QICUT_CANVAS_MATERIAL_STORE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasMaterials(
                "library exceeds its 16 KiB limit".to_owned(),
            ));
        }
        let registry: QiCutCanvasMaterialRegistry = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_CANVAS_MATERIAL_STORE_SCHEMA_VERSION {
            return Err(QiCutPreferencesError::InvalidCanvasMaterials(format!(
                "unsupported library schema version {}",
                registry.schema_version
            )));
        }
        qicut_validate_canvas_material_keep_set(QiCutCanvasMaterialKind::Style, &registry.styles)?;
        qicut_validate_canvas_material_keep_set(
            QiCutCanvasMaterialKind::Effect,
            &registry.effects,
        )?;
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutCanvasMaterialRegistry,
    ) -> Result<(), QiCutPreferencesError> {
        let parent = self.registry_path.parent().ok_or_else(|| {
            QiCutPreferencesError::Unavailable("Canvas material path has no parent".to_owned())
        })?;
        let encoded = serde_json::to_vec_pretty(registry)?;
        if encoded.len() as u64 > QICUT_CANVAS_MATERIAL_STORE_FILE_LIMIT {
            return Err(QiCutPreferencesError::InvalidCanvasMaterials(
                "library exceeds its 16 KiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-Canvas-Material-Library-")
            .tempfile_in(parent)?;
        temporary.write_all(&encoded)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.registry_path)
            .map_err(|error| QiCutPreferencesError::Io(error.error))?;
        Ok(())
    }
}

fn qicut_canvas_material_keep_set(
    registry: &QiCutCanvasMaterialRegistry,
    kind: QiCutCanvasMaterialKind,
) -> &QiCutCanvasMaterialKeepSet {
    match kind {
        QiCutCanvasMaterialKind::Style => &registry.styles,
        QiCutCanvasMaterialKind::Effect => &registry.effects,
    }
}

fn qicut_canvas_material_keep_set_mut(
    registry: &mut QiCutCanvasMaterialRegistry,
    kind: QiCutCanvasMaterialKind,
) -> &mut QiCutCanvasMaterialKeepSet {
    match kind {
        QiCutCanvasMaterialKind::Style => &mut registry.styles,
        QiCutCanvasMaterialKind::Effect => &mut registry.effects,
    }
}

fn qicut_validate_canvas_material_id(
    kind: QiCutCanvasMaterialKind,
    id: &str,
) -> Result<(), QiCutPreferencesError> {
    if qicut_canvas_material(kind, id).is_none() {
        return Err(QiCutPreferencesError::InvalidCanvasMaterials(format!(
            "unknown {:?} ID {id:?}",
            kind
        )));
    }
    Ok(())
}

fn qicut_validate_canvas_material_keep_set(
    kind: QiCutCanvasMaterialKind,
    keep_set: &QiCutCanvasMaterialKeepSet,
) -> Result<(), QiCutPreferencesError> {
    if keep_set.favorites.len() > QICUT_CANVAS_MATERIAL_FAVORITE_LIMIT
        || keep_set.recent.len() > QICUT_CANVAS_MATERIAL_RECENT_LIMIT
    {
        return Err(QiCutPreferencesError::InvalidCanvasMaterials(
            "favorite or recent list exceeds its item limit".to_owned(),
        ));
    }
    for ids in [&keep_set.favorites, &keep_set.recent] {
        let mut seen = BTreeSet::new();
        for id in ids {
            qicut_validate_canvas_material_id(kind, id)?;
            if !seen.insert(id) {
                return Err(QiCutPreferencesError::InvalidCanvasMaterials(
                    "favorite or recent list contains a duplicate ID".to_owned(),
                ));
            }
        }
    }
    Ok(())
}

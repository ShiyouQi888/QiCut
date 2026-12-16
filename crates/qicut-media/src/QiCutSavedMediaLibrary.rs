//! Persistent, per-user library for media reused across QiCut projects.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use thiserror::Error;

const QICUT_SAVED_MEDIA_MAX_ENTRIES: usize = 20_000;
const QICUT_SAVED_MEDIA_MAX_DEPTH: usize = 12;
const QICUT_SAVED_MEDIA_MAX_PAGE_SIZE: usize = 100;
const QICUT_SAVED_MEDIA_MAX_QUERY_BYTES: usize = 256;
const QICUT_SAVED_BUNDLE_MANIFEST: &str = "QiCut-Saved-Bundle.json";
const QICUT_SAVED_BUNDLE_MAX_BYTES: u64 = 16 * 1024 * 1024;
const QICUT_SAVED_BUNDLE_MAX_ASSETS: usize = 32;

#[derive(Debug, Deserialize, Serialize)]
struct QiCutSavedBundleManifest {
    version: u32,
    payload: serde_json::Value,
    assets: Vec<QiCutSavedBundleAsset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    luts: Vec<QiCutSavedBundleAsset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fonts: Vec<QiCutSavedBundleAsset>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct QiCutSavedBundleAsset {
    pub asset_id: String,
    pub filename: String,
}

pub struct QiCutSavedBundle {
    pub payload: serde_json::Value,
    pub assets: Vec<(String, PathBuf)>,
    pub luts: Vec<(String, PathBuf)>,
    pub fonts: Vec<(String, PathBuf)>,
}

#[derive(Debug, Error)]
pub enum QiCutSavedMediaLibraryError {
    #[error("saved media path is invalid: {0}")]
    InvalidPath(String),
    #[error("saved media path is unsafe: {0}")]
    UnsafePath(String),
    #[error("saved media item already exists: {0}")]
    AlreadyExists(String),
    #[error("saved media item was not found: {0}")]
    NotFound(String),
    #[error("saved media item has the wrong type: {0}")]
    WrongType(String),
    #[error("saved media query or page limits are invalid")]
    InvalidQuery,
    #[error("saved media library operation failed: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutSavedMediaEntryKind {
    File,
    Folder,
    Bundle,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutSavedMediaEntry {
    /// Library-relative path using `/` separators.
    pub relative_path: String,
    pub name: String,
    pub kind: QiCutSavedMediaEntryKind,
    pub size_bytes: Option<u64>,
    pub modified_unix_ms: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutSavedMediaPage {
    pub directory: String,
    pub offset: usize,
    pub total_matches: usize,
    pub truncated: bool,
    pub entries: Vec<QiCutSavedMediaEntry>,
}

/// Filesystem-backed personal media library. All exposed paths are relative to this root.
#[derive(Clone, Debug)]
pub struct QiCutSavedMediaLibrary {
    root: PathBuf,
}

impl QiCutSavedMediaLibrary {
    pub fn for_current_user() -> Result<Self, QiCutSavedMediaLibraryError> {
        let root = if let Some(root) = env::var_os("QICUT_SAVED_MEDIA_ROOT") {
            PathBuf::from(root)
        } else {
            qicut_default_saved_media_root()?
        };
        Self::new(root)
    }

    pub fn new(root: impl Into<PathBuf>) -> Result<Self, QiCutSavedMediaLibraryError> {
        let root = root.into();
        if !root.is_absolute() || root.to_string_lossy().starts_with("\\\\") {
            return Err(QiCutSavedMediaLibraryError::UnsafePath(
                "the library root must be an absolute local path".to_owned(),
            ));
        }
        match fs::symlink_metadata(&root) {
            Ok(metadata) if qicut_saved_media_is_link(&metadata) => {
                return Err(QiCutSavedMediaLibraryError::UnsafePath(
                    "the library root cannot be a symbolic link".to_owned(),
                ));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(QiCutSavedMediaLibraryError::WrongType(
                    "the library root must be a directory".to_owned(),
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(&root)?;
            }
            Err(error) => return Err(error.into()),
        }
        let root = fs::canonicalize(root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Publish a self-contained editable bundle after all source files have been copied.
    pub fn save_bundle(
        &self,
        relative_path: &str,
        payload: serde_json::Value,
        assets: &[(String, PathBuf)],
    ) -> Result<(), QiCutSavedMediaLibraryError> {
        self.save_bundle_with_dependencies(relative_path, payload, assets, &[], &[])
    }

    pub fn save_bundle_with_luts(
        &self,
        relative_path: &str,
        payload: serde_json::Value,
        assets: &[(String, PathBuf)],
        luts: &[(String, PathBuf)],
    ) -> Result<(), QiCutSavedMediaLibraryError> {
        self.save_bundle_with_dependencies(relative_path, payload, assets, luts, &[])
    }

    pub fn save_bundle_with_dependencies(
        &self,
        relative_path: &str,
        payload: serde_json::Value,
        assets: &[(String, PathBuf)],
        luts: &[(String, PathBuf)],
        fonts: &[(String, PathBuf)],
    ) -> Result<(), QiCutSavedMediaLibraryError> {
        if assets.len() > QICUT_SAVED_BUNDLE_MAX_ASSETS
            || luts.len() > QICUT_SAVED_BUNDLE_MAX_ASSETS
            || fonts.len() > 64
        {
            return Err(QiCutSavedMediaLibraryError::InvalidQuery);
        }
        let components = qicut_saved_media_components(relative_path)?;
        let (name, parents) = components
            .split_last()
            .ok_or(QiCutSavedMediaLibraryError::InvalidQuery)?;
        let parent = self.resolve_directory_components(parents)?;
        let destination = parent.join(name);
        if fs::symlink_metadata(&destination).is_ok() {
            return Err(QiCutSavedMediaLibraryError::AlreadyExists(
                relative_path.to_owned(),
            ));
        }
        let temporary = tempfile::Builder::new()
            .prefix("QiCut-Bundle-")
            .tempdir_in(&parent)?;
        let mut records = Vec::with_capacity(assets.len());
        let mut ids = std::collections::HashSet::new();
        for (index, (id, source)) in assets.iter().enumerate() {
            if id.is_empty() || !ids.insert(id) {
                return Err(QiCutSavedMediaLibraryError::InvalidQuery);
            }
            let metadata = fs::symlink_metadata(source)?;
            if qicut_saved_media_is_link(&metadata) || !metadata.is_file() {
                return Err(QiCutSavedMediaLibraryError::WrongType(id.clone()));
            }
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 12
                        && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
                });
            let filename = extension.map_or_else(
                || format!("asset-{index}"),
                |extension| format!("asset-{index}.{extension}"),
            );
            let mut input = fs::File::open(source)?;
            let mut output = fs::File::create(temporary.path().join(&filename))?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            records.push(QiCutSavedBundleAsset {
                asset_id: id.clone(),
                filename,
            });
        }
        let mut lut_records = Vec::with_capacity(luts.len());
        let mut lut_ids = std::collections::HashSet::new();
        for (index, (id, source)) in luts.iter().enumerate() {
            if id.is_empty() || !lut_ids.insert(id) {
                return Err(QiCutSavedMediaLibraryError::InvalidQuery);
            }
            let metadata = fs::symlink_metadata(source)?;
            if qicut_saved_media_is_link(&metadata)
                || !metadata.is_file()
                || metadata.len() > 128 * 1024 * 1024
            {
                return Err(QiCutSavedMediaLibraryError::WrongType(id.clone()));
            }
            let filename = format!("lut-{index}.cube");
            let mut input = fs::File::open(source)?;
            let mut output = fs::File::create(temporary.path().join(&filename))?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            lut_records.push(QiCutSavedBundleAsset {
                asset_id: id.clone(),
                filename,
            });
        }
        let mut font_records = Vec::with_capacity(fonts.len());
        let mut font_ids = std::collections::HashSet::new();
        for (index, (id, source)) in fonts.iter().enumerate() {
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .map(str::to_ascii_lowercase);
            let Some(extension) = extension.filter(|value| matches!(value.as_str(), "ttf" | "otf"))
            else {
                return Err(QiCutSavedMediaLibraryError::WrongType(id.clone()));
            };
            let metadata = fs::symlink_metadata(source)?;
            if id.is_empty()
                || !font_ids.insert(id)
                || qicut_saved_media_is_link(&metadata)
                || !metadata.is_file()
                || metadata.len() > 32 * 1024 * 1024
            {
                return Err(QiCutSavedMediaLibraryError::WrongType(id.clone()));
            }
            let filename = format!("font-{index}.{extension}");
            let mut input = fs::File::open(source)?;
            let mut output = fs::File::create(temporary.path().join(&filename))?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            font_records.push(QiCutSavedBundleAsset {
                asset_id: id.clone(),
                filename,
            });
        }
        let manifest = serde_json::to_vec(&QiCutSavedBundleManifest {
            version: 1,
            payload,
            assets: records,
            luts: lut_records,
            fonts: font_records,
        })
        .map_err(io::Error::other)?;
        if manifest.len() as u64 > QICUT_SAVED_BUNDLE_MAX_BYTES {
            return Err(QiCutSavedMediaLibraryError::InvalidQuery);
        }
        let mut file = fs::File::create(temporary.path().join(QICUT_SAVED_BUNDLE_MANIFEST))?;
        file.write_all(&manifest)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temporary.path(), destination)?;
        Ok(())
    }

    pub fn load_bundle(
        &self,
        relative_path: &str,
    ) -> Result<QiCutSavedBundle, QiCutSavedMediaLibraryError> {
        use std::io::Read;
        let directory = self.resolve_directory(relative_path)?;
        let manifest_path = directory.join(QICUT_SAVED_BUNDLE_MANIFEST);
        let metadata = fs::symlink_metadata(&manifest_path)?;
        if qicut_saved_media_is_link(&metadata)
            || !metadata.is_file()
            || metadata.len() > QICUT_SAVED_BUNDLE_MAX_BYTES
        {
            return Err(QiCutSavedMediaLibraryError::UnsafePath(
                relative_path.to_owned(),
            ));
        }
        let mut bytes = Vec::new();
        fs::File::open(manifest_path)?
            .take(QICUT_SAVED_BUNDLE_MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > QICUT_SAVED_BUNDLE_MAX_BYTES {
            return Err(QiCutSavedMediaLibraryError::InvalidQuery);
        }
        let manifest: QiCutSavedBundleManifest =
            serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if manifest.version != 1
            || manifest.assets.len() > QICUT_SAVED_BUNDLE_MAX_ASSETS
            || manifest.luts.len() > QICUT_SAVED_BUNDLE_MAX_ASSETS
            || manifest.fonts.len() > 64
        {
            return Err(QiCutSavedMediaLibraryError::InvalidQuery);
        }
        let mut assets = Vec::with_capacity(manifest.assets.len());
        let mut ids = std::collections::HashSet::new();
        for asset in manifest.assets {
            if asset.asset_id.is_empty()
                || !ids.insert(asset.asset_id.clone())
                || qicut_saved_media_components(&asset.filename)?.len() != 1
            {
                return Err(QiCutSavedMediaLibraryError::InvalidQuery);
            }
            let path = self.resolve_file(&format!("{relative_path}/{}", asset.filename))?;
            assets.push((asset.asset_id, path));
        }
        let mut luts = Vec::with_capacity(manifest.luts.len());
        let mut lut_ids = std::collections::HashSet::new();
        for lut in manifest.luts {
            if lut.asset_id.is_empty()
                || !lut_ids.insert(lut.asset_id.clone())
                || qicut_saved_media_components(&lut.filename)?.len() != 1
            {
                return Err(QiCutSavedMediaLibraryError::InvalidQuery);
            }
            let path = self.resolve_file(&format!("{relative_path}/{}", lut.filename))?;
            luts.push((lut.asset_id, path));
        }
        let mut fonts = Vec::with_capacity(manifest.fonts.len());
        let mut font_ids = std::collections::HashSet::new();
        for font in manifest.fonts {
            if font.asset_id.is_empty()
                || !font_ids.insert(font.asset_id.clone())
                || qicut_saved_media_components(&font.filename)?.len() != 1
            {
                return Err(QiCutSavedMediaLibraryError::InvalidQuery);
            }
            let path = self.resolve_file(&format!("{relative_path}/{}", font.filename))?;
            fonts.push((font.asset_id, path));
        }
        Ok(QiCutSavedBundle {
            payload: manifest.payload,
            assets,
            luts,
            fonts,
        })
    }

    pub fn list(
        &self,
        directory: &str,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<QiCutSavedMediaPage, QiCutSavedMediaLibraryError> {
        qicut_validate_saved_media_query(query, offset, limit)?;
        let directory_path = self.resolve_directory(directory)?;
        let mut matches = Vec::new();
        let mut truncated = false;
        for (visited, item) in fs::read_dir(&directory_path)?.enumerate() {
            if visited >= QICUT_SAVED_MEDIA_MAX_ENTRIES {
                truncated = true;
                break;
            }
            let item = item?;
            let path = item.path();
            let metadata = fs::symlink_metadata(&path)?;
            if qicut_saved_media_is_link(&metadata) {
                continue;
            }
            let Some(relative_path) = self.relative_path_string(&path) else {
                continue;
            };
            let name = item.file_name().to_string_lossy().into_owned();
            if !qicut_saved_media_matches(&relative_path, query) {
                continue;
            }
            matches.push(qicut_saved_media_entry_at(
                relative_path,
                name,
                &metadata,
                &path,
            ));
        }
        matches.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.relative_path.cmp(&right.relative_path))
        });
        Ok(qicut_saved_media_page(
            directory, matches, offset, limit, truncated,
        ))
    }

    pub fn search(
        &self,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<QiCutSavedMediaPage, QiCutSavedMediaLibraryError> {
        qicut_validate_saved_media_query(query, offset, limit)?;
        let mut pending = vec![(self.root.clone(), 0_usize)];
        let mut matches = Vec::new();
        let mut visited = 0_usize;
        let mut truncated = false;
        while let Some((directory, depth)) = pending.pop() {
            if depth > QICUT_SAVED_MEDIA_MAX_DEPTH {
                truncated = true;
                continue;
            }
            for item in fs::read_dir(&directory)? {
                if visited >= QICUT_SAVED_MEDIA_MAX_ENTRIES {
                    truncated = true;
                    break;
                }
                visited += 1;
                let item = item?;
                let path = item.path();
                let metadata = fs::symlink_metadata(&path)?;
                if qicut_saved_media_is_link(&metadata) {
                    continue;
                }
                let Some(relative_path) = self.relative_path_string(&path) else {
                    continue;
                };
                let name = item.file_name().to_string_lossy().into_owned();
                if qicut_saved_media_matches(&relative_path, query) {
                    matches.push(qicut_saved_media_entry_at(
                        relative_path.clone(),
                        name,
                        &metadata,
                        &path,
                    ));
                }
                if metadata.is_dir() && !qicut_saved_media_is_bundle(&path) {
                    if depth < QICUT_SAVED_MEDIA_MAX_DEPTH {
                        pending.push((path, depth + 1));
                    } else {
                        truncated = true;
                    }
                }
            }
            if visited >= QICUT_SAVED_MEDIA_MAX_ENTRIES {
                break;
            }
        }
        matches.sort_by(|left, right| {
            left.relative_path
                .to_lowercase()
                .cmp(&right.relative_path.to_lowercase())
                .then_with(|| left.relative_path.cmp(&right.relative_path))
        });
        Ok(qicut_saved_media_page(
            "", matches, offset, limit, truncated,
        ))
    }

    pub fn create_folder(
        &self,
        relative_path: &str,
    ) -> Result<QiCutSavedMediaEntry, QiCutSavedMediaLibraryError> {
        let components = qicut_saved_media_components(relative_path)?;
        let name = components
            .last()
            .cloned()
            .ok_or_else(|| QiCutSavedMediaLibraryError::InvalidPath(relative_path.to_owned()))?;
        let parent = self.resolve_directory_components(&components[..components.len() - 1])?;
        let destination = parent.join(&name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(QiCutSavedMediaLibraryError::AlreadyExists(
                    relative_path.to_owned(),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::create_dir(&destination)?;
        let metadata = fs::symlink_metadata(&destination)?;
        Ok(qicut_saved_media_entry(
            qicut_join_components(&components),
            name,
            &metadata,
        ))
    }

    /// Copy a regular file into the library without replacing an existing item.
    pub fn add_file(
        &self,
        source: &Path,
        relative_path: &str,
    ) -> Result<QiCutSavedMediaEntry, QiCutSavedMediaLibraryError> {
        let components = qicut_saved_media_components(relative_path)?;
        let name = components
            .last()
            .cloned()
            .ok_or_else(|| QiCutSavedMediaLibraryError::InvalidPath(relative_path.to_owned()))?;
        let source_metadata = fs::symlink_metadata(source)?;
        if qicut_saved_media_is_link(&source_metadata) || !source_metadata.is_file() {
            return Err(QiCutSavedMediaLibraryError::WrongType(
                "saved media can only be copied from a regular file".to_owned(),
            ));
        }
        let source = fs::canonicalize(source)?;
        let parent = self.resolve_directory_components(&components[..components.len() - 1])?;
        let destination = parent.join(&name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(QiCutSavedMediaLibraryError::AlreadyExists(
                    relative_path.to_owned(),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }

        let mut input = fs::File::open(source)?;
        let mut temporary = NamedTempFile::new_in(&parent)?;
        io::copy(&mut input, temporary.as_file_mut())?;
        temporary.as_file_mut().flush()?;
        temporary.as_file().sync_all()?;
        temporary.persist_noclobber(&destination).map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                QiCutSavedMediaLibraryError::AlreadyExists(relative_path.to_owned())
            } else {
                QiCutSavedMediaLibraryError::Io(error.error)
            }
        })?;
        let metadata = fs::symlink_metadata(&destination)?;
        Ok(qicut_saved_media_entry(
            qicut_join_components(&components),
            name,
            &metadata,
        ))
    }

    pub fn remove_file(&self, relative_path: &str) -> Result<(), QiCutSavedMediaLibraryError> {
        let path = self.resolve_existing(relative_path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if qicut_saved_media_is_link(&metadata) || !metadata.is_file() {
            return Err(QiCutSavedMediaLibraryError::WrongType(
                relative_path.to_owned(),
            ));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    pub fn remove_empty_folder(
        &self,
        relative_path: &str,
    ) -> Result<(), QiCutSavedMediaLibraryError> {
        let path = self.resolve_existing(relative_path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if qicut_saved_media_is_link(&metadata) || !metadata.is_dir() {
            return Err(QiCutSavedMediaLibraryError::WrongType(
                relative_path.to_owned(),
            ));
        }
        fs::remove_dir(path)?;
        Ok(())
    }

    /// Remove a recognized bundle only when its directory contains exactly its declared files.
    pub fn remove_bundle(&self, relative_path: &str) -> Result<(), QiCutSavedMediaLibraryError> {
        let bundle = self.load_bundle(relative_path)?;
        let directory = self.resolve_directory(relative_path)?;
        let mut expected = bundle
            .assets
            .into_iter()
            .chain(bundle.luts)
            .chain(bundle.fonts)
            .map(|(_, path)| path)
            .collect::<std::collections::HashSet<_>>();
        expected.insert(directory.join(QICUT_SAVED_BUNDLE_MANIFEST));
        let mut actual = std::collections::HashSet::new();
        for item in fs::read_dir(&directory)? {
            let item = item?;
            let metadata = fs::symlink_metadata(item.path())?;
            if qicut_saved_media_is_link(&metadata)
                || !metadata.is_file()
                || !expected.contains(&item.path())
            {
                return Err(QiCutSavedMediaLibraryError::UnsafePath(
                    relative_path.to_owned(),
                ));
            }
            actual.insert(item.path());
        }
        if actual != expected {
            return Err(QiCutSavedMediaLibraryError::UnsafePath(
                relative_path.to_owned(),
            ));
        }
        for path in actual {
            fs::remove_file(path)?;
        }
        fs::remove_dir(directory)?;
        Ok(())
    }

    /// Move or rename one file inside the library without replacing an existing item.
    pub fn move_file(
        &self,
        source_relative_path: &str,
        destination_relative_path: &str,
    ) -> Result<QiCutSavedMediaEntry, QiCutSavedMediaLibraryError> {
        if source_relative_path == destination_relative_path {
            return Err(QiCutSavedMediaLibraryError::InvalidPath(
                "source and destination paths must differ".to_owned(),
            ));
        }
        let source = self.resolve_file(source_relative_path)?;
        let entry = self.add_file(&source, destination_relative_path)?;
        self.remove_file(source_relative_path)?;
        Ok(entry)
    }

    /// Move a folder or editable bundle within the library. Existing destinations are rejected.
    pub fn move_folder(
        &self,
        source_relative_path: &str,
        destination_relative_path: &str,
    ) -> Result<QiCutSavedMediaEntry, QiCutSavedMediaLibraryError> {
        let source = self.resolve_existing(source_relative_path)?;
        let metadata = fs::symlink_metadata(&source)?;
        if qicut_saved_media_is_link(&metadata) || !metadata.is_dir() {
            return Err(QiCutSavedMediaLibraryError::WrongType(
                source_relative_path.to_owned(),
            ));
        }
        let components = qicut_saved_media_components(destination_relative_path)?;
        let (name, parents) = components
            .split_last()
            .ok_or(QiCutSavedMediaLibraryError::InvalidQuery)?;
        let parent = self.resolve_directory_components(parents)?;
        if parent.starts_with(&source) {
            return Err(QiCutSavedMediaLibraryError::InvalidPath(
                destination_relative_path.to_owned(),
            ));
        }
        let destination = parent.join(name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(QiCutSavedMediaLibraryError::AlreadyExists(
                    destination_relative_path.to_owned(),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        fs::rename(source, &destination)?;
        let metadata = fs::symlink_metadata(&destination)?;
        Ok(qicut_saved_media_entry_at(
            qicut_join_components(&components),
            name.clone(),
            &metadata,
            &destination,
        ))
    }

    pub fn resolve_file(
        &self,
        relative_path: &str,
    ) -> Result<PathBuf, QiCutSavedMediaLibraryError> {
        let path = self.resolve_existing(relative_path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if qicut_saved_media_is_link(&metadata) || !metadata.is_file() {
            return Err(QiCutSavedMediaLibraryError::WrongType(
                relative_path.to_owned(),
            ));
        }
        fs::canonicalize(path).map_err(Into::into)
    }

    fn resolve_existing(
        &self,
        relative_path: &str,
    ) -> Result<PathBuf, QiCutSavedMediaLibraryError> {
        let components = qicut_saved_media_components(relative_path)?;
        let mut path = self.root.clone();
        for component in components {
            path.push(component);
            let metadata = fs::symlink_metadata(&path).map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    QiCutSavedMediaLibraryError::NotFound(relative_path.to_owned())
                } else {
                    error.into()
                }
            })?;
            if qicut_saved_media_is_link(&metadata) {
                return Err(QiCutSavedMediaLibraryError::UnsafePath(
                    relative_path.to_owned(),
                ));
            }
        }
        Ok(path)
    }

    fn resolve_directory(
        &self,
        relative_path: &str,
    ) -> Result<PathBuf, QiCutSavedMediaLibraryError> {
        if relative_path.is_empty() {
            return Ok(self.root.clone());
        }
        let components = qicut_saved_media_components(relative_path)?;
        self.resolve_directory_components(&components)
    }

    fn resolve_directory_components(
        &self,
        components: &[String],
    ) -> Result<PathBuf, QiCutSavedMediaLibraryError> {
        let mut path = self.root.clone();
        for component in components {
            path.push(component);
            let metadata = fs::symlink_metadata(&path).map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    QiCutSavedMediaLibraryError::NotFound(path.display().to_string())
                } else {
                    error.into()
                }
            })?;
            if qicut_saved_media_is_link(&metadata) {
                return Err(QiCutSavedMediaLibraryError::UnsafePath(
                    path.display().to_string(),
                ));
            }
            if !metadata.is_dir() {
                return Err(QiCutSavedMediaLibraryError::WrongType(
                    path.display().to_string(),
                ));
            }
        }
        Ok(path)
    }

    fn relative_path_string(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(&self.root).ok()?;
        let components = relative
            .components()
            .map(|component| component.as_os_str().to_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?;
        Some(qicut_join_components(&components))
    }
}

fn qicut_default_saved_media_root() -> Result<PathBuf, QiCutSavedMediaLibraryError> {
    #[cfg(target_os = "windows")]
    {
        let profile = env::var_os("USERPROFILE").ok_or_else(|| {
            QiCutSavedMediaLibraryError::UnsafePath(
                "USERPROFILE is not available; set QICUT_SAVED_MEDIA_ROOT".to_owned(),
            )
        })?;
        Ok(PathBuf::from(profile)
            .join("Videos")
            .join("QiCut")
            .join("Saved"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(data_home) = env::var_os("XDG_DATA_HOME") {
            return Ok(PathBuf::from(data_home).join("QiCut").join("Saved"));
        }
        let home = env::var_os("HOME").ok_or_else(|| {
            QiCutSavedMediaLibraryError::UnsafePath(
                "HOME is not available; set QICUT_SAVED_MEDIA_ROOT".to_owned(),
            )
        })?;
        Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("QiCut")
            .join("Saved"))
    }
}

fn qicut_saved_media_is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const QICUT_FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & QICUT_FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn qicut_validate_saved_media_query(
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<(), QiCutSavedMediaLibraryError> {
    if query.len() > QICUT_SAVED_MEDIA_MAX_QUERY_BYTES
        || limit == 0
        || limit > QICUT_SAVED_MEDIA_MAX_PAGE_SIZE
        || offset > QICUT_SAVED_MEDIA_MAX_ENTRIES
    {
        return Err(QiCutSavedMediaLibraryError::InvalidQuery);
    }
    Ok(())
}

fn qicut_saved_media_components(
    relative_path: &str,
) -> Result<Vec<String>, QiCutSavedMediaLibraryError> {
    if relative_path.is_empty()
        || relative_path.len() > 32_768
        || relative_path
            .chars()
            .any(|character| matches!(character, '\\' | ':' | '\0'))
        || relative_path.starts_with('/')
    {
        return Err(QiCutSavedMediaLibraryError::InvalidPath(
            relative_path.to_owned(),
        ));
    }
    let components = relative_path
        .split('/')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if components.iter().any(|component| {
        component.is_empty()
            || component == "."
            || component == ".."
            || component.len() > 255
            || component.ends_with(['.', ' '])
            || component
                .chars()
                .any(|character| matches!(character, '<' | '>' | '"' | '|' | '?' | '*'))
            || component.chars().any(char::is_control)
            || qicut_saved_media_is_reserved_name(component)
    }) {
        return Err(QiCutSavedMediaLibraryError::InvalidPath(
            relative_path.to_owned(),
        ));
    }
    Ok(components)
}

fn qicut_saved_media_is_reserved_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

fn qicut_saved_media_matches(path: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || path.to_lowercase().contains(&query)
}

fn qicut_saved_media_entry(
    relative_path: String,
    name: String,
    metadata: &fs::Metadata,
) -> QiCutSavedMediaEntry {
    QiCutSavedMediaEntry {
        relative_path,
        name,
        kind: if metadata.is_dir() {
            QiCutSavedMediaEntryKind::Folder
        } else {
            QiCutSavedMediaEntryKind::File
        },
        size_bytes: metadata.is_file().then_some(metadata.len()),
        modified_unix_ms: metadata
            .modified()
            .ok()
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64),
    }
}

fn qicut_saved_media_is_bundle(path: &Path) -> bool {
    fs::symlink_metadata(path.join(QICUT_SAVED_BUNDLE_MANIFEST))
        .is_ok_and(|metadata| metadata.is_file() && !qicut_saved_media_is_link(&metadata))
}

fn qicut_saved_media_entry_at(
    relative_path: String,
    name: String,
    metadata: &fs::Metadata,
    path: &Path,
) -> QiCutSavedMediaEntry {
    let mut entry = qicut_saved_media_entry(relative_path, name, metadata);
    if metadata.is_dir() && qicut_saved_media_is_bundle(path) {
        entry.kind = QiCutSavedMediaEntryKind::Bundle;
    }
    entry
}

fn qicut_saved_media_page(
    directory: &str,
    matches: Vec<QiCutSavedMediaEntry>,
    offset: usize,
    limit: usize,
    truncated: bool,
) -> QiCutSavedMediaPage {
    let total_matches = matches.len();
    let entries = matches.into_iter().skip(offset).take(limit).collect();
    QiCutSavedMediaPage {
        directory: directory.to_owned(),
        offset,
        total_matches,
        truncated,
        entries,
    }
}

fn qicut_join_components(components: &[String]) -> String {
    components.join("/")
}

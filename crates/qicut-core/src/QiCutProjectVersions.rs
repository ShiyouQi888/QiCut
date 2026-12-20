//! Durable, immutable whole-project versions for QiCut.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::QiCutProject;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::{
    QICUT_MANIFEST_NAME, QiCutCoreError, qicut_atomic_write_json, qicut_resolve_asset_path,
    qicut_state_file_exists,
};

const QICUT_PROJECT_VERSIONS_FILE_NAME: &str = "QiCut-Versions.json";
const QICUT_PROJECT_VERSION_DIRECTORY: &str = "QiCut-Versions";
const QICUT_PROJECT_VERSION_SNAPSHOT_FILE_NAME: &str = "QiCut-Version.json";
const QICUT_PROJECT_VERSIONS_SCHEMA_VERSION: u32 = 1;
const QICUT_PROJECT_VERSION_LIMIT: usize = 1_024;
const QICUT_PROJECT_VERSION_CATALOG_MAX_BYTES: u64 = 4 << 20;
const QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES: u64 = 128 << 20;
const QICUT_PROJECT_VERSION_FILE_LIMIT: usize = 20_000;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionInfo {
    pub version_id: String,
    pub project_id: String,
    pub name: String,
    pub created_at_unix_ms: u64,
    pub project_revision: u64,
    pub operation_id: String,
    pub manifest_sha256: String,
    pub file_count: usize,
    pub media_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_at_unix_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutProjectVersionFileKind {
    ProjectManifest,
    Media,
    Lut,
    Font,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutProjectVersionFileChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionFileState {
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionFileChange {
    pub kind: QiCutProjectVersionFileKind,
    pub item_id: String,
    pub name: String,
    pub change: QiCutProjectVersionFileChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<QiCutProjectVersionFileState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<QiCutProjectVersionFileState>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionDiffSummary {
    /// Counts include `QiCut.project.json` as a file alongside registered media, LUTs, and fonts.
    pub files_before: usize,
    pub files_after: usize,
    pub added_files: usize,
    pub removed_files: usize,
    pub modified_files: usize,
    pub unchanged_files: usize,
    pub file_bytes_before: u64,
    pub file_bytes_after: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionDiffPage {
    pub from_version: QiCutProjectVersionInfo,
    pub to_version: QiCutProjectVersionInfo,
    pub summary: QiCutProjectVersionDiffSummary,
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<usize>,
    pub changes: Vec<QiCutProjectVersionFileChange>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutProjectVersionCatalog {
    schema_version: u32,
    project_id: String,
    versions: Vec<QiCutProjectVersionInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutProjectVersionSnapshot {
    schema_version: u32,
    version_id: String,
    project_id: String,
    name: String,
    created_at_unix_ms: u64,
    project_revision: u64,
    manifest_sha256: String,
    files: Vec<QiCutProjectVersionFile>,
    project: QiCutProject,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutProjectVersionFile {
    relative_path: String,
    size: u64,
    sha256: String,
}

pub(super) fn qicut_save_project_version(
    project_root: &Path,
    project: &QiCutProject,
    asset_sources: &BTreeMap<String, PathBuf>,
    name: &str,
    operation_id: &str,
) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
    qicut_validate_version_name(name)?;
    qicut_validate_operation_id(operation_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let mut catalog = qicut_load_catalog(&root, &project.project_id)?;
    if let Some(existing) = catalog
        .versions
        .iter()
        .find(|version| version.operation_id == operation_id)
    {
        if existing.name == name && existing.project_revision == project.revision {
            return Ok(existing.clone());
        }
        return Err(QiCutCoreError::OperationIdReused);
    }
    if catalog.versions.len() >= QICUT_PROJECT_VERSION_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project history reached its {QICUT_PROJECT_VERSION_LIMIT}-version limit"
        )));
    }

    let created_at_unix_ms = qicut_unix_time_ms()?;
    let version_id = qicut_new_version_id(&catalog)?;
    let mut versioned_project = project.clone();
    let mut files = BTreeMap::<String, QiCutProjectVersionFile>::new();

    for asset in &mut versioned_project.assets {
        let source = asset_sources
            .get(&asset.id)
            .ok_or_else(|| QiCutCoreError::InvalidAssetPath(asset.relative_path.clone()))?;
        let (relative_path, file) = qicut_copy_content_addressed_asset(&root, source)?;
        files.insert(relative_path.clone(), file);
        asset.relative_path = relative_path;
        asset.linked_source_path = None;
    }

    for lut in &mut versioned_project.luts {
        let source = qicut_resolve_asset_path(&root.join(QICUT_MANIFEST_NAME), &lut.relative_path)?;
        let relative_path = format!("media/luts/versions/{version_id}/{}.cube", lut.id);
        let file = qicut_copy_to_relative_path(&root, &source, &relative_path)?;
        files.insert(relative_path.clone(), file);
        lut.relative_path = relative_path;
    }

    for font in &mut versioned_project.fonts {
        let source =
            qicut_resolve_asset_path(&root.join(QICUT_MANIFEST_NAME), &font.relative_path)?;
        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|value| matches!(value.as_str(), "ttf" | "otf"))
            .ok_or_else(|| QiCutCoreError::InvalidAssetPath(font.relative_path.clone()))?;
        let relative_path = format!(
            "media/fonts/versions/{version_id}/{}.{}",
            font.id, extension
        );
        let file = qicut_copy_to_relative_path(&root, &source, &relative_path)?;
        files.insert(relative_path.clone(), file);
        font.relative_path = relative_path;
    }

    if files.len() > QICUT_PROJECT_VERSION_FILE_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project version exceeds its {QICUT_PROJECT_VERSION_FILE_LIMIT}-file limit"
        )));
    }
    let media_bytes = files.values().try_fold(0_u64, |total, file| {
        total.checked_add(file.size).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("project version media size overflow".to_owned())
        })
    })?;
    let project_bytes = serde_json::to_vec(&versioned_project)?;
    if project_bytes.len() as u64 > QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project version manifest exceeds the {} MiB limit",
            QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES >> 20
        )));
    }
    let manifest_sha256 = qicut_sha256(&project_bytes);
    let snapshot = QiCutProjectVersionSnapshot {
        schema_version: QICUT_PROJECT_VERSIONS_SCHEMA_VERSION,
        version_id: version_id.clone(),
        project_id: project.project_id.clone(),
        name: name.to_owned(),
        created_at_unix_ms,
        project_revision: project.revision,
        manifest_sha256: manifest_sha256.clone(),
        files: files.into_values().collect(),
        project: versioned_project,
    };
    let snapshot_bytes = serde_json::to_vec_pretty(&snapshot)?;
    if snapshot_bytes.len() as u64 > QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "complete project version snapshot exceeds the {} MiB limit",
            QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES >> 20
        )));
    }

    let versions_root = qicut_ensure_directory(&root, Path::new(QICUT_PROJECT_VERSION_DIRECTORY))?;
    let version_directory = versions_root.join(&version_id);
    match fs::symlink_metadata(&version_directory) {
        Ok(_) => {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "QiCut version directory already exists: {version_id}"
            )));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(QiCutCoreError::Io(error)),
    }
    fs::create_dir(&version_directory)?;
    let snapshot_path = version_directory.join(QICUT_PROJECT_VERSION_SNAPSHOT_FILE_NAME);
    if let Err(error) = qicut_atomic_write_json(&snapshot_path, &snapshot) {
        qicut_remove_owned_version_directory(&root, &version_directory);
        return Err(error);
    }

    let info = QiCutProjectVersionInfo {
        version_id,
        project_id: project.project_id.clone(),
        name: name.to_owned(),
        created_at_unix_ms,
        project_revision: project.revision,
        operation_id: operation_id.to_owned(),
        manifest_sha256,
        file_count: snapshot.files.len(),
        media_bytes,
        deleted_at_unix_ms: None,
    };
    catalog.versions.push(info.clone());
    if let Err(error) = qicut_write_catalog(&root, &catalog) {
        qicut_remove_owned_version_directory(&root, &version_directory);
        return Err(error);
    }
    Ok(info)
}

pub(super) fn qicut_find_project_version_operation(
    project_root: &Path,
    project_id: &str,
    name: &str,
    project_revision: u64,
    operation_id: &str,
) -> Result<Option<QiCutProjectVersionInfo>, QiCutCoreError> {
    qicut_validate_version_name(name)?;
    qicut_validate_operation_id(operation_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let Some(existing) = catalog
        .versions
        .into_iter()
        .find(|version| version.operation_id == operation_id)
    else {
        return Ok(None);
    };
    if existing.name == name && existing.project_revision == project_revision {
        Ok(Some(existing))
    } else {
        Err(QiCutCoreError::OperationIdReused)
    }
}

pub(super) fn qicut_list_project_versions(
    project_root: &Path,
    project_id: &str,
    include_deleted: bool,
) -> Result<Vec<QiCutProjectVersionInfo>, QiCutCoreError> {
    let root = qicut_canonical_project_root(project_root)?;
    let mut versions = qicut_load_catalog(&root, project_id)?.versions;
    if !include_deleted {
        versions.retain(|version| version.deleted_at_unix_ms.is_none());
    }
    versions.sort_by(|left, right| {
        right
            .created_at_unix_ms
            .cmp(&left.created_at_unix_ms)
            .then_with(|| right.version_id.cmp(&left.version_id))
    });
    Ok(versions)
}

pub(super) fn qicut_read_project_version(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
) -> Result<QiCutProject, QiCutCoreError> {
    qicut_read_project_version_snapshot(project_root, project_id, version_id)
        .map(|snapshot| snapshot.project)
}

pub(super) fn qicut_compare_project_versions(
    project_root: &Path,
    project_id: &str,
    from_version_id: &str,
    to_version_id: &str,
    offset: usize,
    limit: usize,
) -> Result<QiCutProjectVersionDiffPage, QiCutCoreError> {
    if offset > QICUT_PROJECT_VERSION_FILE_LIMIT + 1 || !(1..=512).contains(&limit) {
        return Err(QiCutCoreError::InvalidOperation(
            "version diff offset must be at most 20,001 and limit must be 1–512".to_owned(),
        ));
    }
    if from_version_id == to_version_id {
        return Err(QiCutCoreError::InvalidOperation(
            "project version comparison requires two different version IDs".to_owned(),
        ));
    }

    let root = qicut_canonical_project_root(project_root)?;
    let from_snapshot = qicut_read_project_version_snapshot(&root, project_id, from_version_id)?;
    let to_snapshot = qicut_read_project_version_snapshot(&root, project_id, to_version_id)?;
    let from_version = qicut_version_info_from_snapshot(&root, project_id, from_version_id)?;
    let to_version = qicut_version_info_from_snapshot(&root, project_id, to_version_id)?;
    let from_items = qicut_project_version_diff_items(&from_snapshot)?;
    let to_items = qicut_project_version_diff_items(&to_snapshot)?;

    let mut keys = BTreeSet::new();
    keys.extend(from_items.keys().cloned());
    keys.extend(to_items.keys().cloned());
    let mut changes = Vec::new();
    let mut added_files = 0;
    let mut removed_files = 0;
    let mut modified_files = 0;
    let mut unchanged_files = 0;

    for key in keys {
        let before = from_items.get(&key);
        let after = to_items.get(&key);
        let (change, name) = match (before, after) {
            (None, Some(after)) => {
                added_files += 1;
                (QiCutProjectVersionFileChangeKind::Added, after.name.clone())
            }
            (Some(before), None) => {
                removed_files += 1;
                (
                    QiCutProjectVersionFileChangeKind::Removed,
                    before.name.clone(),
                )
            }
            (Some(before), Some(after))
                if before.file.sha256 != after.file.sha256
                    || before.file.size != after.file.size =>
            {
                modified_files += 1;
                (
                    QiCutProjectVersionFileChangeKind::Modified,
                    after.name.clone(),
                )
            }
            (Some(_), Some(_)) => {
                unchanged_files += 1;
                continue;
            }
            (None, None) => continue,
        };
        changes.push(QiCutProjectVersionFileChange {
            kind: key.0,
            item_id: key.1,
            name,
            change,
            before: before.map(|item| qicut_file_state(&item.file)),
            after: after.map(|item| qicut_file_state(&item.file)),
        });
    }

    let summary = QiCutProjectVersionDiffSummary {
        files_before: from_items.len(),
        files_after: to_items.len(),
        added_files,
        removed_files,
        modified_files,
        unchanged_files,
        file_bytes_before: from_version.media_bytes,
        file_bytes_after: to_version.media_bytes,
    };
    let page_end = offset.saturating_add(limit).min(changes.len());
    let page_changes = if offset >= changes.len() {
        Vec::new()
    } else {
        changes[offset..page_end].to_vec()
    };
    let has_more = page_end < changes.len();
    Ok(QiCutProjectVersionDiffPage {
        from_version,
        to_version,
        summary,
        offset,
        limit,
        has_more,
        next_offset: has_more.then_some(page_end),
        changes: page_changes,
    })
}

fn qicut_read_project_version_snapshot(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
) -> Result<QiCutProjectVersionSnapshot, QiCutCoreError> {
    qicut_validate_version_id(version_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let info = catalog
        .versions
        .iter()
        .find(|version| version.version_id == version_id)
        .ok_or_else(|| QiCutCoreError::NotFound(version_id.to_owned()))?;
    if info.deleted_at_unix_ms.is_some() {
        return Err(QiCutCoreError::NotFound(version_id.to_owned()));
    }
    let relative_snapshot = Path::new(QICUT_PROJECT_VERSION_DIRECTORY)
        .join(version_id)
        .join(QICUT_PROJECT_VERSION_SNAPSHOT_FILE_NAME);
    let snapshot_path = qicut_resolve_existing_file(&root, &relative_snapshot)?;
    let metadata = fs::metadata(&snapshot_path)?;
    if metadata.len() > QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES {
        return Err(QiCutCoreError::HistoryStateInvalid(format!(
            "QiCut version manifest exceeds the {} MiB limit",
            QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES >> 20
        )));
    }
    let snapshot: QiCutProjectVersionSnapshot = serde_json::from_slice(&fs::read(snapshot_path)?)?;
    let project_bytes = serde_json::to_vec(&snapshot.project)?;
    if snapshot.schema_version != QICUT_PROJECT_VERSIONS_SCHEMA_VERSION
        || snapshot.version_id != info.version_id
        || snapshot.project_id != project_id
        || snapshot.name != info.name
        || snapshot.created_at_unix_ms != info.created_at_unix_ms
        || snapshot.project_revision != info.project_revision
        || snapshot.manifest_sha256 != info.manifest_sha256
        || qicut_sha256(&project_bytes) != info.manifest_sha256
        || snapshot.project.project_id != project_id
        || snapshot.project.revision != info.project_revision
    {
        return Err(QiCutCoreError::HistoryStateInvalid(format!(
            "QiCut version metadata does not match snapshot {version_id}"
        )));
    }
    qicut_verify_snapshot_files(&root, &snapshot)?;
    Ok(snapshot)
}

fn qicut_version_info_from_snapshot(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
    let catalog = qicut_load_catalog(project_root, project_id)?;
    catalog
        .versions
        .into_iter()
        .find(|version| version.version_id == version_id)
        .filter(|version| version.deleted_at_unix_ms.is_none())
        .ok_or_else(|| QiCutCoreError::NotFound(version_id.to_owned()))
}

#[derive(Clone)]
struct QiCutProjectVersionDiffItem {
    name: String,
    file: QiCutProjectVersionFile,
}

fn qicut_project_version_diff_items(
    snapshot: &QiCutProjectVersionSnapshot,
) -> Result<
    BTreeMap<(QiCutProjectVersionFileKind, String), QiCutProjectVersionDiffItem>,
    QiCutCoreError,
> {
    let file_by_path = snapshot
        .files
        .iter()
        .map(|file| (file.relative_path.as_str(), file))
        .collect::<BTreeMap<_, _>>();
    let mut items = BTreeMap::new();
    let manifest_bytes = serde_json::to_vec(&snapshot.project)?;
    items.insert(
        (
            QiCutProjectVersionFileKind::ProjectManifest,
            snapshot.project_id.clone(),
        ),
        QiCutProjectVersionDiffItem {
            name: QICUT_MANIFEST_NAME.to_owned(),
            file: QiCutProjectVersionFile {
                relative_path: QICUT_MANIFEST_NAME.to_owned(),
                size: manifest_bytes.len() as u64,
                sha256: snapshot.manifest_sha256.clone(),
            },
        },
    );

    for asset in &snapshot.project.assets {
        let file = file_by_path
            .get(asset.relative_path.as_str())
            .copied()
            .ok_or_else(|| {
                QiCutCoreError::HistoryStateInvalid(
                    "project version is missing a registered media file".to_owned(),
                )
            })?;
        qicut_insert_project_version_diff_item(
            &mut items,
            QiCutProjectVersionFileKind::Media,
            &asset.id,
            asset
                .metadata
                .display_name
                .clone()
                .unwrap_or_else(|| asset.id.clone()),
            file,
        )?;
    }
    for lut in &snapshot.project.luts {
        let file = file_by_path
            .get(lut.relative_path.as_str())
            .copied()
            .ok_or_else(|| {
                QiCutCoreError::HistoryStateInvalid(
                    "project version is missing a registered LUT file".to_owned(),
                )
            })?;
        qicut_insert_project_version_diff_item(
            &mut items,
            QiCutProjectVersionFileKind::Lut,
            &lut.id,
            lut.title
                .clone()
                .unwrap_or_else(|| qicut_file_name(&lut.relative_path)),
            file,
        )?;
    }
    for font in &snapshot.project.fonts {
        let file = file_by_path
            .get(font.relative_path.as_str())
            .copied()
            .ok_or_else(|| {
                QiCutCoreError::HistoryStateInvalid(
                    "project version is missing a registered font file".to_owned(),
                )
            })?;
        qicut_insert_project_version_diff_item(
            &mut items,
            QiCutProjectVersionFileKind::Font,
            &font.id,
            font.family.clone(),
            file,
        )?;
    }
    Ok(items)
}

fn qicut_insert_project_version_diff_item(
    items: &mut BTreeMap<(QiCutProjectVersionFileKind, String), QiCutProjectVersionDiffItem>,
    kind: QiCutProjectVersionFileKind,
    item_id: &str,
    name: String,
    file: &QiCutProjectVersionFile,
) -> Result<(), QiCutCoreError> {
    if items
        .insert(
            (kind, item_id.to_owned()),
            QiCutProjectVersionDiffItem {
                name,
                file: file.clone(),
            },
        )
        .is_some()
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "project version contains duplicate file identities".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_file_name(relative_path: &str) -> String {
    Path::new(relative_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(relative_path)
        .to_owned()
}

fn qicut_file_state(file: &QiCutProjectVersionFile) -> QiCutProjectVersionFileState {
    QiCutProjectVersionFileState {
        relative_path: file.relative_path.clone(),
        size_bytes: file.size,
        sha256: file.sha256.clone(),
    }
}

pub(super) fn qicut_set_project_version_deleted(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
    deleted: bool,
) -> Result<QiCutProjectVersionInfo, QiCutCoreError> {
    qicut_validate_version_id(version_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let mut catalog = qicut_load_catalog(&root, project_id)?;
    let info = catalog
        .versions
        .iter_mut()
        .find(|version| version.version_id == version_id)
        .ok_or_else(|| QiCutCoreError::NotFound(version_id.to_owned()))?;
    if info.deleted_at_unix_ms.is_some() == deleted {
        return Ok(info.clone());
    }
    info.deleted_at_unix_ms = if deleted {
        Some(qicut_unix_time_ms()?)
    } else {
        None
    };
    let result = info.clone();
    qicut_write_catalog(&root, &catalog)?;
    Ok(result)
}

fn qicut_copy_content_addressed_asset(
    project_root: &Path,
    source: &Path,
) -> Result<(String, QiCutProjectVersionFile), QiCutCoreError> {
    let (size, digest) = qicut_hash_file(source)?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 12
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .map(str::to_ascii_lowercase);
    let filename = extension.map_or_else(|| digest.clone(), |value| format!("{digest}.{value}"));
    let relative_path = format!("media/versions/assets/{filename}");
    qicut_copy_verified(project_root, source, &relative_path, size, &digest)?;
    Ok((
        relative_path.clone(),
        QiCutProjectVersionFile {
            relative_path,
            size,
            sha256: digest,
        },
    ))
}

fn qicut_copy_to_relative_path(
    project_root: &Path,
    source: &Path,
    relative_path: &str,
) -> Result<QiCutProjectVersionFile, QiCutCoreError> {
    let (size, digest) = qicut_hash_file(source)?;
    qicut_copy_verified(project_root, source, relative_path, size, &digest)?;
    Ok(QiCutProjectVersionFile {
        relative_path: relative_path.to_owned(),
        size,
        sha256: digest,
    })
}

fn qicut_copy_verified(
    project_root: &Path,
    source: &Path,
    relative_path: &str,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), QiCutCoreError> {
    let target = qicut_target_path(project_root, relative_path)?;
    let parent_relative = Path::new(relative_path)
        .parent()
        .ok_or_else(|| QiCutCoreError::UnsafeAssetPath(relative_path.to_owned()))?;
    let parent = qicut_ensure_directory(project_root, parent_relative)?;
    match fs::symlink_metadata(&target) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            let (size, digest) = qicut_hash_file(&target)?;
            if size == expected_size && digest == expected_sha256 {
                return Ok(());
            }
            return Err(QiCutCoreError::InvalidAssetPath(relative_path.to_owned()));
        }
        Ok(_) => return Err(QiCutCoreError::InvalidAssetPath(relative_path.to_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(QiCutCoreError::Io(error)),
    }

    let mut input = File::open(source)?;
    let mut temporary = NamedTempFile::new_in(&parent)?;
    let mut hasher = Sha256::new();
    let mut copied = 0_u64;
    let mut buffer = [0_u8; 128 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        temporary.write_all(&buffer[..count])?;
        hasher.update(&buffer[..count]);
        copied = copied.checked_add(count as u64).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("project version media size overflow".to_owned())
        })?;
    }
    let digest = qicut_hex_digest(&hasher.finalize());
    if copied != expected_size || digest != expected_sha256 {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "media changed while saving project version: {relative_path}"
        )));
    }
    temporary.as_file().sync_all()?;
    temporary
        .persist_noclobber(&target)
        .map_err(|error| QiCutCoreError::Io(error.error))?;
    Ok(())
}

fn qicut_verify_snapshot_files(
    project_root: &Path,
    snapshot: &QiCutProjectVersionSnapshot,
) -> Result<(), QiCutCoreError> {
    if snapshot.files.len() > QICUT_PROJECT_VERSION_FILE_LIMIT {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut version contains too many media files".to_owned(),
        ));
    }
    let mut listed = BTreeSet::new();
    for file in &snapshot.files {
        if !listed.insert(file.relative_path.as_str())
            || file.sha256.len() != 64
            || !file.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "QiCut version media index contains invalid or duplicate entries".to_owned(),
            ));
        }
        let path = qicut_resolve_existing_file(project_root, Path::new(&file.relative_path))?;
        let (size, digest) = qicut_hash_file(&path)?;
        if size != file.size || digest != file.sha256 {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "QiCut version media checksum failed: {}",
                file.relative_path
            )));
        }
    }
    let mut expected = BTreeSet::new();
    expected.extend(
        snapshot
            .project
            .assets
            .iter()
            .map(|asset| asset.relative_path.as_str()),
    );
    expected.extend(
        snapshot
            .project
            .luts
            .iter()
            .map(|lut| lut.relative_path.as_str()),
    );
    expected.extend(
        snapshot
            .project
            .fonts
            .iter()
            .map(|font| font.relative_path.as_str()),
    );
    if listed != expected {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut version media index does not match its project manifest".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_load_catalog(
    project_root: &Path,
    project_id: &str,
) -> Result<QiCutProjectVersionCatalog, QiCutCoreError> {
    let path = project_root.join(QICUT_PROJECT_VERSIONS_FILE_NAME);
    if !qicut_state_file_exists(&path)? {
        return Ok(QiCutProjectVersionCatalog {
            schema_version: QICUT_PROJECT_VERSIONS_SCHEMA_VERSION,
            project_id: project_id.to_owned(),
            versions: Vec::new(),
        });
    }
    if fs::metadata(&path)?.len() > QICUT_PROJECT_VERSION_CATALOG_MAX_BYTES {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog exceeds its size limit".to_owned(),
        ));
    }
    let catalog: QiCutProjectVersionCatalog = serde_json::from_slice(&fs::read(path)?)?;
    if catalog.schema_version != QICUT_PROJECT_VERSIONS_SCHEMA_VERSION
        || catalog.project_id != project_id
        || catalog.versions.len() > QICUT_PROJECT_VERSION_LIMIT
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog is incompatible with this project".to_owned(),
        ));
    }
    let mut version_ids = BTreeSet::new();
    let mut operation_ids = BTreeSet::new();
    for version in &catalog.versions {
        qicut_validate_version_id(&version.version_id)?;
        qicut_validate_version_name(&version.name)?;
        qicut_validate_operation_id(&version.operation_id)?;
        if version.project_id != project_id
            || version.manifest_sha256.len() != 64
            || !version
                .manifest_sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
            || !version_ids.insert(version.version_id.as_str())
            || !operation_ids.insert(version.operation_id.as_str())
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "QiCut project version catalog contains invalid or duplicate entries".to_owned(),
            ));
        }
    }
    Ok(catalog)
}

fn qicut_write_catalog(
    project_root: &Path,
    catalog: &QiCutProjectVersionCatalog,
) -> Result<(), QiCutCoreError> {
    let path = project_root.join(QICUT_PROJECT_VERSIONS_FILE_NAME);
    qicut_state_file_exists(&path)?;
    qicut_atomic_write_json(&path, catalog)
}

fn qicut_canonical_project_root(project_root: &Path) -> Result<PathBuf, QiCutCoreError> {
    let root = fs::canonicalize(project_root)?;
    if !root.is_dir() {
        return Err(QiCutCoreError::InvalidManifestName);
    }
    Ok(root)
}

fn qicut_ensure_directory(
    project_root: &Path,
    relative_path: &Path,
) -> Result<PathBuf, QiCutCoreError> {
    if relative_path.as_os_str().is_empty()
        || relative_path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(QiCutCoreError::UnsafeAssetPath(
            relative_path.to_string_lossy().into_owned(),
        ));
    }
    let root = qicut_canonical_project_root(project_root)?;
    let mut current = root.clone();
    for component in relative_path.components() {
        let Component::Normal(name) = component else {
            return Err(QiCutCoreError::UnsafeAssetPath(
                relative_path.to_string_lossy().into_owned(),
            ));
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(QiCutCoreError::InvalidAssetPath(
                    relative_path.to_string_lossy().into_owned(),
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(QiCutCoreError::Io(error)),
        }
        let canonical = fs::canonicalize(&current)?;
        if !canonical.starts_with(&root) {
            return Err(QiCutCoreError::InvalidAssetPath(
                relative_path.to_string_lossy().into_owned(),
            ));
        }
    }
    Ok(current)
}

fn qicut_target_path(project_root: &Path, relative_path: &str) -> Result<PathBuf, QiCutCoreError> {
    if relative_path.is_empty()
        || relative_path.contains('\\')
        || relative_path.contains(':')
        || Path::new(relative_path)
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(QiCutCoreError::UnsafeAssetPath(relative_path.to_owned()));
    }
    let root = qicut_canonical_project_root(project_root)?;
    let target = root.join(relative_path);
    if let Ok(metadata) = fs::symlink_metadata(&target)
        && metadata.file_type().is_symlink()
    {
        return Err(QiCutCoreError::InvalidAssetPath(relative_path.to_owned()));
    }
    Ok(target)
}

fn qicut_resolve_existing_file(
    project_root: &Path,
    relative_path: &Path,
) -> Result<PathBuf, QiCutCoreError> {
    let root = qicut_canonical_project_root(project_root)?;
    if relative_path.as_os_str().is_empty()
        || relative_path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut version file path is unsafe".to_owned(),
        ));
    }
    let mut current = root.clone();
    for component in relative_path.components() {
        let Component::Normal(name) = component else {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "QiCut version file path is unsafe".to_owned(),
            ));
        };
        current.push(name);
        let metadata = fs::symlink_metadata(&current).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                QiCutCoreError::InvalidAssetPath(relative_path.to_string_lossy().into_owned())
            } else {
                QiCutCoreError::Io(error)
            }
        })?;
        if metadata.file_type().is_symlink() {
            return Err(QiCutCoreError::InvalidAssetPath(
                relative_path.to_string_lossy().into_owned(),
            ));
        }
    }
    let canonical = fs::canonicalize(&current)?;
    if !canonical.starts_with(&root) || !canonical.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(
            relative_path.to_string_lossy().into_owned(),
        ));
    }
    Ok(canonical)
}

fn qicut_hash_file(path: &Path) -> Result<(u64, String), QiCutCoreError> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(QiCutCoreError::InvalidAssetPath(path.display().to_string()));
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 128 * 1024];
    let mut size = 0_u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        size = size.checked_add(count as u64).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("project version media size overflow".to_owned())
        })?;
    }
    Ok((size, qicut_hex_digest(&hasher.finalize())))
}

fn qicut_sha256(bytes: &[u8]) -> String {
    qicut_hex_digest(&Sha256::digest(bytes))
}

fn qicut_hex_digest(bytes: &[u8]) -> String {
    qicut_hex_bytes(bytes)
}

fn qicut_hex_bytes(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn qicut_new_version_id(catalog: &QiCutProjectVersionCatalog) -> Result<String, QiCutCoreError> {
    for _ in 0..8 {
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|error| {
            QiCutCoreError::InvalidOperation(format!(
                "could not create a unique QiCut version ID: {error}"
            ))
        })?;
        let candidate = format!("qicut-version-{}", qicut_hex_bytes(&random));
        if !catalog
            .versions
            .iter()
            .any(|version| version.version_id == candidate)
        {
            return Ok(candidate);
        }
    }
    Err(QiCutCoreError::InvalidOperation(
        "could not create a unique QiCut version ID".to_owned(),
    ))
}

fn qicut_validate_version_id(version_id: &str) -> Result<(), QiCutCoreError> {
    if !version_id.starts_with("qicut-version-")
        || version_id.len() != "qicut-version-".len() + 32
        || !version_id["qicut-version-".len()..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(QiCutCoreError::InvalidOperation(
            "version_id must be a QiCut-generated version identifier".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_version_name(name: &str) -> Result<(), QiCutCoreError> {
    if name.trim().is_empty() || name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err(QiCutCoreError::InvalidOperation(
            "project version name must contain 1-128 visible characters".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_operation_id(operation_id: &str) -> Result<(), QiCutCoreError> {
    if operation_id.is_empty()
        || operation_id.len() > 128
        || operation_id.chars().any(char::is_control)
    {
        return Err(QiCutCoreError::InvalidOperation(
            "operation_id must contain 1-128 printable characters".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_unix_time_ms() -> Result<u64, QiCutCoreError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| QiCutCoreError::InvalidOperation(error.to_string()))?;
    u64::try_from(duration.as_millis()).map_err(|_| {
        QiCutCoreError::InvalidOperation("system clock is outside the supported range".to_owned())
    })
}

fn qicut_remove_owned_version_directory(project_root: &Path, directory: &Path) {
    let Ok(root) = qicut_canonical_project_root(project_root) else {
        return;
    };
    let Ok(target) = fs::canonicalize(directory) else {
        return;
    };
    if target.starts_with(root.join(QICUT_PROJECT_VERSION_DIRECTORY)) {
        let _ = fs::remove_dir_all(target);
    }
}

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
const QICUT_PROJECT_VERSIONS_SCHEMA_VERSION: u32 = 2;
const QICUT_PROJECT_VERSIONS_LEGACY_SCHEMA_VERSION: u32 = 1;
const QICUT_PROJECT_VERSION_LIMIT: usize = 1_024;
const QICUT_PROJECT_VERSION_BRANCH_LIMIT: usize = 128;
const QICUT_PROJECT_VERSION_CATALOG_MAX_BYTES: u64 = 4 << 20;
const QICUT_PROJECT_VERSION_MANIFEST_MAX_BYTES: u64 = 128 << 20;
const QICUT_PROJECT_VERSION_FILE_LIMIT: usize = 20_000;
const QICUT_PROJECT_VERSION_GC_SCAN_ENTRY_LIMIT: usize = 100_000;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionInfo {
    pub version_id: String,
    #[serde(default = "qicut_default_project_version_branch_id")]
    pub branch_id: String,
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

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionBranchInfo {
    pub branch_id: String,
    pub name: String,
    #[serde(default = "qicut_default_main_branch_operation_id")]
    pub operation_id: String,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_version_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_version_id: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionBranchCatalog {
    pub active_branch_id: String,
    pub branches: Vec<QiCutProjectVersionBranchInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectVersionBranchSwitchResult {
    pub active_branch_id: String,
    pub branch_name: String,
    pub restored_version_id: Option<String>,
    pub mutation: Option<super::QiCutMutationResult>,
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

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionGcFile {
    pub relative_path: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionGcPreview {
    pub plan_id: String,
    /// Exact soft-deleted version IDs that this plan permanently removes from the catalog.
    pub version_ids: Vec<String>,
    pub version_count: usize,
    /// Includes version snapshots and unshared media, LUT, and font files. It excludes files
    /// that are still referenced by an active or unselected recoverable version.
    pub file_count: usize,
    pub reclaimable_bytes: u64,
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<usize>,
    pub files: Vec<QiCutProjectVersionGcFile>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct QiCutProjectVersionGcReport {
    pub plan_id: String,
    pub purged_version_ids: Vec<String>,
    pub files_removed: usize,
    pub bytes_reclaimed: u64,
    pub cleanup_complete: bool,
    /// At most 64 failed paths are returned; a later preview can plan the remaining orphan files.
    pub cleanup_errors: Vec<String>,
}

#[derive(Clone, Debug)]
struct QiCutProjectVersionGcFileEntry {
    relative_path: String,
    size_bytes: u64,
    sha256: String,
}

#[derive(Debug)]
struct QiCutProjectVersionGcPlan {
    plan_id: String,
    catalog: QiCutProjectVersionCatalog,
    version_ids: Vec<String>,
    files: Vec<QiCutProjectVersionGcFileEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QiCutProjectVersionCatalog {
    schema_version: u32,
    project_id: String,
    versions: Vec<QiCutProjectVersionInfo>,
    #[serde(default)]
    branches: Vec<QiCutProjectVersionBranchInfo>,
    #[serde(default = "qicut_default_project_version_branch_id")]
    active_branch_id: String,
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
        branch_id: catalog.active_branch_id.clone(),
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
    let Some(branch) = catalog
        .branches
        .iter_mut()
        .find(|branch| branch.branch_id == catalog.active_branch_id)
    else {
        qicut_remove_owned_version_directory(&root, &version_directory);
        return Err(QiCutCoreError::HistoryStateInvalid(
            "the active project version branch is missing".to_owned(),
        ));
    };
    branch.head_version_id = Some(info.version_id.clone());
    branch.updated_at_unix_ms = created_at_unix_ms;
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

pub(super) fn qicut_list_project_version_branches(
    project_root: &Path,
    project_id: &str,
) -> Result<QiCutProjectVersionBranchCatalog, QiCutCoreError> {
    let root = qicut_canonical_project_root(project_root)?;
    let mut catalog = qicut_load_catalog(&root, project_id)?;
    catalog.branches.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
    });
    Ok(QiCutProjectVersionBranchCatalog {
        active_branch_id: catalog.active_branch_id,
        branches: catalog.branches,
    })
}

pub(super) fn qicut_find_project_version_branch_operation(
    project_root: &Path,
    project_id: &str,
    name: &str,
    base_version_id: &str,
    operation_id: &str,
) -> Result<Option<QiCutProjectVersionBranchInfo>, QiCutCoreError> {
    qicut_validate_project_version_branch_name(name)?;
    qicut_validate_project_version_branch_operation_id(operation_id)?;
    qicut_validate_version_id(base_version_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let Some(existing) = catalog
        .branches
        .into_iter()
        .find(|branch| branch.operation_id == operation_id)
    else {
        return Ok(None);
    };
    if existing.name == name && existing.base_version_id.as_deref() == Some(base_version_id) {
        Ok(Some(existing))
    } else {
        Err(QiCutCoreError::OperationIdReused)
    }
}

pub(super) fn qicut_create_project_version_branch(
    project_root: &Path,
    project_id: &str,
    name: &str,
    base_version_id: &str,
    operation_id: &str,
) -> Result<QiCutProjectVersionBranchInfo, QiCutCoreError> {
    qicut_validate_project_version_branch_name(name)?;
    qicut_validate_project_version_branch_operation_id(operation_id)?;
    qicut_validate_version_id(base_version_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let mut catalog = qicut_load_catalog(&root, project_id)?;
    if let Some(existing) = catalog
        .branches
        .iter()
        .find(|branch| branch.operation_id == operation_id)
    {
        if existing.name == name && existing.base_version_id.as_deref() == Some(base_version_id) {
            return Ok(existing.clone());
        }
        return Err(QiCutCoreError::OperationIdReused);
    }
    if catalog.branches.len() >= QICUT_PROJECT_VERSION_BRANCH_LIMIT {
        return Err(QiCutCoreError::InvalidOperation(format!(
            "project history reached its {QICUT_PROJECT_VERSION_BRANCH_LIMIT}-branch limit"
        )));
    }
    if catalog
        .branches
        .iter()
        .any(|branch| branch.name.eq_ignore_ascii_case(name))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "a project version branch already uses that name".to_owned(),
        ));
    }
    let base = catalog
        .versions
        .iter()
        .find(|version| {
            version.version_id == base_version_id && version.deleted_at_unix_ms.is_none()
        })
        .ok_or_else(|| QiCutCoreError::NotFound(base_version_id.to_owned()))?;
    qicut_read_project_version_snapshot(&root, project_id, &base.version_id)?;
    let created_at_unix_ms = qicut_unix_time_ms()?;
    let branch_id = qicut_new_branch_id(&catalog)?;
    let branch = QiCutProjectVersionBranchInfo {
        branch_id,
        name: name.to_owned(),
        operation_id: operation_id.to_owned(),
        created_at_unix_ms,
        updated_at_unix_ms: created_at_unix_ms,
        base_version_id: Some(base_version_id.to_owned()),
        head_version_id: Some(base_version_id.to_owned()),
    };
    catalog.branches.push(branch.clone());
    qicut_write_catalog(&root, &catalog)?;
    Ok(branch)
}

pub(super) fn qicut_project_version_branch(
    project_root: &Path,
    project_id: &str,
    branch_id: &str,
) -> Result<(QiCutProjectVersionBranchInfo, String), QiCutCoreError> {
    qicut_validate_project_version_branch_id(branch_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let branch = catalog
        .branches
        .into_iter()
        .find(|branch| branch.branch_id == branch_id)
        .ok_or_else(|| QiCutCoreError::NotFound(branch_id.to_owned()))?;
    Ok((branch, catalog.active_branch_id))
}

pub(super) fn qicut_set_active_project_version_branch(
    project_root: &Path,
    project_id: &str,
    branch_id: &str,
    head_version_id: Option<&str>,
) -> Result<QiCutProjectVersionBranchInfo, QiCutCoreError> {
    qicut_validate_project_version_branch_id(branch_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let mut catalog = qicut_load_catalog(&root, project_id)?;
    if let Some(version_id) = head_version_id {
        qicut_validate_version_id(version_id)?;
        if !catalog
            .versions
            .iter()
            .any(|version| version.version_id == version_id && version.deleted_at_unix_ms.is_none())
        {
            return Err(QiCutCoreError::NotFound(version_id.to_owned()));
        }
    }
    let now = qicut_unix_time_ms()?;
    let branch = catalog
        .branches
        .iter_mut()
        .find(|branch| branch.branch_id == branch_id)
        .ok_or_else(|| QiCutCoreError::NotFound(branch_id.to_owned()))?;
    if let Some(version_id) = head_version_id {
        branch.head_version_id = Some(version_id.to_owned());
    }
    branch.updated_at_unix_ms = now;
    let result = branch.clone();
    catalog.active_branch_id = branch_id.to_owned();
    qicut_write_catalog(&root, &catalog)?;
    Ok(result)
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

pub(super) fn qicut_preview_project_version_gc(
    project_root: &Path,
    project_id: &str,
    requested_version_ids: Option<&[String]>,
    offset: usize,
    limit: usize,
) -> Result<QiCutProjectVersionGcPreview, QiCutCoreError> {
    if offset > QICUT_PROJECT_VERSION_GC_SCAN_ENTRY_LIMIT || !(1..=128).contains(&limit) {
        return Err(QiCutCoreError::InvalidOperation(
            "version GC preview offset must be at most 100,000 and limit must be 1–128".to_owned(),
        ));
    }
    let plan = qicut_project_version_gc_plan(project_root, project_id, requested_version_ids)?;
    let reclaimable_bytes = plan.files.iter().try_fold(0_u64, |total, file| {
        total.checked_add(file.size_bytes).ok_or_else(|| {
            QiCutCoreError::InvalidOperation("version GC byte count overflow".to_owned())
        })
    })?;
    let end = offset.saturating_add(limit).min(plan.files.len());
    let files = if offset >= plan.files.len() {
        Vec::new()
    } else {
        plan.files[offset..end]
            .iter()
            .map(|file| QiCutProjectVersionGcFile {
                relative_path: file.relative_path.clone(),
                size_bytes: file.size_bytes,
            })
            .collect()
    };
    let has_more = end < plan.files.len();
    Ok(QiCutProjectVersionGcPreview {
        plan_id: plan.plan_id,
        version_count: plan.version_ids.len(),
        version_ids: plan.version_ids,
        file_count: plan.files.len(),
        reclaimable_bytes,
        offset,
        limit,
        has_more,
        next_offset: has_more.then_some(end),
        files,
    })
}

pub(super) fn qicut_gc_project_versions(
    project_root: &Path,
    project_id: &str,
    expected_plan_id: &str,
    version_ids: &[String],
    confirm_permanent_deletion: bool,
) -> Result<QiCutProjectVersionGcReport, QiCutCoreError> {
    if !confirm_permanent_deletion {
        return Err(QiCutCoreError::InvalidOperation(
            "permanent project-version garbage collection requires explicit confirmation"
                .to_owned(),
        ));
    }
    if expected_plan_id.len() != 64
        || !expected_plan_id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(QiCutCoreError::InvalidOperation(
            "plan_id must be a 64-character QiCut plan fingerprint".to_owned(),
        ));
    }
    let mut plan = qicut_project_version_gc_plan(project_root, project_id, Some(version_ids))?;
    if plan.plan_id != expected_plan_id {
        return Err(QiCutCoreError::InvalidOperation(
            "project-version GC plan is stale; preview the current plan again".to_owned(),
        ));
    }

    let root = qicut_canonical_project_root(project_root)?;
    let purged = plan.version_ids.iter().cloned().collect::<BTreeSet<_>>();
    if !purged.is_empty() {
        plan.catalog
            .versions
            .retain(|version| !purged.contains(&version.version_id));
        qicut_write_catalog(&root, &plan.catalog)?;
    }

    let mut files_removed = 0;
    let mut bytes_reclaimed = 0_u64;
    let mut cleanup_errors = Vec::new();
    for file in &plan.files {
        match qicut_remove_project_version_gc_file(&root, file) {
            Ok(Some(bytes)) => {
                files_removed += 1;
                bytes_reclaimed = bytes_reclaimed.saturating_add(bytes);
            }
            Ok(None) => {}
            Err(error) => qicut_record_project_version_gc_error(
                &mut cleanup_errors,
                format!("{}: {error}", file.relative_path),
            ),
        }
    }
    if let Err(error) = qicut_prune_empty_version_storage_directories(&root) {
        qicut_record_project_version_gc_error(&mut cleanup_errors, error.to_string());
    }

    Ok(QiCutProjectVersionGcReport {
        plan_id: plan.plan_id,
        purged_version_ids: plan.version_ids,
        files_removed,
        bytes_reclaimed,
        cleanup_complete: cleanup_errors.is_empty(),
        cleanup_errors,
    })
}

fn qicut_record_project_version_gc_error(errors: &mut Vec<String>, message: String) {
    const ERROR_LIMIT: usize = 64;
    const OMITTED_MARKER: &str = "Additional cleanup errors were omitted";
    if errors.len() < ERROR_LIMIT - 1 {
        errors.push(message);
    } else if errors.len() == ERROR_LIMIT - 1 {
        errors.push(OMITTED_MARKER.to_owned());
    }
}

fn qicut_project_version_gc_plan(
    project_root: &Path,
    project_id: &str,
    requested_version_ids: Option<&[String]>,
) -> Result<QiCutProjectVersionGcPlan, QiCutCoreError> {
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let catalog_bytes = serde_json::to_vec(&catalog)?;
    let catalog_sha256 = qicut_sha256(&catalog_bytes);
    let mut version_ids = BTreeSet::new();
    match requested_version_ids {
        Some(requested) => {
            if requested.len() > QICUT_PROJECT_VERSION_LIMIT {
                return Err(QiCutCoreError::InvalidOperation(
                    "version GC accepts at most 1,024 version IDs".to_owned(),
                ));
            }
            for version_id in requested {
                qicut_validate_version_id(version_id)?;
                if !version_ids.insert(version_id.clone()) {
                    return Err(QiCutCoreError::InvalidOperation(
                        "version GC version IDs must be unique".to_owned(),
                    ));
                }
            }
        }
        None => {
            version_ids.extend(
                catalog
                    .versions
                    .iter()
                    .filter(|version| version.deleted_at_unix_ms.is_some())
                    .map(|version| version.version_id.clone()),
            );
        }
    }
    for version_id in &version_ids {
        let Some(version) = catalog
            .versions
            .iter()
            .find(|version| &version.version_id == version_id)
        else {
            return Err(QiCutCoreError::NotFound(version_id.clone()));
        };
        if version.deleted_at_unix_ms.is_none() {
            return Err(QiCutCoreError::InvalidOperation(format!(
                "active project version cannot be permanently collected: {version_id}"
            )));
        }
    }
    let version_ids = version_ids.into_iter().collect::<Vec<_>>();
    let selected = version_ids
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut retained_files = BTreeMap::<String, (u64, String)>::new();
    for version in &catalog.versions {
        let is_selected = selected.contains(version.version_id.as_str());
        let snapshot = qicut_load_project_version_snapshot(
            &root,
            project_id,
            &version.version_id,
            true,
            false,
        )?;
        if !is_selected {
            let relative_snapshot = Path::new(QICUT_PROJECT_VERSION_DIRECTORY)
                .join(&version.version_id)
                .join(QICUT_PROJECT_VERSION_SNAPSHOT_FILE_NAME);
            let relative_snapshot_text = relative_snapshot
                .to_str()
                .ok_or_else(|| {
                    QiCutCoreError::HistoryStateInvalid(
                        "version snapshot path is not valid UTF-8".to_owned(),
                    )
                })?
                .replace('\\', "/");
            let snapshot_path = qicut_resolve_existing_file(&root, &relative_snapshot)?;
            let (snapshot_size, snapshot_sha256) = qicut_hash_file(&snapshot_path)?;
            retained_files.insert(relative_snapshot_text, (snapshot_size, snapshot_sha256));
            for file in snapshot.files {
                let expected = (file.size, file.sha256);
                if retained_files
                    .insert(file.relative_path.clone(), expected.clone())
                    .is_some_and(|previous| previous != expected)
                {
                    return Err(QiCutCoreError::HistoryStateInvalid(format!(
                        "retained project versions disagree about file {}",
                        file.relative_path
                    )));
                }
            }
        }
    }

    let storage_files = qicut_scan_project_version_storage(&root)?;
    for (relative_path, (size, digest)) in &retained_files {
        let Some(actual) = storage_files.get(relative_path) else {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "retained project version file is missing: {relative_path}"
            )));
        };
        if actual.size_bytes != *size || actual.sha256 != *digest {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "retained project version file checksum failed: {relative_path}"
            )));
        }
    }
    let files = storage_files
        .into_values()
        .filter(|file| !retained_files.contains_key(&file.relative_path))
        .collect::<Vec<_>>();
    let file_fingerprint = files
        .iter()
        .map(|file| (&file.relative_path, file.size_bytes, &file.sha256))
        .collect::<Vec<_>>();
    let plan_bytes =
        serde_json::to_vec(&(project_id, &catalog_sha256, &version_ids, file_fingerprint))?;
    Ok(QiCutProjectVersionGcPlan {
        plan_id: qicut_sha256(&plan_bytes),
        catalog,
        version_ids,
        files,
    })
}

fn qicut_scan_project_version_storage(
    project_root: &Path,
) -> Result<BTreeMap<String, QiCutProjectVersionGcFileEntry>, QiCutCoreError> {
    let mut files = BTreeMap::new();
    let mut scanned_entries = 0_usize;
    for relative_root in [
        "QiCut-Versions",
        "media/versions/assets",
        "media/luts/versions",
        "media/fonts/versions",
    ] {
        if !qicut_validate_project_version_storage_directory(
            project_root,
            Path::new(relative_root),
        )? {
            continue;
        }
        qicut_scan_project_version_storage_directory(
            project_root,
            Path::new(relative_root),
            &mut scanned_entries,
            &mut files,
        )?;
    }
    Ok(files)
}

fn qicut_validate_project_version_storage_directory(
    project_root: &Path,
    relative_directory: &Path,
) -> Result<bool, QiCutCoreError> {
    let mut current = project_root.to_path_buf();
    for component in relative_directory.components() {
        let Component::Normal(name) = component else {
            return Err(QiCutCoreError::UnsafeAssetPath(
                relative_directory.to_string_lossy().into_owned(),
            ));
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(QiCutCoreError::HistoryStateInvalid(format!(
                    "version storage path contains a non-directory or symbolic link: {}",
                    relative_directory.display()
                )));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(QiCutCoreError::Io(error)),
        }
    }
    Ok(true)
}

fn qicut_scan_project_version_storage_directory(
    project_root: &Path,
    relative_directory: &Path,
    scanned_entries: &mut usize,
    files: &mut BTreeMap<String, QiCutProjectVersionGcFileEntry>,
) -> Result<(), QiCutCoreError> {
    let directory = project_root.join(relative_directory);
    let metadata = match fs::symlink_metadata(&directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(QiCutCoreError::Io(error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(QiCutCoreError::HistoryStateInvalid(format!(
            "version storage directory is not a real directory: {}",
            relative_directory.display()
        )));
    }
    for entry in fs::read_dir(&directory)? {
        *scanned_entries = scanned_entries.saturating_add(1);
        if *scanned_entries > QICUT_PROJECT_VERSION_GC_SCAN_ENTRY_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(
                "version storage contains more than 100,000 entries".to_owned(),
            ));
        }
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "version storage contains a symbolic link: {}",
                path.display()
            )));
        }
        let child_relative = relative_directory.join(entry.file_name());
        if metadata.is_dir() {
            qicut_scan_project_version_storage_directory(
                project_root,
                &child_relative,
                scanned_entries,
                files,
            )?;
        } else if metadata.is_file() {
            let relative_path = child_relative
                .to_str()
                .ok_or_else(|| {
                    QiCutCoreError::HistoryStateInvalid(
                        "version storage contains a non-UTF-8 path".to_owned(),
                    )
                })?
                .replace('\\', "/");
            let (size_bytes, sha256) = qicut_hash_file(&path)?;
            files.insert(
                relative_path.clone(),
                QiCutProjectVersionGcFileEntry {
                    relative_path,
                    size_bytes,
                    sha256,
                },
            );
        } else {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "version storage contains an unsupported filesystem entry: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn qicut_remove_project_version_gc_file(
    project_root: &Path,
    file: &QiCutProjectVersionGcFileEntry,
) -> Result<Option<u64>, QiCutCoreError> {
    let relative_path = Path::new(&file.relative_path);
    if !qicut_is_project_version_storage_file(relative_path) {
        return Err(QiCutCoreError::InvalidAssetPath(file.relative_path.clone()));
    }
    if !qicut_validate_project_version_storage_directory(
        project_root,
        relative_path
            .parent()
            .ok_or_else(|| QiCutCoreError::InvalidAssetPath(file.relative_path.clone()))?,
    )? {
        return Ok(None);
    }
    let target = qicut_target_path(project_root, &file.relative_path)?;
    match fs::symlink_metadata(&target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(QiCutCoreError::Io(error)),
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(QiCutCoreError::InvalidAssetPath(file.relative_path.clone()));
        }
        Ok(_) => {}
    }
    let path = qicut_resolve_existing_file(project_root, Path::new(&file.relative_path))?;
    let (size, digest) = qicut_hash_file(&path)?;
    if size != file.size_bytes || digest != file.sha256 {
        return Err(QiCutCoreError::InvalidOperation(
            "file changed after preview; it was preserved".to_owned(),
        ));
    }
    fs::remove_file(path)?;
    Ok(Some(size))
}

fn qicut_is_project_version_storage_file(relative_path: &Path) -> bool {
    [
        Path::new("QiCut-Versions"),
        Path::new("media/versions/assets"),
        Path::new("media/luts/versions"),
        Path::new("media/fonts/versions"),
    ]
    .iter()
    .any(|root| relative_path.starts_with(root) && relative_path != *root)
}

fn qicut_prune_empty_version_storage_directories(
    project_root: &Path,
) -> Result<(), QiCutCoreError> {
    let mut visited = 0_usize;
    for relative_root in [
        "QiCut-Versions",
        "media/versions/assets",
        "media/luts/versions",
        "media/fonts/versions",
    ] {
        if !qicut_validate_project_version_storage_directory(
            project_root,
            Path::new(relative_root),
        )? {
            continue;
        }
        qicut_prune_empty_version_storage_directory(
            project_root,
            Path::new(relative_root),
            true,
            &mut visited,
        )?;
    }
    Ok(())
}

fn qicut_prune_empty_version_storage_directory(
    project_root: &Path,
    relative_directory: &Path,
    is_root: bool,
    visited: &mut usize,
) -> Result<(), QiCutCoreError> {
    let directory = project_root.join(relative_directory);
    let metadata = match fs::symlink_metadata(&directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(QiCutCoreError::Io(error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(QiCutCoreError::HistoryStateInvalid(format!(
            "version storage directory changed during cleanup: {}",
            relative_directory.display()
        )));
    }
    let entries = fs::read_dir(&directory)?.collect::<Result<Vec<_>, _>>()?;
    for entry in entries {
        *visited = visited.saturating_add(1);
        if *visited > QICUT_PROJECT_VERSION_GC_SCAN_ENTRY_LIMIT {
            return Err(QiCutCoreError::InvalidOperation(
                "version storage cleanup exceeded its 100,000-entry limit".to_owned(),
            ));
        }
        let path = entry.path();
        let child_metadata = fs::symlink_metadata(&path)?;
        if child_metadata.file_type().is_symlink() {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "version storage changed to a symbolic link during cleanup: {}",
                path.display()
            )));
        }
        if child_metadata.is_dir() {
            let child_relative = relative_directory.join(entry.file_name());
            qicut_prune_empty_version_storage_directory(
                project_root,
                &child_relative,
                false,
                visited,
            )?;
        }
    }
    if !is_root {
        match fs::remove_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(QiCutCoreError::Io(error)),
        }
    }
    Ok(())
}

fn qicut_read_project_version_snapshot(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
) -> Result<QiCutProjectVersionSnapshot, QiCutCoreError> {
    qicut_load_project_version_snapshot(project_root, project_id, version_id, false, true)
}

fn qicut_load_project_version_snapshot(
    project_root: &Path,
    project_id: &str,
    version_id: &str,
    include_deleted: bool,
    verify_files: bool,
) -> Result<QiCutProjectVersionSnapshot, QiCutCoreError> {
    qicut_validate_version_id(version_id)?;
    let root = qicut_canonical_project_root(project_root)?;
    let catalog = qicut_load_catalog(&root, project_id)?;
    let info = catalog
        .versions
        .iter()
        .find(|version| version.version_id == version_id)
        .ok_or_else(|| QiCutCoreError::NotFound(version_id.to_owned()))?;
    if !include_deleted && info.deleted_at_unix_ms.is_some() {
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
    if verify_files {
        qicut_verify_snapshot_files(&root, &snapshot)?;
    } else {
        qicut_validate_snapshot_file_index(&snapshot)?;
    }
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
    if !catalog
        .versions
        .iter()
        .any(|version| version.version_id == version_id)
    {
        return Err(QiCutCoreError::NotFound(version_id.to_owned()));
    }
    if deleted
        && catalog.branches.iter().any(|branch| {
            branch.head_version_id.as_deref() == Some(version_id)
                || branch.base_version_id.as_deref() == Some(version_id)
        })
    {
        return Err(QiCutCoreError::InvalidOperation(
            "a version referenced by a branch head or base cannot be deleted; move the branch first"
                .to_owned(),
        ));
    }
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
    qicut_validate_snapshot_file_index(snapshot)?;
    for file in &snapshot.files {
        let path = qicut_resolve_existing_file(project_root, Path::new(&file.relative_path))?;
        let (size, digest) = qicut_hash_file(&path)?;
        if size != file.size || digest != file.sha256 {
            return Err(QiCutCoreError::HistoryStateInvalid(format!(
                "QiCut version media checksum failed: {}",
                file.relative_path
            )));
        }
    }
    Ok(())
}

fn qicut_validate_snapshot_file_index(
    snapshot: &QiCutProjectVersionSnapshot,
) -> Result<(), QiCutCoreError> {
    if snapshot.files.len() > QICUT_PROJECT_VERSION_FILE_LIMIT {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut version contains too many media files".to_owned(),
        ));
    }
    let mut listed = BTreeSet::new();
    for file in &snapshot.files {
        if !qicut_is_safe_version_relative_path(&file.relative_path)
            || !listed.insert(file.relative_path.as_str())
            || file.sha256.len() != 64
            || !file.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "QiCut version media index contains invalid or duplicate entries".to_owned(),
            ));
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
    if snapshot.project.assets.iter().any(|asset| {
        let Some(name) = asset.relative_path.strip_prefix("media/versions/assets/") else {
            return true;
        };
        name.is_empty() || name.contains('/')
    }) || snapshot.project.luts.iter().any(|lut| {
        lut.relative_path
            != format!(
                "media/luts/versions/{}/{}.cube",
                snapshot.version_id, lut.id
            )
    }) || snapshot.project.fonts.iter().any(|font| {
        let Some(name) = font
            .relative_path
            .strip_prefix(&format!("media/fonts/versions/{}/", snapshot.version_id))
        else {
            return true;
        };
        let Some((file_id, extension)) = name.rsplit_once('.') else {
            return true;
        };
        file_id != font.id || !matches!(extension, "ttf" | "otf")
    }) {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut version media index contains a path outside its managed version storage"
                .to_owned(),
        ));
    }
    Ok(())
}

fn qicut_is_safe_version_relative_path(relative_path: &str) -> bool {
    !relative_path.is_empty()
        && !relative_path.contains('\\')
        && !relative_path.contains(':')
        && Path::new(relative_path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn qicut_load_catalog(
    project_root: &Path,
    project_id: &str,
) -> Result<QiCutProjectVersionCatalog, QiCutCoreError> {
    let path = project_root.join(QICUT_PROJECT_VERSIONS_FILE_NAME);
    if !qicut_state_file_exists(&path)? {
        let created_at_unix_ms = qicut_unix_time_ms()?;
        return Ok(QiCutProjectVersionCatalog {
            schema_version: QICUT_PROJECT_VERSIONS_SCHEMA_VERSION,
            project_id: project_id.to_owned(),
            versions: Vec::new(),
            branches: vec![qicut_main_project_version_branch(created_at_unix_ms)],
            active_branch_id: qicut_default_project_version_branch_id(),
        });
    }
    if fs::metadata(&path)?.len() > QICUT_PROJECT_VERSION_CATALOG_MAX_BYTES {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog exceeds its size limit".to_owned(),
        ));
    }
    let mut catalog: QiCutProjectVersionCatalog = serde_json::from_slice(&fs::read(path)?)?;
    if !matches!(
        catalog.schema_version,
        QICUT_PROJECT_VERSIONS_LEGACY_SCHEMA_VERSION | QICUT_PROJECT_VERSIONS_SCHEMA_VERSION
    ) || catalog.project_id != project_id
        || catalog.versions.len() > QICUT_PROJECT_VERSION_LIMIT
    {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog is incompatible with this project".to_owned(),
        ));
    }
    if catalog.branches.is_empty() {
        let created_at_unix_ms = catalog
            .versions
            .iter()
            .map(|version| version.created_at_unix_ms)
            .min()
            .unwrap_or(qicut_unix_time_ms()?);
        catalog
            .branches
            .push(qicut_main_project_version_branch(created_at_unix_ms));
        catalog.active_branch_id = qicut_default_project_version_branch_id();
        if let Some(head) = catalog
            .versions
            .iter()
            .filter(|version| version.deleted_at_unix_ms.is_none())
            .max_by_key(|version| version.created_at_unix_ms)
            .map(|version| version.version_id.clone())
        {
            catalog.branches[0].head_version_id = Some(head);
        }
    }
    catalog.schema_version = QICUT_PROJECT_VERSIONS_SCHEMA_VERSION;
    let mut version_ids = BTreeSet::new();
    let mut operation_ids = BTreeSet::new();
    let mut branch_ids = BTreeSet::new();
    let mut branch_names = BTreeSet::new();
    let mut branch_operation_ids = BTreeSet::new();
    if catalog.branches.is_empty() || catalog.branches.len() > QICUT_PROJECT_VERSION_BRANCH_LIMIT {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog has an invalid branch count".to_owned(),
        ));
    }
    for branch in &catalog.branches {
        qicut_validate_project_version_branch_id(&branch.branch_id)?;
        qicut_validate_project_version_branch_name(&branch.name)?;
        qicut_validate_project_version_branch_operation_id(&branch.operation_id)?;
        if !branch_ids.insert(branch.branch_id.as_str())
            || !branch_names.insert(branch.name.to_ascii_lowercase())
            || !branch_operation_ids.insert(branch.operation_id.as_str())
        {
            return Err(QiCutCoreError::HistoryStateInvalid(
                "QiCut project version catalog contains duplicate branches".to_owned(),
            ));
        }
    }
    if !branch_ids.contains(catalog.active_branch_id.as_str()) {
        return Err(QiCutCoreError::HistoryStateInvalid(
            "QiCut project version catalog selects a missing active branch".to_owned(),
        ));
    }
    for version in &catalog.versions {
        qicut_validate_version_id(&version.version_id)?;
        qicut_validate_project_version_branch_id(&version.branch_id)?;
        qicut_validate_version_name(&version.name)?;
        qicut_validate_operation_id(&version.operation_id)?;
        if version.project_id != project_id
            || !branch_ids.contains(version.branch_id.as_str())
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
    for branch in &catalog.branches {
        for version_id in [
            branch.base_version_id.as_deref(),
            branch.head_version_id.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            qicut_validate_version_id(version_id)?;
            if !catalog
                .versions
                .iter()
                .any(|version| version.version_id == version_id)
            {
                return Err(QiCutCoreError::HistoryStateInvalid(
                    "QiCut project version branch refers to a missing version".to_owned(),
                ));
            }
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

fn qicut_new_branch_id(catalog: &QiCutProjectVersionCatalog) -> Result<String, QiCutCoreError> {
    for _ in 0..8 {
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|error| {
            QiCutCoreError::InvalidOperation(format!(
                "could not create a unique QiCut version branch ID: {error}"
            ))
        })?;
        let candidate = format!("qicut-branch-{}", qicut_hex_bytes(&random));
        if !catalog
            .branches
            .iter()
            .any(|branch| branch.branch_id == candidate)
        {
            return Ok(candidate);
        }
    }
    Err(QiCutCoreError::InvalidOperation(
        "could not create a unique QiCut version branch ID".to_owned(),
    ))
}

fn qicut_validate_project_version_branch_id(branch_id: &str) -> Result<(), QiCutCoreError> {
    if branch_id != qicut_default_project_version_branch_id()
        && (!branch_id.starts_with("qicut-branch-")
            || branch_id.len() != "qicut-branch-".len() + 32
            || !branch_id["qicut-branch-".len()..]
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(QiCutCoreError::InvalidOperation(
            "branch_id must be a QiCut-generated project version branch identifier".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_project_version_branch_name(name: &str) -> Result<(), QiCutCoreError> {
    if name.trim().is_empty() || name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err(QiCutCoreError::InvalidOperation(
            "project version branch name must contain 1-128 visible characters".to_owned(),
        ));
    }
    Ok(())
}

fn qicut_validate_project_version_branch_operation_id(
    operation_id: &str,
) -> Result<(), QiCutCoreError> {
    qicut_validate_operation_id(operation_id)
}

fn qicut_default_project_version_branch_id() -> String {
    "main".to_owned()
}

fn qicut_default_main_branch_operation_id() -> String {
    "qicut-main-branch".to_owned()
}

fn qicut_main_project_version_branch(created_at_unix_ms: u64) -> QiCutProjectVersionBranchInfo {
    QiCutProjectVersionBranchInfo {
        branch_id: qicut_default_project_version_branch_id(),
        name: "Main".to_owned(),
        operation_id: qicut_default_main_branch_operation_id(),
        created_at_unix_ms,
        updated_at_unix_ms: created_at_unix_ms,
        base_version_id: None,
        head_version_id: None,
    }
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

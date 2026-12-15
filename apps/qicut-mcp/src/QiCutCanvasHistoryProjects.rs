//! Cross-project Canvas generation history, limited to recently opened QiCut projects.

use std::path::{Path, PathBuf};

use qicut_core::{
    QiCutEditCommand, QiCutMediaImportRequest, QiCutMutationResult, QiCutProjectStore,
};
use qicut_preferences::{QiCutRecentProject, QiCutRecentProjectStore};
use qicut_project::{QiCutAsset, QiCutAssetKind, QiCutProject};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const QICUT_CANVAS_HISTORY_PROJECT_ASSET_LIMIT: usize = 600;

#[derive(Clone)]
struct QiCutCanvasHistoryProject {
    store: QiCutProjectStore,
    manifest_path: PathBuf,
    project_id: String,
    project_name: String,
    is_active_project: bool,
    project: QiCutProject,
}

#[derive(Clone, Debug)]
pub(crate) struct QiCutCanvasHistoryProjectList {
    pub items: Vec<Value>,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct QiCutCanvasHistoryBringResult {
    pub asset: QiCutAsset,
    pub revision: u64,
    pub mutation: QiCutMutationResult,
}

pub(crate) fn qicut_list_canvas_history_projects(
    current_store: &QiCutProjectStore,
    current_project: &QiCutProject,
    asset_kind: Option<QiCutAssetKind>,
) -> Result<QiCutCanvasHistoryProjectList, String> {
    let current_manifest = current_store.manifest_path().to_path_buf();
    let recent_projects = QiCutRecentProjectStore::for_current_user()
        .and_then(|store| store.list())
        .map_err(|error| error.to_string())?;
    let mut projects = Vec::with_capacity(recent_projects.len().saturating_add(1));
    let mut current_added = false;

    for recent in recent_projects {
        if qicut_same_manifest_path(&recent.manifest_path, &current_manifest) {
            projects.push(qicut_current_history_project(
                current_store,
                &current_manifest,
                current_project,
            ));
            current_added = true;
            continue;
        }
        if let Some(project) = qicut_open_recent_history_project(&recent) {
            projects.push(project);
        }
    }
    if !current_added {
        projects.insert(
            0,
            qicut_current_history_project(current_store, &current_manifest, current_project),
        );
    }

    let mut items = Vec::new();
    for project in projects {
        for asset in project.project.assets.iter().rev().filter(|asset| {
            asset.linked_source_path.is_none()
                && asset_kind.is_none_or(|kind| asset.kind == kind)
                && qicut_asset_is_generated_history(asset)
        }) {
            if qicut_asset_file_exists(&project.store, asset) {
                items.push(qicut_canvas_history_item(&project, asset));
                if items.len() > QICUT_CANVAS_HISTORY_PROJECT_ASSET_LIMIT {
                    break;
                }
            }
        }
        if items.len() > QICUT_CANVAS_HISTORY_PROJECT_ASSET_LIMIT {
            break;
        }
    }
    let truncated = items.len() > QICUT_CANVAS_HISTORY_PROJECT_ASSET_LIMIT;
    items.truncate(QICUT_CANVAS_HISTORY_PROJECT_ASSET_LIMIT);
    Ok(QiCutCanvasHistoryProjectList { items, truncated })
}

pub(crate) fn qicut_bring_canvas_history_project_asset(
    destination_store: &QiCutProjectStore,
    destination_project_id: &str,
    source_project_ref: &str,
    source_asset_id: &str,
    destination_asset_id: &str,
    expected_revision: u64,
    operation_id: &str,
) -> Result<QiCutCanvasHistoryBringResult, String> {
    if source_project_ref.len() > 96
        || !source_project_ref.starts_with("qicut-recent-")
        || operation_id.len() > 96
    {
        return Err("source_project_ref or operation_id is invalid".to_owned());
    }
    let destination_manifest = destination_store.manifest_path().to_path_buf();
    let destination_project = destination_store
        .snapshot()
        .map_err(|error| error.to_string())?;
    if destination_project.project_id != destination_project_id {
        return Err("The destination project changed while history was being copied".to_owned());
    }
    let source_project = qicut_resolve_recent_history_project(source_project_ref)?;
    if qicut_same_manifest_path(&source_project.manifest_path, &destination_manifest) {
        return Err(
            "Use the current project's generated history for assets already in this project"
                .to_owned(),
        );
    }
    let source_asset = source_project
        .project
        .assets
        .iter()
        .find(|asset| asset.id == source_asset_id)
        .filter(|asset| asset.linked_source_path.is_none())
        .filter(|asset| qicut_asset_is_generated_history(asset))
        .cloned()
        .ok_or_else(|| "The source asset is no longer in generated history".to_owned())?;
    let source_path = qicut_resolve_managed_asset_path(&source_project.store, &source_asset)?;

    let (_, mut mutation) = destination_store
        .import_media_file_with_provenance(
            &source_path,
            QiCutMediaImportRequest {
                asset_id: destination_asset_id.to_owned(),
                kind: source_asset.kind,
                duration_us: source_asset.duration_us,
                expected_revision,
                operation_id: operation_id.to_owned(),
                provenance: source_asset.provenance.clone(),
                media_dimensions: source_asset.media_dimensions,
                media_probe: source_asset.media_probe.clone(),
            },
        )
        .map_err(|error| error.to_string())?;

    let mut destination_snapshot = destination_store
        .snapshot()
        .map_err(|error| error.to_string())?;
    if destination_snapshot
        .assets
        .iter()
        .find(|asset| asset.id == destination_asset_id)
        .is_some_and(|asset| asset.metadata != source_asset.metadata)
    {
        let metadata_operation_id = qicut_canvas_history_metadata_operation_id(operation_id);
        mutation = destination_store
            .apply(
                &metadata_operation_id,
                destination_snapshot.revision,
                QiCutEditCommand::SetAssetMetadata {
                    asset_id: destination_asset_id.to_owned(),
                    metadata: source_asset.metadata,
                },
            )
            .map_err(|error| {
                format!(
                    "The asset was imported, but its library metadata could not be copied: {error}"
                )
            })?;
        destination_snapshot = destination_store
            .snapshot()
            .map_err(|error| error.to_string())?;
    }
    let revision = destination_snapshot.revision;
    let asset = destination_snapshot
        .assets
        .into_iter()
        .find(|asset| asset.id == destination_asset_id)
        .ok_or_else(|| {
            "The imported generated asset is missing from the destination project".to_owned()
        })?;
    Ok(QiCutCanvasHistoryBringResult {
        asset,
        revision,
        mutation,
    })
}

fn qicut_resolve_recent_history_project(
    project_ref: &str,
) -> Result<QiCutCanvasHistoryProject, String> {
    let recent_projects = QiCutRecentProjectStore::for_current_user()
        .and_then(|store| store.list())
        .map_err(|error| error.to_string())?;
    for recent in recent_projects {
        let Some(project) = qicut_open_recent_history_project(&recent) else {
            continue;
        };
        if qicut_canvas_history_project_ref(&project.manifest_path, &project.project_id)
            == project_ref
        {
            return Ok(project);
        }
    }
    Err("source_project_ref is not a recently opened QiCut project".to_owned())
}

fn qicut_open_recent_history_project(
    recent: &QiCutRecentProject,
) -> Option<QiCutCanvasHistoryProject> {
    let store = QiCutProjectStore::open(&recent.manifest_path).ok()?;
    let project = store.snapshot().ok()?;
    (project.project_id == recent.project_id).then(|| QiCutCanvasHistoryProject {
        store: store.clone(),
        manifest_path: store.manifest_path().to_path_buf(),
        project_id: project.project_id.clone(),
        project_name: project.name.clone(),
        is_active_project: false,
        project,
    })
}

fn qicut_current_history_project(
    store: &QiCutProjectStore,
    manifest_path: &Path,
    project: &QiCutProject,
) -> QiCutCanvasHistoryProject {
    QiCutCanvasHistoryProject {
        store: store.clone(),
        manifest_path: manifest_path.to_path_buf(),
        project_id: project.project_id.clone(),
        project_name: project.name.clone(),
        is_active_project: true,
        project: project.clone(),
    }
}

fn qicut_asset_is_generated_history(asset: &QiCutAsset) -> bool {
    asset
        .provenance
        .as_ref()
        .and_then(|provenance| provenance.generation.as_ref())
        .is_some()
}

fn qicut_asset_file_exists(store: &QiCutProjectStore, asset: &QiCutAsset) -> bool {
    store.resolve_asset_path(&asset.relative_path).is_ok()
}

fn qicut_resolve_managed_asset_path(
    store: &QiCutProjectStore,
    asset: &QiCutAsset,
) -> Result<PathBuf, String> {
    if asset.linked_source_path.is_some() {
        return Err("linked assets are not eligible for generated history import".to_owned());
    }
    let path = store
        .resolve_asset_path(&asset.relative_path)
        .map_err(|error| format!("source asset is no longer available: {error}"))?;
    if !path.is_file() {
        return Err("source asset file is no longer available".to_owned());
    }
    Ok(path)
}

fn qicut_canvas_history_item(project: &QiCutCanvasHistoryProject, asset: &QiCutAsset) -> Value {
    json!({
        "project_id": project.project_id,
        "project_ref": (!project.is_active_project).then(|| qicut_canvas_history_project_ref(&project.manifest_path, &project.project_id)),
        "is_active_project": project.is_active_project,
        "project_name": project.project_name,
        "asset_id": asset.id,
        "relative_path": asset.relative_path,
        "kind": asset.kind,
        "duration_us": asset.duration_us,
        "metadata": asset.metadata,
        "media_dimensions": asset.media_dimensions,
        "provenance_source": asset.provenance.as_ref().map(|provenance| &provenance.source),
        "generation": asset.provenance.as_ref().and_then(|provenance| provenance.generation.as_ref()),
    })
}

fn qicut_canvas_history_project_ref(manifest_path: &Path, project_id: &str) -> String {
    let canonical = fs_canonical_path_key(manifest_path);
    let digest = Sha256::digest(format!("{project_id}\n{canonical}").as_bytes());
    let encoded = digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("qicut-recent-{encoded}")
}

fn qicut_canvas_history_metadata_operation_id(operation_id: &str) -> String {
    let digest =
        Sha256::digest(format!("qicut.canvas.history.metadata\n{operation_id}").as_bytes());
    let encoded = digest[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("qicut_history_meta_{encoded}")
}

fn fs_canonical_path_key(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}

fn qicut_same_manifest_path(first: &Path, second: &Path) -> bool {
    fs_canonical_path_key(first) == fs_canonical_path_key(second)
}

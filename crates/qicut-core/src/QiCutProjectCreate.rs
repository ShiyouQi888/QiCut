//! Atomic creation of blank projects inside a QiCut project workspace.

use std::{
    fs,
    path::{Path, PathBuf},
};

use qicut_project::QiCutProject;
use serde::Serialize;
use tempfile::Builder;

use super::{QICUT_MANIFEST_NAME, QiCutCoreError, QiCutProjectStore};

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectCreateReport {
    pub project_id: String,
    pub project_name: String,
    pub directory_name: String,
    pub manifest_path: PathBuf,
    pub already_exists: bool,
}

/// Create an empty project at `projects/<directory_name>` without replacing existing data.
///
/// Repeating the request is safe only when the destination still contains the exact blank
/// project originally requested. Any edited project or unrelated destination is left untouched.
pub fn qicut_create_project_directory(
    base_store: &QiCutProjectStore,
    directory_name: &str,
    project: QiCutProject,
) -> Result<QiCutProjectCreateReport, QiCutCoreError> {
    if !qicut_project_directory_name_is_valid(directory_name) {
        return Err(QiCutCoreError::UnsafeOutputPath(directory_name.to_owned()));
    }

    let project_root = base_store
        .manifest_path()
        .parent()
        .ok_or(QiCutCoreError::InvalidManifestName)?;
    let project_root = fs::canonicalize(project_root)?;
    let projects_directory = project_root.join("projects");
    fs::create_dir_all(&projects_directory)?;
    let projects_directory = fs::canonicalize(projects_directory)?;
    if !projects_directory.starts_with(&project_root) || !projects_directory.is_dir() {
        return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
    }

    let destination = projects_directory.join(directory_name);
    if let Some(report) = qicut_existing_matching_project(&destination, directory_name, &project)? {
        return Ok(report);
    }

    let destination = base_store.resolve_project_package_import_directory(directory_name)?;
    let staging = Builder::new()
        .prefix(".qicut-create-")
        .tempdir_in(&projects_directory)?;
    let staged_manifest = staging.path().join(QICUT_MANIFEST_NAME);
    let staged_store = QiCutProjectStore::create(&staged_manifest, project.clone())?;
    drop(staged_store);

    match fs::rename(staging.path(), &destination) {
        Ok(()) => Ok(qicut_project_create_report(
            project,
            directory_name,
            destination.join(QICUT_MANIFEST_NAME),
            false,
        )),
        Err(rename_error) => {
            if let Some(report) =
                qicut_existing_matching_project(&destination, directory_name, &project)?
            {
                return Ok(report);
            }
            Err(QiCutCoreError::Io(rename_error))
        }
    }
}

fn qicut_existing_matching_project(
    destination: &Path,
    directory_name: &str,
    project: &QiCutProject,
) -> Result<Option<QiCutProjectCreateReport>, QiCutCoreError> {
    let metadata = match fs::symlink_metadata(destination) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(QiCutCoreError::Io(error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
    }

    let manifest_path = destination.join(QICUT_MANIFEST_NAME);
    let manifest_metadata = match fs::symlink_metadata(&manifest_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
        }
        Err(error) => return Err(QiCutCoreError::Io(error)),
    };
    if manifest_metadata.file_type().is_symlink() || !manifest_metadata.is_file() {
        return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
    }

    let existing_store = QiCutProjectStore::open(&manifest_path)?;
    if existing_store.snapshot()? != *project {
        return Err(QiCutCoreError::InvalidOutputPath(directory_name.to_owned()));
    }

    Ok(Some(qicut_project_create_report(
        project.clone(),
        directory_name,
        manifest_path,
        true,
    )))
}

fn qicut_project_create_report(
    project: QiCutProject,
    directory_name: &str,
    manifest_path: PathBuf,
    already_exists: bool,
) -> QiCutProjectCreateReport {
    QiCutProjectCreateReport {
        project_id: project.project_id,
        project_name: project.name,
        directory_name: directory_name.to_owned(),
        manifest_path,
        already_exists,
    }
}

fn qicut_project_directory_name_is_valid(directory_name: &str) -> bool {
    !directory_name.is_empty()
        && directory_name.len() <= 96
        && directory_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

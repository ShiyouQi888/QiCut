use std::{
    io::Write,
    path::{Path, PathBuf},
    thread,
};

use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::QiCutProject;
use windows_sys::Win32::Foundation::HWND;

use super::qicut_editor;

pub(super) fn qicut_spawn(hwnd: HWND, selected_film_path: PathBuf) -> Result<(), String> {
    let film_path = std::fs::canonicalize(&selected_film_path)
        .map_err(|error| format!("Could not resolve the selected OpenFilm project: {error}"))?;
    if film_path.file_name().and_then(|name| name.to_str()) != Some("film.html") {
        return Err("Choose the root-level film.html file from an OpenFilm project".to_owned());
    }
    let project_root = film_path
        .parent()
        .ok_or_else(|| "The selected film.html has no project directory".to_owned())?
        .to_path_buf();
    let manifest_path = project_root.join("QiCut.project.json");
    let existing_store = qicut_open_destination(&manifest_path)?;
    let existing_project = existing_store
        .as_ref()
        .map(|store| store.snapshot().map_err(|error| error.to_string()))
        .transpose()?;
    if !unsafe { super::qicut_confirm_openfilm_project_import(hwnd, &film_path) } {
        return Ok(());
    }
    let (project_id, project_name, expected_revision) = match existing_project {
        Some(project) => (project.project_id, project.name, Some(project.revision)),
        None => {
            let project_name = project_root
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("OpenFilm Import")
                .chars()
                .take(80)
                .collect::<String>();
            (
                format!("qicut-openfilm-{:x}", qicut_timestamp()),
                project_name,
                None,
            )
        }
    };
    let operation_id = format!("desktop_openfilm_import_{:x}", qicut_timestamp());
    qicut_editor::qicut_mark_busy("Converting the OpenFilm project to a native QiCut timeline…")?;

    let hwnd_token = hwnd as usize;
    let worker = thread::Builder::new()
        .name("qicut-openfilm-project-import".to_owned())
        .spawn(move || {
            let result = QiCutOpenFilmImportRequest {
                film_path,
                project_root,
                manifest_path,
                project_id,
                project_name,
                expected_revision,
                operation_id,
                existing_store,
            }
            .run();
            if let Err(error) =
                qicut_editor::qicut_post_openfilm_import_result(hwnd_token as HWND, result)
            {
                qicut_editor::qicut_finish_operation_error(hwnd_token as HWND, error);
            }
        });
    if let Err(error) = worker {
        let message = format!("Could not start the OpenFilm importer: {error}");
        qicut_editor::qicut_finish_operation_error(hwnd, message.clone());
        return Err(message);
    }
    Ok(())
}

fn qicut_open_destination(manifest_path: &Path) -> Result<Option<QiCutProjectStore>, String> {
    match std::fs::symlink_metadata(manifest_path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            QiCutProjectStore::open(manifest_path)
                .map(Some)
                .map_err(|error| {
                    format!("Could not open the QiCut project beside film.html: {error}")
                })
        }
        Ok(_) => Err("The destination QiCut.project.json must be a regular project file".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "Could not inspect the destination project: {error}"
        )),
    }
}

struct QiCutOpenFilmImportRequest {
    film_path: PathBuf,
    project_root: PathBuf,
    manifest_path: PathBuf,
    project_id: String,
    project_name: String,
    expected_revision: Option<u64>,
    operation_id: String,
    existing_store: Option<QiCutProjectStore>,
}

impl QiCutOpenFilmImportRequest {
    fn run(self) -> Result<qicut_editor::QiCutDesktopState, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("Could not start the OpenFilm importer: {error}"))?;
        let imported = runtime
            .block_on(
                qicut_openfilm::QiCutOpenFilmImporter::from_environment().import_file(
                    &self.film_path,
                    &self.project_id,
                    &self.project_name,
                ),
            )
            .map_err(|error| format!("OpenFilm import failed: {error}"))?;
        let created_files = imported
            .created_lut_files
            .iter()
            .chain(&imported.created_font_files)
            .cloned()
            .collect::<Vec<_>>();
        let imported_clip_count = imported.imported_clip_count;
        let skipped_element_count = imported.skipped_element_count;
        let diagnostic_count = imported.diagnostics.len();
        let stamp = qicut_timestamp();
        let report_bytes = match serde_json::to_vec_pretty(&serde_json::json!({
            "format_id": "qicut.openfilm_import_report",
            "schema_version": 1,
            "source_film": self.film_path.display().to_string(),
            "destination_manifest": self.manifest_path.display().to_string(),
            "imported_clip_count": imported_clip_count,
            "skipped_element_count": skipped_element_count,
            "diagnostics": &imported.diagnostics,
        })) {
            Ok(contents) => contents,
            Err(error) => {
                qicut_remove_import_files(&created_files);
                return Err(format!("Could not encode OpenFilm diagnostics: {error}"));
            }
        };
        let project = imported.project;
        let imported_content = QiCutOpenFilmContentIds::from_project(&project);
        if imported_content.sequences.is_empty() {
            qicut_remove_import_files(&created_files);
            return Err("OpenFilm import did not produce a sequence".to_owned());
        }

        let store = match self.existing_store {
            Some(store) => {
                let Some(expected_revision) = self.expected_revision else {
                    qicut_remove_import_files(&created_files);
                    return Err("OpenFilm import is missing its QiCut revision precondition".into());
                };
                let command = QiCutEditCommand::ReplaceProjectContent {
                    assets: project.assets,
                    fonts: project.fonts,
                    luts: project.luts,
                    sequences: project.sequences,
                    compositions: project.compositions,
                };
                match store.apply(&self.operation_id, expected_revision, command.clone()) {
                    Ok(_) => store,
                    Err(first_error) => {
                        match store.apply(&self.operation_id, expected_revision, command) {
                            Ok(_) => store,
                            Err(retry_error) => {
                                qicut_remove_import_files(&created_files);
                                return Err(format!(
                                    "Could not apply OpenFilm import: {first_error}; retry confirmation failed: {retry_error}"
                                ));
                            }
                        }
                    }
                }
            }
            None => match QiCutProjectStore::create(&self.manifest_path, project) {
                Ok(store) => store,
                Err(error) => {
                    let recovered =
                        QiCutProjectStore::open(&self.manifest_path)
                            .ok()
                            .filter(|store| {
                                store
                                    .snapshot()
                                    .is_ok_and(|candidate| imported_content.matches(&candidate))
                            });
                    if let Some(store) = recovered {
                        store
                    } else {
                        qicut_remove_import_files(&created_files);
                        return Err(format!(
                            "Could not create the imported QiCut project: {error}"
                        ));
                    }
                }
            },
        };

        let report = qicut_write_import_report(&self.project_root, stamp, &report_bytes);
        let mut next_state =
            qicut_editor::qicut_open_project_state(store.manifest_path().to_path_buf())?;
        next_state.status = match report {
            Ok(path) => format!(
                "Imported OpenFilm: {imported_clip_count} clip(s), {skipped_element_count} skipped, {diagnostic_count} diagnostic(s). Report: {}",
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("QiCut report")
            ),
            Err(error) => format!(
                "Imported OpenFilm: {imported_clip_count} clip(s), {skipped_element_count} skipped, {diagnostic_count} diagnostic(s); report could not be saved: {error}"
            ),
        };
        Ok(next_state)
    }
}

struct QiCutOpenFilmContentIds {
    sequences: Vec<String>,
    assets: Vec<String>,
    compositions: Vec<String>,
    fonts: Vec<String>,
    luts: Vec<String>,
}

impl QiCutOpenFilmContentIds {
    fn from_project(project: &QiCutProject) -> Self {
        Self {
            sequences: project
                .sequences
                .iter()
                .map(|item| item.id.clone())
                .collect(),
            assets: project.assets.iter().map(|item| item.id.clone()).collect(),
            compositions: project
                .compositions
                .iter()
                .map(|item| item.id.clone())
                .collect(),
            fonts: project.fonts.iter().map(|item| item.id.clone()).collect(),
            luts: project.luts.iter().map(|item| item.id.clone()).collect(),
        }
    }

    fn matches(&self, project: &QiCutProject) -> bool {
        !self.sequences.is_empty()
            && self
                .sequences
                .iter()
                .all(|id| project.sequences.iter().any(|item| &item.id == id))
            && self
                .assets
                .iter()
                .all(|id| project.assets.iter().any(|item| &item.id == id))
            && self
                .compositions
                .iter()
                .all(|id| project.compositions.iter().any(|item| &item.id == id))
            && self
                .fonts
                .iter()
                .all(|id| project.fonts.iter().any(|item| &item.id == id))
            && self
                .luts
                .iter()
                .all(|id| project.luts.iter().any(|item| &item.id == id))
    }
}

fn qicut_remove_import_files(paths: &[PathBuf]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

fn qicut_write_import_report(
    project_root: &Path,
    stamp: u128,
    contents: &[u8],
) -> Result<PathBuf, String> {
    let suffix = format!("{:x}-{}", stamp, std::process::id());
    let temporary_path = project_root.join(format!("QiCut-OpenFilm-Import-{suffix}.tmp"));
    let report_path = project_root.join(format!("QiCut-OpenFilm-Import-{suffix}.json"));
    let write_result = (|| -> Result<(), std::io::Error> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
        std::fs::rename(&temporary_path, &report_path)
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(error.to_string());
    }
    Ok(report_path)
}

fn qicut_timestamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
}

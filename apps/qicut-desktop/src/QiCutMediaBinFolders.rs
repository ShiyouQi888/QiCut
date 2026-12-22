//! Project-bin folder navigation and revision-checked media placement commands.

use super::*;
use qicut_project::QiCutMediaFolder;

pub(super) fn qicut_media_bin_folders_for_state(
    state: &QiCutDesktopState,
    project: &QiCutProject,
) -> Vec<(String, String, usize)> {
    let filter = state.media_search.trim().to_lowercase();
    let folder_by_id = project
        .media_folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect::<HashMap<_, _>>();
    let mut recursive_counts = HashMap::<String, usize>::new();
    for asset in &project.assets {
        if let Some(folder_id) = asset.folder_id.as_deref()
            && folder_by_id.contains_key(folder_id)
        {
            *recursive_counts.entry(folder_id.to_owned()).or_default() += 1;
        }
    }
    let mut deepest_first = project
        .media_folders
        .iter()
        .map(|folder| {
            let mut depth = 1_usize;
            let mut parent_id = folder.parent_id.as_deref();
            for _ in 0..qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT {
                let Some(id) = parent_id else { break };
                let Some(parent) = folder_by_id.get(id) else {
                    break;
                };
                depth = depth.saturating_add(1);
                parent_id = parent.parent_id.as_deref();
            }
            (depth, folder.id.clone(), folder.parent_id.clone())
        })
        .collect::<Vec<_>>();
    deepest_first.sort_unstable_by_key(|folder| std::cmp::Reverse(folder.0));
    for (_, folder_id, parent_id) in deepest_first {
        if let Some(parent_id) = parent_id {
            let child_count = recursive_counts.get(&folder_id).copied().unwrap_or(0);
            *recursive_counts.entry(parent_id).or_default() += child_count;
        }
    }
    project
        .media_folders
        .iter()
        .filter(|folder| folder.parent_id == state.media_folder_id)
        .filter(|folder| filter.is_empty() || folder.name.to_lowercase().contains(&filter))
        .map(|folder| {
            (
                folder.id.clone(),
                folder.name.clone(),
                recursive_counts.get(&folder.id).copied().unwrap_or(0),
            )
        })
        .collect()
}

pub(super) fn qicut_visible_media_bin_folders() -> Vec<(String, String, usize)> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    qicut_media_bin_folders_for_state(&state, project)
}

fn qicut_media_folder_path_from_map(
    folder_id: &str,
    folders: &HashMap<&str, &QiCutMediaFolder>,
) -> Option<String> {
    let mut components = Vec::new();
    let mut current = Some(folder_id);
    for _ in 0..qicut_project::QICUT_MEDIA_FOLDER_DEPTH_LIMIT {
        let Some(id) = current else {
            break;
        };
        let folder = folders.get(id)?;
        components.push(folder.name.as_str());
        current = folder.parent_id.as_deref();
    }
    if current.is_some() {
        return None;
    }
    components.reverse();
    Some(format!("Project bin / {}", components.join(" / ")))
}

pub(super) fn qicut_media_folder_path(project: &QiCutProject, folder_id: &str) -> Option<String> {
    let folders = project
        .media_folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect::<HashMap<_, _>>();
    qicut_media_folder_path_from_map(folder_id, &folders)
}

pub(super) fn qicut_media_folder_menu_entries() -> Vec<(String, String)> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let folders = project
        .media_folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect::<HashMap<_, _>>();
    project
        .media_folders
        .iter()
        .filter_map(|folder| {
            qicut_media_folder_path_from_map(&folder.id, &folders)
                .map(|path| (folder.id.clone(), path))
        })
        .collect()
}

pub(super) fn qicut_media_folder_move_destinations() -> Vec<(String, String)> {
    let Some((current_id, _, _)) = qicut_media_folder_current_snapshot() else {
        return Vec::new();
    };
    let Some(current_path) = qicut_lock_state()
        .and_then(|state| state.project.clone())
        .and_then(|project| qicut_media_folder_path(&project, &current_id))
    else {
        return Vec::new();
    };
    let descendant_prefix = format!("{current_path} / ");
    qicut_media_folder_menu_entries()
        .into_iter()
        .filter(|(folder_id, path)| {
            folder_id != &current_id && !path.starts_with(&descendant_prefix)
        })
        .collect()
}

pub(super) fn qicut_media_folder_current_snapshot() -> Option<(String, String, Option<String>)> {
    let state = qicut_lock_state()?;
    let folder_id = state.media_folder_id.as_ref()?;
    let project = state.project.as_ref()?;
    let folder = project
        .media_folders
        .iter()
        .find(|folder| &folder.id == folder_id)?;
    Some((
        folder.id.clone(),
        folder.name.clone(),
        folder.parent_id.clone(),
    ))
}

pub(super) fn qicut_current_media_folder_id() -> Option<String> {
    qicut_lock_state().and_then(|state| state.media_folder_id.clone())
}

pub(super) fn qicut_selected_media_asset_ids() -> Vec<String> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    if !state.selected_asset_ids.is_empty() {
        return state.selected_asset_ids.clone();
    }
    state.selected_asset_id.iter().cloned().collect()
}

pub(super) fn qicut_set_media_folder(folder_id: Option<String>) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current media operation to finish".to_owned());
    }
    if let Some(folder_id) = folder_id.as_ref()
        && state.project.as_ref().is_none_or(|project| {
            !project
                .media_folders
                .iter()
                .any(|folder| folder.id == *folder_id)
        })
    {
        return Err("The selected project media folder no longer exists".to_owned());
    }
    state.media_folder_id = folder_id;
    state.media_folder_drop_target_id = None;
    state.media_asset_scroll = 0;
    state.selected_asset_id = None;
    state.selected_asset_ids.clear();
    state.media_selection_anchor_asset_id = None;
    Ok(())
}

pub(super) fn qicut_create_media_folder(name: String) -> Result<String, String> {
    let (parent_id, folder_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current media operation to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a QiCut project first".to_owned())?;
        let mut stamp = qicut_timestamp();
        let folder_id = loop {
            let candidate = format!("media_folder_{stamp:x}");
            if !project
                .media_folders
                .iter()
                .any(|folder| folder.id == candidate)
            {
                break candidate;
            }
            stamp = stamp.saturating_add(1);
        };
        (state.media_folder_id.clone(), folder_id)
    };
    qicut_apply_command(
        QiCutEditCommand::CreateMediaFolder {
            folder: QiCutMediaFolder {
                id: folder_id.clone(),
                name,
                parent_id,
            },
        },
        "Created project media folder".to_owned(),
    )?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.media_folder_id = Some(folder_id.clone());
    state.media_asset_scroll = 0;
    state.selected_asset_id = None;
    state.selected_asset_ids.clear();
    state.media_selection_anchor_asset_id = None;
    Ok(folder_id)
}

pub(super) fn qicut_rename_current_media_folder(name: String) -> Result<(), String> {
    let folder_id = qicut_media_folder_current_snapshot()
        .map(|(folder_id, _, _)| folder_id)
        .ok_or_else(|| "Select a project media folder to rename".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::RenameMediaFolder { folder_id, name },
        "Renamed project media folder".to_owned(),
    )
}

pub(super) fn qicut_move_current_media_folder(new_parent_id: Option<String>) -> Result<(), String> {
    let folder_id = qicut_media_folder_current_snapshot()
        .map(|(folder_id, _, _)| folder_id)
        .ok_or_else(|| "Select a project media folder to move".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::MoveMediaFolder {
            folder_id,
            new_parent_id,
        },
        "Moved project media folder".to_owned(),
    )
}

pub(super) fn qicut_delete_current_media_folder() -> Result<(), String> {
    let (folder_id, _, parent_id) = qicut_media_folder_current_snapshot()
        .ok_or_else(|| "Select a project media folder to delete".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::DeleteMediaFolder {
            folder_id: folder_id.clone(),
        },
        "Deleted empty project media folder".to_owned(),
    )?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.media_folder_id.as_deref() == Some(&folder_id) {
        state.media_folder_id = parent_id;
    }
    state.media_asset_scroll = 0;
    state.selected_asset_id = None;
    state.selected_asset_ids.clear();
    state.media_selection_anchor_asset_id = None;
    Ok(())
}

pub(super) fn qicut_move_selected_media_to_folder(
    folder_id: Option<String>,
) -> Result<usize, String> {
    let asset_ids = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current media operation to finish".to_owned());
        }
        let mut asset_ids = state.selected_asset_ids.clone();
        if asset_ids.is_empty()
            && let Some(asset_id) = state.selected_asset_id.as_ref()
        {
            asset_ids.push(asset_id.clone());
        }
        asset_ids
    };
    if asset_ids.is_empty() {
        return Err("Select one or more media assets first".to_owned());
    }
    let moved = asset_ids.len();
    qicut_apply_command(
        QiCutEditCommand::MoveAssetsToMediaFolder {
            asset_ids,
            folder_id,
        },
        format!("Moved {moved} media asset(s)"),
    )?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.media_folder_drop_target_id = None;
    state.media_asset_scroll = 0;
    state.selected_asset_id = None;
    state.selected_asset_ids.clear();
    state.media_selection_anchor_asset_id = None;
    Ok(moved)
}

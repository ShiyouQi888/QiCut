//! Cost approval, durable run recovery, output import, and timeline placement.

use super::*;

pub(super) unsafe fn qicut_openfilm_submit(hwnd: HWND) {
    let prepared = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            if state.pending {
                return None;
            }
            let service_id = state.service_id.clone()?;
            let service = state
                .services
                .iter()
                .find(|service| service.id == service_id)?;
            let model_id = state.model_id.clone()?;
            let model = state.models.iter().find(|model| model.id == model_id)?;
            state.form.as_ref()?;
            Some((
                state.manifest_path.clone(),
                state.project_id.clone(),
                service_id,
                service.has_key,
                state.verb.clone(),
                model.id.clone(),
                model.name.clone(),
                state.rows.clone(),
                state.assets.clone(),
            ))
        });
    let Some((
        _manifest_path,
        project_id,
        service_id,
        has_key,
        verb,
        model_id,
        model_name,
        rows,
        assets,
    )) = prepared
    else {
        unsafe {
            qicut_openfilm_set_status(hwnd, "Load a live model form before submitting a run.")
        };
        return;
    };
    if !has_key {
        unsafe {
            qicut_openfilm_set_status(
                hwnd,
                "Save an OpenFilm account key in Manage services before generating.",
            )
        };
        return;
    }
    let (arguments, inputs) = match unsafe {
        qicut_openfilm_form::qicut_openfilm_collect_form_values(hwnd, &rows, &assets)
    } {
        Ok(values) => values,
        Err(error) => {
            unsafe { qicut_openfilm_set_status(hwnd, &error) };
            return;
        }
    };
    let (_store, project, _sequence_id) =
        match super::super::qicut_editor::qicut_operation_context() {
            Ok(context) => context,
            Err(error) => {
                unsafe { qicut_openfilm_set_status(hwnd, &error) };
                return;
            }
        };
    if project.project_id != project_id {
        unsafe {
            qicut_openfilm_set_status(
                hwnd,
                "The active project changed. Close this form and open it again.",
            )
        };
        return;
    }
    let operation_id = qicut_openfilm_new_operation_id();
    let asset_id_prefix = qicut_openfilm_asset_id_prefix();
    let approval_text = format!(
        "Approve this exact OpenFilm request?\n\nTask: {verb}\nModel: {model_name}\nModel ID: {model_id}\n\nOpenFilm may charge the account connected to this service. QiCut will submit one request and save its operation ID for status recovery."
    );
    if unsafe { qicut_openfilm_confirmation(hwnd, &approval_text) } != IDYES {
        unsafe { qicut_openfilm_set_status(hwnd, "No OpenFilm request was submitted.") };
        return;
    }
    let Some((token, request_manifest, request_project, selected_service, selected_verb)) =
        (unsafe { qicut_openfilm_begin_request(hwnd, true) })
    else {
        return;
    };
    if request_project != project_id
        || selected_service.as_deref() != Some(service_id.as_str())
        || selected_verb != verb
    {
        unsafe {
            qicut_openfilm_set_status(
                hwnd,
                "The OpenFilm selection changed. Reload its live form before submitting.",
            )
        };
        return;
    }
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.operation_id = Some(operation_id.clone());
        state.operation_ready = false;
        state.imported = false;
        state.placing_after_take = false;
        state.placement_completed = false;
        state.status =
            format!("Approved. Submitting one {verb} run with operation ID {operation_id}…");
    }
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_OPERATION_ID)),
            super::super::qicut_wide(&operation_id).as_ptr(),
        );
    }
    let request = json!({
        "project_id": project_id,
        "service_id": service_id,
        "verb": verb,
        "model": model_id,
        "arguments": arguments,
        "inputs": inputs,
        "output_asset_id_prefix": asset_id_prefix,
        "expected_revision": project.revision,
        "cost_approved_by_user": true,
        "operation_id": operation_id.clone()
    });
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            request_manifest,
            "media.openfilm_run",
            request,
            QiCutOpenFilmWorkerKind::Run { operation_id },
        );
    }
}

pub(super) unsafe fn qicut_openfilm_refresh_status(hwnd: HWND) {
    let operation_id = match unsafe {
        super::qicut_openfilm_form::qicut_openfilm_read_control_text(
            hwnd,
            QICUT_OPENFILM_OPERATION_ID,
        )
    } {
        Ok(operation_id) if qicut_openfilm_valid_operation_id(&operation_id) => {
            operation_id.trim().to_owned()
        }
        Ok(_) => {
            unsafe {
                qicut_openfilm_set_status(
                    hwnd,
                    "Paste a saved OpenFilm operation ID to recover its status.",
                )
            };
            return;
        }
        Err(error) => {
            unsafe { qicut_openfilm_set_status(hwnd, &error) };
            return;
        }
    };
    let Some((token, manifest, project_id, _, _)) =
        (unsafe { qicut_openfilm_begin_request(hwnd, false) })
    else {
        return;
    };
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.operation_id = Some(operation_id.clone());
        state.operation_ready = false;
        state.status = format!("Refreshing OpenFilm run {operation_id}…");
    }
    let arguments = json!({ "project_id": project_id, "operation_id": operation_id.clone() });
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            manifest,
            "media.openfilm_run_status",
            arguments,
            QiCutOpenFilmWorkerKind::Status { operation_id },
        );
        qicut_openfilm_layout(hwnd);
    }
}

pub(super) unsafe fn qicut_openfilm_take(hwnd: HWND) {
    let operation_id = match unsafe {
        super::qicut_openfilm_form::qicut_openfilm_read_control_text(
            hwnd,
            QICUT_OPENFILM_OPERATION_ID,
        )
    } {
        Ok(operation_id) if qicut_openfilm_valid_operation_id(&operation_id) => {
            operation_id.trim().to_owned()
        }
        Ok(_) => {
            unsafe {
                qicut_openfilm_set_status(
                    hwnd,
                    "Check a completed OpenFilm operation before importing its result.",
                )
            };
            return;
        }
        Err(error) => {
            unsafe { qicut_openfilm_set_status(hwnd, &error) };
            return;
        }
    };
    if !QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.operation_ready)
        })
        .unwrap_or(false)
    {
        unsafe {
            qicut_openfilm_set_status(
                hwnd,
                "Refresh this run and wait for status 'completed' before importing.",
            )
        };
        return;
    }
    let (_store, project, _) = match super::super::qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(error) => {
            unsafe { qicut_openfilm_set_status(hwnd, &error) };
            return;
        }
    };
    let Some((token, manifest, project_id, _, _)) =
        (unsafe { qicut_openfilm_begin_request(hwnd, false) })
    else {
        return;
    };
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.operation_id = Some(operation_id.clone());
        state.status = format!("Importing completed OpenFilm outputs for {operation_id}…");
    }
    let arguments = json!({
        "project_id": project_id,
        "operation_id": operation_id.clone(),
        "expected_revision": project.revision
    });
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            manifest,
            "media.openfilm_run_take",
            arguments,
            QiCutOpenFilmWorkerKind::Take { operation_id },
        );
        qicut_openfilm_layout(hwnd);
    }
}

pub(super) unsafe fn qicut_openfilm_place_imported(hwnd: HWND, requested_operation_id: &str) {
    let operation_id = if qicut_openfilm_valid_operation_id(requested_operation_id) {
        requested_operation_id.to_owned()
    } else {
        match unsafe {
            super::qicut_openfilm_form::qicut_openfilm_read_control_text(
                hwnd,
                QICUT_OPENFILM_OPERATION_ID,
            )
        } {
            Ok(operation_id) if qicut_openfilm_valid_operation_id(&operation_id) => {
                operation_id.trim().to_owned()
            }
            _ => {
                unsafe {
                    qicut_openfilm_set_status(
                        hwnd,
                        "Import a completed result before placing outputs on the timeline.",
                    )
                };
                return;
            }
        }
    };
    let is_imported = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                state.imported && state.operation_id.as_deref() == Some(operation_id.as_str())
            })
        })
        .unwrap_or(false);
    if !is_imported {
        unsafe {
            qicut_openfilm_set_status(
                hwnd,
                "Import this run's outputs before placing them on the timeline.",
            )
        };
        return;
    }
    let (_store, project, sequence_id) = match super::super::qicut_editor::qicut_operation_context()
    {
        Ok(context) => context,
        Err(error) => {
            unsafe { qicut_openfilm_set_status(hwnd, &error) };
            return;
        }
    };
    let Some((token, manifest, project_id, _, _)) =
        (unsafe { qicut_openfilm_begin_request(hwnd, false) })
    else {
        return;
    };
    let start_us = super::super::qicut_editor::qicut_current_playhead_us();
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.placing_after_take = true;
        state.status = format!("Placing imported outputs at {start_us} μs…");
    }
    let arguments = json!({
        "project_id": project_id,
        "operation_id": operation_id.clone(),
        "expected_revision": project.revision,
        "sequence_id": sequence_id,
        "start_us": start_us
    });
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            manifest,
            "media.openfilm_run_place",
            arguments,
            QiCutOpenFilmWorkerKind::Place { operation_id },
        );
        qicut_openfilm_layout(hwnd);
    }
}

fn qicut_openfilm_valid_operation_id(operation_id: &str) -> bool {
    let operation_id = operation_id.trim();
    !operation_id.is_empty()
        && operation_id.len() <= 128
        && !operation_id.chars().any(char::is_control)
}

fn qicut_openfilm_new_operation_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let serial = QICUT_OPENFILM_NEXT_OPERATION.fetch_add(1, Ordering::Relaxed);
    format!("qicut-openfilm-{now}-{serial:x}")
}

fn qicut_openfilm_asset_id_prefix() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let serial = QICUT_OPENFILM_NEXT_OPERATION.fetch_add(1, Ordering::Relaxed);
    format!("qicutof-{now}-{serial:x}")
}

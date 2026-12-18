//! Live OpenFilm model-form rendering and provider argument mapping.

use super::*;

pub(super) unsafe fn qicut_openfilm_rebuild_form(hwnd: HWND) {
    let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
    else {
        return;
    };
    let Some(state) = windows.get_mut(&(hwnd as isize)) else {
        return;
    };
    unsafe {
        for row in &state.rows {
            DestroyWindow(GetDlgItem(hwnd, i32::from(row.label_id)));
            DestroyWindow(GetDlgItem(hwnd, i32::from(row.control_id)));
        }
    }
    state.rows.clear();
    state.total_form_height = 0;
    state.scroll_offset = 0;
    let Some(form) = state.form.clone() else {
        unsafe {
            SetWindowTextW(
                GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_INFO)),
                super::super::qicut_wide(
                    "Choose a live model to render its native OpenFilm request form.",
                )
                .as_ptr(),
            );
        }
        drop(windows);
        unsafe { qicut_openfilm_layout(hwnd) };
        return;
    };
    state.assets = qicut_openfilm_registered_assets();
    let mut descriptors = Vec::new();
    if let Some(fields) = form.get("fields").and_then(Value::as_array) {
        descriptors.extend(
            fields
                .iter()
                .filter(|field| field.get("scope").and_then(Value::as_str) == Some("arguments"))
                .cloned()
                .map(|descriptor| (QiCutOpenFilmFormRowKind::Argument, descriptor)),
        );
    }
    if let Some(asset_inputs) = form.get("asset_inputs").and_then(Value::as_array) {
        descriptors.extend(
            asset_inputs
                .iter()
                .filter(|input| {
                    input.get("type").and_then(Value::as_str) == Some("registered_asset")
                })
                .cloned()
                .map(|descriptor| (QiCutOpenFilmFormRowKind::Asset, descriptor)),
        );
    }
    if descriptors.len() > QICUT_OPENFILM_MAX_DYNAMIC_ROWS {
        state.status =
            "The live model form exceeds QiCut's native row limit and was not rendered.".to_owned();
        drop(windows);
        unsafe { qicut_openfilm_layout(hwnd) };
        return;
    }
    let mut top = 0_i32;
    for (index, (kind, descriptor)) in descriptors.into_iter().enumerate() {
        let row_index = index as u16;
        let label_id = QICUT_OPENFILM_DYNAMIC_BASE.saturating_add(row_index.saturating_mul(2));
        let control_id = label_id.saturating_add(1);
        let height = match &kind {
            QiCutOpenFilmFormRowKind::Asset => 140,
            QiCutOpenFilmFormRowKind::Argument => qicut_openfilm_argument_row_height(&descriptor),
        };
        let title = if kind == QiCutOpenFilmFormRowKind::Asset {
            descriptor
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Registered asset")
        } else {
            descriptor
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_else(|| {
                    descriptor
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Argument")
                })
        };
        let required = descriptor
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let label_title = if required {
            format!("{title}  ·  required")
        } else {
            title.to_owned()
        };
        let description = descriptor
            .get("description")
            .and_then(Value::as_str)
            .filter(|description| !description.is_empty())
            .unwrap_or_default();
        let label_text = if description.is_empty() {
            label_title
        } else {
            format!("{label_title}\n{description}")
        };
        unsafe {
            qicut_openfilm_create_control(
                hwnd,
                "STATIC",
                &label_text,
                WS_CHILD | WS_VISIBLE,
                label_id,
                false,
            );
        }
        let asset_indices = if matches!(&kind, QiCutOpenFilmFormRowKind::Asset) {
            qicut_openfilm_asset_indices(
                &state.assets,
                descriptor
                    .get("media_kind")
                    .and_then(Value::as_str)
                    .unwrap_or("any"),
            )
        } else {
            Vec::new()
        };
        unsafe {
            qicut_openfilm_create_form_control(hwnd, control_id, &kind, &descriptor);
            qicut_openfilm_initialize_form_control(
                hwnd,
                control_id,
                &kind,
                &descriptor,
                &state.assets,
                &asset_indices,
            );
        }
        state.rows.push(QiCutOpenFilmFormRow {
            label_id,
            control_id,
            top,
            height,
            kind,
            descriptor,
            asset_indices,
        });
        top = top.saturating_add(height + 8);
    }
    state.total_form_height = top;
    let model_id = state.model_id.as_deref().unwrap_or("selected model");
    let details = form
        .get("dialogue")
        .and_then(Value::as_bool)
        .map(|dialogue| if dialogue { " · dialogue capable" } else { "" })
        .unwrap_or("");
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_INFO)),
            super::super::qicut_wide(&format!("Model: {model_id}{details} · fields come from the current OpenFilm model specification.")).as_ptr(),
        );
    }
    drop(windows);
    unsafe { qicut_openfilm_layout(hwnd) };
}

fn qicut_openfilm_argument_row_height(descriptor: &Value) -> i32 {
    let field_type = descriptor
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("string");
    if descriptor.get("enum").and_then(Value::as_array).is_some() {
        76
    } else if field_type == "boolean" {
        68
    } else if matches!(field_type, "string")
        && matches!(
            descriptor.get("name").and_then(Value::as_str),
            Some("prompt" | "text")
        )
    {
        132
    } else {
        76
    }
}

unsafe fn qicut_openfilm_create_form_control(
    hwnd: HWND,
    id: u16,
    kind: &QiCutOpenFilmFormRowKind,
    descriptor: &Value,
) {
    let class = match kind {
        QiCutOpenFilmFormRowKind::Asset => "LISTBOX",
        QiCutOpenFilmFormRowKind::Argument => {
            if descriptor.get("enum").and_then(Value::as_array).is_some() {
                "COMBOBOX"
            } else if descriptor.get("type").and_then(Value::as_str) == Some("boolean") {
                "BUTTON"
            } else {
                "EDIT"
            }
        }
    };
    let style = match kind {
        QiCutOpenFilmFormRowKind::Asset => {
            let max_items = descriptor
                .get("max_items")
                .and_then(Value::as_u64)
                .unwrap_or(1);
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | if max_items > 1 { 0x0801 } else { 0x0001 }
        }
        QiCutOpenFilmFormRowKind::Argument if class == "COMBOBOX" => {
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | CBS_DROPDOWNLIST as u32
                | CBS_HASSTRINGS as u32
        }
        QiCutOpenFilmFormRowKind::Argument if class == "BUTTON" => {
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32
        }
        QiCutOpenFilmFormRowKind::Argument => {
            let field_name = descriptor
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if matches!(field_name, "prompt" | "text") {
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | ES_MULTILINE as u32
                    | ES_AUTOVSCROLL as u32
                    | ES_WANTRETURN as u32
            } else {
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32
            }
        }
    };
    unsafe {
        qicut_openfilm_create_control(hwnd, class, "", style, id, class != "BUTTON");
    }
}

unsafe fn qicut_openfilm_initialize_form_control(
    hwnd: HWND,
    id: u16,
    kind: &QiCutOpenFilmFormRowKind,
    descriptor: &Value,
    assets: &[QiCutAsset],
    asset_indices: &[usize],
) {
    let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
    unsafe {
        match kind {
            QiCutOpenFilmFormRowKind::Argument => {
                if let Some(choices) = descriptor.get("enum").and_then(Value::as_array) {
                    let mut default_index = 0;
                    for (index, choice) in choices
                        .iter()
                        .filter(|choice| choice.is_string() || choice.is_number())
                        .enumerate()
                    {
                        let label = super::super::qicut_wide(
                            choice
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| choice.to_string())
                                .as_str(),
                        );
                        SendMessageW(control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
                        if descriptor.get("default") == Some(choice) {
                            default_index = index;
                        }
                    }
                    if !choices.is_empty() {
                        SendMessageW(control, CB_SETCURSEL, default_index, 0);
                    }
                } else if descriptor.get("type").and_then(Value::as_str) == Some("boolean") {
                    if descriptor.get("default").and_then(Value::as_bool) == Some(true) {
                        SendMessageW(control, BM_SETCHECK, 1, 0);
                    }
                } else if let Some(default) = descriptor.get("default")
                    && (default.is_string() || default.is_number())
                {
                    let value = default
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| default.to_string());
                    SetWindowTextW(control, super::super::qicut_wide(&value).as_ptr());
                }
            }
            QiCutOpenFilmFormRowKind::Asset => {
                if asset_indices.is_empty() {
                    let label =
                        super::super::qicut_wide("No registered assets match this input type.");
                    SendMessageW(control, LB_ADDSTRING, 0, label.as_ptr() as LPARAM);
                    EnableControl(control, 0);
                } else {
                    for asset_index in asset_indices {
                        let Some(asset) = assets.get(*asset_index) else {
                            continue;
                        };
                        let name = qicut_openfilm_asset_label(asset);
                        let label = super::super::qicut_wide(&name);
                        SendMessageW(control, LB_ADDSTRING, 0, label.as_ptr() as LPARAM);
                    }
                }
            }
        }
    }
}

fn qicut_openfilm_registered_assets() -> Vec<QiCutAsset> {
    super::super::qicut_editor::qicut_lock_state()
        .and_then(|state| state.project.as_ref().map(|project| project.assets.clone()))
        .unwrap_or_default()
}

fn qicut_openfilm_asset_indices(assets: &[QiCutAsset], media_kind: &str) -> Vec<usize> {
    assets
        .iter()
        .enumerate()
        .filter_map(|(index, asset)| {
            let matches = match media_kind {
                "image" => asset.kind == QiCutAssetKind::Image,
                "audio" => asset.kind == QiCutAssetKind::Audio,
                "video" => asset.kind == QiCutAssetKind::Video,
                "audio_or_video" => {
                    matches!(asset.kind, QiCutAssetKind::Audio | QiCutAssetKind::Video)
                }
                _ => true,
            };
            matches.then_some(index)
        })
        .collect()
}

fn qicut_openfilm_asset_label(asset: &QiCutAsset) -> String {
    let name = asset.metadata.display_name.as_deref().unwrap_or_else(|| {
        Path::new(&asset.relative_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Media asset")
    });
    let kind = match asset.kind {
        QiCutAssetKind::Image => "Image",
        QiCutAssetKind::Audio => "Audio",
        QiCutAssetKind::Video => "Video",
    };
    format!("{kind}  ·  {name}")
}

pub(super) unsafe fn qicut_openfilm_collect_form_values(
    hwnd: HWND,
    rows: &[QiCutOpenFilmFormRow],
    assets: &[QiCutAsset],
) -> Result<(Value, Vec<Value>), String> {
    let mut arguments = Map::new();
    let mut inputs = Vec::new();
    for row in rows {
        match row.kind {
            QiCutOpenFilmFormRowKind::Argument => {
                let name = row
                    .descriptor
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty() && name.len() <= 128)
                    .ok_or_else(|| "The live form contains an invalid argument name.".to_owned())?;
                let required = row
                    .descriptor
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let field_type = row
                    .descriptor
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("string");
                let value = if row
                    .descriptor
                    .get("enum")
                    .and_then(Value::as_array)
                    .is_some()
                {
                    let selected = unsafe {
                        SendMessageW(
                            GetDlgItem(hwnd, i32::from(row.control_id)),
                            CB_GETCURSEL,
                            0,
                            0,
                        )
                    };
                    usize::try_from(selected).ok().and_then(|selected| {
                        row.descriptor
                            .get("enum")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter(|choice| choice.is_string() || choice.is_number())
                            .nth(selected)
                            .cloned()
                    })
                } else if field_type == "boolean" {
                    let checked = unsafe {
                        SendMessageW(
                            GetDlgItem(hwnd, i32::from(row.control_id)),
                            BM_GETCHECK,
                            0,
                            0,
                        ) == 1
                    };
                    Some(Value::Bool(checked))
                } else {
                    let text = unsafe { qicut_openfilm_read_control_text(hwnd, row.control_id)? };
                    if text.len() > 16_384 {
                        return Err(format!("{name} exceeds QiCut's 16 KiB field limit."));
                    }
                    if text.trim().is_empty() {
                        None
                    } else {
                        match field_type {
                            "integer" => {
                                let parsed = text
                                    .trim()
                                    .parse::<i64>()
                                    .map_err(|_| format!("{name} must be a whole number."))?;
                                Some(Value::Number(parsed.into()))
                            }
                            "number" => {
                                let parsed = text
                                    .trim()
                                    .parse::<f64>()
                                    .map_err(|_| format!("{name} must be a finite number."))?;
                                let number = serde_json::Number::from_f64(parsed)
                                    .ok_or_else(|| format!("{name} must be a finite number."))?;
                                Some(Value::Number(number))
                            }
                            _ => Some(Value::String(text)),
                        }
                    }
                };
                let Some(value) = value else {
                    if required {
                        return Err(format!("Complete the required field '{name}'."));
                    }
                    continue;
                };
                if matches!(field_type, "integer" | "number") {
                    let Some(number) = value.as_f64() else {
                        return Err(format!("The value for {name} is not numeric."));
                    };
                    if row
                        .descriptor
                        .get("minimum")
                        .and_then(Value::as_f64)
                        .is_some_and(|minimum| number < minimum)
                        || row
                            .descriptor
                            .get("maximum")
                            .and_then(Value::as_f64)
                            .is_some_and(|maximum| number > maximum)
                    {
                        return Err(format!(
                            "{name} is outside the range advertised by OpenFilm."
                        ));
                    }
                }
                arguments.insert(name.to_owned(), value);
            }
            QiCutOpenFilmFormRowKind::Asset => {
                let flag = row
                    .descriptor
                    .get("argument")
                    .and_then(Value::as_str)
                    .filter(|flag| !flag.is_empty() && flag.len() <= 128)
                    .ok_or_else(|| {
                        "The live form contains an invalid asset argument.".to_owned()
                    })?;
                let max_items = row
                    .descriptor
                    .get("max_items")
                    .and_then(Value::as_u64)
                    .and_then(|count| usize::try_from(count).ok())
                    .unwrap_or(1)
                    .clamp(1, 32);
                let control = unsafe { GetDlgItem(hwnd, i32::from(row.control_id)) };
                let selected = if max_items == 1 {
                    usize::try_from(unsafe { SendMessageW(control, LB_GETCURSEL, 0, 0) })
                        .ok()
                        .into_iter()
                        .collect::<Vec<_>>()
                } else {
                    (0..row.asset_indices.len())
                        .filter(|index| unsafe { SendMessageW(control, LB_GETSEL, *index, 0) } > 0)
                        .collect::<Vec<_>>()
                };
                let required = row
                    .descriptor
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if selected.is_empty() {
                    if required {
                        return Err(format!("Select a registered asset for '{flag}'."));
                    }
                    continue;
                }
                if selected.len() > max_items {
                    return Err(format!("Select at most {max_items} asset(s) for '{flag}'."));
                }
                let mut paths = Vec::with_capacity(selected.len());
                for item_index in selected {
                    let asset_index = *row.asset_indices.get(item_index).ok_or_else(|| {
                        "A selected project asset is no longer available.".to_owned()
                    })?;
                    let asset = assets.get(asset_index).ok_or_else(|| {
                        "A selected project asset is no longer available.".to_owned()
                    })?;
                    let extension = Path::new(&asset.relative_path)
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .filter(|extension| {
                            !extension.is_empty()
                                && extension.len() <= 12
                                && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                        });
                    let path = if let Some(extension) = extension {
                        format!("assets/asset-{:04}.{extension}", inputs.len() + 1)
                    } else {
                        format!("assets/asset-{:04}", inputs.len() + 1)
                    };
                    paths.push(Value::String(path.clone()));
                    inputs.push(json!({ "path": path, "asset_id": asset.id }));
                    if inputs.len() > 32 {
                        return Err(
                            "Select at most 32 registered inputs across this request.".to_owned()
                        );
                    }
                }
                let argument_value = if paths.len() == 1 {
                    paths.into_iter().next().unwrap_or(Value::Null)
                } else {
                    Value::Array(paths)
                };
                arguments.insert(flag.to_owned(), argument_value);
            }
        }
    }
    Ok((Value::Object(arguments), inputs))
}

pub(super) unsafe fn qicut_openfilm_read_control_text(
    hwnd: HWND,
    control_id: u16,
) -> Result<String, String> {
    let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    if control.is_null() {
        return Err("An OpenFilm form control is unavailable.".to_owned());
    }
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let copied = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    if copied < 0 {
        return Err("QiCut could not read an OpenFilm form field.".to_owned());
    }
    buffer.truncate(copied as usize);
    Ok(String::from_utf16_lossy(&buffer))
}

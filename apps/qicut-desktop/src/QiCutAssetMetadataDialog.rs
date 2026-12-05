//! Native editor for searchable media library metadata.

use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_project::QiCutAssetMetadata;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, ES_AUTOHSCROLL,
            ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetClientRect, GetDlgItem,
            GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, LoadCursorW, MoveWindow, PostMessageW,
            RegisterClassW, SW_SHOW, SetForegroundWindow, SetWindowTextW, ShowWindow, WM_CLOSE,
            WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD,
            WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_MAXIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
            WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_METADATA_NAME: u16 = 4510;
const QICUT_METADATA_NOTES: u16 = 4511;
const QICUT_METADATA_TAGS: u16 = 4512;
const QICUT_METADATA_STATUS: u16 = 4513;
const QICUT_METADATA_SAVE: u16 = 4514;
const QICUT_METADATA_CANCEL: u16 = 4515;
const QICUT_METADATA_NAME_LABEL: u16 = 4520;
const QICUT_METADATA_NOTES_LABEL: u16 = 4521;
const QICUT_METADATA_TAGS_LABEL: u16 = 4522;

static QICUT_METADATA_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_METADATA_CONTEXT: OnceLock<Mutex<Option<QiCutAssetMetadataDialogState>>> =
    OnceLock::new();

struct QiCutAssetMetadataDialogState {
    parent: isize,
    window: isize,
    manifest_path: PathBuf,
    project_id: String,
    revision: u64,
    asset_id: String,
    metadata: QiCutAssetMetadata,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_metadata_context()
        .lock()
        .map_err(|_| "QiCut asset metadata window is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let snapshot = qicut_editor::qicut_selected_asset_metadata_snapshot()?;
    *qicut_metadata_context()
        .lock()
        .map_err(|_| "QiCut asset metadata window is unavailable".to_owned())? =
        Some(QiCutAssetMetadataDialogState {
            parent: parent as isize,
            window: 0,
            manifest_path: snapshot.manifest_path,
            project_id: snapshot.project_id,
            revision: snapshot.revision,
            asset_id: snapshot.asset_id,
            metadata: snapshot.metadata,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Asset Metadata");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            qicut_class_name().as_ptr(),
            title.as_ptr(),
            (WS_OVERLAPPEDWINDOW & !WS_THICKFRAME & !WS_MAXIMIZEBOX) | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            560,
            540,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_metadata_context()
            .lock()
            .map_err(|_| "QiCut asset metadata window is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's asset metadata editor".to_owned());
    }
    if let Ok(mut state) = qicut_metadata_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
    }
    Ok(())
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_METADATA_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class_name = qicut_class_name();
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_metadata_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's asset metadata window".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_class_name() -> Vec<u16> {
    qicut_wide("QiCutAssetMetadataWindow")
}

fn qicut_metadata_context() -> &'static Mutex<Option<QiCutAssetMetadataDialogState>> {
    QICUT_METADATA_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_metadata_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_layout_controls(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                match control_id {
                    QICUT_METADATA_SAVE => {
                        qicut_save_metadata(window);
                        0
                    }
                    QICUT_METADATA_CANCEL => {
                        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
                0
            }
            WM_CLOSE => {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
                0
            }
            WM_NCDESTROY => {
                let parent = qicut_metadata_context()
                    .lock()
                    .ok()
                    .and_then(|mut context| context.take().map(|state| state.parent as HWND));
                if let Some(parent) = parent {
                    EnableWindow(parent, 1);
                    SetForegroundWindow(parent);
                    PostMessageW(parent, QICUT_WM_REFRESH, 0, 0);
                }
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(null()) };
    for (id, label) in [
        (QICUT_METADATA_NAME_LABEL, "Library name"),
        (QICUT_METADATA_NOTES_LABEL, "Production notes"),
        (QICUT_METADATA_TAGS_LABEL, "Search tags (one per line)"),
        (QICUT_METADATA_STATUS, ""),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                qicut_wide("STATIC").as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    let empty = qicut_wide("");
    for (id, style) in [
        (
            QICUT_METADATA_NAME,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
        ),
        (
            QICUT_METADATA_NOTES,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_WANTRETURN as u32,
        ),
        (
            QICUT_METADATA_TAGS,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_WANTRETURN as u32,
        ),
    ] {
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                qicut_wide("EDIT").as_ptr(),
                empty.as_ptr(),
                style,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    for (id, label) in [
        (QICUT_METADATA_SAVE, "Save Metadata"),
        (QICUT_METADATA_CANCEL, "Cancel"),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                qicut_wide("BUTTON").as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    if let Some(metadata) = qicut_metadata_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.metadata.clone()))
    {
        let name = metadata.display_name.unwrap_or_default();
        let notes = metadata.notes.unwrap_or_default();
        let tags = metadata.tags.join("\r\n");
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_METADATA_NAME)),
                qicut_wide(&name).as_ptr(),
            );
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_METADATA_NOTES)),
                qicut_wide(&notes).as_ptr(),
            );
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_METADATA_TAGS)),
                qicut_wide(&tags).as_ptr(),
            );
        }
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let name_label = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_NAME_LABEL)) };
    let name = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_NAME)) };
    let notes_label = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_NOTES_LABEL)) };
    let notes = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_NOTES)) };
    let tags_label = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_TAGS_LABEL)) };
    let tags = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_TAGS)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_STATUS)) };
    let save = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_SAVE)) };
    let cancel = unsafe { GetDlgItem(window, i32::from(QICUT_METADATA_CANCEL)) };
    let notes_height = ((height - 212) / 2).clamp(64, 180);
    let tags_top = 116 + notes_height;
    unsafe {
        MoveWindow(name_label, 18, 16, width - 36, 20, 1);
        MoveWindow(name, 18, 38, width - 36, 26, 1);
        MoveWindow(notes_label, 18, 74, width - 36, 20, 1);
        MoveWindow(notes, 18, 96, width - 36, notes_height, 1);
        MoveWindow(tags_label, 18, tags_top, width - 36, 20, 1);
        MoveWindow(tags, 18, tags_top + 22, width - 36, notes_height, 1);
        MoveWindow(status, 18, height - 56, width - 230, 24, 1);
        MoveWindow(save, width - 204, height - 62, 112, 30, 1);
        MoveWindow(cancel, width - 84, height - 62, 66, 30, 1);
    }
}

fn qicut_save_metadata(window: HWND) {
    let Some((manifest_path, project_id, revision, asset_id)) =
        qicut_metadata_context().lock().ok().and_then(|context| {
            context.as_ref().map(|state| {
                (
                    state.manifest_path.clone(),
                    state.project_id.clone(),
                    state.revision,
                    state.asset_id.clone(),
                )
            })
        })
    else {
        qicut_set_status(window, "Asset metadata editor state is unavailable");
        return;
    };
    let name = unsafe { qicut_read_text(window, QICUT_METADATA_NAME) };
    let notes = unsafe { qicut_read_text(window, QICUT_METADATA_NOTES) };
    let tags = unsafe { qicut_read_text(window, QICUT_METADATA_TAGS) };
    let metadata = QiCutAssetMetadata {
        display_name: (!name.trim().is_empty()).then_some(name),
        notes: (!notes.trim().is_empty()).then_some(notes),
        tags: tags
            .lines()
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect(),
    };
    match qicut_editor::qicut_set_asset_metadata_for_revision(
        &manifest_path,
        &project_id,
        revision,
        asset_id,
        metadata,
    ) {
        Ok(()) => unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
        },
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_set_status(window: HWND, text: &str) {
    let message = qicut_wide(text);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_METADATA_STATUS)),
            message.as_ptr(),
        );
    }
}

unsafe fn qicut_read_text(window: HWND, control_id: u16) -> String {
    let control = unsafe { GetDlgItem(window, i32::from(control_id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut value = vec![0_u16; length.saturating_add(1)];
    let read = unsafe { GetWindowTextW(control, value.as_mut_ptr(), value.len() as i32) };
    OsString::from_wide(&value[..(read.max(0) as usize).min(value.len())])
        .to_string_lossy()
        .into_owned()
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

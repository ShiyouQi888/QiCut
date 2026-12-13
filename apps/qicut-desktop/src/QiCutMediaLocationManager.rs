//! Native management for current-user external media directory permissions.

use std::{
    ffi::{OsString, c_void},
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_core::{QiCutMediaLocationSummary, QiCutUserMediaLocationStore};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, ES_AUTOHSCROLL,
            GetClientRect, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, IDYES,
            LB_ADDSTRING, LB_GETSELCOUNT, LB_GETSELITEMS, LB_RESETCONTENT, LBS_EXTENDEDSEL,
            LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LoadCursorW, MB_ICONWARNING, MB_YESNO, MessageBoxW,
            MoveWindow, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowTextW,
            ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE,
            WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_MAXIMIZEBOX,
            WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_choose_local_media_directory};

const QICUT_LOCATION_LIST: u16 = 4610;
const QICUT_LOCATION_GROUP: u16 = 4611;
const QICUT_LOCATION_STATUS: u16 = 4612;
const QICUT_LOCATION_ADD: u16 = 4613;
const QICUT_LOCATION_SET_GROUP: u16 = 4614;
const QICUT_LOCATION_REMOVE: u16 = 4615;
const QICUT_LOCATION_CLOSE: u16 = 4616;
const QICUT_LOCATION_GROUP_EDIT: u16 = 4617;

static QICUT_LOCATION_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_LOCATION_CONTEXT: OnceLock<Mutex<Option<QiCutMediaLocationManagerState>>> =
    OnceLock::new();

struct QiCutMediaLocationManagerState {
    parent: isize,
    window: isize,
    locations: Vec<QiCutMediaLocationSummary>,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_location_context()
        .lock()
        .map_err(|_| "QiCut media location manager is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    let locations = QiCutUserMediaLocationStore::for_current_user()
        .and_then(|store| store.list())
        .map_err(|error| error.to_string())?;
    *qicut_location_context()
        .lock()
        .map_err(|_| "QiCut media location manager is unavailable".to_owned())? =
        Some(QiCutMediaLocationManagerState {
            parent: parent as isize,
            window: 0,
            locations,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Authorized Media Folders");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            qicut_class_name().as_ptr(),
            title.as_ptr(),
            (WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX & !WS_THICKFRAME) | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            820,
            560,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_location_context()
            .lock()
            .map_err(|_| "QiCut media location manager is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's media location manager".to_owned());
    }
    if let Ok(mut state) = qicut_location_context().lock()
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
    QICUT_LOCATION_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class_name = qicut_class_name();
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_location_window_proc),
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
                return Err("Windows could not register QiCut's media location manager".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_class_name() -> Vec<u16> {
    qicut_wide("QiCutMediaLocationManagerWindow")
}

fn qicut_location_context() -> &'static Mutex<Option<QiCutMediaLocationManagerState>> {
    QICUT_LOCATION_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_location_window_proc(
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
                qicut_refresh_locations(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_COMMAND => {
                match (wparam & 0xffff) as u16 {
                    QICUT_LOCATION_ADD => qicut_add_location(window),
                    QICUT_LOCATION_SET_GROUP => qicut_apply_group(window),
                    QICUT_LOCATION_REMOVE => qicut_remove_locations(window),
                    QICUT_LOCATION_CLOSE => {
                        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
                    }
                    _ => return DefWindowProcW(window, message, wparam, lparam),
                }
                0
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
                let parent = qicut_location_context()
                    .lock()
                    .ok()
                    .and_then(|mut context| context.take().map(|state| state.parent as HWND));
                if let Some(parent) = parent {
                    EnableWindow(parent, 1);
                    SetForegroundWindow(parent);
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        parent,
                        QICUT_WM_REFRESH,
                        0,
                        0,
                    );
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
        (
            QICUT_LOCATION_STATUS,
            "Select one or more folders to group or revoke.",
        ),
        (QICUT_LOCATION_GROUP, "Group name (blank clears the group)"),
        (QICUT_LOCATION_LIST, ""),
        (QICUT_LOCATION_GROUP_EDIT, ""),
        (QICUT_LOCATION_ADD, "Authorize Folder..."),
        (QICUT_LOCATION_SET_GROUP, "Apply Group"),
        (QICUT_LOCATION_REMOVE, "Revoke Selected"),
        (QICUT_LOCATION_CLOSE, "Close"),
    ] {
        let class = match id {
            QICUT_LOCATION_STATUS | QICUT_LOCATION_GROUP => "STATIC",
            QICUT_LOCATION_LIST => "LISTBOX",
            QICUT_LOCATION_GROUP_EDIT => "EDIT",
            _ => "BUTTON",
        };
        let style = match id {
            QICUT_LOCATION_LIST => {
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | LBS_EXTENDEDSEL as u32
                    | LBS_NOTIFY as u32
                    | LBS_NOINTEGRALHEIGHT as u32
            }
            QICUT_LOCATION_GROUP_EDIT => WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            _ => WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        };
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                if id == QICUT_LOCATION_LIST || id == QICUT_LOCATION_GROUP_EDIT {
                    WS_EX_CLIENTEDGE
                } else {
                    0
                },
                qicut_wide(class).as_ptr(),
                label.as_ptr(),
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
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_LIST)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_STATUS)) };
    let group_label = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_GROUP)) };
    let group = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_GROUP_EDIT)) };
    let add = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_ADD)) };
    let set_group = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_SET_GROUP)) };
    let remove = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_REMOVE)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_CLOSE)) };
    let actions_top = height - 100;
    unsafe {
        MoveWindow(status, 18, 14, width - 36, 24, 1);
        MoveWindow(list, 18, 44, width - 36, (actions_top - 52).max(1), 1);
        MoveWindow(group_label, 18, actions_top, 300, 20, 1);
        MoveWindow(group, 18, actions_top + 22, (width - 270).max(1), 28, 1);
        MoveWindow(add, width - 238, actions_top + 20, 112, 32, 1);
        MoveWindow(set_group, width - 120, actions_top + 20, 102, 32, 1);
        MoveWindow(remove, width - 238, height - 42, 138, 30, 1);
        MoveWindow(close, width - 84, height - 42, 66, 30, 1);
    }
}

unsafe fn qicut_add_location(window: HWND) {
    let Some(path) = (unsafe { qicut_choose_local_media_directory(window) }) else {
        return;
    };
    let group = unsafe { qicut_read_text(window, QICUT_LOCATION_GROUP_EDIT) };
    let group = (!group.trim().is_empty()).then(|| group.trim().to_owned());
    let result = QiCutUserMediaLocationStore::for_current_user()
        .and_then(|store| store.add_many(&[path], group.as_deref()));
    match result {
        Ok(locations) => {
            unsafe { qicut_refresh_locations(window) };
            qicut_set_status(
                window,
                &format!("Authorized {} directory.", locations.len()),
            );
        }
        Err(error) => qicut_set_status(window, &format!("Could not authorize folder: {error}")),
    }
}

unsafe fn qicut_apply_group(window: HWND) {
    let Some(paths) = (unsafe { qicut_selected_paths(window) }) else {
        qicut_set_status(window, "Select at least one authorized folder first.");
        return;
    };
    let group = unsafe { qicut_read_text(window, QICUT_LOCATION_GROUP_EDIT) };
    let group = (!group.trim().is_empty()).then(|| group.trim().to_owned());
    match QiCutUserMediaLocationStore::for_current_user()
        .and_then(|store| store.set_group(&paths, group.as_deref()))
    {
        Ok(locations) => {
            unsafe { qicut_refresh_locations(window) };
            qicut_set_status(
                window,
                &format!("Updated group for {} directories.", locations.len()),
            );
        }
        Err(error) => qicut_set_status(window, &format!("Could not update folder group: {error}")),
    }
}

unsafe fn qicut_remove_locations(window: HWND) {
    let Some(paths) = (unsafe { qicut_selected_paths(window) }) else {
        qicut_set_status(window, "Select at least one authorized folder first.");
        return;
    };
    let prompt = qicut_wide(&format!(
        "Revoke access to {} selected folder(s)? Linked assets in those folders will become unavailable.",
        paths.len()
    ));
    let title = qicut_wide("QiCut — Revoke Media Folder Access");
    if unsafe {
        MessageBoxW(
            window,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } != IDYES
    {
        return;
    }
    match QiCutUserMediaLocationStore::for_current_user()
        .and_then(|store| store.remove_many(&paths))
    {
        Ok(removed) => {
            unsafe { qicut_refresh_locations(window) };
            qicut_set_status(
                window,
                &format!("Revoked access to {} directories.", removed.len()),
            );
        }
        Err(error) => qicut_set_status(window, &format!("Could not revoke folder access: {error}")),
    }
}

unsafe fn qicut_selected_paths(window: HWND) -> Option<Vec<String>> {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_LIST)) };
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if count <= 0 {
        return None;
    }
    let mut indices = vec![0_i32; count as usize];
    let selected = unsafe {
        SendMessageW(
            list,
            LB_GETSELITEMS,
            indices.len(),
            indices.as_mut_ptr() as LPARAM,
        )
    };
    if selected <= 0 {
        return None;
    }
    qicut_location_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.locations.clone()))
        .map(|locations| {
            indices
                .into_iter()
                .take(selected as usize)
                .filter_map(|index| {
                    locations
                        .get(index as usize)
                        .map(|location| location.path.clone())
                })
                .collect()
        })
}

unsafe fn qicut_refresh_locations(window: HWND) {
    match QiCutUserMediaLocationStore::for_current_user().and_then(|store| store.list()) {
        Ok(locations) => {
            if let Ok(mut context) = qicut_location_context().lock()
                && let Some(state) = context.as_mut()
            {
                state.locations = locations.clone();
            }
            let list = unsafe { GetDlgItem(window, i32::from(QICUT_LOCATION_LIST)) };
            unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
            for location in locations {
                let label = match location.group.as_deref() {
                    Some(group) => format!("[{group}]  {}", location.path),
                    None => format!("[Ungrouped]  {}", location.path),
                };
                let label = qicut_wide(&label);
                unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
            }
        }
        Err(error) => qicut_set_status(
            window,
            &format!("Could not read authorized folders: {error}"),
        ),
    }
}

fn qicut_set_status(window: HWND, text: &str) {
    let message = qicut_wide(text);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_LOCATION_STATUS)),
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

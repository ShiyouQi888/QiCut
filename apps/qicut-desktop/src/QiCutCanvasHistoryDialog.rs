//! Native Canvas history browser for generated and uploaded media.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_project::QiCutAssetKind;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST,
            CBS_HASSTRINGS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DestroyWindow, GetClientRect, GetDlgItem, IDC_ARROW, LB_ADDSTRING, LB_ERR,
            LB_GETCURSEL, LB_RESETCONTENT, LBN_DBLCLK, LBN_SELCHANGE, LBS_NOINTEGRALHEIGHT,
            LBS_NOTIFY, LoadCursorW, MoveWindow, PostMessageW, RegisterClassW, SW_SHOW,
            SendMessageW, SetForegroundWindow, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE,
            WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
            WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{qicut_editor, qicut_wide};
use qicut_editor::{QiCutCanvasHistoryBrowserEntry, QiCutCanvasMadeHistoryTarget};

const QICUT_CANVAS_HISTORY_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 67, 97, 110, 118, 97, 115, 72, 105, 115, 116, 111, 114, 121, 87, 105,
    110, 100, 111, 119, 0,
];
const QICUT_CANVAS_HISTORY_SOURCE: u16 = 4810;
const QICUT_CANVAS_HISTORY_SCOPE: u16 = 4811;
const QICUT_CANVAS_HISTORY_FILTER: u16 = 4812;
const QICUT_CANVAS_HISTORY_LIST: u16 = 4813;
const QICUT_CANVAS_HISTORY_STATUS: u16 = 4814;
const QICUT_CANVAS_HISTORY_ADD: u16 = 4815;
const QICUT_CANVAS_HISTORY_CLOSE: u16 = 4816;
const QICUT_CANVAS_HISTORY_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_CANVAS_HISTORY_LBN_SELCHANGE: u16 = LBN_SELCHANGE as u16;
const QICUT_CANVAS_HISTORY_LBN_DBLCLK: u16 = LBN_DBLCLK as u16;
const QICUT_CANVAS_HISTORY_LOAD_FINISHED: u32 = 0x8000 + 84;

static QICUT_CANVAS_HISTORY_WINDOW_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CANVAS_HISTORY_CONTEXT: OnceLock<Mutex<Option<QiCutCanvasHistoryState>>> =
    OnceLock::new();

struct QiCutCanvasHistoryState {
    parent: isize,
    window: isize,
    entries: Vec<QiCutCanvasHistoryBrowserEntry>,
    visible_indices: Vec<usize>,
    load_generation: usize,
    loading: bool,
    load_error: Option<String>,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_window_class()?;
    if let Some(state) = qicut_canvas_history_context()
        .lock()
        .map_err(|_| "QiCut Canvas history is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    if qicut_editor::qicut_canvas_history_browser_entries(false, false).is_none() {
        return Err("Open a Canvas board before browsing media history".to_owned());
    }

    *qicut_canvas_history_context()
        .lock()
        .map_err(|_| "QiCut Canvas history is unavailable".to_owned())? =
        Some(QiCutCanvasHistoryState {
            parent: parent as isize,
            window: 0,
            entries: Vec::new(),
            visible_indices: Vec::new(),
            load_generation: 0,
            loading: false,
            load_error: None,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Canvas History");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_CANVAS_HISTORY_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            980,
            680,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_canvas_history_context()
            .lock()
            .map_err(|_| "QiCut Canvas history is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut Canvas history".to_owned());
    }
    if let Ok(mut state) = qicut_canvas_history_context().lock()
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

fn qicut_register_window_class() -> Result<(), String> {
    QICUT_CANVAS_HISTORY_WINDOW_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_canvas_history_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_CANVAS_HISTORY_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut Canvas history".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_canvas_history_context() -> &'static Mutex<Option<QiCutCanvasHistoryState>> {
    QICUT_CANVAS_HISTORY_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_canvas_history_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if let Ok(mut context) = qicut_canvas_history_context().lock()
                    && let Some(state) = context.as_mut()
                {
                    state.window = window as isize;
                }
                qicut_create_controls(window);
                qicut_reload_entries(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                let notification = ((wparam >> 16) & 0xffff) as u16;
                match (control_id, notification) {
                    (QICUT_CANVAS_HISTORY_SOURCE, QICUT_CANVAS_HISTORY_CBN_SELCHANGE)
                    | (QICUT_CANVAS_HISTORY_SCOPE, QICUT_CANVAS_HISTORY_CBN_SELCHANGE) => {
                        qicut_reload_entries(window);
                        0
                    }
                    (QICUT_CANVAS_HISTORY_FILTER, QICUT_CANVAS_HISTORY_CBN_SELCHANGE) => {
                        qicut_render_loaded_entries(window);
                        0
                    }
                    (QICUT_CANVAS_HISTORY_LIST, QICUT_CANVAS_HISTORY_LBN_SELCHANGE) => {
                        qicut_update_status(window);
                        0
                    }
                    (QICUT_CANVAS_HISTORY_LIST, QICUT_CANVAS_HISTORY_LBN_DBLCLK)
                    | (QICUT_CANVAS_HISTORY_ADD, 0) => {
                        qicut_add_selected(window);
                        0
                    }
                    (QICUT_CANVAS_HISTORY_CLOSE, 0) => {
                        qicut_close(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_CLOSE => {
                qicut_close(window);
                0
            }
            QICUT_CANVAS_HISTORY_LOAD_FINISHED => {
                qicut_render_loaded_entries(window);
                0
            }
            WM_NCDESTROY => {
                qicut_release_window(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(null()) };
    let combo_class = qicut_wide("COMBOBOX");
    for (id, labels, selected) in [
        (
            QICUT_CANVAS_HISTORY_SOURCE,
            ["Generation history", "Uploaded on this board"].as_slice(),
            0,
        ),
        (
            QICUT_CANVAS_HISTORY_SCOPE,
            ["This project", "All recent projects"].as_slice(),
            0,
        ),
        (
            QICUT_CANVAS_HISTORY_FILTER,
            ["All media", "Images", "Videos", "Audio"].as_slice(),
            0,
        ),
    ] {
        let control = unsafe {
            CreateWindowExW(
                0,
                combo_class.as_ptr(),
                qicut_wide("").as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            )
        };
        if control.is_null() {
            qicut_set_status(
                window,
                "Windows could not create the Canvas history filters",
            );
            continue;
        }
        for label in labels {
            let label = qicut_wide(label);
            unsafe { SendMessageW(control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
        }
        unsafe { SendMessageW(control, CB_SETCURSEL, selected, 0) };
    }

    let list_class = qicut_wide("LISTBOX");
    let list = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            list_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | LBS_NOTIFY as u32
                | LBS_NOINTEGRALHEIGHT as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_HISTORY_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    if list.is_null() {
        qicut_set_status(window, "Windows could not create the Canvas history list");
    }

    let static_class = qicut_wide("STATIC");
    let status = unsafe {
        CreateWindowExW(
            0,
            static_class.as_ptr(),
            qicut_wide("Loading history…").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_HISTORY_STATUS as usize as *mut _,
            instance,
            null(),
        )
    };
    if status.is_null() {
        qicut_set_status(window, "Windows could not create the Canvas history status");
    }

    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CANVAS_HISTORY_ADD, "Add to Canvas"),
        (QICUT_CANVAS_HISTORY_CLOSE, "Close"),
    ] {
        let label = qicut_wide(label);
        let button = unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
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
            )
        };
        if button.is_null() {
            qicut_set_status(window, "Windows could not create Canvas history actions");
        }
    }
    unsafe { qicut_layout_controls(window) };
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let margin = 16;
    let filter_top = 16;
    let filter_width = ((width - margin * 2 - 20) / 3).max(120);
    for (index, id) in [
        QICUT_CANVAS_HISTORY_SOURCE,
        QICUT_CANVAS_HISTORY_SCOPE,
        QICUT_CANVAS_HISTORY_FILTER,
    ]
    .into_iter()
    .enumerate()
    {
        let control = unsafe { GetDlgItem(window, i32::from(id)) };
        unsafe {
            MoveWindow(
                control,
                margin + (filter_width + 10) * index as i32,
                filter_top,
                filter_width,
                260,
                1,
            );
        }
    }
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_STATUS)) };
    let add = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_ADD)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_CLOSE)) };
    let footer_top = (height - 48).max(80);
    unsafe {
        MoveWindow(
            list,
            margin,
            54,
            (width - margin * 2).max(1),
            (footer_top - 66).max(80),
            1,
        );
        MoveWindow(
            status,
            margin + 4,
            footer_top + 10,
            (width - 260).max(100),
            26,
            1,
        );
        MoveWindow(add, width - 228, footer_top + 4, 124, 30, 1);
        MoveWindow(close, width - 94, footer_top + 4, 78, 30, 1);
    }
}

unsafe fn qicut_reload_entries(window: HWND) {
    let source = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SOURCE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let scope = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SCOPE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let uploaded_only = source == 1;
    let scope_control = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SCOPE)) };
    unsafe { EnableWindow(scope_control, i32::from(!uploaded_only)) };

    let generation = if let Ok(mut context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.load_generation = state.load_generation.wrapping_add(1);
        state.loading = true;
        state.load_error = None;
        state.entries.clear();
        state.visible_indices.clear();
        state.load_generation
    } else {
        qicut_set_status(window, "QiCut Canvas history is unavailable.");
        return;
    };
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SOURCE)),
            0,
        );
        EnableWindow(scope_control, 0);
    }
    qicut_set_status(window, "Loading history from the selected projects…");

    let window_token = window as usize;
    let worker = thread::Builder::new()
        .name("qicut-canvas-history".to_owned())
        .spawn(move || {
            let result =
                qicut_editor::qicut_canvas_history_browser_entries(scope == 1, uploaded_only);
            let window = window_token as HWND;
            if window.is_null() {
                return;
            }
            let Ok(mut context) = qicut_canvas_history_context().lock() else {
                return;
            };
            let Some(state) = context.as_mut().filter(|state| {
                state.window == window as isize && state.load_generation == generation
            }) else {
                return;
            };
            state.loading = false;
            match result {
                Some(entries) => {
                    state.entries = entries;
                    state.load_error = None;
                }
                None => {
                    state.entries.clear();
                    state.load_error = Some(
                        "The active project or Canvas board changed while history was loading."
                            .to_owned(),
                    );
                }
            }
            drop(context);
            unsafe {
                PostMessageW(window, QICUT_CANVAS_HISTORY_LOAD_FINISHED, generation, 0);
            }
        });
    if let Err(error) = worker {
        if let Ok(mut context) = qicut_canvas_history_context().lock()
            && let Some(state) = context.as_mut()
            && state.load_generation == generation
        {
            state.loading = false;
            state.load_error = Some(format!("Could not start the history reader: {error}"));
        }
        qicut_render_loaded_entries(window);
    }
}

fn qicut_render_loaded_entries(window: HWND) {
    let filter = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_FILTER)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let (entries, visible_indices, loading, load_error) = {
        let Ok(mut context) = qicut_canvas_history_context().lock() else {
            qicut_set_status(window, "QiCut Canvas history is unavailable.");
            return;
        };
        let Some(state) = context.as_mut() else {
            qicut_set_status(window, "QiCut Canvas history is unavailable.");
            return;
        };
        let visible_indices = state
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let matches = match filter {
                    1 => entry.media_kind == QiCutAssetKind::Image,
                    2 => entry.media_kind == QiCutAssetKind::Video,
                    3 => entry.media_kind == QiCutAssetKind::Audio,
                    _ => true,
                };
                matches.then_some(index)
            })
            .collect::<Vec<_>>();
        state.visible_indices = visible_indices.clone();
        (
            state.entries.clone(),
            visible_indices,
            state.loading,
            state.load_error.clone(),
        )
    };
    let source = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SOURCE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SOURCE)),
            i32::from(!loading),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_SCOPE)),
            i32::from(!loading && source != 1),
        );
    }

    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    for index in &visible_indices {
        if let Some(entry) = entries.get(*index) {
            let label = qicut_wide(&entry.label);
            unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
        }
    }
    if loading {
        qicut_set_status(window, "Loading history from the selected projects…");
    } else if let Some(error) = load_error {
        qicut_set_status(window, &error);
    } else {
        qicut_update_status(window);
    }
}

fn qicut_update_status(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    let selected = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
    let status = if let Ok(context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_ref()
    {
        if selected != LB_ERR as isize {
            state
                .visible_indices
                .get(selected as usize)
                .and_then(|index| state.entries.get(*index))
                .map(|entry| entry.label.clone())
                .unwrap_or_else(|| "Choose an item to add to the current Canvas board.".to_owned())
        } else if state.visible_indices.is_empty() {
            "No history yet for this selection.".to_owned()
        } else {
            format!(
                "{} items · Select a result and choose Add to Canvas, or double-click it.",
                state.visible_indices.len()
            )
        }
    } else {
        "Canvas history is unavailable.".to_owned()
    };
    qicut_set_status(window, &status);
}

unsafe fn qicut_add_selected(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    let selected = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
    if selected == LB_ERR as isize {
        qicut_set_status(window, "Select a history item first.");
        return;
    }
    let target = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            let entry_index = *state.visible_indices.get(selected as usize)?;
            state
                .entries
                .get(entry_index)
                .map(|entry| entry.target.clone())
        });
    let Some(target) = target else {
        qicut_set_status(window, "The selected history item is no longer available.");
        return;
    };
    let parent = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.parent as HWND));
    let Some(parent) = parent else {
        qicut_set_status(window, "QiCut's Canvas window is no longer available.");
        return;
    };
    let mut client = RECT::default();
    unsafe { GetClientRect(parent, &mut client) };
    let center =
        super::qicut_canvas_viewport::qicut_canvas_viewport_center(client.right, client.bottom);
    let (x_px, y_px) =
        super::qicut_canvas_viewport::qicut_canvas_screen_to_position(center.0, center.1)
            .unwrap_or((0.0, 0.0));
    let result = match target {
        QiCutCanvasMadeHistoryTarget::CurrentProject { asset_id } => {
            qicut_editor::qicut_add_canvas_history_asset_at(&asset_id, x_px, y_px)
        }
        QiCutCanvasMadeHistoryTarget::OtherProject {
            manifest_path,
            project_id,
            asset_id,
        } => qicut_editor::qicut_bring_canvas_made_history_asset_at(
            &manifest_path,
            &project_id,
            &asset_id,
            x_px,
            y_px,
        ),
        QiCutCanvasMadeHistoryTarget::UploadedAsset { asset_id } => {
            qicut_editor::qicut_add_canvas_uploaded_asset_at(&asset_id, x_px, y_px)
        }
    };
    match result {
        Ok(()) => unsafe { qicut_close(window) },
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_set_status(window: HWND, value: &str) {
    let control = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_STATUS)) };
    let value = qicut_wide(value);
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW(control, value.as_ptr()) };
}

unsafe fn qicut_close(window: HWND) {
    let parent = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.parent as HWND));
    unsafe { DestroyWindow(window) };
    if let Some(parent) = parent {
        unsafe { EnableWindow(parent, 1) };
        unsafe { SetForegroundWindow(parent) };
    }
}

fn qicut_release_window(window: HWND) {
    if let Ok(mut context) = qicut_canvas_history_context().lock()
        && context
            .as_ref()
            .is_some_and(|state| state.window == window as isize)
    {
        *context = None;
    }
}

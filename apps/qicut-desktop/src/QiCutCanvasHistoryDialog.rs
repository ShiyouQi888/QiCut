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
    Graphics::Gdi::{
        BeginPaint, COLOR_BTNFACE, EndPaint, HDC, PAINTSTRUCT, SetBkMode, SetTextColor,
        TRANSPARENT, TextOutW,
    },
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
            WM_NCDESTROY, WM_PAINT, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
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
const QICUT_CANVAS_HISTORY_PREVIEW_READY: u32 = 0x8000 + 85;

static QICUT_CANVAS_HISTORY_WINDOW_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CANVAS_HISTORY_CONTEXT: OnceLock<Mutex<Option<QiCutCanvasHistoryState>>> =
    OnceLock::new();
static QICUT_CANVAS_HISTORY_PREVIEW_QUEUE: OnceLock<Mutex<QiCutCanvasHistoryPreviewQueue>> =
    OnceLock::new();

struct QiCutCanvasHistoryState {
    parent: isize,
    window: isize,
    entries: Vec<QiCutCanvasHistoryBrowserEntry>,
    visible_indices: Vec<usize>,
    load_generation: usize,
    loading: bool,
    load_error: Option<String>,
    preview_request_generation: usize,
    preview_loading: bool,
    preview_error: Option<String>,
    preview: Option<qicut_editor::QiCutPreviewFrame>,
}

#[derive(Default)]
struct QiCutCanvasHistoryPreviewQueue {
    pending: Option<QiCutCanvasHistoryPreviewJob>,
    worker_running: bool,
}

struct QiCutCanvasHistoryPreviewJob {
    window_token: usize,
    request_generation: usize,
    entry: QiCutCanvasHistoryBrowserEntry,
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
            preview_request_generation: 0,
            preview_loading: false,
            preview_error: None,
            preview: None,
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
                windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, null(), 1);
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
                        qicut_request_preview(window);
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
            QICUT_CANVAS_HISTORY_PREVIEW_READY => {
                windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, null(), 1);
                0
            }
            WM_PAINT => {
                qicut_paint_preview(window);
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
    let list_width = ((width - margin * 2 - 24) / 2).clamp(280, 520);
    unsafe {
        MoveWindow(list, margin, 54, list_width, (footer_top - 66).max(80), 1);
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

fn qicut_preview_rect(client: &RECT) -> RECT {
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let margin = 16;
    let list_width = ((width - margin * 2 - 24) / 2).clamp(280, 520);
    let footer_top = (height - 48).max(80);
    RECT {
        left: margin + list_width + 16,
        top: 54,
        right: (width - margin).max(margin + list_width + 17),
        bottom: (footer_top - 12).max(80),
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
        state.preview_request_generation = state.preview_request_generation.wrapping_add(1);
        state.preview_loading = false;
        state.preview_error = None;
        state.preview = None;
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
    } else if visible_indices.is_empty() {
        qicut_update_status(window);
    } else {
        unsafe {
            SendMessageW(
                list,
                windows_sys::Win32::UI::WindowsAndMessaging::LB_SETCURSEL,
                0,
                0,
            )
        };
        qicut_update_status(window);
        qicut_request_preview(window);
    }
}

fn qicut_request_preview(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_LIST)) };
    let selected = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
    let setup = {
        let Ok(mut context) = qicut_canvas_history_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        state.preview_request_generation = state.preview_request_generation.wrapping_add(1);
        state.preview = None;
        state.preview_error = None;
        state.preview_loading = false;
        let request_generation = state.preview_request_generation;
        let entry = (selected != LB_ERR as isize)
            .then(|| {
                state
                    .visible_indices
                    .get(selected as usize)
                    .and_then(|index| state.entries.get(*index))
                    .cloned()
            })
            .flatten();
        if let Some(entry) = entry {
            if entry.media_kind == QiCutAssetKind::Audio {
                state.preview_error = Some("Audio entries do not have a still preview.".to_owned());
                None
            } else {
                state.preview_loading = true;
                Some((request_generation, entry))
            }
        } else {
            None
        }
    };
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, null(), 1);
    }
    let Some((request_generation, entry)) = setup else {
        if let Some(queue) = QICUT_CANVAS_HISTORY_PREVIEW_QUEUE.get()
            && let Ok(mut queue) = queue.lock()
            && queue
                .pending
                .as_ref()
                .is_some_and(|job| job.window_token == window as usize)
        {
            queue.pending = None;
        }
        return;
    };
    let queue = QICUT_CANVAS_HISTORY_PREVIEW_QUEUE
        .get_or_init(|| Mutex::new(QiCutCanvasHistoryPreviewQueue::default()));
    let start_worker = if let Ok(mut queue) = queue.lock() {
        queue.pending = Some(QiCutCanvasHistoryPreviewJob {
            window_token: window as usize,
            request_generation,
            entry,
        });
        if queue.worker_running {
            false
        } else {
            queue.worker_running = true;
            true
        }
    } else {
        qicut_set_preview_error(
            window,
            request_generation,
            "The preview queue is unavailable",
        );
        return;
    };
    if !start_worker {
        return;
    }
    let worker = thread::Builder::new()
        .name("qicut-canvas-history-preview".to_owned())
        .spawn(qicut_run_preview_worker);
    if let Err(error) = worker {
        if let Ok(mut queue) = QICUT_CANVAS_HISTORY_PREVIEW_QUEUE
            .get_or_init(|| Mutex::new(QiCutCanvasHistoryPreviewQueue::default()))
            .lock()
        {
            queue.pending = None;
            queue.worker_running = false;
        }
        qicut_set_preview_error(
            window,
            request_generation,
            &format!("Could not start preview rendering: {error}"),
        );
    }
}

fn qicut_run_preview_worker() {
    loop {
        let job = {
            let Some(queue) = QICUT_CANVAS_HISTORY_PREVIEW_QUEUE.get() else {
                return;
            };
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.pending.take() else {
                queue.worker_running = false;
                return;
            };
            job
        };
        let result = qicut_editor::qicut_canvas_history_preview(&job.entry);
        let window = job.window_token as HWND;
        if !window.is_null()
            && let Ok(mut context) = qicut_canvas_history_context().lock()
            && let Some(state) = context.as_mut().filter(|state| {
                state.window == window as isize
                    && state.preview_request_generation == job.request_generation
            })
        {
            state.preview_loading = false;
            match result {
                Ok(preview) => {
                    state.preview = Some(preview);
                    state.preview_error = None;
                }
                Err(error) => {
                    state.preview = None;
                    state.preview_error = Some(error);
                }
            }
            drop(context);
            unsafe {
                PostMessageW(
                    window,
                    QICUT_CANVAS_HISTORY_PREVIEW_READY,
                    job.request_generation,
                    0,
                );
            }
        }
    }
}

fn qicut_set_preview_error(window: HWND, request_generation: usize, error: &str) {
    if let Ok(mut context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_mut().filter(|state| {
            state.window == window as isize
                && state.preview_request_generation == request_generation
        })
    {
        state.preview_loading = false;
        state.preview_error = Some(error.to_owned());
        drop(context);
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, null(), 1);
        }
    }
}

fn qicut_paint_preview(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc: HDC = unsafe { BeginPaint(window, &mut paint) };
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let target = qicut_preview_rect(&client);
    let state = qicut_canvas_history_context().lock();
    if let Ok(state) = state
        && let Some(state) = state.as_ref()
    {
        if let Some(preview) = state.preview.as_ref() {
            unsafe { super::qicut_paint::qicut_draw_frame(hdc, preview, &target) };
        } else {
            let message = if state.preview_loading {
                "Rendering preview…"
            } else {
                state
                    .preview_error
                    .as_deref()
                    .unwrap_or("Select an image or video to preview.")
            };
            let message = qicut_wide(message);
            unsafe {
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, 0x00404040);
                TextOutW(
                    hdc,
                    target.left + 12,
                    target.top + 12,
                    message.as_ptr(),
                    message.len().saturating_sub(1) as i32,
                );
            }
        }
    }
    unsafe { EndPaint(window, &paint) };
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
    if let Some(queue) = QICUT_CANVAS_HISTORY_PREVIEW_QUEUE.get()
        && let Ok(mut queue) = queue.lock()
        && queue
            .pending
            .as_ref()
            .is_some_and(|job| job.window_token == window as usize)
    {
        queue.pending = None;
    }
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

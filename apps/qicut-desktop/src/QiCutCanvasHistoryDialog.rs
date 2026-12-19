//! Native Canvas history browser for generated and uploaded media.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ptr::{null, null_mut},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use qicut_project::QiCutAssetKind;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
    Graphics::Gdi::{
        BeginPaint, CreateFontIndirectW, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS,
        DT_SINGLELINE, DT_VCENTER, DrawFocusRect, DrawTextW, EndPaint, FillRect, FrameRect, HBRUSH,
        HDC, HFONT, LOGFONTW, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode, SetTextColor,
        TRANSPARENT, TextOutW,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
        Input::KeyboardAndMouse::{
            EnableWindow, SetFocus, VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
        },
        WindowsAndMessaging::{
            BS_OWNERDRAW, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE,
            CBS_DROPDOWNLIST, CBS_HASSTRINGS, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT,
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetDlgCtrlID,
            GetDlgItem, IDC_ARROW, LoadCursorW, MoveWindow, PostMessageW, RegisterClassW,
            SB_BOTTOM, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION,
            SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS,
            SW_SHOW, SendMessageW, SetForegroundWindow, ShowWindow, WM_CLOSE, WM_COMMAND,
            WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
            WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
            WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SETFONT, WM_SIZE, WM_VSCROLL, WNDCLASSW,
            WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
            WS_VISIBLE, WS_VSCROLL,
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
const QICUT_CANVAS_HISTORY_GRID: u16 = 4813;
const QICUT_CANVAS_HISTORY_STATUS: u16 = 4814;
const QICUT_CANVAS_HISTORY_ADD: u16 = 4815;
const QICUT_CANVAS_HISTORY_CLOSE: u16 = 4816;
const QICUT_CANVAS_HISTORY_GRID_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 67, 97, 110, 118, 97, 115, 72, 105, 115, 116, 111, 114, 121, 71, 114,
    105, 100, 87, 105, 110, 100, 111, 119, 0,
];
const QICUT_CANVAS_HISTORY_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_CANVAS_HISTORY_LOAD_FINISHED: u32 = 0x8000 + 84;
const QICUT_CANVAS_HISTORY_THUMBNAILS_READY: u32 = 0x8000 + 85;

static QICUT_CANVAS_HISTORY_WINDOW_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CANVAS_HISTORY_CONTEXT: OnceLock<Mutex<Option<QiCutCanvasHistoryState>>> =
    OnceLock::new();
static QICUT_CANVAS_HISTORY_SESSION: AtomicUsize = AtomicUsize::new(1);
static QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE: OnceLock<Mutex<QiCutCanvasHistoryThumbnailQueue>> =
    OnceLock::new();
static QICUT_CANVAS_HISTORY_BRUSHES: OnceLock<QiCutCanvasHistoryBrushes> = OnceLock::new();
static QICUT_CANVAS_HISTORY_FONT: OnceLock<isize> = OnceLock::new();

struct QiCutCanvasHistoryBrushes {
    canvas: isize,
    panel: isize,
    field: isize,
    border: isize,
    accent: isize,
    accent_pressed: isize,
}

struct QiCutCanvasHistoryState {
    parent: isize,
    window: isize,
    session_generation: usize,
    entries: Vec<QiCutCanvasHistoryBrowserEntry>,
    visible_indices: Vec<usize>,
    selected_index: Option<usize>,
    scroll_offset: i32,
    load_generation: usize,
    loading: bool,
    load_error: Option<String>,
    thumbnails: HashMap<usize, qicut_editor::QiCutPreviewFrame>,
    thumbnail_requested: HashSet<usize>,
    thumbnail_errors: HashSet<usize>,
}

#[derive(Default)]
struct QiCutCanvasHistoryThumbnailQueue {
    pending: VecDeque<QiCutCanvasHistoryThumbnailJob>,
    worker_running: bool,
}

struct QiCutCanvasHistoryThumbnailJob {
    window_token: usize,
    session_generation: usize,
    load_generation: usize,
    entry_index: usize,
    entry: QiCutCanvasHistoryBrowserEntry,
}

#[derive(Clone, Copy)]
struct QiCutCanvasHistoryGridLayout {
    height: i32,
    columns: usize,
    card_width: i32,
    card_height: i32,
    gap: i32,
    max_scroll: i32,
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
            session_generation: QICUT_CANVAS_HISTORY_SESSION.fetch_add(1, Ordering::Relaxed),
            entries: Vec::new(),
            visible_indices: Vec::new(),
            selected_index: None,
            scroll_offset: 0,
            load_generation: 0,
            loading: false,
            load_error: None,
            thumbnails: HashMap::new(),
            thumbnail_requested: HashSet::new(),
            thumbnail_errors: HashSet::new(),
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
        qicut_enable_dark_title_bar(window);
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
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(qicut_canvas_history_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: qicut_canvas_history_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_CANVAS_HISTORY_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut Canvas history".to_owned());
            }
            let grid_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(qicut_canvas_history_grid_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: qicut_canvas_history_canvas_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_CANVAS_HISTORY_GRID_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&grid_class) } == 0 {
                return Err("Windows could not register QiCut Canvas history grid".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_canvas_history_brushes() -> &'static QiCutCanvasHistoryBrushes {
    QICUT_CANVAS_HISTORY_BRUSHES.get_or_init(|| unsafe {
        QiCutCanvasHistoryBrushes {
            canvas: CreateSolidBrush(super::qicut_workspace_layout::QICUT_CANVAS) as isize,
            panel: CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL) as isize,
            field: CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL_ALT) as isize,
            border: CreateSolidBrush(super::qicut_workspace_layout::QICUT_BORDER) as isize,
            accent: CreateSolidBrush(super::qicut_workspace_layout::QICUT_ACCENT) as isize,
            accent_pressed: CreateSolidBrush(super::qicut_workspace_layout::QICUT_ACCENT_PRESSED)
                as isize,
        }
    })
}

fn qicut_canvas_history_canvas_brush() -> HBRUSH {
    qicut_canvas_history_brushes().canvas as HBRUSH
}

fn qicut_canvas_history_panel_brush() -> HBRUSH {
    qicut_canvas_history_brushes().panel as HBRUSH
}

fn qicut_canvas_history_field_brush() -> HBRUSH {
    qicut_canvas_history_brushes().field as HBRUSH
}

fn qicut_canvas_history_font() -> HFONT {
    *QICUT_CANVAS_HISTORY_FONT.get_or_init(|| {
        let mut font = LOGFONTW {
            lfHeight: super::qicut_workspace_layout::QICUT_WORKSPACE_FONT_HEIGHT,
            lfWeight: 400,
            ..LOGFONTW::default()
        };
        font.lfFaceName[..8].copy_from_slice(&[83, 101, 103, 111, 101, 32, 85, 73]);
        unsafe { CreateFontIndirectW(&font) as isize }
    }) as HFONT
}

unsafe fn qicut_enable_dark_title_bar(window: HWND) {
    let enabled = 1i32;
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&enabled as *const i32).cast(),
            std::mem::size_of_val(&enabled) as u32,
        );
    }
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
            WM_ERASEBKGND => {
                let dc = wparam as HDC;
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                FillRect(dc, &client, qicut_canvas_history_panel_brush());
                1
            }
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                let control_id = GetDlgCtrlID(lparam as HWND) as u16;
                SetTextColor(
                    dc,
                    if control_id == QICUT_CANVAS_HISTORY_STATUS {
                        super::qicut_workspace_layout::QICUT_TEXT
                    } else {
                        super::qicut_workspace_layout::QICUT_TEXT_MUTED
                    },
                );
                SetBkMode(dc, TRANSPARENT as i32);
                qicut_canvas_history_panel_brush() as LRESULT
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wparam as HDC;
                SetTextColor(dc, super::qicut_workspace_layout::QICUT_TEXT);
                SetBkColor(dc, super::qicut_workspace_layout::QICUT_PANEL_ALT);
                qicut_canvas_history_field_brush() as LRESULT
            }
            WM_CTLCOLORBTN => {
                let dc = wparam as HDC;
                SetTextColor(dc, super::qicut_workspace_layout::QICUT_TEXT);
                SetBkColor(dc, super::qicut_workspace_layout::QICUT_PANEL_ALT);
                qicut_canvas_history_field_brush() as LRESULT
            }
            WM_DRAWITEM => {
                if qicut_draw_action_button(lparam as *const DRAWITEMSTRUCT) {
                    1
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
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
                    (QICUT_CANVAS_HISTORY_ADD, 0) => {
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
                let session_generation = qicut_canvas_history_context()
                    .lock()
                    .ok()
                    .and_then(|context| context.as_ref().map(|state| state.session_generation));
                if session_generation == Some(wparam) {
                    qicut_render_loaded_entries(window);
                }
                0
            }
            QICUT_CANVAS_HISTORY_THUMBNAILS_READY => {
                let session_generation = qicut_canvas_history_context()
                    .lock()
                    .ok()
                    .and_then(|context| context.as_ref().map(|state| state.session_generation));
                if session_generation == Some(wparam) {
                    let grid = GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_GRID));
                    windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1);
                    qicut_schedule_visible_thumbnails(grid);
                }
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

unsafe extern "system" fn qicut_canvas_history_grid_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_ERASEBKGND => {
                let dc = wparam as HDC;
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                FillRect(dc, &client, qicut_canvas_history_canvas_brush());
                1
            }
            WM_PAINT => {
                qicut_paint_grid(window);
                0
            }
            WM_LBUTTONDOWN => {
                qicut_select_grid_card(window, lparam, false);
                0
            }
            WM_LBUTTONDBLCLK => {
                qicut_select_grid_card(window, lparam, true);
                0
            }
            WM_KEYDOWN if (wparam as u16) == VK_RETURN => {
                let parent = qicut_canvas_history_context()
                    .lock()
                    .ok()
                    .and_then(|context| context.as_ref().map(|state| state.window as HWND));
                if let Some(parent) = parent {
                    qicut_add_selected(parent);
                }
                0
            }
            WM_KEYDOWN if matches!(wparam as u16, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT) => {
                qicut_move_grid_selection(window, wparam as u16);
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam >> 16) as u16 as i16) as i32;
                qicut_scroll_grid_wheel(window, -delta);
                0
            }
            WM_VSCROLL => {
                qicut_handle_grid_scroll(window, wparam);
                0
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

    let grid = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            QICUT_CANVAS_HISTORY_GRID_CLASS_NAME.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_HISTORY_GRID as usize as *mut _,
            instance,
            null(),
        )
    };
    if grid.is_null() {
        qicut_set_status(window, "Windows could not create the Canvas history grid");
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
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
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
    let font = qicut_canvas_history_font();
    if !font.is_null() {
        for id in [
            QICUT_CANVAS_HISTORY_SOURCE,
            QICUT_CANVAS_HISTORY_SCOPE,
            QICUT_CANVAS_HISTORY_FILTER,
            QICUT_CANVAS_HISTORY_GRID,
            QICUT_CANVAS_HISTORY_STATUS,
            QICUT_CANVAS_HISTORY_ADD,
            QICUT_CANVAS_HISTORY_CLOSE,
        ] {
            let control = unsafe { GetDlgItem(window, i32::from(id)) };
            if !control.is_null() {
                unsafe { SendMessageW(control, WM_SETFONT, font as WPARAM, 1) };
            }
        }
    }
    unsafe { qicut_layout_controls(window) };
}

fn qicut_draw_action_button(draw_item: *const DRAWITEMSTRUCT) -> bool {
    let Some(item) = (unsafe { draw_item.as_ref() }) else {
        return false;
    };
    let id = item.CtlID as u16;
    let primary = match id {
        QICUT_CANVAS_HISTORY_ADD => true,
        QICUT_CANVAS_HISTORY_CLOSE => false,
        _ => return false,
    };
    let brushes = qicut_canvas_history_brushes();
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let fill = if primary {
        if pressed || disabled {
            brushes.accent_pressed as HBRUSH
        } else {
            brushes.accent as HBRUSH
        }
    } else if pressed || disabled {
        brushes.field as HBRUSH
    } else {
        brushes.panel as HBRUSH
    };
    let label = qicut_wide(if primary { "Add to Canvas" } else { "Close" });
    let mut text = item.rcItem;
    text.left += 8;
    text.right -= 8;
    unsafe {
        FillRect(item.hDC, &item.rcItem, fill);
        FrameRect(
            item.hDC,
            &item.rcItem,
            if primary {
                brushes.accent as HBRUSH
            } else {
                brushes.border as HBRUSH
            },
        );
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(
            item.hDC,
            if disabled {
                super::qicut_workspace_layout::QICUT_TEXT_MUTED
            } else {
                super::qicut_workspace_layout::QICUT_TEXT
            },
        );
        DrawTextW(
            item.hDC,
            label.as_ptr(),
            label.len().saturating_sub(1) as i32,
            &mut text,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        if item.itemState & ODS_FOCUS != 0 {
            let mut focus = item.rcItem;
            focus.left += 4;
            focus.top += 3;
            focus.right -= 4;
            focus.bottom -= 3;
            DrawFocusRect(item.hDC, &focus);
        }
    }
    true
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
    let grid = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_GRID)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_STATUS)) };
    let add = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_ADD)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_CLOSE)) };
    let footer_top = (height - 48).max(80);
    unsafe {
        MoveWindow(
            grid,
            margin,
            54,
            (width - margin * 2).max(160),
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
    qicut_sync_grid_scroll(grid);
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

    let (generation, session_generation) = if let Ok(mut context) =
        qicut_canvas_history_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.load_generation = state.load_generation.wrapping_add(1);
        state.loading = true;
        state.load_error = None;
        state.entries.clear();
        state.visible_indices.clear();
        state.selected_index = None;
        state.scroll_offset = 0;
        state.thumbnails.clear();
        state.thumbnail_requested.clear();
        state.thumbnail_errors.clear();
        (state.load_generation, state.session_generation)
    } else {
        qicut_set_status(window, "QiCut Canvas history is unavailable.");
        return;
    };
    let grid = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_GRID)) };
    unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1) };
    if let Some(queue) = QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE.get()
        && let Ok(mut queue) = queue.lock()
    {
        queue
            .pending
            .retain(|job| job.session_generation != session_generation);
    }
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
                state.window == window as isize
                    && state.session_generation == session_generation
                    && state.load_generation == generation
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
                PostMessageW(
                    window,
                    QICUT_CANVAS_HISTORY_LOAD_FINISHED,
                    session_generation,
                    0,
                );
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
    let (visible_indices, loading, load_error) = {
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
        state.selected_index = (!visible_indices.is_empty()).then_some(0);
        state.scroll_offset = 0;
        (visible_indices, state.loading, state.load_error.clone())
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

    let grid = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_HISTORY_GRID)) };
    qicut_sync_grid_scroll(grid);
    if loading {
        qicut_set_status(window, "Loading history from the selected projects…");
    } else if let Some(error) = load_error {
        qicut_set_status(window, &error);
    } else if visible_indices.is_empty() {
        qicut_update_status(window);
    } else {
        qicut_update_status(window);
        qicut_schedule_visible_thumbnails(grid);
    }
    unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1) };
}

fn qicut_grid_layout(width: i32, height: i32, item_count: usize) -> QiCutCanvasHistoryGridLayout {
    let width = width.max(1);
    let height = height.max(1);
    let gap = 12;
    let columns = (((width + gap) / (168 + gap)).max(1)) as usize;
    let card_width = ((width - gap * (columns as i32 + 1)) / columns as i32).clamp(120, 224);
    let card_height = card_width + 54;
    let rows = item_count.div_ceil(columns);
    let content_height = gap + rows as i32 * (card_height + gap);
    QiCutCanvasHistoryGridLayout {
        height,
        columns,
        card_width,
        card_height,
        gap,
        max_scroll: (content_height - height).max(0),
    }
}

fn qicut_sync_grid_scroll(grid: HWND) {
    if grid.is_null() {
        return;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let (layout, offset) = {
        let Ok(mut context) = qicut_canvas_history_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        let layout = qicut_grid_layout(
            client.right - client.left,
            client.bottom - client.top,
            state.visible_indices.len(),
        );
        state.scroll_offset = state.scroll_offset.clamp(0, layout.max_scroll);
        (layout, state.scroll_offset)
    };
    let info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: (layout.max_scroll + layout.height - 1).max(0),
        nPage: layout.height as u32,
        nPos: offset,
        ..SCROLLINFO::default()
    };
    unsafe { windows_sys::Win32::UI::Controls::SetScrollInfo(grid, SB_VERT, &info, 1) };
}

fn qicut_schedule_visible_thumbnails(grid: HWND) {
    if grid.is_null() {
        return;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let (session_generation, jobs) = {
        let Ok(mut context) = qicut_canvas_history_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        let layout = qicut_grid_layout(
            client.right - client.left,
            client.bottom - client.top,
            state.visible_indices.len(),
        );
        let first_row = (state.scroll_offset / (layout.card_height + layout.gap)).max(0) as usize;
        let last_row = ((state.scroll_offset + layout.height) / (layout.card_height + layout.gap))
            .max(0) as usize
            + 1;
        let mut jobs = Vec::new();
        for row in first_row..=last_row {
            for column in 0..layout.columns {
                let visible_index = row * layout.columns + column;
                let Some(entry_index) = state.visible_indices.get(visible_index).copied() else {
                    continue;
                };
                if state.thumbnails.contains_key(&entry_index)
                    || state.thumbnail_requested.contains(&entry_index)
                    || state.thumbnail_errors.contains(&entry_index)
                {
                    continue;
                }
                let Some(entry) = state.entries.get(entry_index) else {
                    continue;
                };
                if entry.media_kind == QiCutAssetKind::Audio {
                    continue;
                }
                state.thumbnail_requested.insert(entry_index);
                jobs.push(QiCutCanvasHistoryThumbnailJob {
                    window_token: state.window as usize,
                    session_generation: state.session_generation,
                    load_generation: state.load_generation,
                    entry_index,
                    entry: entry.clone(),
                });
                if jobs.len() >= 18 {
                    break;
                }
            }
            if jobs.len() >= 18 {
                break;
            }
        }
        (state.session_generation, jobs)
    };
    let queue = QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE
        .get_or_init(|| Mutex::new(QiCutCanvasHistoryThumbnailQueue::default()));
    let (start_worker, dropped) = if let Ok(mut queue) = queue.lock() {
        let mut dropped = Vec::new();
        queue.pending.retain(|job| {
            if job.session_generation == session_generation {
                dropped.push((job.session_generation, job.load_generation, job.entry_index));
                false
            } else {
                true
            }
        });
        queue.pending.extend(jobs);
        let start_worker = if queue.pending.is_empty() || queue.worker_running {
            false
        } else {
            queue.worker_running = true;
            true
        };
        (start_worker, dropped)
    } else {
        return;
    };
    if !dropped.is_empty()
        && let Ok(mut context) = qicut_canvas_history_context().lock()
        && let Some(state) = context
            .as_mut()
            .filter(|state| state.session_generation == session_generation)
    {
        for (job_session, generation, entry_index) in dropped {
            if state.session_generation != job_session {
                continue;
            }
            if state.load_generation == generation {
                state.thumbnail_requested.remove(&entry_index);
            }
        }
    }
    if !start_worker {
        return;
    }
    if let Err(error) = thread::Builder::new()
        .name("qicut-canvas-history-thumbnails".to_owned())
        .spawn(qicut_run_thumbnail_worker)
    {
        let failed_jobs = if let Ok(mut queue) = QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutCanvasHistoryThumbnailQueue::default()))
            .lock()
        {
            let failed_jobs = queue.pending.drain(..).collect::<Vec<_>>();
            queue.worker_running = false;
            failed_jobs
        } else {
            Vec::new()
        };
        let parent = qicut_canvas_history_context()
            .lock()
            .ok()
            .and_then(|context| context.as_ref().map(|state| state.window as HWND));
        if let Some(parent) = parent {
            if let Ok(mut context) = qicut_canvas_history_context().lock()
                && let Some(state) = context
                    .as_mut()
                    .filter(|state| state.window as HWND == parent)
            {
                let session_generation = state.session_generation;
                for job in failed_jobs {
                    if state.session_generation == job.session_generation
                        && state.load_generation == job.load_generation
                    {
                        state.thumbnail_requested.remove(&job.entry_index);
                        state.thumbnail_errors.insert(job.entry_index);
                    }
                }
                drop(context);
                unsafe {
                    PostMessageW(
                        parent,
                        QICUT_CANVAS_HISTORY_THUMBNAILS_READY,
                        session_generation,
                        0,
                    );
                }
            }
            qicut_set_status(
                parent,
                &format!("Could not start thumbnail rendering: {error}"),
            );
        }
    }
}

fn qicut_run_thumbnail_worker() {
    loop {
        let job = {
            let Some(queue) = QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE.get() else {
                return;
            };
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.pending.pop_front() else {
                queue.worker_running = false;
                return;
            };
            job
        };
        let result = qicut_editor::qicut_canvas_history_preview(&job.entry);
        let window = job.window_token as HWND;
        if window.is_null() {
            continue;
        }
        let changed = if let Ok(mut context) = qicut_canvas_history_context().lock()
            && let Some(state) = context.as_mut().filter(|state| {
                state.window == window as isize
                    && state.session_generation == job.session_generation
                    && state.load_generation == job.load_generation
            }) {
            state.thumbnail_requested.remove(&job.entry_index);
            match result {
                Ok(preview) => {
                    state.thumbnails.insert(job.entry_index, preview);
                    if state.thumbnails.len() > 64 {
                        let evict = state
                            .thumbnails
                            .keys()
                            .copied()
                            .find(|index| {
                                !state.visible_indices.contains(index) && *index != job.entry_index
                            })
                            .or_else(|| {
                                state
                                    .thumbnails
                                    .keys()
                                    .copied()
                                    .find(|index| *index != job.entry_index)
                            });
                        if let Some(evict) = evict {
                            state.thumbnails.remove(&evict);
                        }
                    }
                }
                Err(_) => {
                    state.thumbnail_errors.insert(job.entry_index);
                }
            }
            true
        } else {
            false
        };
        if changed {
            unsafe {
                PostMessageW(
                    window,
                    QICUT_CANVAS_HISTORY_THUMBNAILS_READY,
                    job.session_generation,
                    0,
                );
            }
        }
    }
}

fn qicut_paint_grid(grid: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc: HDC = unsafe { BeginPaint(grid, &mut paint) };
    let font = qicut_canvas_history_font();
    let previous_font = if font.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { SelectObject(hdc, font.cast()) }
    };
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let context = qicut_canvas_history_context().lock();
    if let Ok(context) = context
        && let Some(state) = context.as_ref()
    {
        if state.loading {
            qicut_draw_grid_message(hdc, &client, "Loading history from the selected projects…");
        } else if let Some(error) = state.load_error.as_deref() {
            qicut_draw_grid_message(hdc, &client, error);
        } else if state.visible_indices.is_empty() {
            qicut_draw_grid_message(hdc, &client, "No history yet for this selection.");
        } else {
            let layout = qicut_grid_layout(
                client.right - client.left,
                client.bottom - client.top,
                state.visible_indices.len(),
            );
            let first_row =
                (state.scroll_offset / (layout.card_height + layout.gap)).max(0) as usize;
            let last_row = ((state.scroll_offset + layout.height)
                / (layout.card_height + layout.gap))
                .max(0) as usize;
            for row in first_row..=last_row {
                for column in 0..layout.columns {
                    let visible_index = row * layout.columns + column;
                    let Some(entry_index) = state.visible_indices.get(visible_index).copied()
                    else {
                        continue;
                    };
                    let Some(entry) = state.entries.get(entry_index) else {
                        continue;
                    };
                    let left = layout.gap + column as i32 * (layout.card_width + layout.gap);
                    let top = layout.gap + row as i32 * (layout.card_height + layout.gap)
                        - state.scroll_offset;
                    let card = RECT {
                        left,
                        top,
                        right: left + layout.card_width,
                        bottom: top + layout.card_height,
                    };
                    if card.bottom < 0 || card.top > layout.height {
                        continue;
                    }
                    let thumb = RECT {
                        left: card.left + 2,
                        top: card.top + 2,
                        right: card.right - 2,
                        bottom: card.top + layout.card_width - 2,
                    };
                    let brushes = qicut_canvas_history_brushes();
                    unsafe {
                        FillRect(hdc, &card, brushes.panel as HBRUSH);
                        FillRect(hdc, &thumb, brushes.field as HBRUSH);
                    }
                    if let Some(frame) = state.thumbnails.get(&entry_index) {
                        unsafe { super::qicut_paint::qicut_draw_frame(hdc, frame, &thumb) };
                    } else if entry.media_kind == QiCutAssetKind::Audio {
                        qicut_draw_grid_centered_text(
                            hdc,
                            &thumb,
                            "♫ AUDIO",
                            super::qicut_workspace_layout::QICUT_ACCENT,
                        );
                    } else if state.thumbnail_errors.contains(&entry_index) {
                        qicut_draw_grid_centered_text(
                            hdc,
                            &thumb,
                            "Preview unavailable",
                            super::qicut_workspace_layout::QICUT_TEXT_MUTED,
                        );
                    } else {
                        qicut_draw_grid_centered_text(
                            hdc,
                            &thumb,
                            "Rendering…",
                            super::qicut_workspace_layout::QICUT_TEXT_MUTED,
                        );
                    }
                    let media = match entry.media_kind {
                        QiCutAssetKind::Image => "IMAGE",
                        QiCutAssetKind::Video => "VIDEO",
                        QiCutAssetKind::Audio => "AUDIO",
                    };
                    let media_rect = RECT {
                        left: card.left + 8,
                        top: card.top + layout.card_width + 2,
                        right: card.right - 8,
                        bottom: card.top + layout.card_width + 19,
                    };
                    qicut_draw_grid_text(
                        hdc,
                        &media_rect,
                        media,
                        super::qicut_workspace_layout::QICUT_TEXT_MUTED,
                    );
                    let label_rect = RECT {
                        left: card.left + 8,
                        top: card.top + layout.card_width + 20,
                        right: card.right - 8,
                        bottom: card.bottom - 18,
                    };
                    qicut_draw_grid_text(
                        hdc,
                        &label_rect,
                        &entry.label,
                        super::qicut_workspace_layout::QICUT_TEXT,
                    );
                    let source = match &entry.target {
                        QiCutCanvasMadeHistoryTarget::OtherProject { project_id, .. } => {
                            format!("Other project · {project_id}")
                        }
                        QiCutCanvasMadeHistoryTarget::UploadedAsset { .. } => {
                            "Uploaded to this board".to_owned()
                        }
                        QiCutCanvasMadeHistoryTarget::CurrentProject { .. } => {
                            "This project".to_owned()
                        }
                    };
                    let source_rect = RECT {
                        left: card.left + 8,
                        top: card.top + layout.card_width + 37,
                        right: card.right - 8,
                        bottom: card.bottom - 2,
                    };
                    qicut_draw_grid_text(
                        hdc,
                        &source_rect,
                        &source,
                        super::qicut_workspace_layout::QICUT_TEXT_MUTED,
                    );
                    unsafe {
                        FrameRect(
                            hdc,
                            &card,
                            if state.selected_index == Some(visible_index) {
                                brushes.accent as HBRUSH
                            } else {
                                brushes.border as HBRUSH
                            },
                        );
                    }
                }
            }
        }
    }
    unsafe {
        if !previous_font.is_null() {
            SelectObject(hdc, previous_font);
        }
        EndPaint(grid, &paint);
    }
}

fn qicut_draw_grid_message(hdc: HDC, client: &RECT, text: &str) {
    let text = qicut_wide(text);
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, super::qicut_workspace_layout::QICUT_TEXT_MUTED);
        TextOutW(
            hdc,
            client.left + 18,
            client.top + 18,
            text.as_ptr(),
            text.len().saturating_sub(1) as i32,
        );
    }
}

fn qicut_draw_grid_centered_text(hdc: HDC, bounds: &RECT, value: &str, color: u32) {
    let text = qicut_wide(value);
    let mut bounds = *bounds;
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        windows_sys::Win32::Graphics::Gdi::DrawTextW(
            hdc,
            text.as_ptr(),
            text.len().saturating_sub(1) as i32,
            &mut bounds,
            windows_sys::Win32::Graphics::Gdi::DT_CENTER
                | windows_sys::Win32::Graphics::Gdi::DT_END_ELLIPSIS
                | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE
                | windows_sys::Win32::Graphics::Gdi::DT_VCENTER,
        );
    }
}

fn qicut_draw_grid_text(hdc: HDC, bounds: &RECT, value: &str, color: u32) {
    let text = qicut_wide(value);
    let mut bounds = *bounds;
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        windows_sys::Win32::Graphics::Gdi::DrawTextW(
            hdc,
            text.as_ptr(),
            text.len().saturating_sub(1) as i32,
            &mut bounds,
            windows_sys::Win32::Graphics::Gdi::DT_END_ELLIPSIS
                | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE
                | windows_sys::Win32::Graphics::Gdi::DT_VCENTER,
        );
    }
}

fn qicut_select_grid_card(grid: HWND, lparam: LPARAM, add: bool) {
    let x = (lparam as u16 as i16) as i32;
    let y = ((lparam >> 16) as u16 as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    {
        let Ok(mut context) = qicut_canvas_history_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        let layout = qicut_grid_layout(
            client.right - client.left,
            client.bottom - client.top,
            state.visible_indices.len(),
        );
        let content_y = y + state.scroll_offset;
        if x < layout.gap || content_y < layout.gap {
            return;
        }
        let column = ((x - layout.gap) / (layout.card_width + layout.gap)) as usize;
        let row = ((content_y - layout.gap) / (layout.card_height + layout.gap)) as usize;
        if column >= layout.columns {
            return;
        }
        let left = layout.gap + column as i32 * (layout.card_width + layout.gap);
        let top = layout.gap + row as i32 * (layout.card_height + layout.gap);
        if x >= left + layout.card_width || content_y >= top + layout.card_height {
            return;
        }
        let visible_index = row * layout.columns + column;
        if visible_index >= state.visible_indices.len() {
            return;
        }
        state.selected_index = Some(visible_index);
    }
    unsafe { SetFocus(grid) };
    qicut_update_status(grid);
    unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1) };
    if add {
        let parent = qicut_canvas_history_context()
            .lock()
            .ok()
            .and_then(|context| context.as_ref().map(|state| state.window as HWND));
        if let Some(parent) = parent {
            unsafe { qicut_add_selected(parent) };
        }
    }
}

fn qicut_move_grid_selection(grid: HWND, key: u16) {
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let moved = if let Ok(mut context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_mut()
    {
        if state.visible_indices.is_empty() {
            false
        } else {
            let layout = qicut_grid_layout(
                client.right - client.left,
                client.bottom - client.top,
                state.visible_indices.len(),
            );
            let current = state.selected_index.unwrap_or(0);
            let last = state.visible_indices.len() - 1;
            let next = match key {
                VK_UP => current.saturating_sub(layout.columns),
                VK_DOWN => current.saturating_add(layout.columns).min(last),
                VK_LEFT => current.saturating_sub(1),
                VK_RIGHT => current.saturating_add(1).min(last),
                _ => current,
            };
            state.selected_index = Some(next);
            let row = next / layout.columns;
            let top = layout.gap + row as i32 * (layout.card_height + layout.gap);
            let bottom = top + layout.card_height;
            if top < state.scroll_offset {
                state.scroll_offset = top;
            } else if bottom > state.scroll_offset + layout.height {
                state.scroll_offset = bottom - layout.height;
            }
            true
        }
    } else {
        false
    };
    if moved {
        qicut_sync_grid_scroll(grid);
        qicut_schedule_visible_thumbnails(grid);
        qicut_update_status(grid);
        unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1) };
    }
}

fn qicut_scroll_grid(grid: HWND, delta: i32) {
    if grid.is_null() || delta == 0 {
        return;
    }
    if let Ok(mut context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_mut()
    {
        let mut client = RECT::default();
        unsafe { GetClientRect(grid, &mut client) };
        let layout = qicut_grid_layout(
            client.right - client.left,
            client.bottom - client.top,
            state.visible_indices.len(),
        );
        state.scroll_offset = (state.scroll_offset + delta).clamp(0, layout.max_scroll);
    }
    qicut_sync_grid_scroll(grid);
    qicut_schedule_visible_thumbnails(grid);
    unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(grid, null(), 1) };
}

fn qicut_handle_grid_scroll(grid: HWND, wparam: WPARAM) {
    let command = (wparam & 0xffff) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let current_offset = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.scroll_offset))
        .unwrap_or(0);
    let item_count = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.visible_indices.len()))
        .unwrap_or_default();
    let layout = qicut_grid_layout(
        client.right - client.left,
        client.bottom - client.top,
        item_count,
    );
    let next = match command {
        SB_LINEUP => current_offset - layout.card_height - layout.gap,
        SB_LINEDOWN => current_offset + layout.card_height + layout.gap,
        SB_PAGEUP => current_offset - layout.height,
        SB_PAGEDOWN => current_offset + layout.height,
        SB_TOP => 0,
        SB_BOTTOM => layout.max_scroll,
        SB_THUMBPOSITION | SB_THUMBTRACK => {
            let mut info = SCROLLINFO {
                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..SCROLLINFO::default()
            };
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetScrollInfo(grid, SB_VERT, &mut info)
            };
            info.nTrackPos
        }
        _ => current_offset,
    };
    qicut_scroll_grid(grid, next - current_offset);
}

fn qicut_scroll_grid_wheel(grid: HWND, delta: i32) {
    let mut client = RECT::default();
    unsafe { GetClientRect(grid, &mut client) };
    let item_count = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.visible_indices.len()))
        .unwrap_or_default();
    let layout = qicut_grid_layout(
        client.right - client.left,
        client.bottom - client.top,
        item_count,
    );
    let rows = delta.saturating_mul(3) / 120;
    qicut_scroll_grid(grid, rows * (layout.card_height + layout.gap));
}

fn qicut_update_status(window: HWND) {
    let (owner, status) = if let Ok(context) = qicut_canvas_history_context().lock()
        && let Some(state) = context.as_ref()
    {
        let status = if let Some(selected) = state.selected_index {
            state
                .visible_indices
                .get(selected)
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
        };
        (state.window as HWND, status)
    } else {
        (window, "Canvas history is unavailable.".to_owned())
    };
    qicut_set_status(owner, &status);
}

unsafe fn qicut_add_selected(window: HWND) {
    let target = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            let entry_index = *state.visible_indices.get(state.selected_index?)?;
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
    let context = qicut_canvas_history_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            Some((state.parent as HWND, state.session_generation))
        });
    if let Some(queue) = QICUT_CANVAS_HISTORY_THUMBNAIL_QUEUE.get()
        && let Ok(mut queue) = queue.lock()
    {
        queue
            .pending
            .retain(|job| Some(job.session_generation) != context.map(|(_, session)| session));
    }
    let parent = context.map(|(parent, _)| parent);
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

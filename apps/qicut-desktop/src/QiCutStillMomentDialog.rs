//! Native, frame-aligned still moment picker shared with QiCut's MCP suggestions.

use std::{
    ffi::c_void,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{
        Mutex, OnceLock,
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    thread,
};

use qicut_preferences::QiCutStillMomentStore;
use qicut_project::{QiCutSequence, qicut_timeline_marker_position_us};
use qicut_render::{
    QiCutStillMomentSuggestionSource, qicut_normalize_still_moments, qicut_still_moment_suggestions,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, COLOR_BTNFACE, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
        FrameRect, HDC, InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, PS_SOLID, ScreenToClient,
        SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    },
    System::{LibraryLoader::GetModuleHandleW, SystemServices::GC_ZOOM},
    UI::{
        Input::KeyboardAndMouse::{
            EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_END,
            VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT,
        },
        Input::Touch::{
            CloseGestureInfoHandle, GESTURECONFIG, GESTUREINFO, GID_ZOOM, GetGestureInfo,
            SetGestureConfig,
        },
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST,
            CBS_HASSTRINGS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DestroyWindow, GF_BEGIN, GF_END, GetClientRect, GetDlgItem, IDC_ARROW, KillTimer,
            LB_ADDSTRING, LB_ERR, LB_GETSELCOUNT, LB_GETSELITEMS, LB_RESETCONTENT, LB_SETSEL,
            LBN_SELCHANGE, LBS_EXTENDEDSEL, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LoadCursorW,
            MoveWindow, PostMessageW, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
            SetTimer, SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_GESTURE,
            WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD,
            WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_STILL_MOMENT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 83, 116, 105, 108, 108, 77, 111, 109, 101, 110, 116, 68, 105, 97, 108,
    111, 103, 0,
];
const QICUT_STILL_SOURCE: u16 = 4610;
const QICUT_STILL_INTERVAL: u16 = 4611;
const QICUT_STILL_GENERATE: u16 = 4612;
const QICUT_STILL_LIST: u16 = 4613;
const QICUT_STILL_STATUS: u16 = 4614;
const QICUT_STILL_SELECT_ALL: u16 = 4615;
const QICUT_STILL_SELECT_NONE: u16 = 4616;
const QICUT_STILL_SAVE: u16 = 4617;
const QICUT_STILL_CLOSE: u16 = 4618;
const QICUT_STILL_HINT: u16 = 4619;
const QICUT_STILL_SOURCE_LABEL: u16 = 4620;
const QICUT_STILL_INTERVAL_LABEL: u16 = 4621;
const QICUT_STILL_PREVIEW: u16 = 4622;
const QICUT_STILL_ADD_PLAYHEAD: u16 = 4623;
const QICUT_STILL_REMOVE_SELECTED: u16 = 4624;
const QICUT_STILL_STRIP_TIMER: usize = 4;
const QICUT_STILL_STRIP_POLL_TIMER: usize = 5;
const QICUT_STILL_CURSOR_PREVIEW_TIMER: usize = 6;
const QICUT_STILL_MAX_MOMENTS: usize = 500;
const QICUT_STILL_STRIP_MAX_CELLS: usize = 12;
const QICUT_STILL_STRIP_BATCH_SIZE: usize = 3;
const QICUT_STILL_STRIP_CELL_STEPS_US: [u64; 14] = [
    100_000,
    200_000,
    500_000,
    1_000_000,
    2_000_000,
    5_000_000,
    10_000_000,
    15_000_000,
    30_000_000,
    60_000_000,
    120_000_000,
    300_000_000,
    600_000_000,
    1_800_000_000,
];
const QICUT_STILL_INTERVALS: [u8; 8] = [1, 2, 3, 5, 10, 15, 30, 60];
const QICUT_STILL_PREVIEW_TIMER: usize = 3;
const QICUT_STILL_PREVIEW_POLL_MS: u32 = 100;

type QiCutStillStripFrames = Vec<(u64, qicut_editor::QiCutPreviewFrame)>;
type QiCutStillStripReceiver = Receiver<Result<QiCutStillStripFrames, String>>;

static QICUT_STILL_MOMENT_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_STILL_MOMENT_CONTEXT: OnceLock<Mutex<Option<QiCutStillMomentDialogState>>> =
    OnceLock::new();

struct QiCutStillMomentDialogState {
    parent: isize,
    window: isize,
    project_id: String,
    project_revision: u64,
    sequence_id: String,
    sequence: QiCutSequence,
    duration_us: u64,
    candidates: Vec<u64>,
    saved_count: usize,
    preview: Option<qicut_editor::QiCutPreviewFrame>,
    preview_receiver: Option<Receiver<Result<qicut_editor::QiCutPreviewFrame, String>>>,
    preview_at_us: Option<u64>,
    preview_follows_cursor: bool,
    cursor_preview_pending: bool,
    strip_start_us: f64,
    strip_zoom: f64,
    strip_cursor_us: u64,
    strip_drag: Option<QiCutStillStripDrag>,
    strip_generation: u64,
    strip_render_generation: Option<u64>,
    strip_frames: Vec<(u64, qicut_editor::QiCutPreviewFrame)>,
    strip_receiver: Option<QiCutStillStripReceiver>,
    gesture_zoom: Option<QiCutStillGestureZoom>,
}

#[derive(Clone, Copy)]
struct QiCutStillGestureZoom {
    initial_distance: u64,
    initial_zoom: f64,
    anchor: f64,
}

#[derive(Clone, Copy)]
struct QiCutStillStripDrag {
    start_x: i32,
    start_us: f64,
    mode: QiCutStillStripDragMode,
}

#[derive(Clone, Copy)]
enum QiCutStillStripDragMode {
    Cursor,
    Pan,
    Zoom,
    MoveSelected(u64),
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_still_moment_context()
        .lock()
        .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .cloned()
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let saved = QiCutStillMomentStore::for_current_user()
        .and_then(|store| store.get(&project.project_id, &sequence_id))
        .map_err(|error| format!("Could not read saved QiCut still moments: {error}"))?;
    let candidates = saved.map_or_else(Vec::new, |selection| selection.at_us);
    let saved_count = candidates.len();
    let duration_us = qicut_editor::qicut_sequence_duration_us(&sequence);
    let strip_cursor_us = candidates.first().copied().unwrap_or_else(|| {
        qicut_editor::qicut_current_playhead_us().min(duration_us.saturating_sub(1))
    });
    *qicut_still_moment_context()
        .lock()
        .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())? =
        Some(QiCutStillMomentDialogState {
            parent: parent as isize,
            window: 0,
            project_id: project.project_id,
            project_revision: project.revision,
            sequence_id,
            duration_us,
            sequence,
            candidates,
            saved_count,
            preview: None,
            preview_receiver: None,
            preview_at_us: None,
            preview_follows_cursor: false,
            cursor_preview_pending: false,
            strip_start_us: 0.0,
            strip_zoom: 1.0,
            strip_cursor_us,
            strip_drag: None,
            strip_generation: 0,
            strip_render_generation: None,
            strip_frames: Vec::new(),
            strip_receiver: None,
            gesture_zoom: None,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Still Moment Selection");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_STILL_MOMENT_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            820,
            640,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_still_moment_context()
            .lock()
            .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's still-moment picker".to_owned());
    }
    if let Ok(mut state) = qicut_still_moment_context().lock()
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
    QICUT_STILL_MOMENT_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: CS_HREDRAW
                    | CS_VREDRAW
                    | windows_sys::Win32::UI::WindowsAndMessaging::CS_DBLCLKS,
                lpfnWndProc: Some(qicut_still_moment_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_STILL_MOMENT_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's still-moment picker".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_still_moment_context() -> &'static Mutex<Option<QiCutStillMomentDialogState>> {
    QICUT_STILL_MOMENT_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_still_moment_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_enable_zoom_gesture(window);
                qicut_render_candidates(window, true);
                qicut_schedule_strip_thumbnails(window, 80);
                qicut_preview_cursor(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                qicut_schedule_strip_thumbnails(window, 180);
                InvalidateRect(window, null(), 1);
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                let notification = ((wparam >> 16) & 0xffff) as u16;
                match (control_id, notification) {
                    (id, notification)
                        if id == QICUT_STILL_SOURCE && notification == CBN_SELCHANGE as u16 =>
                    {
                        qicut_update_interval_enabled(window);
                        0
                    }
                    (id, notification)
                        if id == QICUT_STILL_LIST && notification == LBN_SELCHANGE as u16 =>
                    {
                        qicut_update_status(window, None);
                        0
                    }
                    (QICUT_STILL_GENERATE, 0) => {
                        qicut_generate_candidates(window);
                        0
                    }
                    (QICUT_STILL_SELECT_ALL, 0) => {
                        qicut_select_all(window, true);
                        0
                    }
                    (QICUT_STILL_SELECT_NONE, 0) => {
                        qicut_select_all(window, false);
                        0
                    }
                    (QICUT_STILL_PREVIEW, 0) => {
                        qicut_preview_selected(window);
                        0
                    }
                    (QICUT_STILL_ADD_PLAYHEAD, 0) => {
                        qicut_add_playhead(window);
                        0
                    }
                    (QICUT_STILL_REMOVE_SELECTED, 0) => {
                        qicut_remove_selected_candidates(window);
                        0
                    }
                    (QICUT_STILL_SAVE, 0) => {
                        qicut_save_selection(window);
                        0
                    }
                    (QICUT_STILL_CLOSE, 0) => {
                        DestroyWindow(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_TIMER if wparam == QICUT_STILL_PREVIEW_TIMER => {
                qicut_poll_preview(window);
                0
            }
            WM_TIMER if wparam == QICUT_STILL_STRIP_TIMER => {
                KillTimer(window, QICUT_STILL_STRIP_TIMER);
                qicut_start_strip_thumbnail_worker(window);
                0
            }
            WM_TIMER if wparam == QICUT_STILL_STRIP_POLL_TIMER => {
                qicut_poll_strip_thumbnails(window);
                0
            }
            WM_TIMER if wparam == QICUT_STILL_CURSOR_PREVIEW_TIMER => {
                KillTimer(window, QICUT_STILL_CURSOR_PREVIEW_TIMER);
                qicut_preview_cursor(window);
                0
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let x = (lparam as u16 as i16) as i32;
                let y = ((lparam >> 16) as u16 as i16) as i32;
                if qicut_begin_strip_drag(window, x, y) {
                    if message == WM_LBUTTONDBLCLK {
                        qicut_add_cursor(window);
                    }
                    0
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_MOUSEMOVE => {
                if qicut_update_strip_drag(window, (lparam as u16 as i16) as i32) {
                    0
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_LBUTTONUP => {
                if qicut_end_strip_drag(window) {
                    0
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_MOUSEWHEEL => {
                if qicut_handle_strip_wheel(window, wparam, lparam) {
                    0
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_GESTURE => {
                if qicut_handle_native_gesture(window, lparam) {
                    0
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_PAINT => {
                qicut_paint_preview(window);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_RETURN => {
                qicut_add_cursor(window);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_LEFT || wparam as u16 == VK_RIGHT => {
                qicut_step_cursor(window, if wparam as u16 == VK_LEFT { -1 } else { 1 });
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_HOME || wparam as u16 == VK_END => {
                qicut_move_cursor_to_edge(window, wparam as u16 == VK_END);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
                DestroyWindow(window);
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            WM_NCDESTROY => {
                KillTimer(window, QICUT_STILL_PREVIEW_TIMER);
                KillTimer(window, QICUT_STILL_STRIP_TIMER);
                KillTimer(window, QICUT_STILL_STRIP_POLL_TIMER);
                KillTimer(window, QICUT_STILL_CURSOR_PREVIEW_TIMER);
                let parent = qicut_still_moment_context()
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
    let static_class = qicut_wide("STATIC");
    let button_class = qicut_wide("BUTTON");
    let combo_class = qicut_wide("COMBOBOX");
    let list_class = qicut_wide("LISTBOX");
    for (id, label) in [
        (QICUT_STILL_SOURCE_LABEL, "Candidate source"),
        (QICUT_STILL_INTERVAL_LABEL, "Interval"),
        (
            QICUT_STILL_HINT,
            "Choose quick picks and save them; saving none restores automatic scene midpoints on export.",
        ),
        (QICUT_STILL_STATUS, ""),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                static_class.as_ptr(),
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
    for (id, label) in [
        (QICUT_STILL_SELECT_ALL, "Select All"),
        (QICUT_STILL_SELECT_NONE, "Select None"),
        (QICUT_STILL_PREVIEW, "Preview First Selected"),
        (QICUT_STILL_ADD_PLAYHEAD, "Add Playhead"),
        (QICUT_STILL_REMOVE_SELECTED, "Remove Selected"),
        (QICUT_STILL_GENERATE, "Generate Picks"),
        (QICUT_STILL_SAVE, "Save Selection"),
        (QICUT_STILL_CLOSE, "Close"),
    ] {
        let label = qicut_wide(label);
        unsafe {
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
            );
        }
    }
    for (id, label) in [
        (QICUT_STILL_SOURCE, "STATIC"),
        (QICUT_STILL_INTERVAL, "STATIC"),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                combo_class.as_ptr(),
                label.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | CBS_DROPDOWNLIST as u32
                    | CBS_HASSTRINGS as u32,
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
    let list_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | WS_VSCROLL
        | LBS_NOTIFY as u32
        | LBS_EXTENDEDSEL as u32
        | LBS_NOINTEGRALHEIGHT as u32;
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            list_class.as_ptr(),
            qicut_wide("").as_ptr(),
            list_style,
            0,
            0,
            0,
            0,
            window,
            QICUT_STILL_LIST as usize as *mut _,
            instance,
            null(),
        );
    }
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    for label in ["Scene Midpoints", "Timeline Markers", "Every N Seconds"] {
        let label = qicut_wide(label);
        unsafe { SendMessageW(source, CB_ADDSTRING, 0, label.as_ptr() as isize) };
    }
    unsafe { SendMessageW(source, CB_SETCURSEL, 0, 0) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    for seconds in QICUT_STILL_INTERVALS {
        let label = qicut_wide(&format!("{seconds} seconds"));
        unsafe { SendMessageW(interval, CB_ADDSTRING, 0, label.as_ptr() as isize) };
    }
    unsafe {
        SendMessageW(interval, CB_SETCURSEL, 3, 0);
        qicut_layout_controls(window);
        qicut_update_interval_enabled(window);
    }
}

fn qicut_enable_zoom_gesture(window: HWND) {
    let gesture = GESTURECONFIG {
        dwID: GID_ZOOM,
        dwWant: GC_ZOOM,
        dwBlock: 0,
    };
    unsafe {
        SetGestureConfig(window, 0, 1, &gesture, size_of::<GESTURECONFIG>() as u32);
    }
}

fn qicut_handle_native_gesture(window: HWND, lparam: LPARAM) -> bool {
    let gesture_handle = lparam as windows_sys::Win32::UI::Input::Touch::HGESTUREINFO;
    if gesture_handle.is_null() {
        return false;
    }
    let mut gesture = GESTUREINFO {
        cbSize: size_of::<GESTUREINFO>() as u32,
        ..GESTUREINFO::default()
    };
    let available = unsafe { GetGestureInfo(gesture_handle, &mut gesture) } != 0;
    unsafe { CloseGestureInfoHandle(gesture_handle) };
    if !available || gesture.dwID != GID_ZOOM {
        return true;
    }
    if gesture.dwFlags & GF_BEGIN != 0 {
        if gesture.ullArguments == 0 {
            return true;
        }
        let mut point = POINT {
            x: i32::from(gesture.ptsLocation.x),
            y: i32::from(gesture.ptsLocation.y),
        };
        if unsafe { ScreenToClient(window, &mut point) } == 0 {
            return true;
        }
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client) };
        let strip = qicut_still_strip_rect(&client);
        if point.y < strip.top || point.y > strip.bottom {
            if let Ok(mut context) = qicut_still_moment_context().lock()
                && let Some(state) = context.as_mut()
            {
                state.gesture_zoom = None;
            }
            return true;
        }
        let Some(anchor) = qicut_strip_fraction_at(window, point.x) else {
            return true;
        };
        if let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.gesture_zoom = Some(QiCutStillGestureZoom {
                initial_distance: gesture.ullArguments,
                initial_zoom: state.strip_zoom,
                anchor,
            });
        }
        return true;
    }
    if gesture.dwFlags & GF_END != 0 {
        if let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.gesture_zoom = None;
        }
        qicut_schedule_strip_thumbnails(window, 80);
        return true;
    }
    let gesture_zoom = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().and_then(|state| state.gesture_zoom));
    if let Some(gesture_zoom) = gesture_zoom
        && gesture_zoom.initial_distance != 0
        && gesture.ullArguments != 0
    {
        let zoom = gesture_zoom.initial_zoom * gesture.ullArguments as f64
            / gesture_zoom.initial_distance as f64;
        qicut_set_strip_zoom(window, zoom, gesture_zoom.anchor);
    }
    true
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let source_label = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE_LABEL)) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    let interval_label = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL_LABEL)) };
    let generate = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_GENERATE)) };
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    let hint = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_HINT)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_STATUS)) };
    let select_all = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SELECT_ALL)) };
    let select_none = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SELECT_NONE)) };
    let save = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SAVE)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_CLOSE)) };
    let preview_button = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_PREVIEW)) };
    let add_playhead = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_ADD_PLAYHEAD)) };
    let remove_selected = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_REMOVE_SELECTED)) };
    let list_top = 108;
    let list_width = qicut_still_list_width(width);
    let footer_top = (height - 96).max(list_top + 40);
    let strip_top = (footer_top - 122).max(list_top + 80);
    unsafe {
        MoveWindow(hint, 16, 12, width - 32, 28, 1);
        MoveWindow(source_label, 16, 42, (width / 3 - 16).max(100), 18, 1);
        MoveWindow(
            interval_label,
            width / 3 + 8,
            42,
            (width / 3 - 16).max(100),
            18,
            1,
        );
        MoveWindow(source, 16, 62, (width / 3 - 16).max(100), 28, 1);
        MoveWindow(
            interval,
            width / 3 + 8,
            62,
            (width / 3 - 16).max(100),
            28,
            1,
        );
        MoveWindow(
            generate,
            width * 2 / 3 + 8,
            62,
            (width / 3 - 24).max(100),
            28,
            1,
        );
        MoveWindow(list, 16, list_top, list_width, strip_top - list_top - 10, 1);
        MoveWindow(status, 16, footer_top, width - 32, 24, 1);
        MoveWindow(select_all, 16, footer_top + 34, 84, 28, 1);
        MoveWindow(select_none, 104, footer_top + 34, 90, 28, 1);
        MoveWindow(preview_button, 200, footer_top + 34, 132, 28, 1);
        MoveWindow(add_playhead, 340, footer_top + 34, 104, 28, 1);
        MoveWindow(remove_selected, 450, footer_top + 34, 118, 28, 1);
        MoveWindow(close, width - 92, footer_top + 34, 76, 28, 1);
        MoveWindow(save, width - 232, footer_top + 34, 132, 28, 1);
        InvalidateRect(window, null(), 1);
    }
}

fn qicut_still_list_width(client_width: i32) -> i32 {
    (client_width * 2 / 5)
        .clamp(260, 380)
        .min((client_width - 360).max(260))
}

fn qicut_still_preview_rect(client: &RECT) -> RECT {
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let list_top = 108;
    let footer_top = (height - 96).max(list_top + 40);
    let strip_top = (footer_top - 122).max(list_top + 80);
    let preview_left = 16 + qicut_still_list_width(width) + 16;
    RECT {
        left: preview_left,
        top: list_top + 22,
        right: (width - 16).max(preview_left + 1),
        bottom: (strip_top - 12).max(list_top + 24),
    }
}

fn qicut_still_strip_rect(client: &RECT) -> RECT {
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let footer_top = (height - 96).max(148);
    RECT {
        left: 16,
        top: (footer_top - 112).max(148),
        right: (width - 16).max(17),
        bottom: (footer_top - 10).max(166),
    }
}

fn qicut_still_strip_zoom_rect(strip: &RECT) -> RECT {
    let left = strip.left + 66;
    RECT {
        left,
        top: strip.top + 2,
        right: (strip.right - 96).max(left + 1),
        bottom: strip.top + 19,
    }
}

fn qicut_paint_preview(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc: HDC = unsafe { BeginPaint(window, &mut paint) };
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let target = qicut_still_preview_rect(&client);
    let state = qicut_still_moment_context().lock();
    if let Ok(state) = state
        && let Some(state) = state.as_ref()
    {
        if let Some(preview) = state.preview.as_ref() {
            unsafe { super::qicut_paint::qicut_draw_frame(hdc, preview, &target) };
        } else {
            let message = qicut_wide("Click the filmstrip to scrub. Press Enter to add a frame.");
            unsafe {
                TextOutW(
                    hdc,
                    target.left + 8,
                    target.top + 8,
                    message.as_ptr(),
                    message.len().saturating_sub(1) as i32,
                );
            }
        }
    }
    qicut_paint_strip(hdc, window, &client);
    unsafe { EndPaint(window, &paint) };
}

fn qicut_paint_strip(hdc: HDC, window: HWND, client: &RECT) {
    let target = qicut_still_strip_rect(client);
    let width = target.right - target.left;
    let height = target.bottom - target.top;
    if width < 1 || height < 1 {
        return;
    }
    let background = unsafe { CreateSolidBrush(qicut_strip_rgb(31, 35, 40)) };
    if !background.is_null() {
        unsafe {
            FillRect(hdc, &target, background);
            DeleteObject(background as _);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, qicut_strip_rgb(239, 242, 246));
        }
    }
    let state = qicut_still_moment_context().lock();
    let Ok(state) = state else {
        return;
    };
    let Some(state) = state.as_ref() else {
        return;
    };
    qicut_paint_strip_zoom(hdc, &target, state.duration_us, state.strip_zoom);
    if state.duration_us == 0 {
        let message = qicut_wide("The selected sequence is empty.");
        unsafe {
            TextOutW(
                hdc,
                target.left + 10,
                target.top + 12,
                message.as_ptr(),
                message.len().saturating_sub(1) as i32,
            );
        }
        return;
    }

    let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
    let start_us = state
        .strip_start_us
        .clamp(0.0, state.duration_us as f64 - span_us);
    let end_us = start_us + span_us;
    let step_us = qicut_strip_cell_step(span_us, width);
    let image_top = target.top + 22;
    let image_bottom = target.bottom - 19;
    let first_cell = (start_us / step_us as f64).floor() as u64;
    let last_cell = (end_us / step_us as f64).ceil() as u64;
    for cell in
        first_cell..last_cell.min(first_cell.saturating_add(QICUT_STILL_STRIP_MAX_CELLS as u64))
    {
        let cell_start = cell.saturating_mul(step_us);
        let cell_end = cell_start.saturating_add(step_us).min(state.duration_us);
        let left = target.left
            + (((cell_start as f64 - start_us) / span_us) * f64::from(width)).floor() as i32;
        let right = target.left
            + (((cell_end as f64 - start_us) / span_us) * f64::from(width)).ceil() as i32;
        let cell_left = left.max(target.left).min(target.right - 1);
        let cell_rect = RECT {
            left: cell_left,
            top: image_top,
            right: right.min(target.right).max(cell_left + 1),
            bottom: image_bottom.max(image_top + 1),
        };
        let mut image_rect = cell_rect;
        image_rect.bottom -= 12;
        let raw_time_us = cell_start.saturating_add((cell_end.saturating_sub(cell_start)) / 2);
        let time_us =
            qicut_normalize_still_moments(&state.sequence, state.duration_us, &[raw_time_us], 1)
                .first()
                .copied()
                .unwrap_or(raw_time_us);
        if let Some((_, frame)) = state
            .strip_frames
            .iter()
            .find(|(at_us, _)| *at_us == time_us)
        {
            unsafe { super::qicut_paint::qicut_draw_frame(hdc, frame, &image_rect) };
        } else {
            let placeholder = unsafe { CreateSolidBrush(qicut_strip_rgb(47, 52, 59)) };
            if !placeholder.is_null() {
                unsafe {
                    FillRect(hdc, &image_rect, placeholder);
                    DeleteObject(placeholder as _);
                }
            }
        }
        let border = unsafe { CreateSolidBrush(qicut_strip_rgb(84, 91, 101)) };
        if !border.is_null() {
            unsafe {
                FrameRect(hdc, &image_rect, border);
                DeleteObject(border as _);
            }
        }
        let label = qicut_wide(&qicut_format_strip_time(time_us));
        unsafe {
            TextOutW(
                hdc,
                cell_rect.left + 4,
                image_bottom - 12,
                label.as_ptr(),
                label.len().saturating_sub(1) as i32,
            );
        }
    }

    let timeline_marker = unsafe { CreateSolidBrush(qicut_strip_rgb(105, 192, 225)) };
    if !timeline_marker.is_null() {
        for marker in &state.sequence.markers {
            if let Some(at_us) = qicut_timeline_marker_position_us(&state.sequence, marker)
                && at_us as f64 >= start_us
                && at_us as f64 <= end_us
            {
                let x = target.left
                    + (((at_us as f64 - start_us) / span_us) * f64::from(width)).round() as i32;
                let tick = RECT {
                    left: (x - 1).max(target.left),
                    top: image_top,
                    right: (x + 2).min(target.right),
                    bottom: target.bottom - 2,
                };
                unsafe { FillRect(hdc, &tick, timeline_marker) };
            }
        }
        unsafe { DeleteObject(timeline_marker as _) };
    }

    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    let selected_count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if selected_count > 0 && selected_count != LB_ERR as isize {
        let mut rows = vec![0_i32; (selected_count as usize).min(QICUT_STILL_MAX_MOMENTS)];
        let selected =
            unsafe { SendMessageW(list, LB_GETSELITEMS, rows.len(), rows.as_mut_ptr() as isize) };
        if selected > 0 {
            let marker = unsafe { CreateSolidBrush(qicut_strip_rgb(250, 166, 70)) };
            if !marker.is_null() {
                for row in rows.into_iter().take(selected as usize) {
                    if let Ok(row) = usize::try_from(row)
                        && let Some(at_us) = state.candidates.get(row).copied()
                        && at_us as f64 >= start_us
                        && at_us as f64 <= end_us
                    {
                        let x = target.left
                            + (((at_us as f64 - start_us) / span_us) * f64::from(width)).round()
                                as i32;
                        let dot = RECT {
                            left: x - 3,
                            top: target.bottom - 8,
                            right: x + 4,
                            bottom: target.bottom - 1,
                        };
                        unsafe { FillRect(hdc, &dot, marker) };
                    }
                }
                unsafe { DeleteObject(marker as _) };
            }
        }
    }
    let cursor_x = target.left
        + (((state.strip_cursor_us as f64 - start_us) / span_us) * f64::from(width)).round() as i32;
    if cursor_x >= target.left && cursor_x <= target.right {
        let cursor_pen = unsafe { CreatePen(PS_SOLID, 2, qicut_strip_rgb(255, 191, 105)) };
        if !cursor_pen.is_null() {
            let old_pen = unsafe { SelectObject(hdc, cursor_pen as _) };
            unsafe {
                MoveToEx(hdc, cursor_x, image_top - 2, std::ptr::null_mut());
                LineTo(hdc, cursor_x, target.bottom - 2);
                SelectObject(hdc, old_pen);
                DeleteObject(cursor_pen as _);
            }
        }
    }
    let caption = qicut_wide(&format!(
        "Filmstrip   {}   Zoom {:.1}×   Drag to scrub · Ctrl+wheel to zoom · Shift+drag to pan · Enter to add",
        qicut_format_moment(state.strip_cursor_us),
        state.strip_zoom
    ));
    unsafe {
        TextOutW(
            hdc,
            target.left + 8,
            target.top + 4,
            caption.as_ptr(),
            caption.len().saturating_sub(1) as i32,
        );
    }
}

fn qicut_paint_strip_zoom(hdc: HDC, strip: &RECT, duration_us: u64, zoom: f64) {
    let slider = qicut_still_strip_zoom_rect(strip);
    let label = qicut_wide("Zoom");
    let value = qicut_wide(&format!("{:.0}%", zoom.max(1.0) * 100.0));
    let label_y = slider.top + 3;
    unsafe {
        TextOutW(
            hdc,
            strip.left + 8,
            label_y,
            label.as_ptr(),
            label.len().saturating_sub(1) as i32,
        );
        TextOutW(
            hdc,
            slider.right + 10,
            label_y,
            value.as_ptr(),
            value.len().saturating_sub(1) as i32,
        );
    }
    if slider.right <= slider.left {
        return;
    }
    let maximum_zoom = (duration_us as f64 / 1_000_000.0).max(1.0);
    let fraction = if maximum_zoom <= 1.0 {
        0.0
    } else {
        (zoom.max(1.0).ln() / maximum_zoom.ln()).clamp(0.0, 1.0)
    };
    let x =
        (f64::from(slider.left) + fraction * f64::from(slider.right - slider.left)).round() as i32;
    let center_y = (slider.top + slider.bottom) / 2;
    let rail = unsafe { CreatePen(PS_SOLID, 1, qicut_strip_rgb(108, 116, 126)) };
    if !rail.is_null() {
        let previous = unsafe { SelectObject(hdc, rail as _) };
        unsafe {
            MoveToEx(hdc, slider.left, center_y, null_mut());
            LineTo(hdc, slider.right, center_y);
            SelectObject(hdc, previous);
            DeleteObject(rail as _);
        }
    }
    let thumb = unsafe { CreatePen(PS_SOLID, 3, qicut_strip_rgb(93, 180, 255)) };
    if !thumb.is_null() {
        let previous = unsafe { SelectObject(hdc, thumb as _) };
        unsafe {
            MoveToEx(hdc, x, center_y - 5, null_mut());
            LineTo(hdc, x, center_y + 6);
            SelectObject(hdc, previous);
            DeleteObject(thumb as _);
        }
    }
}

fn qicut_strip_rgb(red: u8, green: u8, blue: u8) -> u32 {
    u32::from(red) | (u32::from(green) << 8) | (u32::from(blue) << 16)
}

fn qicut_strip_cell_step(span_us: f64, width_px: i32) -> u64 {
    let minimum_step_us = span_us.max(1.0) * 112.0 / f64::from(width_px.max(1));
    QICUT_STILL_STRIP_CELL_STEPS_US
        .iter()
        .copied()
        .find(|step| *step as f64 >= minimum_step_us)
        .unwrap_or_else(|| {
            *QICUT_STILL_STRIP_CELL_STEPS_US
                .last()
                .unwrap_or(&1_800_000_000)
        })
}

fn qicut_strip_visible_times(
    sequence: &QiCutSequence,
    duration_us: u64,
    start_us: f64,
    zoom: f64,
    width_px: i32,
) -> Vec<u64> {
    if duration_us == 0 || width_px <= 0 {
        return Vec::new();
    }
    let span_us = (duration_us as f64 / zoom.max(1.0)).clamp(1.0, duration_us as f64);
    let start_us = start_us.clamp(0.0, (duration_us as f64 - span_us).max(0.0));
    let end_us = (start_us + span_us).min(duration_us as f64);
    let step_us = qicut_strip_cell_step(span_us, width_px);
    let first_cell = (start_us / step_us as f64).floor() as u64;
    let mut candidates = Vec::with_capacity(QICUT_STILL_STRIP_MAX_CELLS);
    for cell in first_cell..first_cell.saturating_add(QICUT_STILL_STRIP_MAX_CELLS as u64) {
        let cell_start = cell.saturating_mul(step_us);
        if cell_start as f64 >= end_us {
            break;
        }
        let cell_end = cell_start.saturating_add(step_us).min(duration_us);
        if cell_end > cell_start {
            candidates.push(cell_start + (cell_end - cell_start) / 2);
        }
    }
    qicut_normalize_still_moments(
        sequence,
        duration_us,
        &candidates,
        QICUT_STILL_STRIP_MAX_CELLS,
    )
}

fn qicut_schedule_strip_thumbnails(window: HWND, delay_ms: u32) {
    unsafe {
        SetTimer(window, QICUT_STILL_STRIP_TIMER, delay_ms.max(1), None);
    }
}

fn qicut_prioritize_strip_times(mut times: Vec<u64>, cursor_us: u64, dragging: bool) -> Vec<u64> {
    times.sort_by_key(|time| (time.abs_diff(cursor_us), *time));
    // Keep a scrub responsive while the pointer is moving. Fill the rest in small batches.
    times.truncate(if dragging {
        1
    } else {
        QICUT_STILL_STRIP_BATCH_SIZE
    });
    times
}

fn qicut_start_strip_thumbnail_worker(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let strip_width = qicut_still_strip_rect(&client).right - qicut_still_strip_rect(&client).left;
    let snapshot = qicut_still_moment_context().lock().ok().and_then(|state| {
        let state = state.as_ref()?;
        let visible = qicut_strip_visible_times(
            &state.sequence,
            state.duration_us,
            state.strip_start_us,
            state.strip_zoom,
            strip_width,
        );
        let missing = visible
            .into_iter()
            .filter(|time_us| {
                !state
                    .strip_frames
                    .iter()
                    .any(|(cached, _)| cached == time_us)
            })
            .collect::<Vec<_>>();
        let missing = qicut_prioritize_strip_times(
            missing,
            state.strip_cursor_us,
            matches!(
                state.strip_drag.map(|drag| drag.mode),
                Some(QiCutStillStripDragMode::Cursor)
            ),
        );
        (!missing.is_empty() && state.strip_receiver.is_none() && state.preview_receiver.is_none())
            .then_some((
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.strip_generation,
                missing,
            ))
    });
    let Some((project_id, revision, sequence_id, generation, times_us)) = snapshot else {
        return;
    };
    let (store, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    let (sender, receiver) = sync_channel(1);
    if let Ok(mut state) = qicut_still_moment_context().lock()
        && let Some(state) = state.as_mut()
        && state.strip_receiver.is_none()
    {
        state.strip_receiver = Some(receiver);
        state.strip_render_generation = Some(generation);
    } else {
        return;
    }
    if unsafe {
        SetTimer(
            window,
            QICUT_STILL_STRIP_POLL_TIMER,
            QICUT_STILL_PREVIEW_POLL_MS,
            None,
        )
    } == 0
    {
        if let Ok(mut state) = qicut_still_moment_context().lock()
            && let Some(state) = state.as_mut()
        {
            state.strip_receiver = None;
            state.strip_render_generation = None;
        }
        qicut_update_status(
            window,
            Some("Windows could not schedule filmstrip updates."),
        );
        return;
    }
    let worker = thread::Builder::new()
        .name("qicut-still-filmstrip".to_owned())
        .spawn(move || {
            let result = qicut_editor::qicut_render_still_moment_strip(
                &store,
                &project,
                &sequence_id,
                &times_us,
            );
            let _ = sender.send(result);
        });
    if let Err(error) = worker {
        unsafe { KillTimer(window, QICUT_STILL_STRIP_POLL_TIMER) };
        if let Ok(mut state) = qicut_still_moment_context().lock()
            && let Some(state) = state.as_mut()
        {
            state.strip_receiver = None;
            state.strip_render_generation = None;
        }
        qicut_update_status(
            window,
            Some(&format!("Could not start filmstrip rendering: {error}")),
        );
    }
}

fn qicut_poll_strip_thumbnails(window: HWND) {
    let result = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            let state = context.as_mut()?;
            let result = match state.strip_receiver.as_ref()?.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(
                    "The filmstrip renderer ended without a result".to_owned(),
                )),
                Err(TryRecvError::Empty) => None,
            }?;
            let generation = state.strip_render_generation.take();
            state.strip_receiver = None;
            Some((generation, result))
        });
    let Some((generation, result)) = result else {
        return;
    };
    unsafe { KillTimer(window, QICUT_STILL_STRIP_POLL_TIMER) };
    let mut retry_latest_view = false;
    match result {
        Ok(frames) => {
            let mut client = RECT::default();
            unsafe { GetClientRect(window, &mut client) };
            let strip_width =
                qicut_still_strip_rect(&client).right - qicut_still_strip_rect(&client).left;
            if let Ok(mut context) = qicut_still_moment_context().lock()
                && let Some(state) = context.as_mut()
                && generation == Some(state.strip_generation)
            {
                let visible = qicut_strip_visible_times(
                    &state.sequence,
                    state.duration_us,
                    state.strip_start_us,
                    state.strip_zoom,
                    strip_width,
                );
                state
                    .strip_frames
                    .retain(|(time_us, _)| visible.contains(time_us));
                state.strip_frames.extend(
                    frames
                        .into_iter()
                        .filter(|(time_us, _)| visible.contains(time_us)),
                );
                state.strip_frames.sort_by_key(|(time_us, _)| *time_us);
                state.strip_frames.dedup_by_key(|(time_us, _)| *time_us);
                state.strip_frames.truncate(QICUT_STILL_STRIP_MAX_CELLS);
            }
            retry_latest_view = true;
        }
        Err(message) => qicut_update_status(
            window,
            Some(&format!("Filmstrip preview failed: {message}")),
        ),
    }
    unsafe { InvalidateRect(window, null(), 1) };
    if retry_latest_view {
        qicut_schedule_strip_thumbnails(window, 80);
    }
    let cursor_preview_pending = qicut_still_moment_context()
        .lock()
        .ok()
        .is_some_and(|state| {
            state
                .as_ref()
                .is_some_and(|state| state.cursor_preview_pending)
        });
    if cursor_preview_pending {
        qicut_schedule_cursor_preview(window);
    }
}

fn qicut_strip_time_at(window: HWND, x: i32) -> Option<u64> {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let strip = qicut_still_strip_rect(&client);
    if x < strip.left || x > strip.right {
        return None;
    }
    let state = qicut_still_moment_context().lock().ok()?;
    let state = state.as_ref()?;
    if state.duration_us == 0 {
        return None;
    }
    let width = (strip.right - strip.left).max(1);
    let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
    let fraction = f64::from(x - strip.left) / f64::from(width);
    let requested = (state.strip_start_us + fraction * span_us)
        .round()
        .clamp(0.0, state.duration_us.saturating_sub(1) as f64) as u64;
    qicut_normalize_still_moments(&state.sequence, state.duration_us, &[requested], 1)
        .first()
        .copied()
}

fn qicut_strip_fraction_at(window: HWND, x: i32) -> Option<f64> {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let strip = qicut_still_strip_rect(&client);
    (x >= strip.left && x <= strip.right)
        .then(|| f64::from(x - strip.left) / f64::from((strip.right - strip.left).max(1)))
}

fn qicut_begin_strip_drag(window: HWND, x: i32, y: i32) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let strip = qicut_still_strip_rect(&client);
    if x < strip.left || x > strip.right || y < strip.top || y > strip.bottom {
        return false;
    }
    let zoom_slider = qicut_still_strip_zoom_rect(&strip);
    if x >= zoom_slider.left
        && x <= zoom_slider.right
        && y >= zoom_slider.top
        && y <= zoom_slider.bottom
    {
        if let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.strip_drag = Some(QiCutStillStripDrag {
                start_x: x,
                start_us: state.strip_zoom,
                mode: QiCutStillStripDragMode::Zoom,
            });
        }
        unsafe {
            SetFocus(window);
            SetCapture(window);
        }
        qicut_set_strip_zoom_from_x(window, x);
        return true;
    }
    let Some(time_us) = qicut_strip_time_at(window, x) else {
        return true;
    };
    let selected_rows = qicut_selected_rows(window).unwrap_or_default();
    let mode = qicut_still_moment_context().lock().ok().and_then(|state| {
        let state = state.as_ref()?;
        let width = f64::from((strip.right - strip.left).max(1));
        let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
        let selected = selected_rows
            .iter()
            .filter_map(|row| {
                state.candidates.get(*row).map(|at_us| {
                    (
                        *at_us,
                        (f64::from(strip.left)
                            + (*at_us as f64 - state.strip_start_us) / span_us * width)
                            .round() as i32,
                    )
                })
            })
            .min_by_key(|(_, marker_x)| marker_x.abs_diff(x));
        if let Some((at_us, marker_x)) = selected
            && marker_x.abs_diff(x) <= 9
        {
            return Some(QiCutStillStripDragMode::MoveSelected(at_us));
        }
        Some(if unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0 {
            QiCutStillStripDragMode::Pan
        } else {
            QiCutStillStripDragMode::Cursor
        })
    });
    let Some(mode) = mode else {
        return true;
    };
    if let Ok(mut state) = qicut_still_moment_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.strip_drag = Some(QiCutStillStripDrag {
            start_x: x,
            start_us: state.strip_start_us,
            mode,
        });
    }
    unsafe { SetFocus(window) };
    unsafe { SetCapture(window) };
    if !matches!(mode, QiCutStillStripDragMode::Pan) {
        qicut_set_cursor(window, time_us, true);
    }
    true
}

fn qicut_update_strip_drag(window: HWND, x: i32) -> bool {
    let drag = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().and_then(|state| state.strip_drag));
    let Some(drag) = drag else {
        return false;
    };
    match drag.mode {
        QiCutStillStripDragMode::Pan => {
            let mut client = RECT::default();
            unsafe { GetClientRect(window, &mut client) };
            let strip = qicut_still_strip_rect(&client);
            let view_changed = qicut_still_moment_context()
                .lock()
                .ok()
                .and_then(|mut context| {
                    let state = context.as_mut()?;
                    let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
                    let delta = f64::from(x - drag.start_x) * span_us
                        / f64::from((strip.right - strip.left).max(1));
                    let start_us = (drag.start_us - delta)
                        .clamp(0.0, (state.duration_us as f64 - span_us).max(0.0));
                    if (state.strip_start_us - start_us).abs() <= 0.5 {
                        return None;
                    }
                    state.strip_start_us = start_us;
                    state.strip_generation = state.strip_generation.wrapping_add(1);
                    Some(())
                })
                .is_some();
            if view_changed {
                qicut_schedule_strip_thumbnails(window, 120);
                unsafe { InvalidateRect(window, null(), 1) };
            }
        }
        QiCutStillStripDragMode::Cursor | QiCutStillStripDragMode::MoveSelected(_) => {
            if let Some(time_us) = qicut_strip_time_at(window, x) {
                qicut_set_cursor(window, time_us, true);
            }
        }
        QiCutStillStripDragMode::Zoom => qicut_set_strip_zoom_from_x(window, x),
    }
    true
}

fn qicut_end_strip_drag(window: HWND) -> bool {
    let drag = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut state| state.as_mut().and_then(|state| state.strip_drag.take()));
    let Some(drag) = drag else {
        return false;
    };
    unsafe { ReleaseCapture() };
    match drag.mode {
        QiCutStillStripDragMode::MoveSelected(from_us) => {
            let to_us = qicut_still_moment_context()
                .lock()
                .ok()
                .and_then(|state| state.as_ref().map(|state| state.strip_cursor_us))
                .unwrap_or(from_us);
            qicut_move_selected_candidate(window, from_us, to_us);
        }
        QiCutStillStripDragMode::Cursor => {
            qicut_schedule_cursor_preview(window);
            qicut_schedule_strip_thumbnails(window, 200);
        }
        QiCutStillStripDragMode::Pan => qicut_schedule_strip_thumbnails(window, 80),
        QiCutStillStripDragMode::Zoom => qicut_schedule_strip_thumbnails(window, 80),
    }
    true
}

fn qicut_set_cursor(window: HWND, requested_us: u64, preview: bool) {
    let changed_view = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            let state = context.as_mut()?;
            let time_us = qicut_normalize_still_moments(
                &state.sequence,
                state.duration_us,
                &[requested_us],
                1,
            )
            .first()
            .copied()?;
            state.strip_cursor_us = time_us;
            let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
            let margin = span_us / 10.0;
            let mut new_start = state.strip_start_us;
            if (time_us as f64) < new_start + margin {
                new_start = time_us as f64 - margin;
            } else if (time_us as f64) > new_start + span_us - margin {
                new_start = time_us as f64 - span_us + margin;
            }
            new_start = new_start.clamp(0.0, (state.duration_us as f64 - span_us).max(0.0));
            let view_changed = (new_start - state.strip_start_us).abs() > 0.5;
            if view_changed {
                state.strip_start_us = new_start;
                state.strip_generation = state.strip_generation.wrapping_add(1);
            }
            Some(view_changed)
        });
    if let Some(view_changed) = changed_view {
        if preview
            && let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.cursor_preview_pending = true;
        }
        if view_changed || preview {
            qicut_schedule_strip_thumbnails(window, 120);
        }
        unsafe { InvalidateRect(window, null(), 1) };
        if preview {
            unsafe { SetTimer(window, QICUT_STILL_CURSOR_PREVIEW_TIMER, 280, None) };
        }
    }
}

fn qicut_schedule_cursor_preview(window: HWND) {
    unsafe {
        SetTimer(window, QICUT_STILL_CURSOR_PREVIEW_TIMER, 160, None);
    }
}

fn qicut_zoom_strip(window: HWND, factor: f64, anchor: f64) {
    let requested_zoom = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.strip_zoom * factor));
    if let Some(requested_zoom) = requested_zoom {
        qicut_set_strip_zoom(window, requested_zoom, anchor);
    }
}

fn qicut_set_strip_zoom_from_x(window: HWND, x: i32) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let slider = qicut_still_strip_zoom_rect(&qicut_still_strip_rect(&client));
    let fraction =
        f64::from(x.saturating_sub(slider.left)) / f64::from((slider.right - slider.left).max(1));
    let maximum_zoom = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.duration_us))
        .map(|duration_us| (duration_us as f64 / 1_000_000.0).max(1.0));
    if let Some(maximum_zoom) = maximum_zoom {
        qicut_set_strip_zoom(window, maximum_zoom.powf(fraction.clamp(0.0, 1.0)), 0.5);
    }
}

fn qicut_set_strip_zoom(window: HWND, requested_zoom: f64, anchor: f64) {
    let changed = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            let state = context.as_mut()?;
            if state.duration_us == 0 {
                return None;
            }
            let old_span = state.duration_us as f64 / state.strip_zoom.max(1.0);
            let pivot = state.strip_start_us + anchor.clamp(0.0, 1.0) * old_span;
            let zoom = requested_zoom.clamp(1.0, (state.duration_us as f64 / 1_000_000.0).max(1.0));
            let span = state.duration_us as f64 / zoom;
            let start = (pivot - anchor.clamp(0.0, 1.0) * span)
                .clamp(0.0, (state.duration_us as f64 - span).max(0.0));
            if (zoom - state.strip_zoom).abs() < 0.000_1
                && (start - state.strip_start_us).abs() < 0.5
            {
                return None;
            }
            state.strip_zoom = zoom;
            state.strip_start_us = start;
            state.strip_generation = state.strip_generation.wrapping_add(1);
            Some(())
        });
    if changed.is_some() {
        qicut_schedule_strip_thumbnails(window, 100);
        unsafe { InvalidateRect(window, null(), 1) };
    }
}

fn qicut_pan_strip(window: HWND, delta_fraction: f64) {
    let changed = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            let state = context.as_mut()?;
            let span_us = state.duration_us as f64 / state.strip_zoom.max(1.0);
            let start = (state.strip_start_us + delta_fraction * span_us)
                .clamp(0.0, (state.duration_us as f64 - span_us).max(0.0));
            if (start - state.strip_start_us).abs() < 0.5 {
                return None;
            }
            state.strip_start_us = start;
            state.strip_generation = state.strip_generation.wrapping_add(1);
            Some(())
        });
    if changed.is_some() {
        qicut_schedule_strip_thumbnails(window, 100);
        unsafe { InvalidateRect(window, null(), 1) };
    }
}

fn qicut_handle_strip_wheel(window: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
    let mut point = POINT {
        x: (lparam as u16 as i16) as i32,
        y: ((lparam >> 16) as u16 as i16) as i32,
    };
    if unsafe { ScreenToClient(window, &mut point) } == 0
        || qicut_strip_fraction_at(window, point.x).is_none()
    {
        return false;
    }
    let delta = ((wparam >> 16) as u16 as i16) as f64 / 120.0;
    if delta == 0.0 {
        return true;
    }
    if unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0 {
        let anchor = qicut_strip_fraction_at(window, point.x).unwrap_or(0.5);
        qicut_zoom_strip(window, 1.2_f64.powf(delta), anchor);
    } else {
        let sign = if unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0 {
            1.0
        } else {
            -1.0
        };
        qicut_pan_strip(window, sign * delta * 0.12);
    }
    true
}

fn qicut_move_selected_candidate(window: HWND, from_us: u64, to_us: u64) {
    let selected_times = qicut_selected_rows(window)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            qicut_still_moment_context()
                .lock()
                .ok()
                .and_then(|state| state.as_ref()?.candidates.get(row).copied())
        })
        .collect::<Vec<_>>();
    let identity = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            (
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.duration_us,
                state.candidates.clone(),
            )
        })
    });
    let Some((project_id, revision, sequence_id, duration_us, candidates)) = identity else {
        return;
    };
    let (_, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        qicut_update_status(window, Some("The selected sequence no longer exists."));
        return;
    };
    let requested = candidates
        .iter()
        .map(|time_us| if *time_us == from_us { to_us } else { *time_us })
        .collect::<Vec<_>>();
    let moved =
        qicut_normalize_still_moments(sequence, duration_us, &requested, QICUT_STILL_MAX_MOMENTS);
    let Some(target) = qicut_normalize_still_moments(sequence, duration_us, &[to_us], 1)
        .first()
        .copied()
    else {
        return;
    };
    if !moved.contains(&target) {
        qicut_update_status(
            window,
            Some("Could not move the selected frame to that sequence time."),
        );
        return;
    }
    if let Ok(mut state) = qicut_still_moment_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.candidates = moved.clone();
        state.saved_count = 0;
    }
    qicut_render_candidates(window, false);
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    for (row, time_us) in moved.iter().enumerate() {
        if *time_us == target || selected_times.contains(time_us) {
            unsafe { SendMessageW(list, LB_SETSEL, 1, row as isize) };
        }
    }
    qicut_update_status(
        window,
        Some(&format!(
            "Moved selected frame to {}.",
            qicut_format_moment(target)
        )),
    );
}

fn qicut_step_cursor(window: HWND, direction: i64) {
    let target = qicut_still_moment_context().lock().ok().and_then(|state| {
        let state = state.as_ref()?;
        if unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0 {
            let delta = 1_000_000_u64;
            return Some(if direction < 0 {
                state.strip_cursor_us.saturating_sub(delta)
            } else {
                state.strip_cursor_us.saturating_add(delta)
            });
        }
        let numerator = u128::from(state.sequence.frame_rate.numerator.max(1));
        let denominator = u128::from(state.sequence.frame_rate.denominator.max(1)) * 1_000_000;
        let frame_us = u64::try_from((denominator + numerator / 2) / numerator)
            .unwrap_or(1)
            .max(1);
        Some(if direction < 0 {
            state.strip_cursor_us.saturating_sub(frame_us)
        } else {
            state.strip_cursor_us.saturating_add(frame_us)
        })
    });
    if let Some(target) = target {
        qicut_set_cursor(window, target, true);
    }
}

fn qicut_move_cursor_to_edge(window: HWND, to_end: bool) {
    let target = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            if to_end {
                state.duration_us.saturating_sub(1)
            } else {
                0
            }
        })
    });
    if let Some(target) = target {
        qicut_set_cursor(window, target, true);
    }
}

fn qicut_update_interval_enabled(window: HWND) {
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    let every_selected = unsafe { SendMessageW(source, CB_GETCURSEL, 0, 0) } == 2;
    unsafe { EnableWindow(interval, i32::from(every_selected)) };
}

fn qicut_generate_candidates(window: HWND) {
    let source_control = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let source_index = unsafe { SendMessageW(source_control, CB_GETCURSEL, 0, 0) };
    let source = match source_index {
        0 => QiCutStillMomentSuggestionSource::Scenes,
        1 => QiCutStillMomentSuggestionSource::Markers,
        2 => {
            let interval_control = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
            let interval_index = unsafe { SendMessageW(interval_control, CB_GETCURSEL, 0, 0) };
            let Some(seconds) = usize::try_from(interval_index)
                .ok()
                .and_then(|index| QICUT_STILL_INTERVALS.get(index))
                .copied()
            else {
                qicut_update_status(window, Some("Choose a supported interval."));
                return;
            };
            QiCutStillMomentSuggestionSource::EverySeconds(seconds)
        }
        _ => {
            qicut_update_status(window, Some("Choose a candidate source."));
            return;
        }
    };
    let result = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|state| (state.sequence.clone(), state.duration_us))
        })
        .ok_or_else(|| "QiCut still-moment window state is unavailable".to_owned())
        .and_then(|(sequence, duration_us)| {
            qicut_still_moment_suggestions(&sequence, duration_us, source, QICUT_STILL_MAX_MOMENTS)
                .map_err(str::to_owned)
        });
    match result {
        Ok(candidates) => {
            if let Ok(mut state) = qicut_still_moment_context().lock()
                && let Some(state) = state.as_mut()
            {
                state.candidates = candidates;
                state.saved_count = 0;
                state.preview = None;
                state.preview_at_us = None;
            }
            qicut_render_candidates(window, true);
        }
        Err(message) => qicut_update_status(window, Some(&message)),
    }
}

fn qicut_add_playhead(window: HWND) {
    qicut_add_moment(
        window,
        qicut_editor::qicut_current_playhead_us(),
        "editor playhead",
    );
}

fn qicut_add_cursor(window: HWND) {
    let time_us = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.strip_cursor_us));
    if let Some(time_us) = time_us {
        qicut_add_moment(window, time_us, "filmstrip cursor");
    }
}

fn qicut_add_moment(window: HWND, requested_us: u64, source: &str) {
    let selected_rows = match qicut_selected_rows(window) {
        Ok(rows) => rows,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    let identity = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            (
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.duration_us,
                state.candidates.clone(),
                state.preview_receiver.is_some(),
            )
        })
    });
    let Some((project_id, revision, sequence_id, duration_us, candidates, rendering)) = identity
    else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    };
    if rendering {
        qicut_update_status(
            window,
            Some("Wait for the current preview before adding a moment."),
        );
        return;
    }
    let selected_times = selected_rows
        .into_iter()
        .filter_map(|row| candidates.get(row).copied())
        .collect::<Vec<_>>();
    let (_, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    if duration_us == 0 || requested_us >= duration_us {
        qicut_update_status(
            window,
            Some("Move the cursor inside the selected sequence before adding a frame."),
        );
        return;
    }
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        qicut_update_status(window, Some("The selected sequence no longer exists."));
        return;
    };
    let Some(added_time_us) =
        qicut_normalize_still_moments(sequence, duration_us, &[requested_us], 1)
            .first()
            .copied()
    else {
        qicut_update_status(
            window,
            Some("Could not align the requested time to a sequence frame."),
        );
        return;
    };
    let mut requested = candidates;
    requested.push(requested_us);
    requested.sort_unstable();
    let moments = qicut_normalize_still_moments(sequence, duration_us, &requested, 500);
    if moments.len() == 500 && !moments.contains(&added_time_us) {
        qicut_update_status(
            window,
            Some("The 500-moment limit is full; remove a frame first."),
        );
        return;
    }
    if let Ok(mut state) = qicut_still_moment_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.candidates = moments.clone();
        state.saved_count = 0;
        state.strip_cursor_us = added_time_us;
    }
    qicut_render_candidates(window, false);
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    for (row, time_us) in moments.iter().enumerate() {
        if selected_times.contains(time_us) || *time_us == added_time_us {
            unsafe { SendMessageW(list, LB_SETSEL, 1, row as isize) };
        }
    }
    qicut_update_status(
        window,
        Some(&format!(
            "Added {source} frame at {}.",
            qicut_format_moment(added_time_us)
        )),
    );
    unsafe { InvalidateRect(window, null(), 1) };
}

fn qicut_remove_selected_candidates(window: HWND) {
    let selected_rows = match qicut_selected_rows(window) {
        Ok(rows) => rows,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if selected_rows.is_empty() {
        qicut_update_status(
            window,
            Some("Select one or more candidate moments to remove."),
        );
        return;
    }
    let removed_rows = selected_rows;
    let candidates = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            state
                .candidates
                .iter()
                .enumerate()
                .filter(|(row, _)| !removed_rows.contains(row))
                .map(|(_, time_us)| *time_us)
                .collect::<Vec<_>>()
        })
    });
    let Some(candidates) = candidates else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    };
    let removed_count = removed_rows.len();
    if let Ok(mut state) = qicut_still_moment_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.candidates = candidates;
        state.saved_count = 0;
        state.preview = None;
        state.preview_at_us = None;
    }
    qicut_render_candidates(window, true);
    qicut_update_status(
        window,
        Some(&format!("Removed {removed_count} candidate moments.")),
    );
}

fn qicut_preview_selected(window: HWND) {
    let selected_rows = match qicut_selected_rows(window) {
        Ok(rows) => rows,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    let Some(row) = selected_rows.first().copied() else {
        qicut_update_status(window, Some("Select a moment before previewing."));
        return;
    };
    let time_us = qicut_still_moment_context().lock().ok().and_then(|state| {
        state
            .as_ref()
            .and_then(|state| state.candidates.get(row).copied())
    });
    if let Some(time_us) = time_us {
        qicut_start_preview_at(window, time_us, false);
    } else {
        qicut_update_status(
            window,
            Some("The still-moment list changed. Generate the picks again."),
        );
    }
}

fn qicut_preview_cursor(window: HWND) {
    let time_us = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.strip_cursor_us));
    if let Some(time_us) = time_us {
        qicut_start_preview_at(window, time_us, true);
    }
}

fn qicut_start_preview_at(window: HWND, time_us: u64, follows_cursor: bool) {
    let identity = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            (
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.preview_receiver.is_some(),
            )
        })
    });
    let Some((project_id, revision, sequence_id, already_rendering)) = identity else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    };
    let strip_rendering = qicut_still_moment_context()
        .lock()
        .ok()
        .is_some_and(|state| {
            state
                .as_ref()
                .is_some_and(|state| state.strip_receiver.is_some())
        });
    if already_rendering || strip_rendering {
        if follows_cursor
            && let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.cursor_preview_pending = true;
        } else if strip_rendering {
            qicut_update_status(
                window,
                Some("Wait for the filmstrip thumbnails to finish rendering."),
            );
        }
        return;
    }
    let (store, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    let (sender, receiver) = sync_channel(1);
    if let Ok(mut context) = qicut_still_moment_context().lock()
        && let Some(context) = context.as_mut()
    {
        context.preview = None;
        context.preview_at_us = Some(time_us);
        context.preview_follows_cursor = follows_cursor;
        if follows_cursor {
            context.cursor_preview_pending = false;
        }
        context.preview_receiver = Some(receiver);
    } else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    }
    if unsafe {
        SetTimer(
            window,
            QICUT_STILL_PREVIEW_TIMER,
            QICUT_STILL_PREVIEW_POLL_MS,
            None,
        )
    } == 0
    {
        if let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(context) = context.as_mut()
        {
            context.preview_receiver = None;
            context.preview_at_us = None;
            context.preview_follows_cursor = false;
            context.cursor_preview_pending = follows_cursor;
        }
        qicut_update_status(
            window,
            Some("Windows could not schedule the preview result update."),
        );
        return;
    }
    qicut_set_preview_controls(window, false);
    qicut_update_status(
        window,
        Some(&format!(
            "Rendering preview at {}…",
            qicut_format_moment(time_us)
        )),
    );
    let worker = thread::Builder::new()
        .name("qicut-still-moment-preview".to_owned())
        .spawn(move || {
            let result = qicut_editor::qicut_render_still_moment_preview(
                &store,
                &project,
                &sequence_id,
                time_us,
            );
            let _ = sender.send(result);
        });
    if let Err(error) = worker {
        unsafe { KillTimer(window, QICUT_STILL_PREVIEW_TIMER) };
        if let Ok(mut context) = qicut_still_moment_context().lock()
            && let Some(context) = context.as_mut()
        {
            context.preview_receiver = None;
            context.preview_at_us = None;
            context.preview_follows_cursor = false;
            context.cursor_preview_pending = follows_cursor;
        }
        qicut_set_preview_controls(window, true);
        qicut_update_status(
            window,
            Some(&format!("Could not start frame preview: {error}")),
        );
    }
}

fn qicut_set_preview_controls(window: HWND, enabled: bool) {
    for id in [
        QICUT_STILL_SOURCE,
        QICUT_STILL_INTERVAL,
        QICUT_STILL_GENERATE,
        QICUT_STILL_LIST,
        QICUT_STILL_PREVIEW,
        QICUT_STILL_ADD_PLAYHEAD,
        QICUT_STILL_REMOVE_SELECTED,
    ] {
        let control = unsafe { GetDlgItem(window, i32::from(id)) };
        unsafe { EnableWindow(control, i32::from(enabled)) };
    }
    if enabled {
        qicut_update_interval_enabled(window);
    }
}

fn qicut_poll_preview(window: HWND) {
    let result = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            let context = context.as_mut()?;
            let result = match context.preview_receiver.as_ref()?.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(
                    "The frame-preview worker ended without a result".to_owned(),
                )),
                Err(TryRecvError::Empty) => None,
            }?;
            context.preview_receiver = None;
            let time_us = context.preview_at_us.take().unwrap_or_default();
            let follows_cursor = context.preview_follows_cursor;
            context.preview_follows_cursor = false;
            let preview_result = match result {
                Ok(_preview) if follows_cursor && context.strip_cursor_us != time_us => {
                    context.preview = None;
                    Ok((time_us, true))
                }
                Ok(preview) => {
                    context.preview = Some(preview);
                    Ok((time_us, false))
                }
                Err(message) => {
                    context.preview = None;
                    Err(message)
                }
            };
            Some((preview_result, context.cursor_preview_pending))
        });
    let Some((result, cursor_preview_pending)) = result else {
        return;
    };
    unsafe { KillTimer(window, QICUT_STILL_PREVIEW_TIMER) };
    qicut_set_preview_controls(window, true);
    unsafe { InvalidateRect(window, null(), 1) };
    if cursor_preview_pending {
        qicut_schedule_cursor_preview(window);
    } else {
        qicut_schedule_strip_thumbnails(window, 80);
    }
    match result {
        Ok((time_us, stale_cursor)) => {
            if stale_cursor {
                qicut_schedule_cursor_preview(window);
            } else {
                qicut_update_status(
                    window,
                    Some(&format!(
                        "Preview rendered at {}.",
                        qicut_format_moment(time_us)
                    )),
                );
            }
        }
        Err(message) => qicut_update_status(window, Some(&message)),
    }
}

fn qicut_render_candidates(window: HWND, select_all: bool) {
    let candidates = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.candidates.clone()))
        .unwrap_or_default();
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    let mut failed = false;
    for at_us in &candidates {
        let label = qicut_wide(&qicut_format_moment(*at_us));
        if unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize) }
            == LB_ERR as isize
        {
            failed = true;
            break;
        }
    }
    if select_all && !candidates.is_empty() {
        unsafe { SendMessageW(list, LB_SETSEL, 1, -1) };
    }
    qicut_update_status(
        window,
        failed.then_some("Windows could not populate the still-moment list."),
    );
    unsafe { InvalidateRect(window, null(), 1) };
}

fn qicut_select_all(window: HWND, selected: bool) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    unsafe { SendMessageW(list, LB_SETSEL, usize::from(selected), -1) };
    qicut_update_status(window, None);
}

fn qicut_selected_rows(window: HWND) -> Result<Vec<usize>, String> {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if count == LB_ERR as isize || count <= 0 {
        return Ok(Vec::new());
    }
    let mut rows = vec![0_i32; count as usize];
    let selected =
        unsafe { SendMessageW(list, LB_GETSELITEMS, rows.len(), rows.as_mut_ptr() as isize) };
    if selected != count {
        return Err("Windows could not read the selected still moments".to_owned());
    }
    rows.into_iter()
        .map(|row| {
            usize::try_from(row)
                .map_err(|_| "The still-moment list returned an invalid row".to_owned())
        })
        .collect()
}

fn qicut_update_status(window: HWND, message: Option<&str>) {
    let selected_count = qicut_selected_rows(window).map_or(0, |rows| rows.len());
    let (candidate_count, saved_count) = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|state| (state.candidates.len(), state.saved_count))
        })
        .unwrap_or_default();
    let text = message.map_or_else(
        || format!(
            "Selected {selected_count} of {candidate_count} displayed moments. Last saved selection: {saved_count}."
        ),
        str::to_owned,
    );
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_STATUS)) };
    let wide = qicut_wide(&text);
    unsafe { SetWindowTextW(status, wide.as_ptr()) };
}

fn qicut_save_selection(window: HWND) {
    let selected_rows = match qicut_selected_rows(window) {
        Ok(rows) => rows,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    let identity = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            (
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.candidates.clone(),
            )
        })
    });
    let Some((project_id, revision, sequence_id, candidates)) = identity else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    };
    let mut at_us = Vec::with_capacity(selected_rows.len());
    for row in selected_rows {
        let Some(time_us) = candidates.get(row).copied() else {
            qicut_update_status(
                window,
                Some("The still-moment list changed. Generate the picks again."),
            );
            return;
        };
        at_us.push(time_us);
    }
    let (_, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
        || !project
            .sequences
            .iter()
            .any(|sequence| sequence.id == sequence_id)
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    match QiCutStillMomentStore::for_current_user()
        .and_then(|store| store.save(&project_id, &sequence_id, at_us.clone()))
    {
        Ok(_) => {
            if let Ok(mut state) = qicut_still_moment_context().lock()
                && let Some(state) = state.as_mut()
            {
                state.saved_count = at_us.len();
            }
            qicut_update_status(
                window,
                Some(&format!(
                    "Saved {} still moments for this sequence.",
                    at_us.len()
                )),
            );
        }
        Err(error) => qicut_update_status(
            window,
            Some(&format!("Could not save still moments: {error}")),
        ),
    }
}

fn qicut_format_strip_time(time_us: u64) -> String {
    let total_seconds = time_us / 1_000_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds / 60) % 60;
    let seconds = total_seconds % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

fn qicut_format_moment(time_us: u64) -> String {
    let total_seconds = time_us / 1_000_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds / 60) % 60;
    let seconds = total_seconds % 60;
    let micros = time_us % 1_000_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{micros:06}")
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod strip_priority_tests {
    use super::qicut_prioritize_strip_times;

    #[test]
    fn nearby_frames_are_rendered_first_in_bounded_batches() {
        let times = vec![0, 10, 20, 30, 40];
        assert_eq!(
            qicut_prioritize_strip_times(times.clone(), 27, false),
            vec![30, 20, 40]
        );
        assert_eq!(qicut_prioritize_strip_times(times, 27, true), vec![30]);
        assert_eq!(
            qicut_prioritize_strip_times(vec![20, 10], 15, false),
            vec![10, 20]
        );
    }
}

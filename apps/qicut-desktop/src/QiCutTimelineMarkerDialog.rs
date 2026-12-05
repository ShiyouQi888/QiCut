//! Native editor for QiCut's named, colored timeline markers.

use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_project::{QICUT_TIMELINE_MARKER_NAME_LIMIT, QiCutTimelineMarkerColor};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{
        CreateSolidBrush, HBRUSH, HDC, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_ESCAPE},
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOHSCROLL, GetClientRect, GetDlgCtrlID, GetDlgItem, GetWindowTextLengthW,
            GetWindowTextW, IDC_ARROW, LoadCursorW, MoveWindow, PostMessageW, RegisterClassW,
            SW_SHOW, SetForegroundWindow, SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND,
            WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_KEYDOWN,
            WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_MAXIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_THICKFRAME,
            WS_VISIBLE,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_MARKER_NAME_LABEL: u16 = 4630;
const QICUT_MARKER_NAME: u16 = 4631;
const QICUT_MARKER_COLOR_LABEL: u16 = 4632;
const QICUT_MARKER_COLOR_FIRST: u16 = 4640;
const QICUT_MARKER_STATUS: u16 = 4650;
const QICUT_MARKER_SAVE: u16 = 4651;
const QICUT_MARKER_DELETE: u16 = 4652;
const QICUT_MARKER_CANCEL: u16 = 4653;

static QICUT_MARKER_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_MARKER_PANEL_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_MARKER_FIELD_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_MARKER_CONTEXT: OnceLock<Mutex<Option<QiCutTimelineMarkerDialogState>>> =
    OnceLock::new();

struct QiCutTimelineMarkerDialogState {
    parent: isize,
    window: isize,
    sequence_id: String,
    marker_id: String,
    color: QiCutTimelineMarkerColor,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_marker_context()
        .lock()
        .map_err(|_| "QiCut marker editor is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    let (sequence_id, marker) = qicut_editor::qicut_selected_timeline_marker_snapshot()?;
    *qicut_marker_context()
        .lock()
        .map_err(|_| "QiCut marker editor is unavailable".to_owned())? =
        Some(QiCutTimelineMarkerDialogState {
            parent: parent as isize,
            window: 0,
            sequence_id,
            marker_id: marker.id,
            color: marker.color,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = super::qicut_wide("QiCut — Timeline Marker");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            qicut_class_name().as_ptr(),
            title.as_ptr(),
            (WS_OVERLAPPEDWINDOW & !WS_THICKFRAME & !WS_MAXIMIZEBOX) | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            480,
            270,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_marker_context()
            .lock()
            .map_err(|_| "QiCut marker editor is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's marker editor".to_owned());
    }
    if let Ok(mut state) = qicut_marker_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(GetDlgItem(window, i32::from(QICUT_MARKER_NAME)));
    }
    Ok(())
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_MARKER_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class_name = qicut_class_name();
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_marker_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: qicut_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's marker editor".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_class_name() -> Vec<u16> {
    super::qicut_wide("QiCutTimelineMarkerWindow")
}

fn qicut_panel_brush() -> HBRUSH {
    *QICUT_MARKER_PANEL_BRUSH.get_or_init(|| unsafe { CreateSolidBrush(0x001C_1B1A) as isize })
        as HBRUSH
}

fn qicut_field_brush() -> HBRUSH {
    *QICUT_MARKER_FIELD_BRUSH.get_or_init(|| unsafe { CreateSolidBrush(0x0026_2422) as isize })
        as HBRUSH
}

fn qicut_marker_context() -> &'static Mutex<Option<QiCutTimelineMarkerDialogState>> {
    QICUT_MARKER_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_marker_window_proc(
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
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                SetTextColor(dc, 0x00ED_EDED);
                SetBkMode(dc, TRANSPARENT as i32);
                qicut_panel_brush() as LRESULT
            }
            WM_CTLCOLOREDIT => {
                let dc = wparam as HDC;
                SetTextColor(dc, 0x00ED_EDED);
                SetBkColor(dc, 0x0026_2422);
                qicut_field_brush() as LRESULT
            }
            WM_CTLCOLORBTN => {
                let dc = wparam as HDC;
                let control_id = GetDlgCtrlID(lparam as HWND) as u16;
                let text_color = qicut_color_for_control(control_id)
                    .map(qicut_color_text)
                    .unwrap_or(0x00ED_EDED);
                SetTextColor(dc, text_color);
                SetBkColor(dc, 0x0026_2422);
                qicut_field_brush() as LRESULT
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                if let Some(color) = qicut_color_for_control(control_id) {
                    qicut_set_color(window, color);
                    return 0;
                }
                match control_id {
                    QICUT_MARKER_SAVE => qicut_save_marker(window),
                    QICUT_MARKER_DELETE => qicut_delete_marker(window),
                    QICUT_MARKER_CANCEL => {
                        DestroyWindow(window);
                    }
                    _ => return DefWindowProcW(window, message, wparam, lparam),
                }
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
                let parent = qicut_marker_context()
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
        (QICUT_MARKER_NAME_LABEL, "Marker name"),
        (QICUT_MARKER_COLOR_LABEL, "Color"),
        (QICUT_MARKER_STATUS, ""),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                super::qicut_wide("STATIC").as_ptr(),
                super::qicut_wide(label).as_ptr(),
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
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            super::qicut_wide("EDIT").as_ptr(),
            super::qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_MARKER_NAME as usize as *mut _,
            instance,
            null(),
        );
    }
    for (index, label) in ["Blue", "Green", "Yellow", "Orange", "Red", "Purple"]
        .into_iter()
        .enumerate()
    {
        unsafe {
            CreateWindowExW(
                0,
                super::qicut_wide("BUTTON").as_ptr(),
                super::qicut_wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                0,
                0,
                0,
                0,
                window,
                (QICUT_MARKER_COLOR_FIRST + index as u16) as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    for (id, label) in [
        (QICUT_MARKER_SAVE, "Save"),
        (QICUT_MARKER_DELETE, "Delete"),
        (QICUT_MARKER_CANCEL, "Cancel"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                super::qicut_wide("BUTTON").as_ptr(),
                super::qicut_wide(label).as_ptr(),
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
    if let Some(marker) = qicut_editor::qicut_selected_timeline_marker_snapshot()
        .ok()
        .map(|(_, marker)| marker)
    {
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_MARKER_NAME)),
                super::qicut_wide(marker.name.as_deref().unwrap_or_default()).as_ptr(),
            );
        }
    }
    if let Some(color) = qicut_marker_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.color))
    {
        qicut_refresh_color_buttons(window, color);
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let name_label = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_NAME_LABEL)) };
    let name = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_NAME)) };
    let color_label = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_COLOR_LABEL)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_STATUS)) };
    let save = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_SAVE)) };
    let delete = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_DELETE)) };
    let cancel = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_CANCEL)) };
    let swatch_width = ((width - 36) / 6).max(1);
    unsafe {
        MoveWindow(name_label, 18, 16, width - 36, 20, 1);
        MoveWindow(name, 18, 38, width - 36, 28, 1);
        MoveWindow(color_label, 18, 80, width - 36, 20, 1);
        for index in 0..6 {
            let button = GetDlgItem(window, i32::from(QICUT_MARKER_COLOR_FIRST + index));
            MoveWindow(
                button,
                18 + i32::from(index) * swatch_width,
                104,
                swatch_width - 4,
                30,
                1,
            );
        }
        MoveWindow(status, 18, height - 54, width - 310, 24, 1);
        MoveWindow(save, width - 282, height - 60, 82, 30, 1);
        MoveWindow(delete, width - 192, height - 60, 82, 30, 1);
        MoveWindow(cancel, width - 102, height - 60, 82, 30, 1);
    }
}

fn qicut_color_for_control(control_id: u16) -> Option<QiCutTimelineMarkerColor> {
    match control_id.checked_sub(QICUT_MARKER_COLOR_FIRST)? {
        0 => Some(QiCutTimelineMarkerColor::Blue),
        1 => Some(QiCutTimelineMarkerColor::Green),
        2 => Some(QiCutTimelineMarkerColor::Yellow),
        3 => Some(QiCutTimelineMarkerColor::Orange),
        4 => Some(QiCutTimelineMarkerColor::Red),
        5 => Some(QiCutTimelineMarkerColor::Purple),
        _ => None,
    }
}

fn qicut_color_label(color: QiCutTimelineMarkerColor) -> &'static str {
    match color {
        QiCutTimelineMarkerColor::Blue => "Blue",
        QiCutTimelineMarkerColor::Green => "Green",
        QiCutTimelineMarkerColor::Yellow => "Yellow",
        QiCutTimelineMarkerColor::Orange => "Orange",
        QiCutTimelineMarkerColor::Red => "Red",
        QiCutTimelineMarkerColor::Purple => "Purple",
    }
}

fn qicut_color_text(color: QiCutTimelineMarkerColor) -> COLORREF {
    match color {
        QiCutTimelineMarkerColor::Blue => 0x004C_8DFF,
        QiCutTimelineMarkerColor::Green => 0x003F_BF6F,
        QiCutTimelineMarkerColor::Yellow => 0x00E8_C547,
        QiCutTimelineMarkerColor::Orange => 0x00F0_8A3C,
        QiCutTimelineMarkerColor::Red => 0x00E5_484D,
        QiCutTimelineMarkerColor::Purple => 0x00A5_7CF0,
    }
}

fn qicut_refresh_color_buttons(window: HWND, selected: QiCutTimelineMarkerColor) {
    for (index, color) in [
        QiCutTimelineMarkerColor::Blue,
        QiCutTimelineMarkerColor::Green,
        QiCutTimelineMarkerColor::Yellow,
        QiCutTimelineMarkerColor::Orange,
        QiCutTimelineMarkerColor::Red,
        QiCutTimelineMarkerColor::Purple,
    ]
    .into_iter()
    .enumerate()
    {
        let label = if color == selected {
            format!("● {}", qicut_color_label(color))
        } else {
            qicut_color_label(color).to_owned()
        };
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_MARKER_COLOR_FIRST + index as u16)),
                super::qicut_wide(&label).as_ptr(),
            );
        }
    }
}

fn qicut_set_color(window: HWND, color: QiCutTimelineMarkerColor) {
    if let Ok(mut context) = qicut_marker_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.color = color;
    }
    qicut_refresh_color_buttons(window, color);
}

fn qicut_save_marker(window: HWND) {
    let Some((sequence_id, marker_id, color)) =
        qicut_marker_context().lock().ok().and_then(|context| {
            context.as_ref().map(|state| {
                (
                    state.sequence_id.clone(),
                    state.marker_id.clone(),
                    state.color,
                )
            })
        })
    else {
        qicut_set_status(window, "Marker editor state is unavailable");
        return;
    };
    let name = unsafe { qicut_read_name(window) };
    match qicut_editor::qicut_update_timeline_marker_metadata(&sequence_id, &marker_id, name, color)
    {
        Ok(()) => unsafe {
            DestroyWindow(window);
        },
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_delete_marker(window: HWND) {
    match qicut_editor::qicut_delete_selected_timeline_marker() {
        Ok(true) => unsafe {
            DestroyWindow(window);
        },
        Ok(false) => qicut_set_status(window, "Select a timeline marker first"),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_set_status(window: HWND, text: &str) {
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_MARKER_STATUS)),
            super::qicut_wide(text).as_ptr(),
        );
    }
}

unsafe fn qicut_read_name(window: HWND) -> String {
    let control = unsafe { GetDlgItem(window, i32::from(QICUT_MARKER_NAME)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut value = vec![0_u16; length.saturating_add(1)];
    let read = unsafe { GetWindowTextW(control, value.as_mut_ptr(), value.len() as i32) };
    let name = OsString::from_wide(&value[..(read.max(0) as usize).min(value.len())])
        .to_string_lossy()
        .into_owned();
    name.chars()
        .filter(|character| !character.is_control())
        .take(QICUT_TIMELINE_MARKER_NAME_LIMIT)
        .collect()
}

//! Shared dark controls and buttons for QiCut's native secondary windows.

use std::sync::OnceLock;

use windows_sys::Win32::{
    Foundation::{HWND, LRESULT, RECT},
    Graphics::Dwm::DwmSetWindowAttribute,
    Graphics::Gdi::{
        CreatePen, CreateSolidBrush, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        DeleteObject, DrawTextW, OPAQUE, PS_SOLID, RoundRect, SelectObject, SetBkColor, SetBkMode,
        SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
        WindowsAndMessaging::{
            GetDlgCtrlID, GetWindowTextLengthW, GetWindowTextW, WM_CTLCOLOREDIT,
            WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
        },
    },
};

use super::qicut_workspace_layout::{
    QICUT_ACCENT, QICUT_ACCENT_PRESSED, QICUT_BORDER, QICUT_CANVAS, QICUT_CONTROL,
    QICUT_CONTROL_DISABLED, QICUT_CONTROL_HOVER, QICUT_FOCUS, QICUT_ON_ACCENT, QICUT_PANEL_ALT,
    QICUT_TEXT, QICUT_TEXT_MUTED,
};

static QICUT_NATIVE_DIALOG_PANEL_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_NATIVE_DIALOG_FIELD_BRUSH: OnceLock<isize> = OnceLock::new();

pub(super) fn qicut_native_dialog_panel_brush() -> windows_sys::Win32::Graphics::Gdi::HBRUSH {
    *QICUT_NATIVE_DIALOG_PANEL_BRUSH
        .get_or_init(|| unsafe { CreateSolidBrush(QICUT_PANEL_ALT) as isize })
        as windows_sys::Win32::Graphics::Gdi::HBRUSH
}

pub(super) fn qicut_native_dialog_enable_dark_titlebar(window: HWND) {
    let enabled = 1_i32;
    unsafe {
        DwmSetWindowAttribute(
            window,
            20,
            (&enabled as *const i32).cast(),
            std::mem::size_of_val(&enabled) as u32,
        );
    }
}

unsafe fn qicut_native_dialog_field_brush() -> windows_sys::Win32::Graphics::Gdi::HBRUSH {
    *QICUT_NATIVE_DIALOG_FIELD_BRUSH
        .get_or_init(|| unsafe { CreateSolidBrush(QICUT_CANVAS) as isize })
        as windows_sys::Win32::Graphics::Gdi::HBRUSH
}

pub(super) unsafe fn qicut_native_dialog_control_color(
    message: u32,
    wparam: usize,
) -> Option<LRESULT> {
    let dc = wparam as windows_sys::Win32::Graphics::Gdi::HDC;
    if dc.is_null() {
        return None;
    }
    match message {
        WM_CTLCOLORSTATIC => {
            unsafe {
                SetTextColor(dc, QICUT_TEXT);
                SetBkMode(dc, TRANSPARENT as i32);
                SetBkColor(dc, QICUT_PANEL_ALT);
            }
            Some(qicut_native_dialog_panel_brush() as LRESULT)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            unsafe {
                SetTextColor(dc, QICUT_TEXT);
                SetBkMode(dc, OPAQUE as i32);
                SetBkColor(dc, QICUT_CANVAS);
            }
            Some(unsafe { qicut_native_dialog_field_brush() } as LRESULT)
        }
        _ => None,
    }
}

pub(super) unsafe fn qicut_native_dialog_draw_button(
    item: *const DRAWITEMSTRUCT,
    primary_control_id: u16,
) -> bool {
    if item.is_null() {
        return false;
    }
    let item = unsafe { &*item };
    let control_id = item.CtlID as u16;
    if unsafe { GetDlgCtrlID(item.hwndItem) } as u16 != control_id {
        return false;
    }
    let Some(label) = qicut_native_dialog_control_text(item.hwndItem) else {
        return false;
    };
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let fill = if disabled {
        QICUT_CONTROL_DISABLED
    } else if control_id == primary_control_id {
        if pressed {
            QICUT_ACCENT_PRESSED
        } else {
            QICUT_ACCENT
        }
    } else if pressed {
        QICUT_BORDER
    } else if item.itemState & windows_sys::Win32::UI::Controls::ODS_HOTLIGHT != 0 {
        QICUT_CONTROL_HOVER
    } else {
        QICUT_CONTROL
    };
    let text = if disabled {
        QICUT_TEXT_MUTED
    } else if control_id == primary_control_id {
        QICUT_ON_ACCENT
    } else {
        QICUT_TEXT
    };
    let border_color = if control_id == primary_control_id {
        if pressed {
            QICUT_ACCENT_PRESSED
        } else {
            QICUT_ACCENT
        }
    } else {
        QICUT_BORDER
    };
    let drew_d2d = super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
        item.hDC,
        item.rcItem,
        fill,
        1.0,
        border_color,
        1.0,
        5.0,
        1.0,
    );
    let brush = if drew_d2d {
        std::ptr::null_mut()
    } else {
        unsafe { CreateSolidBrush(fill) }
    };
    let pen = if drew_d2d {
        std::ptr::null_mut()
    } else {
        unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) }
    };
    if !drew_d2d && (brush.is_null() || pen.is_null()) {
        if !brush.is_null() {
            unsafe { DeleteObject(brush.cast()) };
        }
        if !pen.is_null() {
            unsafe { DeleteObject(pen.cast()) };
        }
        return false;
    }
    unsafe {
        if !drew_d2d {
            let old_brush = SelectObject(item.hDC, brush.cast());
            let old_pen = SelectObject(item.hDC, pen.cast());
            RoundRect(
                item.hDC,
                item.rcItem.left,
                item.rcItem.top,
                item.rcItem.right,
                item.rcItem.bottom,
                10,
                10,
            );
            SelectObject(item.hDC, old_pen);
            SelectObject(item.hDC, old_brush);
        }
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, text);
        let mut text_bounds = RECT {
            left: item.rcItem.left + 6,
            top: item.rcItem.top + 1,
            right: item.rcItem.right - 6,
            bottom: item.rcItem.bottom - 1,
        };
        DrawTextW(
            item.hDC,
            label.as_ptr(),
            label.len().saturating_sub(1).min(i32::MAX as usize) as i32,
            &mut text_bounds,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if item.itemState & ODS_FOCUS != 0 && !disabled {
            let focus = RECT {
                left: item.rcItem.left + 3,
                top: item.rcItem.top + 3,
                right: item.rcItem.right - 3,
                bottom: item.rcItem.bottom - 3,
            };
            if !super::qicut_d2d::qicut_d2d_stroke_rounded_rect(
                item.hDC,
                focus,
                QICUT_FOCUS,
                3.0,
                1.0,
                1.0,
            ) {
                let pen = CreatePen(PS_SOLID, 1, QICUT_FOCUS);
                if !pen.is_null() {
                    let old_pen = SelectObject(item.hDC, pen.cast());
                    let old_brush = SelectObject(
                        item.hDC,
                        windows_sys::Win32::Graphics::Gdi::GetStockObject(
                            windows_sys::Win32::Graphics::Gdi::NULL_BRUSH,
                        ),
                    );
                    RoundRect(
                        item.hDC,
                        focus.left,
                        focus.top,
                        focus.right,
                        focus.bottom,
                        6,
                        6,
                    );
                    SelectObject(item.hDC, old_brush);
                    SelectObject(item.hDC, old_pen);
                    DeleteObject(pen.cast());
                }
            }
        }
        if !brush.is_null() {
            DeleteObject(brush.cast());
        }
        if !pen.is_null() {
            DeleteObject(pen.cast());
        }
    }
    true
}

fn qicut_native_dialog_control_text(window: HWND) -> Option<Vec<u16>> {
    let length = unsafe { GetWindowTextLengthW(window) }.max(0) as usize;
    if length == 0 || length > 256 {
        return None;
    }
    let mut text = vec![0_u16; length.saturating_add(1)];
    let read = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) }.max(0);
    (read > 0).then_some(text)
}

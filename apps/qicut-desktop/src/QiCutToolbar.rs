//! Native owner-drawn toolbar controls using the workspace charcoal palette.

use windows_sys::Win32::{
    Graphics::Gdi::{
        CreateFontIndirectW, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, FillRect,
        LOGFONTW, PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        TextOutW,
    },
    UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED},
};

pub(super) fn qicut_draw_item(id: u16, item: *const DRAWITEMSTRUCT) -> bool {
    let is_window_control = matches!(
        id,
        super::QICUT_BUTTON_WINDOW_CLOSE
            | super::QICUT_BUTTON_WINDOW_MINIMIZE
            | super::QICUT_BUTTON_WINDOW_MAXIMIZE
    );
    if !(4101..=4118).contains(&id)
        && !(4119..=4128).contains(&id)
        && id != super::QICUT_CONTROL_PREVIEW_PREV_FRAME
        && id != super::QICUT_CONTROL_PREVIEW_NEXT_FRAME
        && id != super::QICUT_CONTROL_PREVIEW_FIT
        && id != super::QICUT_CONTROL_PREVIEW_QUALITY
        && id != super::QICUT_CONTROL_PREVIEW_FULLSCREEN
        && id != super::QICUT_BUTTON_MORE_COMMANDS
        && id != super::QICUT_BUTTON_SHARE
        && id != super::QICUT_BUTTON_UNDO
        && !(super::QICUT_BUTTON_TIMELINE_SELECT..=super::QICUT_BUTTON_TIMELINE_TEXT).contains(&id)
        && !(super::QICUT_TRACK_CONTROL_BASE
            ..super::QICUT_TRACK_CONTROL_BASE + super::QICUT_TRACK_CONTROL_COUNT)
            .contains(&id)
        && !(super::QICUT_MENU_BUTTON_BASE..super::QICUT_MENU_BUTTON_BASE + 7).contains(&id)
        && !is_window_control
        || item.is_null()
    {
        return false;
    }
    // Windows owns the DRAWITEMSTRUCT for the duration of WM_DRAWITEM.
    let item = unsafe { &*item };
    let rect = item.rcItem;
    let pressed = item.itemState & ODS_SELECTED != 0;
    if is_window_control {
        let color = match id {
            super::QICUT_BUTTON_WINDOW_CLOSE => 0x0056_5EFF,
            super::QICUT_BUTTON_WINDOW_MINIMIZE => 0x002E_BFFF,
            _ => 0x004D_CB29,
        };
        unsafe {
            let surface = CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL);
            if !surface.is_null() {
                FillRect(item.hDC, &rect, surface);
                DeleteObject(surface.cast());
            }
            let brush = CreateSolidBrush(color);
            let pen = CreatePen(PS_SOLID, 1, color);
            if !brush.is_null() && !pen.is_null() {
                let previous_brush = SelectObject(item.hDC, brush.cast());
                let previous_pen = SelectObject(item.hDC, pen.cast());
                let diameter = if pressed { 14 } else { 12 };
                let left = rect.left + (rect.right - rect.left - diameter) / 2;
                let top = rect.top + (rect.bottom - rect.top - diameter) / 2;
                Ellipse(item.hDC, left, top, left + diameter, top + diameter);
                SelectObject(item.hDC, previous_pen);
                SelectObject(item.hDC, previous_brush);
            }
            if !brush.is_null() {
                DeleteObject(brush.cast());
            }
            if !pen.is_null() {
                DeleteObject(pen.cast());
            }
        }
        return true;
    }
    let is_menu_button =
        (super::QICUT_MENU_BUTTON_BASE..super::QICUT_MENU_BUTTON_BASE + 7).contains(&id);
    let active_timeline_tool = match id {
        super::QICUT_BUTTON_TIMELINE_SELECT => {
            !super::qicut_editor::qicut_timeline_hand_tool_active()
        }
        super::QICUT_BUTTON_TIMELINE_HAND => super::qicut_editor::qicut_timeline_hand_tool_active(),
        _ => false,
    };
    let accent = id == super::QICUT_BUTTON_EXPORT
        || id == super::QICUT_BUTTON_PLAY_PAUSE
        || active_timeline_tool;
    let background = if pressed {
        super::qicut_workspace_layout::QICUT_ACCENT_PRESSED
    } else if accent {
        super::qicut_workspace_layout::QICUT_ACCENT
    } else if is_menu_button {
        super::qicut_workspace_layout::QICUT_PANEL
    } else {
        0x0024201F
    };
    unsafe {
        let surface = CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL);
        if !surface.is_null() {
            FillRect(item.hDC, &rect, surface);
            DeleteObject(surface.cast());
        }
        if !is_menu_button || pressed {
            let brush = CreateSolidBrush(background);
            let pen = CreatePen(
                PS_SOLID,
                1,
                if accent {
                    background
                } else {
                    super::qicut_workspace_layout::QICUT_BORDER
                },
            );
            if !brush.is_null() && !pen.is_null() {
                let previous_brush = SelectObject(item.hDC, brush.cast());
                let previous_pen = SelectObject(item.hDC, pen.cast());
                let diameter = if id == super::QICUT_BUTTON_PLAY_PAUSE {
                    40
                } else {
                    10
                };
                RoundRect(
                    item.hDC,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    diameter,
                    diameter,
                );
                SelectObject(item.hDC, previous_pen);
                SelectObject(item.hDC, previous_brush);
            }
            if !brush.is_null() {
                DeleteObject(brush.cast());
            }
            if !pen.is_null() {
                DeleteObject(pen.cast());
            }
        }
        let mut font = LOGFONTW {
            lfHeight: -15,
            ..LOGFONTW::default()
        };
        font.lfFaceName[..8].copy_from_slice(&[83, 101, 103, 111, 101, 32, 85, 73]);
        let font = CreateFontIndirectW(&font);
        let old_font = if font.is_null() {
            std::ptr::null_mut()
        } else {
            SelectObject(item.hDC, font.cast())
        };
        let length =
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(item.hwndItem);
        let mut label = vec![0u16; length.max(0) as usize + 1];
        let mut count = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            item.hwndItem,
            label.as_mut_ptr(),
            label.len() as i32,
        );
        let icon = match id {
            super::QICUT_CONTROL_PREVIEW_PREV_FRAME => Some("◀"),
            super::QICUT_CONTROL_PREVIEW_NEXT_FRAME => Some("▶"),
            super::QICUT_CONTROL_PREVIEW_FULLSCREEN => Some("⛶"),
            super::QICUT_BUTTON_TIMELINE_SELECT => Some("↖"),
            super::QICUT_BUTTON_SPLIT => Some("✂"),
            super::QICUT_BUTTON_TIMELINE_HAND => Some("✋"),
            super::QICUT_BUTTON_TIMELINE_TEXT => Some("T"),
            super::QICUT_BUTTON_UNDO => Some("↶"),
            super::QICUT_BUTTON_PLAY_PAUSE => {
                let label_text = String::from_utf16_lossy(&label[..count.max(0) as usize]);
                Some(if label_text == "Pause" { "Ⅱ" } else { "▶" })
            }
            _ => None,
        };
        if let Some(icon) = icon {
            label = icon.encode_utf16().collect();
            count = label.len() as i32;
        }
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(
            item.hDC,
            if item.itemState & ODS_DISABLED != 0 {
                0x00858079
            } else {
                0x00ECE9E6
            },
        );
        // The toolbar uses centered text, with the default UI font selected by Windows.
        let mut extent = windows_sys::Win32::Foundation::SIZE::default();
        windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
            item.hDC,
            label.as_ptr(),
            count,
            &mut extent,
        );
        TextOutW(
            item.hDC,
            rect.left + ((rect.right - rect.left - extent.cx) / 2).max(2),
            rect.top + ((rect.bottom - rect.top - extent.cy) / 2).max(0),
            label.as_ptr(),
            count,
        );
        if !font.is_null() {
            SelectObject(item.hDC, old_font);
            DeleteObject(font.cast());
        }
    }
    true
}

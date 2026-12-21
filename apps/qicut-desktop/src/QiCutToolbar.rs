//! Native owner-drawn toolbar controls using the workspace charcoal palette.

use windows_sys::Win32::{
    Graphics::Gdi::{
        CreateFontIndirectW, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, FillRect,
        GetStockObject, LOGFONTW, LineTo, MoveToEx, NULL_BRUSH, PS_SOLID, RoundRect, SelectObject,
        SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    },
    UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED},
};

unsafe fn qicut_draw_track_control_icon(item: &DRAWITEMSTRUCT, id: u16, label: &str) -> bool {
    let column = (id - super::QICUT_TRACK_CONTROL_BASE) % 5;
    if !matches!(column, 0 | 2) {
        return false;
    }
    let rect = item.rcItem;
    let center_x = (rect.left + rect.right) / 2;
    let center_y = (rect.top + rect.bottom) / 2;
    let color = if matches!(label, "Track hidden" | "Track muted") {
        super::qicut_workspace_layout::QICUT_TEXT_MUTED
    } else {
        super::qicut_workspace_layout::QICUT_TEXT
    };
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        if pen.is_null() {
            return false;
        }
        let previous_pen = SelectObject(item.hDC, pen.cast());
        let previous_brush = SelectObject(item.hDC, GetStockObject(NULL_BRUSH));
        match column {
            0 => {
                if matches!(label, "Track muted" | "Track audio enabled") {
                    let _ = MoveToEx(item.hDC, center_x - 6, center_y - 2, std::ptr::null_mut());
                    let _ = LineTo(item.hDC, center_x - 3, center_y - 2);
                    let _ = LineTo(item.hDC, center_x + 1, center_y - 5);
                    let _ = LineTo(item.hDC, center_x + 1, center_y + 5);
                    let _ = LineTo(item.hDC, center_x - 3, center_y + 2);
                    let _ = LineTo(item.hDC, center_x - 6, center_y + 2);
                    let _ = LineTo(item.hDC, center_x - 6, center_y - 2);
                    if label == "Track muted" {
                        let _ =
                            MoveToEx(item.hDC, center_x + 3, center_y + 5, std::ptr::null_mut());
                        let _ = LineTo(item.hDC, center_x + 7, center_y - 5);
                    } else {
                        let _ =
                            MoveToEx(item.hDC, center_x + 3, center_y - 3, std::ptr::null_mut());
                        let _ = LineTo(item.hDC, center_x + 5, center_y - 1);
                        let _ = LineTo(item.hDC, center_x + 5, center_y + 1);
                        let _ = LineTo(item.hDC, center_x + 3, center_y + 3);
                    }
                } else {
                    let _ = MoveToEx(item.hDC, center_x - 6, center_y, std::ptr::null_mut());
                    let _ = LineTo(item.hDC, center_x - 2, center_y - 4);
                    let _ = LineTo(item.hDC, center_x + 2, center_y - 4);
                    let _ = LineTo(item.hDC, center_x + 6, center_y);
                    let _ = LineTo(item.hDC, center_x + 2, center_y + 4);
                    let _ = LineTo(item.hDC, center_x - 2, center_y + 4);
                    let _ = LineTo(item.hDC, center_x - 6, center_y);
                    if label == "Track hidden" {
                        let _ =
                            MoveToEx(item.hDC, center_x - 5, center_y + 5, std::ptr::null_mut());
                        let _ = LineTo(item.hDC, center_x + 5, center_y - 5);
                    } else {
                        let pupil = CreateSolidBrush(color);
                        if !pupil.is_null() {
                            let previous = SelectObject(item.hDC, pupil.cast());
                            Ellipse(
                                item.hDC,
                                center_x - 2,
                                center_y - 2,
                                center_x + 2,
                                center_y + 2,
                            );
                            SelectObject(item.hDC, previous);
                            DeleteObject(pupil.cast());
                        }
                    }
                }
            }
            2 => {
                let unlocked = label != "Track locked";
                let _ = MoveToEx(item.hDC, center_x - 3, center_y - 1, std::ptr::null_mut());
                let _ = LineTo(item.hDC, center_x - 3, center_y - 4);
                let _ = LineTo(item.hDC, center_x - 2, center_y - 5);
                let _ = LineTo(item.hDC, center_x + 2, center_y - 5);
                let _ = LineTo(item.hDC, center_x + 3, center_y - 4);
                if !unlocked {
                    let _ = LineTo(item.hDC, center_x + 3, center_y - 1);
                }
                RoundRect(
                    item.hDC,
                    center_x - 5,
                    center_y - 1,
                    center_x + 5,
                    center_y + 7,
                    2,
                    2,
                );
                let keyhole = CreateSolidBrush(color);
                if !keyhole.is_null() {
                    let previous = SelectObject(item.hDC, keyhole.cast());
                    Ellipse(
                        item.hDC,
                        center_x - 1,
                        center_y + 1,
                        center_x + 2,
                        center_y + 4,
                    );
                    SelectObject(item.hDC, previous);
                    DeleteObject(keyhole.cast());
                }
            }
            4 => {
                let dots = CreateSolidBrush(color);
                if !dots.is_null() {
                    let previous = SelectObject(item.hDC, dots.cast());
                    for x in [center_x - 4, center_x, center_x + 4] {
                        Ellipse(item.hDC, x - 1, center_y - 1, x + 2, center_y + 2);
                    }
                    SelectObject(item.hDC, previous);
                    DeleteObject(dots.cast());
                }
            }
            _ => {}
        }
        SelectObject(item.hDC, previous_brush);
        SelectObject(item.hDC, previous_pen);
        DeleteObject(pen.cast());
    }
    true
}

unsafe fn qicut_draw_upload_icon(
    item: &DRAWITEMSTRUCT,
    center_x: i32,
    center_y: i32,
    color: u32,
    compact: bool,
) {
    let pen = unsafe { CreatePen(PS_SOLID, 2, color) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let previous_pen = SelectObject(item.hDC, pen.cast());
        let previous_brush = SelectObject(item.hDC, GetStockObject(NULL_BRUSH));
        let arrow_top = center_y - 7;
        let tray_half_width = if compact { 6 } else { 7 };

        let _ = MoveToEx(item.hDC, center_x, center_y + 1, std::ptr::null_mut());
        let _ = LineTo(item.hDC, center_x, arrow_top);
        let _ = MoveToEx(item.hDC, center_x - 4, center_y - 3, std::ptr::null_mut());
        let _ = LineTo(item.hDC, center_x, arrow_top);
        let _ = LineTo(item.hDC, center_x + 4, center_y - 3);
        let _ = MoveToEx(
            item.hDC,
            center_x - tray_half_width,
            center_y + 2,
            std::ptr::null_mut(),
        );
        let _ = LineTo(item.hDC, center_x - tray_half_width, center_y + 7);
        let _ = LineTo(item.hDC, center_x + tray_half_width, center_y + 7);
        let _ = LineTo(item.hDC, center_x + tray_half_width, center_y + 2);

        SelectObject(item.hDC, previous_brush);
        SelectObject(item.hDC, previous_pen);
        DeleteObject(pen.cast());
    }
}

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
        && !super::QICUT_OWNER_DRAW_CAPTION_BUTTONS.contains(&id)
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
    let caption_editor_active = (id == super::QICUT_CONTROL_CAPTION_VISUAL_TOGGLE
        && super::QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(std::sync::atomic::Ordering::Relaxed))
        || (id == super::QICUT_CONTROL_CAPTION_STYLES_TOGGLE
            && super::QICUT_CAPTION_STYLE_EDITOR_OPEN.load(std::sync::atomic::Ordering::Relaxed));
    let accent = id == super::QICUT_BUTTON_EXPORT
        || id == super::QICUT_BUTTON_PLAY_PAUSE
        || id == super::QICUT_CONTROL_CAPTION_NEW
        || id == super::QICUT_CONTROL_CAPTION_VISUAL_APPLY
        || caption_editor_active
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
        let is_track_control = (super::QICUT_TRACK_CONTROL_BASE
            ..super::QICUT_TRACK_CONTROL_BASE + super::QICUT_TRACK_CONTROL_COUNT)
            .contains(&id);
        if is_track_control {
            let length =
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(item.hwndItem);
            let mut label = vec![0u16; length.max(0) as usize + 1];
            let count = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                item.hwndItem,
                label.as_mut_ptr(),
                label.len() as i32,
            );
            let label = String::from_utf16_lossy(&label[..count.max(0) as usize]);
            if qicut_draw_track_control_icon(item, id, &label) {
                return true;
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
        let text_color = if item.itemState & ODS_DISABLED != 0 {
            0x00858079
        } else {
            0x00ECE9E6
        };
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, text_color);
        // The toolbar uses centered text, with the default UI font selected by Windows.
        let mut extent = windows_sys::Win32::Foundation::SIZE::default();
        windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
            item.hDC,
            label.as_ptr(),
            count,
            &mut extent,
        );
        let icon_button = matches!(id, super::QICUT_BUTTON_SHARE | super::QICUT_BUTTON_EXPORT);
        let text_x = if icon_button {
            let group_width = 16 + 8 + extent.cx;
            let group_left = rect.left + ((rect.right - rect.left - group_width) / 2).max(6);
            qicut_draw_upload_icon(
                item,
                group_left + 8,
                (rect.top + rect.bottom) / 2,
                text_color,
                id == super::QICUT_BUTTON_SHARE,
            );
            group_left + 24
        } else {
            rect.left + ((rect.right - rect.left - extent.cx) / 2).max(2)
        };
        TextOutW(
            item.hDC,
            text_x,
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

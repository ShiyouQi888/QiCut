//! Native owner-drawn toolbar controls using the workspace charcoal palette.

use windows_sys::Win32::{
    Graphics::Gdi::{
        CreateFontIndirectW, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, FillRect,
        GetStockObject, LOGFONTW, LineTo, MoveToEx, NULL_BRUSH, PS_SOLID, RoundRect, SelectObject,
        SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    },
    UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_HOTLIGHT, ODS_SELECTED},
};

/// Draw compact toolbar glyphs with a consistent two-pixel stroke.
unsafe fn qicut_draw_transport_glyph(item: &DRAWITEMSTRUCT, id: u16, color: u32) -> bool {
    let paths: &[&[(i32, i32)]] = match id {
        id if id == super::QICUT_BUTTON_TIMELINE_SELECT => &[&[
            (-6, -7),
            (-3, 6),
            (0, 2),
            (4, 7),
            (6, 5),
            (2, 0),
            (7, -1),
            (-6, -7),
        ]],
        id if id == super::QICUT_BUTTON_SPLIT => &[
            &[(-2, -2), (6, 6)],
            &[(-2, 2), (6, -6)],
            &[
                (-5, -5),
                (-2, -5),
                (-1, -3),
                (-3, -1),
                (-5, -1),
                (-7, -3),
                (-5, -5),
            ],
            &[
                (-5, 1),
                (-3, 1),
                (-1, 3),
                (-2, 5),
                (-5, 5),
                (-7, 3),
                (-5, 1),
            ],
        ],
        id if id == super::QICUT_BUTTON_TIMELINE_HAND => &[&[
            (-6, 0),
            (-4, 0),
            (-2, 3),
            (-2, -6),
            (0, -7),
            (1, -6),
            (1, -2),
            (2, -5),
            (4, -5),
            (4, -2),
            (6, -3),
            (7, -1),
            (6, 4),
            (3, 7),
            (-2, 7),
            (-6, 2),
            (-6, 0),
        ]],
        id if id == super::QICUT_BUTTON_TIMELINE_TEXT => {
            &[&[(-6, -6), (6, -6)], &[(0, -6), (0, 6)], &[(-3, 6), (3, 6)]]
        }
        id if id == super::QICUT_BUTTON_UNDO => &[
            &[(-6, -1), (1, -1), (5, 1), (6, 5)],
            &[(-2, -5), (-6, -1), (-2, 3)],
        ],
        id if id == super::QICUT_CONTROL_PREVIEW_PREV_FRAME => {
            &[&[(-5, -6), (-5, 6)], &[(5, -6), (-2, 0), (5, 6), (5, -6)]]
        }
        id if id == super::QICUT_CONTROL_PREVIEW_NEXT_FRAME => {
            &[&[(5, -6), (5, 6)], &[(-5, -6), (2, 0), (-5, 6), (-5, -6)]]
        }
        id if id == super::QICUT_CONTROL_PREVIEW_FULLSCREEN => &[
            &[(-2, -6), (-6, -6), (-6, -2)],
            &[(2, -6), (6, -6), (6, -2)],
            &[(-6, 2), (-6, 6), (-2, 6)],
            &[(6, 2), (6, 6), (2, 6)],
        ],
        _ => return false,
    };
    let x = (item.rcItem.left + item.rcItem.right) / 2;
    let y = (item.rcItem.top + item.rcItem.bottom) / 2;
    if super::qicut_d2d::qicut_d2d_draw_stroke_paths(
        item.hDC,
        x as f32,
        y as f32,
        item.rcItem,
        paths,
        color,
        1.75,
    ) {
        return true;
    }
    unsafe {
        let pen = CreatePen(PS_SOLID, 2, color);
        if pen.is_null() {
            return false;
        }
        let previous = SelectObject(item.hDC, pen.cast());
        for path in paths {
            let (first, rest) = path.split_first().unwrap();
            MoveToEx(item.hDC, x + first.0, y + first.1, std::ptr::null_mut());
            for &(dx, dy) in rest {
                LineTo(item.hDC, x + dx, y + dy);
            }
        }
        SelectObject(item.hDC, previous);
        DeleteObject(pen.cast());
    }
    true
}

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
    use super::qicut_workspace_layout::{
        QICUT_ACCENT, QICUT_ACCENT_PRESSED, QICUT_BORDER, QICUT_CONTROL, QICUT_CONTROL_DISABLED,
        QICUT_CONTROL_HOVER, QICUT_CONTROL_RADIUS, QICUT_FOCUS, QICUT_ON_ACCENT, QICUT_PANEL,
    };
    let disabled = item.itemState & ODS_DISABLED != 0;
    let hot = item.itemState & ODS_HOTLIGHT != 0;
    let background = if disabled {
        QICUT_CONTROL_DISABLED
    } else if pressed {
        if accent {
            QICUT_ACCENT_PRESSED
        } else {
            QICUT_BORDER
        }
    } else if accent {
        QICUT_ACCENT
    } else if is_menu_button {
        QICUT_PANEL
    } else if hot {
        QICUT_CONTROL_HOVER
    } else {
        QICUT_CONTROL
    };
    unsafe {
        let surface = CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL);
        if !surface.is_null() {
            FillRect(item.hDC, &rect, surface);
            DeleteObject(surface.cast());
        }
        if !is_menu_button || pressed {
            let brush = CreateSolidBrush(background);
            let pen = CreatePen(PS_SOLID, 1, if accent { background } else { QICUT_BORDER });
            if !brush.is_null() && !pen.is_null() {
                let previous_brush = SelectObject(item.hDC, brush.cast());
                let previous_pen = SelectObject(item.hDC, pen.cast());
                let diameter = if id == super::QICUT_BUTTON_PLAY_PAUSE {
                    40
                } else {
                    QICUT_CONTROL_RADIUS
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
        if item.itemState & ODS_FOCUS != 0 && !disabled {
            let focus = windows_sys::Win32::Foundation::RECT {
                left: rect.left + 3,
                top: rect.top + 3,
                right: rect.right - 3,
                bottom: rect.bottom - 3,
            };
            let pen = CreatePen(PS_SOLID, 1, QICUT_FOCUS);
            if !pen.is_null() {
                let old_pen = SelectObject(item.hDC, pen.cast());
                let old_brush = SelectObject(item.hDC, GetStockObject(NULL_BRUSH));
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
        let glyph_color = if disabled {
            super::qicut_workspace_layout::QICUT_TEXT_MUTED
        } else if accent && !is_menu_button {
            QICUT_ON_ACCENT
        } else {
            super::qicut_workspace_layout::QICUT_TEXT
        };
        if qicut_draw_transport_glyph(item, id, glyph_color) {
            return true;
        }
        let mut font = LOGFONTW {
            lfHeight: -15,
            ..LOGFONTW::default()
        };
        let face: Vec<u16> = "Microsoft YaHei UI".encode_utf16().collect();
        font.lfFaceName[..face.len()].copy_from_slice(&face);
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
                Some(if label_text == "Pause" || label_text == "暂停" {
                    "Ⅱ"
                } else {
                    "▶"
                })
            }
            _ => None,
        };
        if let Some(icon) = icon {
            label = icon.encode_utf16().collect();
            count = label.len() as i32;
        }
        let text_color = if item.itemState & ODS_DISABLED != 0 {
            0x00858079
        } else if accent && !is_menu_button {
            QICUT_ON_ACCENT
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

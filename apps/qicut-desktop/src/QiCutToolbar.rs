//! Native owner-drawn toolbar controls using the workspace charcoal palette.

use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        CreateSolidBrush, DeleteObject, FillRect, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    },
    UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED},
};

pub(super) fn qicut_draw_item(id: u16, item: *const DRAWITEMSTRUCT) -> bool {
    if !(4101..=4114).contains(&id)
        && !(4119..=4126).contains(&id)
        && id != super::QICUT_BUTTON_MORE_COMMANDS
        || item.is_null()
    {
        return false;
    }
    // Windows owns the DRAWITEMSTRUCT for the duration of WM_DRAWITEM.
    let item = unsafe { &*item };
    let rect = item.rcItem;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let accent = id == super::QICUT_BUTTON_EXPORT || id == super::QICUT_BUTTON_PLAY_PAUSE;
    let background = if pressed {
        0x00A28AFF
    } else if accent {
        0x00FF706B
    } else {
        0x00282624
    };
    unsafe {
        let brush = CreateSolidBrush(background);
        if !brush.is_null() {
            FillRect(item.hDC, &rect, brush);
            DeleteObject(brush.cast());
        }
        let length =
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(item.hwndItem);
        let mut label = vec![0u16; length.max(0) as usize + 1];
        let count = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            item.hwndItem,
            label.as_mut_ptr(),
            label.len() as i32,
        );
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
        if accent {
            let line = RECT {
                left: rect.left,
                top: rect.bottom - 2,
                right: rect.right,
                bottom: rect.bottom,
            };
            let brush = CreateSolidBrush(0x00FF8F79);
            if !brush.is_null() {
                FillRect(item.hDC, &line, brush);
                DeleteObject(brush.cast());
            }
        }
    }
    true
}

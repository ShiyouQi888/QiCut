//! Hit testing for QiCut's native custom-chrome editor window.

use windows_sys::Win32::{
    Foundation::LRESULT,
    UI::WindowsAndMessaging::{
        HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    },
};

pub(super) const QICUT_CHROME_HEIGHT: i32 = 46;
const QICUT_RESIZE_BORDER: i32 = 8;

pub(super) fn qicut_is_chrome_drag_point(y: i32) -> bool {
    (0..QICUT_CHROME_HEIGHT).contains(&y)
}

pub(super) fn qicut_resize_hit_test(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    maximized: bool,
) -> Option<LRESULT> {
    if maximized || width <= 0 || height <= 0 {
        return None;
    }

    let left = x < QICUT_RESIZE_BORDER;
    let right = x >= width - QICUT_RESIZE_BORDER;
    let top = y < QICUT_RESIZE_BORDER;
    let bottom = y >= height - QICUT_RESIZE_BORDER;

    let hit = match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, _, _, _) => HTLEFT,
        (_, true, _, _) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (_, _, _, true) => HTBOTTOM,
        _ => return None,
    };

    Some(hit as LRESULT)
}

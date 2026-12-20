//! Responsive geometry for QiCut's native no-project launcher.

use std::path::Path;

use windows_sys::Win32::Foundation::RECT;

const QICUT_PROJECT_HUB_CONTENT_MAX_WIDTH: i32 = 1_040;
const QICUT_PROJECT_HUB_HEADER_HEIGHT: i32 = 46;
const QICUT_PROJECT_HUB_ACTION_TOP: i32 = 256;
const QICUT_PROJECT_HUB_ACTION_WIDTH: i32 = 184;
const QICUT_PROJECT_HUB_ACTION_GAP: i32 = 20;
pub(super) const QICUT_PROJECT_HUB_RECENT_TOP: i32 = 404;
const QICUT_PROJECT_HUB_CARD_HEIGHT: i32 = 76;
const QICUT_PROJECT_HUB_CARD_GAP: i32 = 12;

pub(super) fn qicut_project_hub_display_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    if let Some(unc_path) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc_path}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
    }
}

pub(super) fn qicut_project_hub_content_bounds(width: i32, height: i32) -> RECT {
    let (left, right) = qicut_project_hub_content_horizontal_bounds(width);
    RECT {
        left,
        top: QICUT_PROJECT_HUB_HEADER_HEIGHT + 58,
        right,
        bottom: (height - 36).max(QICUT_PROJECT_HUB_HEADER_HEIGHT + 100),
    }
}

fn qicut_project_hub_content_horizontal_bounds(width: i32) -> (i32, i32) {
    let side = if width >= QICUT_PROJECT_HUB_CONTENT_MAX_WIDTH + 96 {
        (width - QICUT_PROJECT_HUB_CONTENT_MAX_WIDTH) / 2
    } else {
        32.min(width / 8)
    };
    (side, (width - side).max(side))
}

pub(super) fn qicut_project_hub_action_bounds(width: i32, create: bool) -> RECT {
    let total_width = QICUT_PROJECT_HUB_ACTION_WIDTH * 2 + QICUT_PROJECT_HUB_ACTION_GAP;
    let left = (width - total_width) / 2;
    let button_left = if create {
        left
    } else {
        left + QICUT_PROJECT_HUB_ACTION_WIDTH + QICUT_PROJECT_HUB_ACTION_GAP
    };
    RECT {
        left: button_left,
        top: QICUT_PROJECT_HUB_ACTION_TOP,
        right: button_left + QICUT_PROJECT_HUB_ACTION_WIDTH,
        bottom: QICUT_PROJECT_HUB_ACTION_TOP + 44,
    }
}

pub(super) fn qicut_project_hub_recent_count(width: i32, height: i32, available: usize) -> usize {
    let columns = qicut_project_hub_recent_columns(width);
    let row_height = QICUT_PROJECT_HUB_CARD_HEIGHT + QICUT_PROJECT_HUB_CARD_GAP;
    let available_height = (height - QICUT_PROJECT_HUB_RECENT_TOP - 42).max(0);
    let rows = (available_height / row_height).max(0) as usize;
    available.min(rows.saturating_mul(columns))
}

pub(super) fn qicut_project_hub_recent_columns(width: i32) -> usize {
    if width >= 820 { 2 } else { 1 }
}

pub(super) fn qicut_project_hub_recent_scroll_rows(
    width: i32,
    height: i32,
    available: usize,
    current: usize,
    delta: isize,
) -> usize {
    let columns = qicut_project_hub_recent_columns(width);
    let visible_count = qicut_project_hub_recent_count(width, height, available);
    let visible_rows = visible_count.div_ceil(columns);
    let total_rows = available.div_ceil(columns);
    let maximum = total_rows.saturating_sub(visible_rows);
    let requested = if delta < 0 {
        current.saturating_sub(delta.unsigned_abs())
    } else {
        current.saturating_add(delta as usize)
    };
    requested.min(maximum)
}

pub(super) fn qicut_project_hub_recent_bounds(width: i32, index: usize) -> RECT {
    let (content_left, content_right) = qicut_project_hub_content_horizontal_bounds(width);
    let columns = qicut_project_hub_recent_columns(width);
    let gap = QICUT_PROJECT_HUB_CARD_GAP;
    let card_width =
        ((content_right - content_left - gap * (columns as i32 - 1)) / columns as i32).max(1);
    let column = index % columns;
    let row = index / columns;
    let left = content_left + column as i32 * (card_width + gap);
    let top = QICUT_PROJECT_HUB_RECENT_TOP + row as i32 * (QICUT_PROJECT_HUB_CARD_HEIGHT + gap);
    RECT {
        left,
        top,
        right: left + card_width,
        bottom: top + QICUT_PROJECT_HUB_CARD_HEIGHT,
    }
}

pub(super) fn qicut_project_hub_recent_index_at(
    width: i32,
    height: i32,
    available: usize,
    x: i32,
    y: i32,
) -> Option<usize> {
    (0..qicut_project_hub_recent_count(width, height, available)).find(|index| {
        let bounds = qicut_project_hub_recent_bounds(width, *index);
        (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
    })
}

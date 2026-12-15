use qicut_project::{QiCutCanvasBoard, QiCutCanvasNode, QiCutCanvasNodeKind};
use windows_sys::Win32::Foundation::RECT;

use super::qicut_editor::{self, QICUT_CANVAS_ORIGIN_X, QICUT_CANVAS_ORIGIN_Y, QiCutDesktopState};

const QICUT_CANVAS_MIN_ZOOM_PERCENT: u16 = 10;
const QICUT_CANVAS_MAX_ZOOM_PERCENT: u16 = 400;
const QICUT_CANVAS_MAX_PAN_PX: i64 = 10_000_000;
const QICUT_CANVAS_WHEEL_DELTA: i32 = 120;
const QICUT_CANVAS_PAN_STEP_PX: i32 = 64;
const QICUT_CANVAS_MINIMAP_WIDTH_PX: i32 = 188;
const QICUT_CANVAS_MINIMAP_HEIGHT_PX: i32 = 140;
const QICUT_CANVAS_OUTLINE_WIDTH_PX: i32 = 280;
const QICUT_CANVAS_OUTLINE_ROW_HEIGHT_PX: i32 = 46;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCanvasResizeAnchor {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCanvasNodeResizeDrag {
    pub(super) board_id: String,
    pub(super) node_id: String,
    pub(super) anchor: QiCutCanvasResizeAnchor,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) zoom: f64,
    pub(super) original_node: QiCutCanvasNode,
    pub(super) project_revision: u64,
    pub(super) aspect_ratio: Option<f64>,
}

pub(super) fn qicut_canvas_resize_handle_points(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    is_group: bool,
) -> Vec<(QiCutCanvasResizeAnchor, f64, f64)> {
    let right = left + width;
    let bottom = top + height;
    let center_x = left + width / 2.0;
    let center_y = top + height / 2.0;
    let mut points = vec![(QiCutCanvasResizeAnchor::BottomRight, right, bottom)];
    if is_group {
        points = vec![
            (QiCutCanvasResizeAnchor::TopLeft, left, top),
            (QiCutCanvasResizeAnchor::Top, center_x, top),
            (QiCutCanvasResizeAnchor::TopRight, right, top),
            (QiCutCanvasResizeAnchor::Right, right, center_y),
            (QiCutCanvasResizeAnchor::BottomRight, right, bottom),
            (QiCutCanvasResizeAnchor::Bottom, center_x, bottom),
            (QiCutCanvasResizeAnchor::BottomLeft, left, bottom),
            (QiCutCanvasResizeAnchor::Left, left, center_y),
        ];
    }
    points
}

pub(super) fn qicut_canvas_resize_anchor_at(
    bounds: (f64, f64, f64, f64),
    is_group: bool,
    pointer: (f64, f64),
    tolerance: f64,
) -> Option<QiCutCanvasResizeAnchor> {
    let (left, top, width, height) = bounds;
    let (pointer_x, pointer_y) = pointer;
    let tolerance_squared = tolerance * tolerance;
    qicut_canvas_resize_handle_points(left, top, width, height, is_group)
        .into_iter()
        .find_map(|(anchor, x, y)| {
            let delta_x = pointer_x - x;
            let delta_y = pointer_y - y;
            (delta_x * delta_x + delta_y * delta_y <= tolerance_squared).then_some(anchor)
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutCanvasOutlineCategory {
    Note,
    Media,
    Group,
    Generate,
    Cut,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutCanvasOutlineLayout {
    pub(super) panel: RECT,
    pub(super) close_button: RECT,
    pub(super) search: RECT,
    pub(super) filters: [RECT; 6],
    pub(super) filter_indices: [usize; 6],
    pub(super) list: RECT,
    pub(super) row_height: i32,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutCanvasMinimapLayout {
    pub(super) panel: RECT,
    pub(super) map: RECT,
    pub(super) world_left: f64,
    pub(super) world_top: f64,
    pub(super) world_right: f64,
    pub(super) world_bottom: f64,
    pub(super) view_world_left: f64,
    pub(super) view_world_top: f64,
    pub(super) view_world_right: f64,
    pub(super) view_world_bottom: f64,
}

fn qicut_canvas_view_world_bounds(
    state: &QiCutDesktopState,
    client_width: i32,
    client_height: i32,
) -> (f64, f64, f64, f64) {
    let view_left = 220.0;
    let view_top = 84.0;
    let view_right = f64::from((client_width - 280).max(400));
    let view_bottom = f64::from((client_height - 24).max(100));
    let zoom = qicut_canvas_zoom_factor(state);
    let origin_x = f64::from(QICUT_CANVAS_ORIGIN_X + state.canvas_pan_x);
    let origin_y = f64::from(QICUT_CANVAS_ORIGIN_Y + state.canvas_pan_y);
    (
        (view_left - origin_x) / zoom,
        (view_top - origin_y) / zoom,
        (view_right - origin_x) / zoom,
        (view_bottom - origin_y) / zoom,
    )
}

fn qicut_canvas_rect_contains(rect: RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

pub(super) fn qicut_canvas_zoom_factor(state: &QiCutDesktopState) -> f64 {
    f64::from(
        state
            .canvas_zoom_percent
            .unwrap_or(100)
            .clamp(QICUT_CANVAS_MIN_ZOOM_PERCENT, QICUT_CANVAS_MAX_ZOOM_PERCENT),
    ) / 100.0
}

fn qicut_set_canvas_zoom_locked(
    state: &mut QiCutDesktopState,
    zoom_percent: u16,
    anchor_x: i32,
    anchor_y: i32,
) -> Result<(), String> {
    if !state.canvas_panel_open {
        return Err("Open the Canvas workspace before changing its zoom".to_owned());
    }
    if state.canvas_drag.is_some() || state.canvas_node_resize_drag.is_some() {
        return Err("Finish the Canvas node drag before changing zoom".to_owned());
    }
    let old_zoom = qicut_canvas_zoom_factor(state);
    let zoom_percent =
        zoom_percent.clamp(QICUT_CANVAS_MIN_ZOOM_PERCENT, QICUT_CANVAS_MAX_ZOOM_PERCENT);
    let new_zoom = f64::from(zoom_percent) / 100.0;
    if (new_zoom - old_zoom).abs() < f64::EPSILON {
        return Ok(());
    }
    let world_x = f64::from(anchor_x - QICUT_CANVAS_ORIGIN_X - state.canvas_pan_x) / old_zoom;
    let world_y = f64::from(anchor_y - QICUT_CANVAS_ORIGIN_Y - state.canvas_pan_y) / old_zoom;
    state.canvas_pan_x = (f64::from(anchor_x - QICUT_CANVAS_ORIGIN_X) - world_x * new_zoom)
        .round()
        .clamp(
            -(QICUT_CANVAS_MAX_PAN_PX as f64),
            QICUT_CANVAS_MAX_PAN_PX as f64,
        ) as i32;
    state.canvas_pan_y = (f64::from(anchor_y - QICUT_CANVAS_ORIGIN_Y) - world_y * new_zoom)
        .round()
        .clamp(
            -(QICUT_CANVAS_MAX_PAN_PX as f64),
            QICUT_CANVAS_MAX_PAN_PX as f64,
        ) as i32;
    state.canvas_zoom_percent = Some(zoom_percent);
    Ok(())
}

pub(super) fn qicut_canvas_zoom_percent() -> u16 {
    qicut_editor::qicut_lock_state()
        .map(|state| {
            state
                .canvas_zoom_percent
                .unwrap_or(100)
                .clamp(QICUT_CANVAS_MIN_ZOOM_PERCENT, QICUT_CANVAS_MAX_ZOOM_PERCENT)
        })
        .unwrap_or(100)
}

pub(super) fn qicut_set_canvas_zoom_at(
    zoom_percent: u16,
    anchor_x: i32,
    anchor_y: i32,
) -> Result<(), String> {
    let mut state = qicut_editor::qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    qicut_set_canvas_zoom_locked(&mut state, zoom_percent, anchor_x, anchor_y)
}

pub(super) fn qicut_zoom_canvas_wheel(delta: i32, anchor_x: i32, anchor_y: i32) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if !state.canvas_panel_open
        || state.canvas_drag.is_some()
        || state.canvas_node_resize_drag.is_some()
    {
        return;
    }
    let accumulated_delta = state.canvas_zoom_wheel_remainder.saturating_add(delta);
    let steps = accumulated_delta / QICUT_CANVAS_WHEEL_DELTA;
    state.canvas_zoom_wheel_remainder = accumulated_delta % QICUT_CANVAS_WHEEL_DELTA;
    if steps == 0 {
        return;
    }
    let factor = 1.2_f64.powi(steps.clamp(-32, 32));
    let zoom_percent = (f64::from(state.canvas_zoom_percent.unwrap_or(100)) * factor)
        .round()
        .clamp(
            f64::from(QICUT_CANVAS_MIN_ZOOM_PERCENT),
            f64::from(QICUT_CANVAS_MAX_ZOOM_PERCENT),
        ) as u16;
    let _ = qicut_set_canvas_zoom_locked(&mut state, zoom_percent, anchor_x, anchor_y);
}

pub(super) fn qicut_canvas_screen_to_position(screen_x: i32, screen_y: i32) -> Option<(f64, f64)> {
    let state = qicut_editor::qicut_lock_state()?;
    if !state.canvas_panel_open {
        return None;
    }
    let zoom = qicut_canvas_zoom_factor(&state);
    Some((
        f64::from(screen_x - QICUT_CANVAS_ORIGIN_X - state.canvas_pan_x) / zoom,
        f64::from(screen_y - QICUT_CANVAS_ORIGIN_Y - state.canvas_pan_y) / zoom,
    ))
}

pub(super) fn qicut_canvas_viewport_center(client_width: i32, client_height: i32) -> (i32, i32) {
    let view_left = 220;
    let view_top = 84;
    let view_right = (client_width - 280).max(400);
    let view_bottom = (client_height - 24).max(100);
    ((view_left + view_right) / 2, (view_top + view_bottom) / 2)
}

pub(super) fn qicut_canvas_view_control_rects(content: RECT) -> Option<[RECT; 3]> {
    const OUTLINE_BUTTON_WIDTH: i32 = 70;
    const MAP_BUTTON_WIDTH: i32 = 58;
    const WIRES_BUTTON_WIDTH: i32 = 66;
    const BUTTON_HEIGHT: i32 = 26;
    const GAP: i32 = 6;
    const RIGHT_MARGIN: i32 = 12;
    let wires_right = content.right.checked_sub(RIGHT_MARGIN)?;
    let wires_left = wires_right.checked_sub(WIRES_BUTTON_WIDTH)?;
    let map_right = wires_left.checked_sub(GAP)?;
    let map_left = map_right.checked_sub(MAP_BUTTON_WIDTH)?;
    let outline_right = map_left.checked_sub(GAP)?;
    let outline_left = outline_right.checked_sub(OUTLINE_BUTTON_WIDTH)?;
    if outline_left < content.left + 24 {
        return None;
    }
    let top = content.bottom.checked_sub(BUTTON_HEIGHT + 9)?;
    let bottom = top.checked_add(BUTTON_HEIGHT)?;
    Some([
        RECT {
            left: outline_left,
            top,
            right: outline_right,
            bottom,
        },
        RECT {
            left: map_left,
            top,
            right: map_right,
            bottom,
        },
        RECT {
            left: wires_left,
            top,
            right: wires_right,
            bottom,
        },
    ])
}

pub(super) fn qicut_canvas_outline_layout(
    state: &QiCutDesktopState,
    content: RECT,
) -> Option<QiCutCanvasOutlineLayout> {
    if !state.canvas_outline_visible {
        return None;
    }
    let board = qicut_canvas_outline_board(state)?;
    let right = content.right.checked_sub(12)?;
    let left = right.checked_sub(QICUT_CANVAS_OUTLINE_WIDTH_PX)?;
    let top = content.top.checked_add(8)?;
    let bottom = content.bottom.checked_sub(52)?;
    if left < content.left + 80 || bottom - top < 190 {
        return None;
    }
    let panel = RECT {
        left,
        top,
        right,
        bottom,
    };
    let close_button = RECT {
        left: right - 31,
        top: top + 7,
        right: right - 9,
        bottom: top + 29,
    };
    let search = RECT {
        left: left + 8,
        top: top + 35,
        right: right - 8,
        bottom: top + 62,
    };
    let filter_width = 82;
    let filter_height = 20;
    let mut present = [true, false, false, false, false, false];
    for node in &board.nodes {
        present[qicut_canvas_outline_category_index(qicut_canvas_outline_category(node))] = true;
    }
    let mut filters = [RECT::default(); 6];
    let mut filter_indices = [0_usize; 6];
    let mut slot = 0_usize;
    for (index, is_present) in present.into_iter().enumerate() {
        if !is_present {
            continue;
        }
        let column = slot % 3;
        let row = slot / 3;
        let filter_left = left + 8 + column as i32 * 86;
        let filter_top = top + 68 + row as i32 * 24;
        filters[slot] = RECT {
            left: filter_left,
            top: filter_top,
            right: filter_left + filter_width,
            bottom: filter_top + filter_height,
        };
        filter_indices[slot] = index;
        slot += 1;
    }
    let list_top = top + 118;
    let list = RECT {
        left: left + 6,
        top: list_top,
        right: right - 6,
        bottom: bottom - 28,
    };
    if list.bottom - list.top < QICUT_CANVAS_OUTLINE_ROW_HEIGHT_PX {
        return None;
    }
    Some(QiCutCanvasOutlineLayout {
        panel,
        close_button,
        search,
        filters,
        filter_indices,
        list,
        row_height: QICUT_CANVAS_OUTLINE_ROW_HEIGHT_PX,
    })
}

fn qicut_canvas_outline_board(state: &QiCutDesktopState) -> Option<&QiCutCanvasBoard> {
    state
        .project
        .as_ref()?
        .canvases
        .iter()
        .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
}

fn qicut_canvas_outline_category(node: &QiCutCanvasNode) -> QiCutCanvasOutlineCategory {
    match &node.kind {
        QiCutCanvasNodeKind::Note { .. } => QiCutCanvasOutlineCategory::Note,
        QiCutCanvasNodeKind::Asset { .. } => QiCutCanvasOutlineCategory::Media,
        QiCutCanvasNodeKind::Group { .. } => QiCutCanvasOutlineCategory::Group,
        QiCutCanvasNodeKind::Generation { .. } => QiCutCanvasOutlineCategory::Generate,
        QiCutCanvasNodeKind::Cut => QiCutCanvasOutlineCategory::Cut,
    }
}

fn qicut_canvas_outline_category_index(category: QiCutCanvasOutlineCategory) -> usize {
    match category {
        QiCutCanvasOutlineCategory::Note => 1,
        QiCutCanvasOutlineCategory::Media => 2,
        QiCutCanvasOutlineCategory::Group => 3,
        QiCutCanvasOutlineCategory::Generate => 4,
        QiCutCanvasOutlineCategory::Cut => 5,
    }
}

pub(super) fn qicut_canvas_outline_rows<'a>(
    state: &'a QiCutDesktopState,
    board: &'a QiCutCanvasBoard,
) -> Vec<&'a QiCutCanvasNode> {
    let query = state.canvas_outline_query.trim().to_lowercase();
    let active_filter = qicut_canvas_outline_effective_filter(state, board);
    board
        .nodes
        .iter()
        .filter(|node| {
            active_filter.is_none_or(|category| qicut_canvas_outline_category(node) == category)
        })
        .filter(|node| {
            if query.is_empty() {
                return true;
            }
            let (kind, title, detail) = super::qicut_paint::qicut_canvas_node_labels(state, node);
            title.to_lowercase().contains(&query)
                || kind.to_lowercase().contains(&query)
                || detail.to_lowercase().contains(&query)
        })
        .collect()
}

pub(super) fn qicut_canvas_outline_effective_filter(
    state: &QiCutDesktopState,
    board: &QiCutCanvasBoard,
) -> Option<QiCutCanvasOutlineCategory> {
    state.canvas_outline_filter.filter(|category| {
        board
            .nodes
            .iter()
            .any(|node| qicut_canvas_outline_category(node) == *category)
    })
}

fn qicut_canvas_outline_filter_at(index: usize) -> Option<QiCutCanvasOutlineCategory> {
    match index {
        0 => None,
        1 => Some(QiCutCanvasOutlineCategory::Note),
        2 => Some(QiCutCanvasOutlineCategory::Media),
        3 => Some(QiCutCanvasOutlineCategory::Group),
        4 => Some(QiCutCanvasOutlineCategory::Generate),
        5 => Some(QiCutCanvasOutlineCategory::Cut),
        _ => None,
    }
}

pub(super) fn qicut_toggle_canvas_outline() -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open {
        return false;
    }
    state.canvas_outline_visible = !state.canvas_outline_visible;
    state.canvas_outline_search_focused = false;
    state.canvas_outline_query.clear();
    state.canvas_outline_filter = None;
    state.canvas_outline_scroll = 0;
    true
}

pub(super) fn qicut_canvas_outline_stop_search() -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_outline_visible || !state.canvas_outline_search_focused {
        return false;
    }
    state.canvas_outline_search_focused = false;
    true
}

pub(super) fn qicut_canvas_outline_search_focused() -> bool {
    qicut_editor::qicut_lock_state()
        .is_some_and(|state| state.canvas_outline_visible && state.canvas_outline_search_focused)
}

pub(super) fn qicut_canvas_outline_clear_search() -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_outline_visible || !state.canvas_outline_search_focused {
        return false;
    }
    state.canvas_outline_query.clear();
    state.canvas_outline_scroll = 0;
    true
}

pub(super) fn qicut_canvas_outline_search_char(value: u32) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open
        || !state.canvas_outline_visible
        || !state.canvas_outline_search_focused
    {
        return false;
    }
    match value {
        8 => {
            state.canvas_outline_query.pop();
        }
        0x20..=0x10FFFF => {
            if let Some(character) = char::from_u32(value)
                && !character.is_control()
                && state.canvas_outline_query.chars().count() < 128
            {
                state.canvas_outline_query.push(character);
            }
        }
        _ => {}
    }
    state.canvas_outline_scroll = 0;
    true
}

pub(super) fn qicut_handle_canvas_outline_click(
    x: i32,
    y: i32,
    content: RECT,
    client_width: i32,
    client_height: i32,
) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || !state.canvas_outline_visible {
        return false;
    }
    let Some(layout) = qicut_canvas_outline_layout(&state, content) else {
        state.canvas_outline_search_focused = false;
        return false;
    };
    if !qicut_canvas_rect_contains(layout.panel, x, y) {
        state.canvas_outline_search_focused = false;
        return false;
    }
    if qicut_canvas_rect_contains(layout.close_button, x, y) {
        state.canvas_outline_visible = false;
        state.canvas_outline_search_focused = false;
        return true;
    }
    if qicut_canvas_rect_contains(layout.search, x, y) {
        state.canvas_outline_search_focused = true;
        return true;
    }
    state.canvas_outline_search_focused = false;
    for (slot, rect) in layout.filters.iter().enumerate() {
        if qicut_canvas_rect_contains(*rect, x, y) {
            state.canvas_outline_filter =
                qicut_canvas_outline_filter_at(layout.filter_indices[slot]);
            state.canvas_outline_scroll = 0;
            return true;
        }
    }
    if qicut_canvas_rect_contains(layout.list, x, y) {
        let Some(board) = qicut_canvas_outline_board(&state) else {
            return true;
        };
        let rows = qicut_canvas_outline_rows(&state, board);
        let visible_index = ((y - layout.list.top) / layout.row_height).max(0) as usize;
        let row_index = state.canvas_outline_scroll.saturating_add(visible_index);
        if let Some(node) = rows.get(row_index) {
            let node_id = node.id.clone();
            let node_x = node.x_px;
            let node_y = node.y_px;
            let (node_width, node_height) = qicut_editor::qicut_canvas_node_dimensions(node);
            let zoom = qicut_canvas_zoom_factor(&state);
            let (center_x, center_y) = qicut_canvas_viewport_center(client_width, client_height);
            state.selected_canvas_node_ids = vec![node_id];
            state.canvas_pan_x = (f64::from(center_x)
                - f64::from(QICUT_CANVAS_ORIGIN_X)
                - (node_x + node_width / 2.0) * zoom)
                .round()
                .clamp(
                    -(QICUT_CANVAS_MAX_PAN_PX as f64),
                    QICUT_CANVAS_MAX_PAN_PX as f64,
                ) as i32;
            state.canvas_pan_y = (f64::from(center_y)
                - f64::from(QICUT_CANVAS_ORIGIN_Y)
                - (node_y + node_height / 2.0) * zoom)
                .round()
                .clamp(
                    -(QICUT_CANVAS_MAX_PAN_PX as f64),
                    QICUT_CANVAS_MAX_PAN_PX as f64,
                ) as i32;
        }
    }
    true
}

pub(super) fn qicut_handle_canvas_outline_wheel(delta: i32, x: i32, y: i32, content: RECT) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || !state.canvas_outline_visible {
        return false;
    }
    let Some(layout) = qicut_canvas_outline_layout(&state, content) else {
        return false;
    };
    if !qicut_canvas_rect_contains(layout.list, x, y) {
        return false;
    }
    let Some(board) = qicut_canvas_outline_board(&state) else {
        return true;
    };
    let row_count = qicut_canvas_outline_rows(&state, board).len();
    let visible_count =
        ((layout.list.bottom - layout.list.top) / layout.row_height).max(1) as usize;
    let max_scroll = row_count.saturating_sub(visible_count);
    let steps = (delta.unsigned_abs() / 120).max(1) as usize * 3;
    state.canvas_outline_scroll = if delta > 0 {
        state.canvas_outline_scroll.saturating_sub(steps)
    } else {
        state
            .canvas_outline_scroll
            .saturating_add(steps)
            .min(max_scroll)
    };
    true
}

pub(super) fn qicut_canvas_minimap_layout(
    state: &QiCutDesktopState,
    client_width: i32,
    client_height: i32,
) -> Option<QiCutCanvasMinimapLayout> {
    if !state.canvas_minimap_visible {
        return None;
    }
    let board = state
        .project
        .as_ref()?
        .canvases
        .iter()
        .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())?;
    let content_right = (client_width - 280).max(400);
    let content_bottom = (client_height - 24).max(100);
    let content = RECT {
        left: 220,
        top: 46,
        right: content_right,
        bottom: content_bottom,
    };
    let panel_right = if qicut_canvas_outline_layout(state, content).is_some() {
        content_right - 12 - QICUT_CANVAS_OUTLINE_WIDTH_PX - 8
    } else {
        content_right - 12
    };
    let panel_bottom = content_bottom - 52;
    if panel_bottom <= 102 {
        return None;
    }
    let panel_top = (panel_bottom - QICUT_CANVAS_MINIMAP_HEIGHT_PX).max(54);
    let panel_left = (panel_right - QICUT_CANVAS_MINIMAP_WIDTH_PX).max(232);
    if panel_right - panel_left < 144 {
        return None;
    }
    let panel = RECT {
        left: panel_left,
        top: panel_top,
        right: panel_right,
        bottom: panel_bottom,
    };
    let map = RECT {
        left: panel.left + 8,
        top: panel.top + 24,
        right: panel.right - 8,
        bottom: panel.bottom - 8,
    };
    if map.right - map.left < 24 || map.bottom - map.top < 24 {
        return None;
    }

    let (view_world_left, view_world_top, view_world_right, view_world_bottom) =
        qicut_canvas_view_world_bounds(state, client_width, client_height);
    let mut world_left = view_world_left;
    let mut world_top = view_world_top;
    let mut world_right = view_world_right;
    let mut world_bottom = view_world_bottom;
    for node in &board.nodes {
        let (width, height) = qicut_editor::qicut_canvas_node_dimensions(node);
        world_left = world_left.min(node.x_px);
        world_top = world_top.min(node.y_px);
        world_right = world_right.max(node.x_px + width);
        world_bottom = world_bottom.max(node.y_px + height);
    }

    let width = (world_right - world_left).max(1.0);
    let height = (world_bottom - world_top).max(1.0);
    let center_x = (world_left + world_right) / 2.0;
    let center_y = (world_top + world_bottom) / 2.0;
    let map_aspect = f64::from(map.right - map.left) / f64::from(map.bottom - map.top);
    let world_aspect = width / height;
    let (width, height) = if world_aspect < map_aspect {
        (height * map_aspect, height)
    } else {
        (width, width / map_aspect)
    };
    let padded_width = width * 1.16;
    let padded_height = height * 1.16;
    Some(QiCutCanvasMinimapLayout {
        panel,
        map,
        world_left: center_x - padded_width / 2.0,
        world_top: center_y - padded_height / 2.0,
        world_right: center_x + padded_width / 2.0,
        world_bottom: center_y + padded_height / 2.0,
        view_world_left,
        view_world_top,
        view_world_right,
        view_world_bottom,
    })
}

pub(super) fn qicut_canvas_minimap_point(
    layout: &QiCutCanvasMinimapLayout,
    world_x: f64,
    world_y: f64,
) -> (i32, i32) {
    let width = (layout.world_right - layout.world_left).max(f64::EPSILON);
    let height = (layout.world_bottom - layout.world_top).max(f64::EPSILON);
    let x = (f64::from(layout.map.left)
        + (world_x - layout.world_left) / width * f64::from(layout.map.right - layout.map.left))
    .round() as i32;
    let y = (f64::from(layout.map.top)
        + (world_y - layout.world_top) / height * f64::from(layout.map.bottom - layout.map.top))
    .round() as i32;
    (x, y)
}

pub(super) fn qicut_handle_canvas_view_control_click(
    x: i32,
    y: i32,
    client_width: i32,
    client_height: i32,
) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open {
        return false;
    }
    let content = RECT {
        left: 220,
        top: 46,
        right: (client_width - 280).max(400),
        bottom: (client_height - 24).max(100),
    };
    let Some([outline_button, map_button, wires_button]) = qicut_canvas_view_control_rects(content)
    else {
        return false;
    };
    if qicut_canvas_rect_contains(outline_button, x, y) {
        state.canvas_outline_visible = !state.canvas_outline_visible;
        state.canvas_outline_search_focused = false;
        state.canvas_outline_query.clear();
        state.canvas_outline_filter = None;
        state.canvas_outline_scroll = 0;
        return true;
    }
    if qicut_canvas_rect_contains(map_button, x, y) {
        state.canvas_minimap_visible = !state.canvas_minimap_visible;
        return true;
    }
    if qicut_canvas_rect_contains(wires_button, x, y) {
        state.canvas_wires_visible = Some(!state.canvas_wires_visible.unwrap_or(true));
        return true;
    }
    false
}

fn qicut_pan_canvas_minimap_to_locked(
    state: &mut QiCutDesktopState,
    layout: QiCutCanvasMinimapLayout,
    screen_x: i32,
    screen_y: i32,
    client_width: i32,
    client_height: i32,
) {
    let ratio_x = (screen_x - layout.map.left) as f64
        / f64::from((layout.map.right - layout.map.left).max(1));
    let ratio_y =
        (screen_y - layout.map.top) as f64 / f64::from((layout.map.bottom - layout.map.top).max(1));
    let world_x =
        layout.world_left + ratio_x.clamp(0.0, 1.0) * (layout.world_right - layout.world_left);
    let world_y =
        layout.world_top + ratio_y.clamp(0.0, 1.0) * (layout.world_bottom - layout.world_top);
    let zoom = qicut_canvas_zoom_factor(state);
    let (view_center_x, view_center_y) = qicut_canvas_viewport_center(client_width, client_height);
    state.canvas_pan_x =
        (f64::from(view_center_x) - f64::from(QICUT_CANVAS_ORIGIN_X) - world_x * zoom)
            .round()
            .clamp(
                -(QICUT_CANVAS_MAX_PAN_PX as f64),
                QICUT_CANVAS_MAX_PAN_PX as f64,
            ) as i32;
    state.canvas_pan_y =
        (f64::from(view_center_y) - f64::from(QICUT_CANVAS_ORIGIN_Y) - world_y * zoom)
            .round()
            .clamp(
                -(QICUT_CANVAS_MAX_PAN_PX as f64),
                QICUT_CANVAS_MAX_PAN_PX as f64,
            ) as i32;
}

pub(super) fn qicut_begin_canvas_minimap_drag(
    screen_x: i32,
    screen_y: i32,
    client_width: i32,
    client_height: i32,
) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || !state.canvas_minimap_visible {
        return false;
    }
    let Some(layout) = qicut_canvas_minimap_layout(&state, client_width, client_height) else {
        return false;
    };
    if !qicut_canvas_rect_contains(layout.map, screen_x, screen_y) {
        return false;
    }
    state.canvas_minimap_drag = Some(layout);
    qicut_pan_canvas_minimap_to_locked(
        &mut state,
        layout,
        screen_x,
        screen_y,
        client_width,
        client_height,
    );
    true
}

pub(super) fn qicut_canvas_minimap_drag_active() -> bool {
    qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_minimap_drag.is_some())
}

pub(super) fn qicut_update_canvas_minimap_drag(
    screen_x: i32,
    screen_y: i32,
    client_width: i32,
    client_height: i32,
) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    let Some(layout) = state.canvas_minimap_drag else {
        return;
    };
    qicut_pan_canvas_minimap_to_locked(
        &mut state,
        layout,
        screen_x,
        screen_y,
        client_width,
        client_height,
    );
}

pub(super) fn qicut_finish_canvas_minimap_drag(
    screen_x: i32,
    screen_y: i32,
    client_width: i32,
    client_height: i32,
) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    let Some(layout) = state.canvas_minimap_drag.take() else {
        return;
    };
    qicut_pan_canvas_minimap_to_locked(
        &mut state,
        layout,
        screen_x,
        screen_y,
        client_width,
        client_height,
    );
}

pub(super) fn qicut_cancel_canvas_minimap_drag() -> bool {
    qicut_editor::qicut_lock_state()
        .and_then(|mut state| state.canvas_minimap_drag.take())
        .is_some()
}

pub(super) fn qicut_fit_canvas(client_width: i32, client_height: i32) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if !state.canvas_panel_open {
        return;
    }
    let Some(board) = state.project.as_ref().and_then(|project| {
        project
            .canvases
            .iter()
            .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
    }) else {
        return;
    };
    if board.nodes.is_empty() {
        state.canvas_zoom_percent = Some(100);
        state.canvas_pan_x = 0;
        state.canvas_pan_y = 0;
        return;
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for node in &board.nodes {
        let (width, height) = qicut_editor::qicut_canvas_node_dimensions(node);
        min_x = min_x.min(node.x_px);
        min_y = min_y.min(node.y_px);
        max_x = max_x.max(node.x_px + width);
        max_y = max_y.max(node.y_px + height);
    }
    let view_left = 220.0;
    let view_top = 84.0;
    let view_right = f64::from((client_width - 280).max(400));
    let view_bottom = f64::from((client_height - 24).max(100));
    let view_width = (view_right - view_left).max(1.0);
    let view_height = (view_bottom - view_top).max(1.0);
    let bounds_width = (max_x - min_x).max(1.0);
    let bounds_height = (max_y - min_y).max(1.0);
    let zoom = ((view_width * 0.6) / bounds_width)
        .min((view_height * 0.6) / bounds_height)
        .min(1.0)
        .clamp(0.1, 4.0);
    let zoom_percent = (zoom * 100.0).round() as u16;
    let zoom = f64::from(zoom_percent) / 100.0;
    let center_x = (min_x + max_x) / 2.0;
    let center_y = (min_y + max_y) / 2.0;
    let (view_center_x, view_center_y) = qicut_canvas_viewport_center(client_width, client_height);
    let view_center_x = f64::from(view_center_x);
    let view_center_y = f64::from(view_center_y);
    state.canvas_zoom_percent = Some(zoom_percent);
    state.canvas_pan_x = (view_center_x - f64::from(QICUT_CANVAS_ORIGIN_X) - center_x * zoom)
        .round()
        .clamp(
            -(QICUT_CANVAS_MAX_PAN_PX as f64),
            QICUT_CANVAS_MAX_PAN_PX as f64,
        ) as i32;
    state.canvas_pan_y = (view_center_y - f64::from(QICUT_CANVAS_ORIGIN_Y) - center_y * zoom)
        .round()
        .clamp(
            -(QICUT_CANVAS_MAX_PAN_PX as f64),
            QICUT_CANVAS_MAX_PAN_PX as f64,
        ) as i32;
}

pub(super) fn qicut_scroll_canvas(delta: i32, horizontal: bool) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if !state.canvas_panel_open {
        return;
    }
    let remainder = if horizontal {
        &mut state.canvas_pan_horizontal_wheel_remainder
    } else {
        &mut state.canvas_pan_vertical_wheel_remainder
    };
    let accumulated_delta = remainder.saturating_add(delta);
    let steps = accumulated_delta / QICUT_CANVAS_WHEEL_DELTA;
    *remainder = accumulated_delta % QICUT_CANVAS_WHEEL_DELTA;
    if steps == 0 {
        return;
    }
    let offset = steps.saturating_mul(QICUT_CANVAS_PAN_STEP_PX);
    if horizontal {
        state.canvas_pan_x = (i64::from(state.canvas_pan_x) - i64::from(offset))
            .clamp(-QICUT_CANVAS_MAX_PAN_PX, QICUT_CANVAS_MAX_PAN_PX)
            as i32;
    } else {
        state.canvas_pan_y = (i64::from(state.canvas_pan_y) - i64::from(offset))
            .clamp(-QICUT_CANVAS_MAX_PAN_PX, QICUT_CANVAS_MAX_PAN_PX)
            as i32;
    }
}

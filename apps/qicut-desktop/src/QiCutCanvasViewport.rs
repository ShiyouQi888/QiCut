use qicut_project::QiCutCanvasNodeKind;

use super::qicut_editor::{
    self, QICUT_CANVAS_CARD_HEIGHT, QICUT_CANVAS_CARD_WIDTH, QICUT_CANVAS_ORIGIN_X,
    QICUT_CANVAS_ORIGIN_Y, QiCutDesktopState,
};

const QICUT_CANVAS_MIN_ZOOM_PERCENT: u16 = 10;
const QICUT_CANVAS_MAX_ZOOM_PERCENT: u16 = 400;
const QICUT_CANVAS_MAX_PAN_PX: i64 = 10_000_000;
const QICUT_CANVAS_WHEEL_DELTA: i32 = 120;
const QICUT_CANVAS_PAN_STEP_PX: i32 = 64;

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
    if state.canvas_drag.is_some() {
        return Err("Finish moving the Canvas node before changing zoom".to_owned());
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
    if !state.canvas_panel_open || state.canvas_drag.is_some() {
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
        let is_group = matches!(&node.kind, QiCutCanvasNodeKind::Group { .. });
        let width = node
            .width_px
            .unwrap_or(f64::from(QICUT_CANVAS_CARD_WIDTH))
            .clamp(160.0, if is_group { 8_000.0 } else { 360.0 });
        let height = node
            .height_px
            .unwrap_or(f64::from(QICUT_CANVAS_CARD_HEIGHT))
            .clamp(96.0, if is_group { 8_000.0 } else { 240.0 });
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

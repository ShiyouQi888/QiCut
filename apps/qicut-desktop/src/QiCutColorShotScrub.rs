//! Pointer capture and playhead scrubbing for the native Color Shots filmstrip.

use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, VK_CONTROL, VK_SHIFT},
        WindowsAndMessaging::GetClientRect,
    },
};

use super::qicut_editor;

const QICUT_COLOR_SHOT_SCRUB_PREVIEW_INTERVAL: Duration = Duration::from_millis(140);

#[derive(Clone, Copy)]
struct QiCutColorShotScrub {
    clip_start_us: u64,
    clip_duration_us: u64,
    frame_left: i32,
    frame_width: i32,
    pointer_down_x: i32,
    moved: bool,
    last_preview_at: Option<Instant>,
}

static QICUT_COLOR_SHOT_SCRUB: OnceLock<Mutex<Option<QiCutColorShotScrub>>> = OnceLock::new();

fn qicut_color_shot_scrub_store() -> &'static Mutex<Option<QiCutColorShotScrub>> {
    QICUT_COLOR_SHOT_SCRUB.get_or_init(|| Mutex::new(None))
}

pub(super) fn qicut_begin(hwnd: HWND, lparam: LPARAM) -> bool {
    if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 || unsafe { GetKeyState(VK_SHIFT as i32) } < 0
    {
        return false;
    }
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let right = client.right;
    let panel_left = (right - super::qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !qicut_editor::qicut_color_desk_mode(state.inspector_mode) {
        return false;
    }
    let shots = qicut_editor::qicut_color_shots(&state);
    let preview_strip_bounds =
        qicut_editor::qicut_preview_color_shot_filmstrip_bounds(client.right, client.bottom);
    let in_preview_strip = preview_strip_bounds.is_some_and(|(left, top, right, bottom)| {
        x >= left && x < right && y >= top + 22 && y < bottom - 20
    });
    let (
        content_left,
        visible_count,
        first_shot,
        card_width,
        stride,
        frame_left_offset,
        frame_top,
        frame_bottom,
    ) = if in_preview_strip {
        let Some((left, _, _, _)) = preview_strip_bounds else {
            return false;
        };
        let visible_count =
            qicut_editor::qicut_preview_color_shot_strip_visible_count(client.right, client.bottom);
        let first_shot = state
            .preview_color_shot_strip_scroll
            .min(shots.len().saturating_sub(visible_count));
        (
            left,
            visible_count,
            first_shot,
            qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH,
            qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH
                + qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_GAP,
            3,
            preview_strip_bounds.map_or(0, |(_, top, _, _)| top + 22),
            preview_strip_bounds.map_or(0, |(_, top, _, _)| top + 65),
        )
    } else {
        if x < panel_left || x >= right {
            return false;
        }
        let strip_top = qicut_editor::qicut_color_shot_list_top(
            qicut_editor::qicut_color_shot_comparison_ids(&state, &shots).is_some(),
        );
        if !(strip_top + 3..strip_top + 30).contains(&y) {
            return false;
        }
        let visible_count = qicut_editor::qicut_color_shot_strip_visible_count(panel_left, right);
        let first_shot = state
            .inspector_color_shot_strip_scroll
            .min(shots.len().saturating_sub(visible_count));
        let card_width = qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH;
        (
            panel_left + 12,
            visible_count,
            first_shot,
            card_width,
            card_width + qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP,
            1,
            strip_top + 3,
            strip_top + 30,
        )
    };
    let relative_x = x - content_left;
    if relative_x < 0 {
        return false;
    }
    let visible_index = (relative_x / stride) as usize;
    if visible_index >= visible_count
        || relative_x % stride >= card_width
        || !(frame_top..frame_bottom).contains(&y)
    {
        return false;
    }
    let Some(shot) = shots.get(first_shot + visible_index) else {
        return false;
    };
    if shot.duration_us == 0 {
        return false;
    }
    let clip_id = shot.clip_id.clone();
    let clip_start_us = shot.start_us;
    let clip_duration_us = shot.duration_us;
    let card_left = content_left + visible_index as i32 * stride;
    let frame_left = card_left + frame_left_offset;
    let frame_width = card_width - frame_left_offset * 2;
    drop(state);
    if let Err(error) = qicut_editor::qicut_select_color_shot(clip_id, false) {
        super::qicut_set_status(format!("Could not select color shot: {error}"));
        return false;
    }
    let Ok(mut scrub) = qicut_color_shot_scrub_store().lock() else {
        return false;
    };
    *scrub = Some(QiCutColorShotScrub {
        clip_start_us,
        clip_duration_us,
        frame_left,
        frame_width,
        pointer_down_x: x,
        moved: false,
        last_preview_at: None,
    });
    true
}

pub(super) fn qicut_update(hwnd: HWND, x: i32) -> bool {
    let now = Instant::now();
    let (playhead_us, preview_due) = {
        let Ok(mut scrub) = qicut_color_shot_scrub_store().lock() else {
            return false;
        };
        let Some(scrub) = scrub.as_mut() else {
            return false;
        };
        if !scrub.moved && x.abs_diff(scrub.pointer_down_x) < 3 {
            return true;
        }
        scrub.moved = true;
        let progress =
            ((x - scrub.frame_left) as f64 / scrub.frame_width.max(1) as f64).clamp(0.0, 1.0);
        let final_offset = scrub.clip_duration_us.saturating_sub(1);
        let offset_us = (final_offset as f64 * progress) as u64;
        let playhead_us = scrub.clip_start_us.saturating_add(offset_us);
        let preview_due = scrub.last_preview_at.is_none_or(|last| {
            now.saturating_duration_since(last) >= QICUT_COLOR_SHOT_SCRUB_PREVIEW_INTERVAL
        });
        if preview_due {
            scrub.last_preview_at = Some(now);
        }
        (playhead_us, preview_due)
    };
    qicut_editor::qicut_set_playhead(playhead_us);
    if preview_due && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
        super::qicut_set_status(format!("Color shot scrub preview failed: {error}"));
    }
    true
}

pub(super) fn qicut_finish(hwnd: HWND, x: i32) -> bool {
    if !qicut_color_shot_scrub_active() {
        return false;
    }
    qicut_update(hwnd, x);
    if qicut_take_color_shot_scrub().is_none() {
        return false;
    }
    unsafe { ReleaseCapture() };
    qicut_refresh_preview(hwnd, "Color shot seek finished; preview refresh failed:");
    true
}

pub(super) fn qicut_capture_lost(hwnd: HWND) -> bool {
    if qicut_take_color_shot_scrub().is_none() {
        return false;
    }
    qicut_refresh_preview(hwnd, "Color shot seek ended; preview refresh failed:");
    true
}

fn qicut_color_shot_scrub_active() -> bool {
    qicut_color_shot_scrub_store()
        .lock()
        .is_ok_and(|scrub| scrub.is_some())
}

fn qicut_take_color_shot_scrub() -> Option<QiCutColorShotScrub> {
    qicut_color_shot_scrub_store()
        .lock()
        .ok()
        .and_then(|mut scrub| scrub.take())
}

fn qicut_refresh_preview(hwnd: HWND, error_prefix: &str) {
    if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
        super::qicut_set_status(format!("{error_prefix} {error}"));
    }
}

//! Native source-range slip and trim interaction for the selected picture clip.

use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, VK_CONTROL, VK_SHIFT},
        WindowsAndMessaging::GetClientRect,
    },
};

use super::qicut_editor::{self, QiCutDesktopSourceBarSnapshot};

pub(super) const QICUT_SOURCE_BAR_TOP: i32 = 492;
const QICUT_SOURCE_BAR_HEIGHT: i32 = 22;
const QICUT_SOURCE_BAR_HANDLE_HIT_PX: i32 = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutSourceBarDragMode {
    Slip,
    Head,
    Tail,
}

struct QiCutSourceBarDrag {
    snapshot: QiCutDesktopSourceBarSnapshot,
    mode: QiCutSourceBarDragMode,
    start_x: i32,
    bar_width: i32,
    preview_source_in_us: u64,
    preview_source_out_us: u64,
    slip_timeline_delta_us: Option<i64>,
}

static QICUT_SOURCE_BAR_DRAG: OnceLock<Mutex<Option<QiCutSourceBarDrag>>> = OnceLock::new();

fn qicut_source_bar_drag_store() -> &'static Mutex<Option<QiCutSourceBarDrag>> {
    QICUT_SOURCE_BAR_DRAG.get_or_init(|| Mutex::new(None))
}

pub(super) fn qicut_preview_range(clip_id: &str) -> Option<(u64, u64)> {
    qicut_source_bar_drag_store()
        .lock()
        .ok()?
        .as_ref()
        .filter(|drag| drag.snapshot.clip_id == clip_id)
        .map(|drag| (drag.preview_source_in_us, drag.preview_source_out_us))
}

pub(super) fn qicut_begin(hwnd: HWND, lparam: LPARAM) -> bool {
    if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 || unsafe { GetKeyState(VK_SHIFT as i32) } < 0
    {
        return false;
    }
    if qicut_editor::qicut_lock_state()
        .is_none_or(|state| state.inspector_mode != qicut_editor::QiCutDesktopInspectorMode::Source)
    {
        return false;
    }
    let snapshot = match qicut_editor::qicut_selected_clip_source_bar_snapshot() {
        Some(snapshot) => snapshot,
        None => return false,
    };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let panel_left =
        (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
    let bar_left = panel_left + 16;
    let bar_width = (client.right - 16 - bar_left).max(1);
    if !(QICUT_SOURCE_BAR_TOP..QICUT_SOURCE_BAR_TOP + QICUT_SOURCE_BAR_HEIGHT).contains(&y)
        || x < bar_left
        || x >= bar_left + bar_width
    {
        return false;
    }
    if snapshot.track_locked {
        super::qicut_set_status("The selected clip is on a locked track".to_owned());
        return false;
    }

    let left = qicut_source_bar_x_for_time(
        snapshot.source_in_us,
        snapshot.source_duration_us,
        bar_left,
        bar_width,
    );
    let right = qicut_source_bar_x_for_time(
        snapshot.source_out_us,
        snapshot.source_duration_us,
        bar_left,
        bar_width,
    );
    if x < left - QICUT_SOURCE_BAR_HANDLE_HIT_PX || x > right + QICUT_SOURCE_BAR_HANDLE_HIT_PX {
        return false;
    }
    let mode = if x.abs_diff(left) <= QICUT_SOURCE_BAR_HANDLE_HIT_PX as u32
        && (x.abs_diff(left) <= x.abs_diff(right) || x > right)
    {
        QiCutSourceBarDragMode::Head
    } else if x.abs_diff(right) <= QICUT_SOURCE_BAR_HANDLE_HIT_PX as u32 {
        QiCutSourceBarDragMode::Tail
    } else {
        QiCutSourceBarDragMode::Slip
    };
    if let Ok(mut drag) = qicut_source_bar_drag_store().lock() {
        *drag = Some(QiCutSourceBarDrag {
            preview_source_in_us: snapshot.source_in_us,
            preview_source_out_us: snapshot.source_out_us,
            snapshot,
            mode,
            start_x: x,
            bar_width,
            slip_timeline_delta_us: None,
        });
        true
    } else {
        false
    }
}

pub(super) fn qicut_update(_hwnd: HWND, x: i32) -> bool {
    let Ok(mut store) = qicut_source_bar_drag_store().lock() else {
        return false;
    };
    let Some(drag) = store.as_mut() else {
        return false;
    };
    let snapshot = &drag.snapshot;
    let requested_delta = i128::from(x - drag.start_x)
        .saturating_mul(i128::from(snapshot.source_duration_us))
        / i128::from(drag.bar_width.max(1));
    let span = snapshot.source_out_us - snapshot.source_in_us;
    let minimum_span = qicut_source_bar_minimum_frame_span(snapshot).min(span);
    let (minimum_delta, maximum_delta) = match drag.mode {
        QiCutSourceBarDragMode::Slip => (
            -i128::from(snapshot.source_in_us),
            i128::from(snapshot.source_duration_us - snapshot.source_out_us),
        ),
        QiCutSourceBarDragMode::Head => {
            let before_clip = u128::from(snapshot.timeline_start_us)
                .saturating_mul(u128::from(snapshot.playback_rate.numerator))
                / u128::from(snapshot.playback_rate.denominator);
            let earliest_source_in = u128::from(snapshot.source_in_us)
                .saturating_sub(before_clip)
                .min(u128::from(snapshot.source_in_us));
            (
                i128::from(u64::try_from(earliest_source_in).unwrap_or_default())
                    - i128::from(snapshot.source_in_us),
                i128::from(span.saturating_sub(minimum_span)),
            )
        }
        QiCutSourceBarDragMode::Tail => (
            i128::from(minimum_span) - i128::from(span),
            i128::from(snapshot.source_duration_us - snapshot.source_out_us),
        ),
    };
    let (source_delta, timeline_delta) =
        qicut_source_bar_clamp_frame_delta(requested_delta, minimum_delta, maximum_delta, snapshot)
            .unwrap_or((0, 0));
    let source_delta = i64::try_from(source_delta).unwrap_or_default();
    let mut timeline_delta = i64::try_from(timeline_delta).unwrap_or_default();
    match drag.mode {
        QiCutSourceBarDragMode::Slip => {
            drag.preview_source_in_us =
                (i128::from(snapshot.source_in_us) + i128::from(source_delta))
                    .clamp(0, i128::from(snapshot.source_duration_us)) as u64;
            drag.preview_source_out_us = drag.preview_source_in_us.saturating_add(span);
            timeline_delta = timeline_delta.saturating_neg();
            drag.slip_timeline_delta_us = (timeline_delta != 0).then_some(timeline_delta);
        }
        QiCutSourceBarDragMode::Head => {
            drag.preview_source_in_us =
                (i128::from(snapshot.source_in_us) + i128::from(source_delta)) as u64;
            drag.preview_source_out_us = snapshot.source_out_us;
            drag.slip_timeline_delta_us = None;
        }
        QiCutSourceBarDragMode::Tail => {
            drag.preview_source_in_us = snapshot.source_in_us;
            drag.preview_source_out_us =
                (i128::from(snapshot.source_out_us) + i128::from(source_delta)) as u64;
            drag.slip_timeline_delta_us = None;
        }
    }
    true
}

pub(super) fn qicut_finish(hwnd: HWND, x: i32) -> bool {
    if !qicut_source_bar_drag_active() {
        return false;
    }
    qicut_update(hwnd, x);
    let drag = qicut_take_source_bar_drag();
    unsafe { ReleaseCapture() };
    let Some(drag) = drag else {
        return false;
    };
    if drag.preview_source_in_us == drag.snapshot.source_in_us
        && drag.preview_source_out_us == drag.snapshot.source_out_us
    {
        return true;
    }
    match qicut_editor::qicut_apply_source_bar_range(
        &drag.snapshot,
        drag.preview_source_in_us,
        drag.preview_source_out_us,
        drag.slip_timeline_delta_us,
    ) {
        Ok(()) => {
            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                super::qicut_set_status(format!(
                    "Source range updated; preview refresh failed: {error}"
                ));
            }
        }
        Err(error) => super::qicut_set_status(format!("Source range edit failed: {error}")),
    }
    true
}

pub(super) fn qicut_capture_lost() -> bool {
    qicut_take_source_bar_drag().is_some()
}

fn qicut_source_bar_drag_active() -> bool {
    qicut_source_bar_drag_store()
        .lock()
        .is_ok_and(|drag| drag.is_some())
}

fn qicut_take_source_bar_drag() -> Option<QiCutSourceBarDrag> {
    qicut_source_bar_drag_store()
        .lock()
        .ok()
        .and_then(|mut drag| drag.take())
}

fn qicut_source_bar_x_for_time(time_us: u64, duration_us: u64, left: i32, width: i32) -> i32 {
    left + (u128::from(time_us.min(duration_us)) * width as u128 / u128::from(duration_us.max(1)))
        as i32
}

fn qicut_source_bar_minimum_frame_span(snapshot: &QiCutDesktopSourceBarSnapshot) -> u64 {
    let numerator = u128::from(snapshot.frame_rate.denominator)
        .saturating_mul(1_000_000)
        .saturating_mul(u128::from(snapshot.playback_rate.numerator));
    let denominator = u128::from(snapshot.frame_rate.numerator)
        .saturating_mul(u128::from(snapshot.playback_rate.denominator));
    u64::try_from(numerator.div_ceil(denominator.max(1))).unwrap_or(u64::MAX)
}

fn qicut_source_bar_frame_count(
    requested_source_delta: i128,
    snapshot: &QiCutDesktopSourceBarSnapshot,
) -> i128 {
    let rate_numerator = i128::from(snapshot.playback_rate.numerator);
    let rate_denominator = i128::from(snapshot.playback_rate.denominator);
    let frame_numerator = i128::from(snapshot.frame_rate.numerator);
    let frame_denominator_us = i128::from(snapshot.frame_rate.denominator) * 1_000_000;
    let source_per_frame_numerator = frame_denominator_us * rate_numerator;
    let source_per_frame_denominator = frame_numerator * rate_denominator;
    qicut_source_bar_div_round_nearest(
        requested_source_delta * source_per_frame_denominator,
        source_per_frame_numerator,
    )
}

fn qicut_source_bar_frame_components(
    frames: i128,
    snapshot: &QiCutDesktopSourceBarSnapshot,
) -> (i128, i128) {
    let frame_numerator = i128::from(snapshot.frame_rate.numerator);
    let frame_denominator_us = i128::from(snapshot.frame_rate.denominator) * 1_000_000;
    let rate_numerator = i128::from(snapshot.playback_rate.numerator);
    let rate_denominator = i128::from(snapshot.playback_rate.denominator);
    let timeline_delta =
        qicut_source_bar_div_round_nearest(frames * frame_denominator_us, frame_numerator);
    let source_delta =
        qicut_source_bar_div_round_nearest(timeline_delta * rate_numerator, rate_denominator);
    (source_delta, timeline_delta)
}

fn qicut_source_bar_clamp_frame_delta(
    requested_source_delta: i128,
    minimum_source_delta: i128,
    maximum_source_delta: i128,
    snapshot: &QiCutDesktopSourceBarSnapshot,
) -> Option<(i128, i128)> {
    let target = requested_source_delta.clamp(minimum_source_delta, maximum_source_delta);
    let mut frames = qicut_source_bar_frame_count(target, snapshot);
    let (mut source_delta, mut timeline_delta) =
        qicut_source_bar_frame_components(frames, snapshot);
    if source_delta < minimum_source_delta {
        frames = frames.saturating_add(1);
        (source_delta, timeline_delta) = qicut_source_bar_frame_components(frames, snapshot);
    } else if source_delta > maximum_source_delta {
        frames = frames.saturating_sub(1);
        (source_delta, timeline_delta) = qicut_source_bar_frame_components(frames, snapshot);
    }
    if source_delta < minimum_source_delta || source_delta > maximum_source_delta {
        return Some((0, 0));
    }
    Some((source_delta, timeline_delta))
}

fn qicut_source_bar_div_round_nearest(numerator: i128, denominator: i128) -> i128 {
    if numerator >= 0 {
        numerator.saturating_add(denominator / 2) / denominator.max(1)
    } else {
        numerator
            .saturating_neg()
            .saturating_add(denominator / 2)
            .checked_div(denominator.max(1))
            .unwrap_or_default()
            .saturating_neg()
    }
}

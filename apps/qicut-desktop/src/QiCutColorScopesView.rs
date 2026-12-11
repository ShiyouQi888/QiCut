//! Native color-scope scheduling and display for the QiCut Windows inspector.

use std::{
    collections::VecDeque,
    ffi::c_void,
    mem::size_of,
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_core::QiCutProjectStore;
use qicut_project::QiCutProject;
use qicut_render::{QiCutColorScopesResult, QiCutRenderEngine};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreatePen, CreateSolidBrush, DIB_RGB_COLORS,
        DeleteObject, FillRect, LineTo, MoveToEx, PS_SOLID, SRCCOPY, SelectObject, SetBkMode,
        SetTextColor, StretchDIBits, TRANSPARENT, TextOutW,
    },
    UI::WindowsAndMessaging::PostMessageW,
};

use crate::qicut_window::QICUT_WM_REFRESH;

use super::{qicut_editor, qicut_timeline};
use qicut_editor::{
    QiCutDesktopColorScopeKey, QiCutDesktopColorScopeTarget, QiCutDesktopColorScopeView,
    QiCutDesktopState,
};

const QICUT_SCOPE_RENDER_EDGE: u32 = 640;
const QICUT_SCOPE_TAB_TOP: i32 = 468;
const QICUT_SCOPE_TAB_HEIGHT: i32 = 20;
const QICUT_SCOPE_TAB_WIDTH: i32 = 62;
const QICUT_SCOPE_CONTENT_TOP: i32 = 496;
const QICUT_SCOPE_FOOTER_HEIGHT: i32 = 58;
const QICUT_SCOPE_BACKGROUND: COLORREF = 0x00100F0D;
const QICUT_SCOPE_BORDER: COLORREF = 0x00383430;
const QICUT_SCOPE_GRID: COLORREF = 0x00282420;
const QICUT_SCOPE_TEXT: COLORREF = 0x00E6E1DC;
const QICUT_SCOPE_MUTED: COLORREF = 0x00958F89;
const QICUT_SCOPE_ACCENT: COLORREF = 0x003878F0;
const QICUT_SCOPE_WARNING: COLORREF = 0x0056A8F5;
static QICUT_COLOR_SCOPE_QUEUE: OnceLock<Mutex<QiCutColorScopeQueue>> = OnceLock::new();

#[derive(Default)]
struct QiCutColorScopeQueue {
    jobs: VecDeque<QiCutColorScopeJob>,
    worker_running: bool,
}

struct QiCutColorScopeJob {
    key: QiCutDesktopColorScopeKey,
    store: QiCutProjectStore,
    project: QiCutProject,
}

#[derive(Clone, Copy)]
enum QiCutScopePalette {
    Luma,
    Red,
    Green,
    Blue,
    Vectorscope,
}

#[derive(Clone, Copy)]
struct QiCutScopeDrawContext<'a> {
    sampled_pixels: u64,
    vector_average_rgb: Option<&'a [[f32; 3]]>,
}

/// Queue the active color target at the playhead for native scope analysis. WM_PAINT never starts work.
pub(super) fn qicut_request_color_scopes(hwnd: HWND) {
    let job = {
        let Some(mut state) = qicut_editor::qicut_lock_state() else {
            return;
        };
        let target = match state.inspector_mode {
            qicut_editor::QiCutDesktopInspectorMode::ColorScopes => {
                state.inspector_color_scope_target
            }
            qicut_editor::QiCutDesktopInspectorMode::Color
            | qicut_editor::QiCutDesktopInspectorMode::ColorWheels
            | qicut_editor::QiCutDesktopInspectorMode::ColorCurves => {
                QiCutDesktopColorScopeTarget::Clip
            }
            _ => return,
        };
        let Some((key, store, project)) = qicut_current_scope_job_for_target(&state, target) else {
            return;
        };
        if state.color_scope_result_key.as_ref() == Some(&key)
            || state.color_scope_pending_key.as_ref() == Some(&key)
            || state.color_scope_attempted_key.as_ref() == Some(&key)
        {
            return;
        }
        state.color_scope_pending_key = Some(key.clone());
        state.color_scope_attempted_key = Some(key.clone());
        state.color_scope_error = None;
        QiCutColorScopeJob {
            key,
            store,
            project,
        }
    };

    let start_worker = {
        let queue =
            QICUT_COLOR_SCOPE_QUEUE.get_or_init(|| Mutex::new(QiCutColorScopeQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            qicut_finish_scope_request(&job.key, Err("scope queue lock is unavailable".to_owned()));
            return;
        };
        queue.jobs.clear();
        queue.jobs.push_back(job);
        if queue.worker_running {
            false
        } else {
            queue.worker_running = true;
            true
        }
    };
    if !start_worker {
        return;
    }

    let hwnd_token = hwnd as usize;
    if let Err(error) = thread::Builder::new()
        .name("qicut-color-scopes".to_owned())
        .spawn(move || qicut_run_color_scope_worker(hwnd_token))
    {
        if let Ok(mut queue) = QICUT_COLOR_SCOPE_QUEUE
            .get_or_init(|| Mutex::new(QiCutColorScopeQueue::default()))
            .lock()
        {
            queue.jobs.clear();
            queue.worker_running = false;
        }
        let key = qicut_editor::qicut_lock_state()
            .and_then(|state| state.color_scope_pending_key.clone());
        if let Some(key) = key {
            qicut_finish_scope_request(&key, Err(error.to_string()));
        }
    }
}

/// Let the operator retry the current failed scope request from the native panel.
pub(super) fn qicut_retry_color_scopes(hwnd: HWND) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    let target = match state.inspector_mode {
        qicut_editor::QiCutDesktopInspectorMode::ColorScopes => state.inspector_color_scope_target,
        qicut_editor::QiCutDesktopInspectorMode::ColorCurves => QiCutDesktopColorScopeTarget::Clip,
        _ => return,
    };
    if state.color_scope_pending_key.is_none()
        && qicut_current_scope_job_for_target(&state, target).is_some()
    {
        state.color_scope_attempted_key = None;
        state.color_scope_error = None;
        state.color_scope_result_key = None;
    }
    drop(state);
    qicut_request_color_scopes(hwnd);
}

/// Change the native chart without rerendering the same source frame.
pub(super) fn qicut_set_color_scope_view(view: QiCutDesktopColorScopeView) {
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.inspector_color_scope_view = view;
    }
}

pub(super) fn qicut_set_color_scope_target(hwnd: HWND, target: QiCutDesktopColorScopeTarget) {
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.inspector_color_scope_target = target;
    }
    qicut_request_color_scopes(hwnd);
}

fn qicut_scope_target_buttons(right: i32) -> (RECT, RECT) {
    let top = qicut_editor::QICUT_INSPECTOR_PANEL_TOP - 3;
    let bottom = qicut_editor::QICUT_INSPECTOR_PANEL_TOP + 18;
    (
        RECT {
            left: right - 162,
            top,
            right: right - 116,
            bottom,
        },
        RECT {
            left: right - 112,
            top,
            right: right - 66,
            bottom,
        },
    )
}

fn qicut_scope_white_balance_button(right: i32) -> RECT {
    RECT {
        left: right - 276,
        top: qicut_editor::QICUT_INSPECTOR_PANEL_TOP - 3,
        right: right - 228,
        bottom: qicut_editor::QICUT_INSPECTOR_PANEL_TOP + 18,
    }
}

fn qicut_scope_match_button(right: i32) -> RECT {
    RECT {
        left: right - 222,
        top: qicut_editor::QICUT_INSPECTOR_PANEL_TOP - 3,
        right: right - 168,
        bottom: qicut_editor::QICUT_INSPECTOR_PANEL_TOP + 18,
    }
}

pub(super) fn qicut_handle_scope_click(hwnd: HWND, x: i32, y: i32, left: i32, right: i32) -> bool {
    if (QICUT_SCOPE_TAB_TOP..QICUT_SCOPE_TAB_TOP + QICUT_SCOPE_TAB_HEIGHT).contains(&y) {
        let tab_left = left + 8;
        let tab_offset = x - tab_left;
        if (0..4 * QICUT_SCOPE_TAB_WIDTH).contains(&tab_offset)
            && tab_offset % QICUT_SCOPE_TAB_WIDTH < QICUT_SCOPE_TAB_WIDTH - 2
        {
            let view = match (tab_offset / QICUT_SCOPE_TAB_WIDTH) as usize {
                0 => QiCutDesktopColorScopeView::Waveform,
                1 => QiCutDesktopColorScopeView::Histogram,
                2 => QiCutDesktopColorScopeView::RgbParade,
                3 => QiCutDesktopColorScopeView::Vectorscope,
                _ => return false,
            };
            qicut_set_color_scope_view(view);
            unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
            return true;
        }
    }
    let white_balance_button = qicut_scope_white_balance_button(right);
    if (white_balance_button.top..white_balance_button.bottom).contains(&y)
        && (white_balance_button.left..white_balance_button.right).contains(&x)
    {
        super::qicut_color_white_balance_view::qicut_toggle_white_balance_picker(hwnd);
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }
    let match_button = qicut_scope_match_button(right);
    if (match_button.top..match_button.bottom).contains(&y)
        && (match_button.left..match_button.right).contains(&x)
    {
        super::qicut_color_match_view::qicut_request_color_match(hwnd);
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }
    let (clip_target, sequence_target) = qicut_scope_target_buttons(right);
    if (clip_target.top..clip_target.bottom).contains(&y)
        && (clip_target.left..clip_target.right).contains(&x)
    {
        qicut_set_color_scope_target(hwnd, QiCutDesktopColorScopeTarget::Clip);
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }
    if (sequence_target.top..sequence_target.bottom).contains(&y)
        && (sequence_target.left..sequence_target.right).contains(&x)
    {
        qicut_set_color_scope_target(hwnd, QiCutDesktopColorScopeTarget::Sequence);
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }
    let refresh = RECT {
        left: right - 62,
        top: qicut_editor::QICUT_INSPECTOR_PANEL_TOP - 3,
        right: right - 10,
        bottom: qicut_editor::QICUT_INSPECTOR_PANEL_TOP + 18,
    };
    if x >= refresh.left && x < refresh.right && y >= refresh.top && y < refresh.bottom {
        qicut_retry_color_scopes(hwnd);
        unsafe { PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0) };
        return true;
    }
    false
}

fn qicut_current_scope_job_for_target(
    state: &QiCutDesktopState,
    target: QiCutDesktopColorScopeTarget,
) -> Option<(QiCutDesktopColorScopeKey, QiCutProjectStore, QiCutProject)> {
    if qicut_editor::qicut_playback_active_for_state(state) {
        return None;
    }
    let project_path = state.manifest_path.clone()?;
    let store = state.store.clone()?;
    let project = state.project.clone()?;
    let sequence_id = state.selected_sequence_id.clone()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)?;
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let time_us = qicut_editor::qicut_snap_timeline_time_us(
        state.playhead_us,
        sequence.frame_rate,
        duration_us.saturating_sub(1),
    );
    let key = QiCutDesktopColorScopeKey {
        project_path,
        project_revision: project.revision,
        sequence_id,
        clip_id: match target {
            QiCutDesktopColorScopeTarget::Sequence => None,
            QiCutDesktopColorScopeTarget::Clip => state.selected_clip_id.clone(),
        },
        time_us,
    };
    if target == QiCutDesktopColorScopeTarget::Clip && key.clip_id.is_none() {
        return None;
    }
    Some((key, store, project))
}

fn qicut_scope_target_for_key(key: &QiCutDesktopColorScopeKey) -> QiCutDesktopColorScopeTarget {
    if key.clip_id.is_some() {
        QiCutDesktopColorScopeTarget::Clip
    } else {
        QiCutDesktopColorScopeTarget::Sequence
    }
}

fn qicut_scope_key_matches_playhead(
    state: &QiCutDesktopState,
    key: &QiCutDesktopColorScopeKey,
) -> bool {
    qicut_scope_key_matches_target(state, key, state.inspector_color_scope_target)
}

fn qicut_scope_key_matches_target(
    state: &QiCutDesktopState,
    key: &QiCutDesktopColorScopeKey,
    target: QiCutDesktopColorScopeTarget,
) -> bool {
    if state.manifest_path.as_ref() != Some(&key.project_path) {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    if project.revision != key.project_revision
        || Some(&key.sequence_id) != state.selected_sequence_id.as_ref()
    {
        return false;
    }
    let current_clip_id = match target {
        QiCutDesktopColorScopeTarget::Sequence => None,
        QiCutDesktopColorScopeTarget::Clip => state.selected_clip_id.as_ref(),
    };
    if key.clip_id.as_ref() != current_clip_id {
        return false;
    }
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == key.sequence_id)
    else {
        return false;
    };
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let time_us = qicut_editor::qicut_snap_timeline_time_us(
        state.playhead_us,
        sequence.frame_rate,
        duration_us.saturating_sub(1),
    );
    key.time_us == time_us
}

pub(super) fn qicut_current_clip_scope_result(
    state: &QiCutDesktopState,
) -> Option<&QiCutColorScopesResult> {
    let key = state.color_scope_result_key.as_ref()?;
    if !qicut_scope_key_matches_target(state, key, QiCutDesktopColorScopeTarget::Clip) {
        return None;
    }
    state.color_scope_result.as_ref()
}

fn qicut_run_color_scope_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue =
                QICUT_COLOR_SCOPE_QUEUE.get_or_init(|| Mutex::new(QiCutColorScopeQueue::default()));
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.jobs.pop_front() else {
                queue.worker_running = false;
                return;
            };
            job
        };
        if qicut_editor::qicut_lock_state()
            .and_then(|state| {
                qicut_current_scope_job_for_target(&state, qicut_scope_target_for_key(&job.key))
                    .map(|(key, _, _)| key)
            })
            .as_ref()
            != Some(&job.key)
        {
            qicut_discard_scope_request(&job.key);
            continue;
        }

        let result = match &runtime {
            Ok(runtime) => {
                if let Some(clip_id) = job.key.clip_id.as_deref() {
                    runtime
                        .block_on(engine.analyze_clip_color_scopes(
                            &job.store,
                            &job.project,
                            &job.key.sequence_id,
                            clip_id,
                            job.key.time_us,
                            Some(QICUT_SCOPE_RENDER_EDGE),
                        ))
                        .map_err(|error| error.to_string())
                } else {
                    runtime
                        .block_on(engine.analyze_color_scopes(
                            &job.store,
                            &job.project,
                            &job.key.sequence_id,
                            job.key.time_us,
                            Some(QICUT_SCOPE_RENDER_EDGE),
                        ))
                        .map_err(|error| error.to_string())
                }
            }
            Err(error) => Err(error.to_string()),
        };
        qicut_finish_scope_request(&job.key, result);
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
    }
}

fn qicut_finish_scope_request(
    key: &QiCutDesktopColorScopeKey,
    result: Result<QiCutColorScopesResult, String>,
) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if state.color_scope_pending_key.as_ref() != Some(key) {
        return;
    }
    state.color_scope_pending_key = None;
    let current_key = qicut_current_scope_job_for_target(&state, qicut_scope_target_for_key(key))
        .map(|(current, _, _)| current);
    if current_key.as_ref() != Some(key) {
        if state.color_scope_attempted_key.as_ref() == Some(key) {
            state.color_scope_attempted_key = None;
        }
        return;
    }
    match result {
        Ok(result) => {
            state.color_scope_result_key = Some(key.clone());
            state.color_scope_result = Some(result);
            state.color_scope_error = None;
        }
        Err(error) => state.color_scope_error = Some(error),
    }
}

fn qicut_discard_scope_request(key: &QiCutDesktopColorScopeKey) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if state.color_scope_pending_key.as_ref() == Some(key) {
        state.color_scope_pending_key = None;
    }
    if state.color_scope_attempted_key.as_ref() == Some(key) {
        state.color_scope_attempted_key = None;
    }
}

pub(super) unsafe fn qicut_draw_color_scopes(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    bottom: i32,
) {
    let title_top = qicut_editor::QICUT_INSPECTOR_PANEL_TOP;
    let result_key_matches = state
        .color_scope_result_key
        .as_ref()
        .is_some_and(|key| qicut_scope_key_matches_playhead(state, key));
    unsafe {
        qicut_scope_text(hdc, left + 16, title_top, "COLOR SCOPES", QICUT_SCOPE_TEXT);
        let white_balance_active =
            super::qicut_color_white_balance_view::qicut_white_balance_picker_active();
        let white_balance_running =
            super::qicut_color_white_balance_view::qicut_white_balance_picker_running();
        let white_balance_available =
            super::qicut_color_white_balance_view::qicut_white_balance_picker_available(state);
        qicut_scope_button(
            hdc,
            qicut_scope_white_balance_button(right),
            if white_balance_active {
                "CANCEL"
            } else if white_balance_running {
                "WAIT"
            } else {
                "PICK"
            },
            if white_balance_active || white_balance_available {
                QICUT_SCOPE_ACCENT
            } else {
                QICUT_SCOPE_MUTED
            },
        );
        let can_match = super::qicut_color_match_view::qicut_color_match_selection_available(state)
            && !super::qicut_color_match_view::qicut_color_match_pending();
        qicut_scope_button(
            hdc,
            qicut_scope_match_button(right),
            if super::qicut_color_match_view::qicut_color_match_pending() {
                "Wait"
            } else {
                "Match"
            },
            if can_match {
                QICUT_SCOPE_ACCENT
            } else {
                QICUT_SCOPE_MUTED
            },
        );
        let (clip_target, sequence_target) = qicut_scope_target_buttons(right);
        qicut_scope_button(
            hdc,
            clip_target,
            "CLIP",
            if state.inspector_color_scope_target == QiCutDesktopColorScopeTarget::Clip {
                QICUT_SCOPE_ACCENT
            } else {
                QICUT_SCOPE_MUTED
            },
        );
        qicut_scope_button(
            hdc,
            sequence_target,
            "SEQ",
            if state.inspector_color_scope_target == QiCutDesktopColorScopeTarget::Sequence {
                QICUT_SCOPE_ACCENT
            } else {
                QICUT_SCOPE_MUTED
            },
        );
        let button = RECT {
            left: right - 62,
            top: title_top - 3,
            right: right - 10,
            bottom: title_top + 18,
        };
        qicut_scope_button(
            hdc,
            button,
            if state.color_scope_error.is_some() {
                "Retry"
            } else {
                "Refresh"
            },
            QICUT_SCOPE_MUTED,
        );
        for (index, (view, label)) in [
            (QiCutDesktopColorScopeView::Waveform, "WAVE"),
            (QiCutDesktopColorScopeView::Histogram, "HIST"),
            (QiCutDesktopColorScopeView::RgbParade, "RGB"),
            (QiCutDesktopColorScopeView::Vectorscope, "VECTOR"),
        ]
        .into_iter()
        .enumerate()
        {
            let tab_left = left + 8 + index as i32 * QICUT_SCOPE_TAB_WIDTH;
            qicut_scope_button(
                hdc,
                RECT {
                    left: tab_left,
                    top: QICUT_SCOPE_TAB_TOP,
                    right: tab_left + QICUT_SCOPE_TAB_WIDTH - 2,
                    bottom: QICUT_SCOPE_TAB_TOP + QICUT_SCOPE_TAB_HEIGHT,
                },
                label,
                if state.inspector_color_scope_view == view {
                    QICUT_SCOPE_ACCENT
                } else {
                    QICUT_SCOPE_MUTED
                },
            );
        }

        let footer_top = (bottom - QICUT_SCOPE_FOOTER_HEIGHT).max(QICUT_SCOPE_CONTENT_TOP + 45);
        let graph = RECT {
            left: left + 12,
            top: QICUT_SCOPE_CONTENT_TOP,
            right: right - 12,
            bottom: (footer_top - 18).max(QICUT_SCOPE_CONTENT_TOP + 32),
        };
        qicut_scope_fill(hdc, graph, QICUT_SCOPE_BACKGROUND);
        qicut_scope_outline(hdc, graph, QICUT_SCOPE_BORDER);
        if let Some(result) = state.color_scope_result.as_ref() {
            match state.inspector_color_scope_view {
                QiCutDesktopColorScopeView::Waveform => {
                    qicut_draw_waveform(hdc, graph, result);
                }
                QiCutDesktopColorScopeView::Histogram => {
                    qicut_draw_histogram(hdc, graph, result);
                }
                QiCutDesktopColorScopeView::RgbParade => {
                    qicut_draw_rgb_parade(hdc, graph, result);
                }
                QiCutDesktopColorScopeView::Vectorscope => {
                    qicut_draw_vectorscope(hdc, graph, result);
                }
            }
            let measurements = &result.scopes.measurements;
            qicut_scope_text(
                hdc,
                left + 12,
                footer_top,
                &format!(
                    "IRE {:.1} · p2 {:.1} · p98 {:.1}",
                    measurements.luma_ire.mean,
                    measurements.luma_ire.low,
                    measurements.luma_ire.high
                ),
                QICUT_SCOPE_TEXT,
            );
            qicut_scope_text(
                hdc,
                left + 12,
                footer_top + 18,
                &format!(
                    "Clip {:.1}% · Crush {:.1}% · WB {}K {:+}",
                    measurements.clipped_fraction * 100.0,
                    measurements.crushed_fraction * 100.0,
                    measurements.white_balance.kelvin,
                    measurements.white_balance.tint
                ),
                QICUT_SCOPE_TEXT,
            );
            qicut_scope_text(
                hdc,
                left + 12,
                footer_top + 36,
                &format!(
                    "Sat {:.2} · Skin {}",
                    measurements.saturation.mean,
                    measurements
                        .skin_tone
                        .offset_from_skin_line_degrees
                        .map_or_else(|| "—".to_owned(), |degrees| format!("{degrees:+.1}°"))
                ),
                QICUT_SCOPE_TEXT,
            );
            let state_label = if !result_key_matches {
                "STALE FRAME"
            } else if state.color_scope_pending_key.is_some() {
                "UPDATING"
            } else {
                "READY"
            };
            qicut_scope_text(
                hdc,
                left + 16,
                QICUT_SCOPE_TAB_TOP + QICUT_SCOPE_TAB_HEIGHT + 7,
                &format!(
                    "{state_label} · {} · {:.2}s · {}×{}",
                    if result.clip_id.is_some() {
                        "CLIP"
                    } else {
                        "SEQUENCE"
                    },
                    result.time_us as f64 / 1_000_000.0,
                    result.width,
                    result.height
                ),
                if result_key_matches {
                    QICUT_SCOPE_MUTED
                } else {
                    QICUT_SCOPE_WARNING
                },
            );
        } else {
            let message = state.color_scope_error.as_deref().map_or_else(
                || {
                    if state.inspector_color_scope_target == QiCutDesktopColorScopeTarget::Clip
                        && state.selected_clip_id.is_none()
                    {
                        "Select a visual clip to inspect its grade."
                    } else {
                        "Rendering the current graded frame…"
                    }
                },
                |error| error,
            );
            qicut_scope_text(
                hdc,
                left + 16,
                QICUT_SCOPE_TAB_TOP + QICUT_SCOPE_TAB_HEIGHT + 10,
                message,
                if state.color_scope_error.is_some() {
                    QICUT_SCOPE_WARNING
                } else {
                    QICUT_SCOPE_MUTED
                },
            );
        }
    }
}

unsafe fn qicut_draw_heatmap(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    data: &[u32],
    source_width: usize,
    source_height: usize,
    palette: QiCutScopePalette,
    context: QiCutScopeDrawContext<'_>,
) {
    let pixels = qicut_density_bitmap(
        data,
        source_width,
        source_height,
        palette,
        context.sampled_pixels,
        context.vector_average_rgb,
    );
    unsafe {
        qicut_scope_bitmap(
            hdc,
            rect,
            &pixels,
            source_width as i32,
            source_height as i32,
        );
    }
}

fn qicut_scope_ire_plot_rect(rect: RECT) -> RECT {
    let width = (rect.right - rect.left).max(2);
    let height = (rect.bottom - rect.top).max(2);
    let left_inset = 24.min(width - 2);
    let right_inset = 6.min((width - left_inset - 1).max(0));
    let top_inset = 6.min(height - 2);
    let bottom_inset = 6.min((height - top_inset - 1).max(0));
    RECT {
        left: rect.left + left_inset,
        top: rect.top + top_inset,
        right: rect.right - right_inset,
        bottom: rect.bottom - bottom_inset,
    }
}

unsafe fn qicut_draw_ire_graticule(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    label_rect: RECT,
    plot_rect: RECT,
    panel_count: usize,
) {
    let plot_width = (plot_rect.right - plot_rect.left).max(1);
    let plot_height = (plot_rect.bottom - plot_rect.top).max(1);
    for ire in [0, 25, 50, 75, 100] {
        let y = plot_rect.bottom - plot_height * ire / 100;
        unsafe {
            qicut_scope_line(
                hdc,
                (plot_rect.left, y),
                (plot_rect.right, y),
                QICUT_SCOPE_GRID,
                1,
            );
            qicut_scope_text(
                hdc,
                label_rect.left + 2,
                (y - 5).max(label_rect.top + 1),
                &ire.to_string(),
                QICUT_SCOPE_MUTED,
            );
        }
    }
    for divider in 1..panel_count {
        let x = plot_rect.left + plot_width * divider as i32 / panel_count as i32;
        unsafe {
            qicut_scope_line(
                hdc,
                (x, plot_rect.top),
                (x, plot_rect.bottom),
                QICUT_SCOPE_GRID,
                1,
            );
        }
    }
}

pub(super) fn qicut_scope_sidecar_view_from_click(
    x: i32,
    y: i32,
    bounds: RECT,
) -> Option<QiCutDesktopColorScopeView> {
    let top = bounds.top + 24;
    let bottom = top + 20;
    if !(top..bottom).contains(&y) {
        return None;
    }
    let tab_width = (bounds.right - bounds.left - 16) / 3;
    if tab_width <= 0 {
        return None;
    }
    let offset = x - (bounds.left + 8);
    if offset < 0 || offset >= tab_width * 3 || offset % tab_width >= tab_width - 2 {
        return None;
    }
    match offset / tab_width {
        0 => Some(QiCutDesktopColorScopeView::Waveform),
        1 => Some(QiCutDesktopColorScopeView::Histogram),
        2 => Some(QiCutDesktopColorScopeView::RgbParade),
        _ => None,
    }
}

pub(super) unsafe fn qicut_draw_color_scope_sidecar(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    bounds: RECT,
) {
    let selected_view = match state.inspector_color_scope_view {
        QiCutDesktopColorScopeView::Vectorscope => QiCutDesktopColorScopeView::Waveform,
        view => view,
    };
    unsafe {
        qicut_scope_fill(hdc, bounds, QICUT_SCOPE_BACKGROUND);
        qicut_scope_outline(hdc, bounds, QICUT_SCOPE_BORDER);
        qicut_scope_text(
            hdc,
            bounds.left + 8,
            bounds.top + 14,
            "COLOR SCOPE",
            QICUT_SCOPE_TEXT,
        );
        for (index, (view, label)) in [
            (QiCutDesktopColorScopeView::Waveform, "WAVE"),
            (QiCutDesktopColorScopeView::Histogram, "HIST"),
            (QiCutDesktopColorScopeView::RgbParade, "RGB"),
        ]
        .into_iter()
        .enumerate()
        {
            let tab_width = (bounds.right - bounds.left - 16) / 3;
            let tab_left = bounds.left + 8 + index as i32 * tab_width;
            qicut_scope_button(
                hdc,
                RECT {
                    left: tab_left,
                    top: bounds.top + 24,
                    right: tab_left + tab_width - 2,
                    bottom: bounds.top + 44,
                },
                label,
                if selected_view == view {
                    QICUT_SCOPE_ACCENT
                } else {
                    QICUT_SCOPE_MUTED
                },
            );
        }

        let content_top = bounds.top + 50;
        let content_bottom = bounds.bottom - 8;
        let gap = 8;
        let pane_height = ((content_bottom - content_top - gap) / 2).max(36);
        let waveform_pane = RECT {
            left: bounds.left + 6,
            top: content_top,
            right: bounds.right - 6,
            bottom: content_top + pane_height,
        };
        let vectorscope_pane = RECT {
            left: bounds.left + 6,
            top: waveform_pane.bottom + gap,
            right: bounds.right - 6,
            bottom: content_bottom,
        };
        qicut_scope_fill(hdc, waveform_pane, QICUT_SCOPE_BACKGROUND);
        qicut_scope_outline(hdc, waveform_pane, QICUT_SCOPE_BORDER);
        qicut_scope_fill(hdc, vectorscope_pane, QICUT_SCOPE_BACKGROUND);
        qicut_scope_outline(hdc, vectorscope_pane, QICUT_SCOPE_BORDER);

        if let Some(result) = qicut_current_clip_scope_result(state) {
            let measurements = &result.scopes.measurements.luma_ire;
            qicut_scope_text(
                hdc,
                waveform_pane.left + 6,
                waveform_pane.top + 13,
                &format!(
                    "{} · {:.0}/{:.0}/{:.0} IRE",
                    match selected_view {
                        QiCutDesktopColorScopeView::Waveform => "WAVE",
                        QiCutDesktopColorScopeView::Histogram => "HIST",
                        QiCutDesktopColorScopeView::RgbParade => "RGB",
                        QiCutDesktopColorScopeView::Vectorscope => "WAVE",
                    },
                    measurements.low,
                    measurements.mean,
                    measurements.high
                ),
                QICUT_SCOPE_TEXT,
            );
            let graph = RECT {
                left: waveform_pane.left + 4,
                top: waveform_pane.top + 18,
                right: waveform_pane.right - 4,
                bottom: waveform_pane.bottom - 4,
            };
            match selected_view {
                QiCutDesktopColorScopeView::Waveform => qicut_draw_waveform(hdc, graph, result),
                QiCutDesktopColorScopeView::Histogram => qicut_draw_histogram(hdc, graph, result),
                QiCutDesktopColorScopeView::RgbParade => qicut_draw_rgb_parade(hdc, graph, result),
                QiCutDesktopColorScopeView::Vectorscope => qicut_draw_waveform(hdc, graph, result),
            }
            qicut_scope_text(
                hdc,
                vectorscope_pane.left + 6,
                vectorscope_pane.top + 13,
                "VECTOR",
                QICUT_SCOPE_TEXT,
            );
            let vector_graph = RECT {
                left: vectorscope_pane.left + 4,
                top: vectorscope_pane.top + 18,
                right: vectorscope_pane.right - 4,
                bottom: vectorscope_pane.bottom - 4,
            };
            qicut_draw_vectorscope(hdc, vector_graph, result);
        } else {
            let message = if state.color_scope_error.is_some() {
                "SCOPE ANALYSIS FAILED"
            } else if state.selected_clip_id.is_none() {
                "SELECT A VIDEO CLIP"
            } else {
                "ANALYZING CURRENT FRAME"
            };
            qicut_scope_text(
                hdc,
                waveform_pane.left + 8,
                waveform_pane.top + 34,
                message,
                QICUT_SCOPE_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_waveform(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    result: &QiCutColorScopesResult,
) {
    let plot = qicut_scope_ire_plot_rect(rect);
    let wave = &result.scopes.waveform;
    unsafe {
        qicut_draw_heatmap(
            hdc,
            plot,
            &wave.luma,
            wave.width as usize,
            wave.height as usize,
            QiCutScopePalette::Luma,
            QiCutScopeDrawContext {
                sampled_pixels: result.scopes.sampled_pixels,
                vector_average_rgb: None,
            },
        );
        qicut_draw_ire_graticule(hdc, rect, plot, 1);
    }
}

unsafe fn qicut_draw_histogram(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    result: &QiCutColorScopesResult,
) {
    let width = 256_usize;
    let height = 128_usize;
    let stride = (width * 3 + 3) & !3;
    let mut pixels = vec![0_u8; stride * height];
    let histogram = &result.scopes.histogram;
    let max_count = histogram.red[2..254]
        .iter()
        .chain(&histogram.green[2..254])
        .chain(&histogram.blue[2..254])
        .chain(&histogram.luma[2..254])
        .copied()
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    for divider in [1, 2, 3] {
        let x = width * divider / 4;
        for y in 0..height {
            let index = y * stride + x * 3;
            pixels[index..index + 3].fill(26);
        }
    }
    let bars: [(&[u32], [f64; 3], f64); 4] = [
        (&histogram.red, [1.0, 80.0 / 255.0, 70.0 / 255.0], 0.55),
        (
            &histogram.green,
            [80.0 / 255.0, 220.0 / 255.0, 110.0 / 255.0],
            0.55,
        ),
        (&histogram.blue, [90.0 / 255.0, 140.0 / 255.0, 1.0], 0.55),
        (&histogram.luma, [235.0 / 255.0; 3], 0.35),
    ];
    for x in 0..width {
        for (bins, color, opacity) in bars {
            if bins[x] == 0 {
                continue;
            }
            let intensity = (f64::from(bins[x]) / max_count).sqrt().clamp(0.0, 1.0);
            let end_y = height - 1;
            let start_y = end_y.saturating_sub((intensity * (height - 1) as f64).round() as usize);
            for y in start_y..=end_y {
                let index = y * stride + x * 3;
                pixels[index] =
                    pixels[index].saturating_add((color[2] * opacity * 255.0).round() as u8);
                pixels[index + 1] =
                    pixels[index + 1].saturating_add((color[1] * opacity * 255.0).round() as u8);
                pixels[index + 2] =
                    pixels[index + 2].saturating_add((color[0] * opacity * 255.0).round() as u8);
            }
        }
    }
    let padding = 6;
    let plot = RECT {
        left: rect.left + padding,
        top: rect.top + padding,
        right: (rect.right - padding).max(rect.left + padding + 1),
        bottom: (rect.bottom - padding).max(rect.top + padding + 1),
    };
    unsafe { qicut_scope_bitmap(hdc, plot, &pixels, width as i32, height as i32) };
}

unsafe fn qicut_draw_rgb_parade(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    result: &QiCutColorScopesResult,
) {
    let plot = qicut_scope_ire_plot_rect(rect);
    let gap = 3;
    let panel_width = ((plot.right - plot.left - gap * 2) / 3).max(1);
    let wave = &result.scopes.waveform;
    for (index, (_, values, palette)) in [
        ("R", &wave.red, QiCutScopePalette::Red),
        ("G", &wave.green, QiCutScopePalette::Green),
        ("B", &wave.blue, QiCutScopePalette::Blue),
    ]
    .into_iter()
    .enumerate()
    {
        let panel_left = plot.left + index as i32 * (panel_width + gap);
        let panel = RECT {
            left: panel_left,
            top: plot.top,
            right: if index == 2 {
                plot.right
            } else {
                (panel_left + panel_width).min(plot.right)
            },
            bottom: plot.bottom,
        };
        unsafe {
            qicut_draw_heatmap(
                hdc,
                panel,
                values,
                wave.width as usize,
                wave.height as usize,
                palette,
                QiCutScopeDrawContext {
                    sampled_pixels: result.scopes.sampled_pixels,
                    vector_average_rgb: None,
                },
            );
        }
    }
    unsafe {
        qicut_draw_ire_graticule(hdc, rect, plot, 3);
    }
    for (index, name) in ["R", "G", "B"].into_iter().enumerate() {
        let panel_left = plot.left + index as i32 * (panel_width + gap);
        let panel = RECT {
            left: panel_left,
            top: plot.top,
            right: if index == 2 {
                plot.right
            } else {
                (panel_left + panel_width).min(plot.right)
            },
            bottom: plot.bottom,
        };
        unsafe {
            qicut_scope_text(hdc, panel.left + 3, panel.top + 3, name, QICUT_SCOPE_TEXT);
            qicut_scope_outline(hdc, panel, QICUT_SCOPE_BORDER);
        }
    }
}

unsafe fn qicut_draw_vectorscope(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    result: &QiCutColorScopesResult,
) {
    let side = ((rect.right - rect.left).min(rect.bottom - rect.top) - 6).max(16);
    let scope = RECT {
        left: rect.left + ((rect.right - rect.left) - side) / 2,
        top: rect.top + ((rect.bottom - rect.top) - side) / 2,
        right: rect.left + ((rect.right - rect.left) - side) / 2 + side,
        bottom: rect.top + ((rect.bottom - rect.top) - side) / 2 + side,
    };
    unsafe {
        qicut_draw_heatmap(
            hdc,
            scope,
            &result.scopes.vectorscope.density,
            result.scopes.vectorscope.width as usize,
            result.scopes.vectorscope.height as usize,
            QiCutScopePalette::Vectorscope,
            QiCutScopeDrawContext {
                sampled_pixels: result.scopes.sampled_pixels,
                vector_average_rgb: Some(result.scopes.vectorscope.average_rgb.as_slice()),
            },
        );
        let center = (
            (scope.left + scope.right) / 2,
            (scope.top + scope.bottom) / 2,
        );
        let radius = (side / 2 - 1).max(1);
        qicut_scope_circle(hdc, center, radius, QICUT_SCOPE_GRID);
        qicut_scope_circle(hdc, center, radius / 2, QICUT_SCOPE_GRID);
        qicut_scope_line(
            hdc,
            (center.0 - radius, center.1),
            (center.0 + radius, center.1),
            QICUT_SCOPE_GRID,
            1,
        );
        qicut_scope_line(
            hdc,
            (center.0, center.1 - radius),
            (center.0, center.1 + radius),
            QICUT_SCOPE_GRID,
            1,
        );
        let targets = &result.scopes.vectorscope.targets;
        let skin = targets.skin_line;
        qicut_scope_line(
            hdc,
            qicut_scope_point(scope, skin[0].x, skin[0].y),
            qicut_scope_point(scope, skin[1].x, skin[1].y),
            QICUT_SCOPE_WARNING,
            1,
        );
        for (name, point, color) in [
            ("R", targets.red, 0x000000FF),
            ("Y", targets.yellow, 0x0000FFFF),
            ("G", targets.green, 0x0000FF00),
            ("C", targets.cyan, 0x00FFFF00),
            ("B", targets.blue, 0x00FF0000),
            ("M", targets.magenta, 0x00FF00FF),
        ] {
            let (x, y) = qicut_scope_point(scope, point.x, point.y);
            qicut_scope_line(hdc, (x - 3, y - 3), (x + 3, y - 3), color, 1);
            qicut_scope_line(hdc, (x + 3, y - 3), (x + 3, y + 3), color, 1);
            qicut_scope_line(hdc, (x + 3, y + 3), (x - 3, y + 3), color, 1);
            qicut_scope_line(hdc, (x - 3, y + 3), (x - 3, y - 3), color, 1);
            qicut_scope_text(
                hdc,
                x + if point.x >= 64 { 8 } else { -12 },
                y - 5,
                name,
                QICUT_SCOPE_MUTED,
            );
        }
    }
}

unsafe fn qicut_scope_circle(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    center: (i32, i32),
    radius: i32,
    color: COLORREF,
) {
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let previous = SelectObject(hdc, pen.cast());
        let segments = 64_i32;
        for segment in 0..segments {
            let start = std::f64::consts::TAU * f64::from(segment) / f64::from(segments);
            let end = std::f64::consts::TAU * f64::from(segment + 1) / f64::from(segments);
            MoveToEx(
                hdc,
                center.0 + (f64::from(radius) * start.cos()).round() as i32,
                center.1 + (f64::from(radius) * start.sin()).round() as i32,
                std::ptr::null_mut(),
            );
            LineTo(
                hdc,
                center.0 + (f64::from(radius) * end.cos()).round() as i32,
                center.1 + (f64::from(radius) * end.sin()).round() as i32,
            );
        }
        SelectObject(hdc, previous);
        DeleteObject(pen.cast());
    }
}

fn qicut_density_bitmap(
    data: &[u32],
    width: usize,
    height: usize,
    palette: QiCutScopePalette,
    sampled_pixels: u64,
    vector_average_rgb: Option<&[[f32; 3]]>,
) -> Vec<u8> {
    let stride = (width * 3 + 3) & !3;
    let mut pixels = vec![0_u8; stride.saturating_mul(height)];
    let cell_count = width.saturating_mul(height).max(1) as f64;
    let pixels_per_cell = sampled_pixels as f64 / cell_count;
    let waveform_log_denominator = (pixels_per_cell * 6.0).ln_1p().max(f64::EPSILON);
    let vectorscope_log_denominator = (pixels_per_cell * 40.0).ln_1p().max(f64::EPSILON);
    for (index, count) in data
        .iter()
        .copied()
        .enumerate()
        .take(width.saturating_mul(height))
    {
        if count == 0 {
            continue;
        }
        let log_count = f64::from(count).ln_1p();
        let strength = match palette {
            QiCutScopePalette::Vectorscope => {
                (0.3 + 0.7 * log_count / vectorscope_log_denominator).min(1.0)
            }
            _ => ((50.0 + 205.0 * log_count / waveform_log_denominator) / 255.0).min(1.0),
        };
        let x = index % width;
        let y = index / width;
        let offset = y * stride + x * 3;
        let (red, green, blue) = match palette {
            QiCutScopePalette::Luma => (0.90 * strength, 0.95 * strength, 0.92 * strength),
            QiCutScopePalette::Red => (strength, 0.32 * strength, 0.30 * strength),
            QiCutScopePalette::Green => (0.35 * strength, strength, 0.42 * strength),
            QiCutScopePalette::Blue => (0.38 * strength, 0.55 * strength, strength),
            QiCutScopePalette::Vectorscope => {
                let color = vector_average_rgb
                    .and_then(|colors| colors.get(index))
                    .copied()
                    .unwrap_or([0.5; 3]);
                let color = [
                    f64::from(color[0]),
                    f64::from(color[1]),
                    f64::from(color[2]),
                ];
                let maximum = color[0].max(color[1]).max(color[2]).max(0.2);
                (
                    (0.35 + 0.65 * color[0] / maximum) * strength,
                    (0.35 + 0.65 * color[1] / maximum) * strength,
                    (0.35 + 0.65 * color[2] / maximum) * strength,
                )
            }
        };
        pixels[offset] = (blue * 255.0).round() as u8;
        pixels[offset + 1] = (green * 255.0).round() as u8;
        pixels[offset + 2] = (red * 255.0).round() as u8;
    }
    pixels
}
unsafe fn qicut_scope_bitmap(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    pixels: &[u8],
    source_width: i32,
    source_height: i32,
) {
    if source_width <= 0 || source_height <= 0 || rect.right <= rect.left || rect.bottom <= rect.top
    {
        return;
    }
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: source_width,
            biHeight: -source_height,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB,
            biSizeImage: pixels.len().min(u32::MAX as usize) as u32,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    unsafe {
        StretchDIBits(
            hdc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            0,
            0,
            source_width,
            source_height,
            pixels.as_ptr().cast::<c_void>(),
            &bitmap,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

unsafe fn qicut_scope_button(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    label: &str,
    color: COLORREF,
) {
    unsafe {
        qicut_scope_fill(hdc, rect, QICUT_SCOPE_BACKGROUND);
        qicut_scope_outline(hdc, rect, color);
        qicut_scope_text(hdc, rect.left + 4, rect.top + 3, label, color);
    }
}

unsafe fn qicut_scope_fill(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
) {
    let brush = unsafe { CreateSolidBrush(color) };
    if !brush.is_null() {
        unsafe {
            FillRect(hdc, &rect, brush);
            DeleteObject(brush.cast());
        }
    }
}

unsafe fn qicut_scope_outline(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
) {
    unsafe {
        qicut_scope_line(hdc, (rect.left, rect.top), (rect.right, rect.top), color, 1);
        qicut_scope_line(
            hdc,
            (rect.right - 1, rect.top),
            (rect.right - 1, rect.bottom),
            color,
            1,
        );
        qicut_scope_line(
            hdc,
            (rect.right, rect.bottom - 1),
            (rect.left, rect.bottom - 1),
            color,
            1,
        );
        qicut_scope_line(
            hdc,
            (rect.left, rect.bottom),
            (rect.left, rect.top),
            color,
            1,
        );
    }
}

unsafe fn qicut_scope_line(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    from: (i32, i32),
    to: (i32, i32),
    color: COLORREF,
    width: i32,
) {
    let pen = unsafe { CreatePen(PS_SOLID, width, color) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let previous = SelectObject(hdc, pen.cast());
        MoveToEx(hdc, from.0, from.1, std::ptr::null_mut());
        LineTo(hdc, to.0, to.1);
        SelectObject(hdc, previous);
        DeleteObject(pen.cast());
    }
}

fn qicut_scope_point(rect: RECT, x: u32, y: u32) -> (i32, i32) {
    (
        rect.left + (u64::from(x) * (rect.right - rect.left).max(1) as u64 / 128) as i32,
        rect.top + (u64::from(y) * (rect.bottom - rect.top).max(1) as u64 / 128) as i32,
    )
}

unsafe fn qicut_scope_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    text: &str,
    color: COLORREF,
) {
    let wide = text.encode_utf16().collect::<Vec<_>>();
    let length = wide.len().min(i32::MAX as usize) as i32;
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        TextOutW(hdc, x, y, wide.as_ptr(), length);
    }
}

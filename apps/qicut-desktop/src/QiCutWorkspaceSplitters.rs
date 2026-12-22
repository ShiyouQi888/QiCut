//! User-adjustable horizontal panel splitters for the native QiCut workspace.

use std::sync::{
    OnceLock,
    atomic::{AtomicI32, AtomicU8, Ordering},
};

use qicut_preferences::{QiCutWorkspaceLayoutPreferences, QiCutWorkspaceLayoutStore};

const QICUT_WORKSPACE_SPLITTER_IDLE: u8 = 0;
const QICUT_WORKSPACE_SPLITTER_MEDIA: u8 = 1;
const QICUT_WORKSPACE_SPLITTER_INSPECTOR: u8 = 2;
const QICUT_WORKSPACE_SPLITTER_WIDE_INSPECTOR: u8 = 3;
const QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS_DEFAULT: i32 = 280;
const QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS_DEFAULT: i32 = 220;
const QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS_DEFAULT: i32 = 340;
const QICUT_WORKSPACE_PANEL_MIN_CENTER_WIDTH_PX: i32 = 220;
const QICUT_WORKSPACE_PANEL_SPLITTER_HIT_SLOP_PX: i32 = 7;

static QICUT_WORKSPACE_LAYOUT_INITIALIZED: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS: AtomicI32 =
    AtomicI32::new(QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS_DEFAULT);
static QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS: AtomicI32 =
    AtomicI32::new(QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS_DEFAULT);
static QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS: AtomicI32 =
    AtomicI32::new(QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS_DEFAULT);
static QICUT_WORKSPACE_TIMELINE_PANEL_HEIGHT_PX: AtomicI32 = AtomicI32::new(0);
static QICUT_WORKSPACE_SPLITTER_DRAG: AtomicU8 = AtomicU8::new(QICUT_WORKSPACE_SPLITTER_IDLE);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QiCutWorkspaceSplitter {
    Media,
    Inspector,
}

pub(super) fn qicut_workspace_splitter_initialize() -> Result<(), String> {
    QICUT_WORKSPACE_LAYOUT_INITIALIZED
        .get_or_init(|| {
            let store = QiCutWorkspaceLayoutStore::for_current_user()
                .map_err(|error| format!("workspace layout preferences unavailable: {error}"))?;
            let preferences = store.load().map_err(|error| {
                format!("workspace layout preferences could not be loaded: {error}")
            })?;
            qicut_workspace_splitter_store_percentages(preferences);
            super::qicut_timeline::qicut_load_saved_timeline_panel_height(
                preferences.timeline_panel_height_px.map(i32::from),
            );
            Ok(())
        })
        .clone()
}

pub(super) fn qicut_workspace_media_panel_percent_tenths() -> i32 {
    let _ = qicut_workspace_splitter_initialize();
    QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS.load(Ordering::Relaxed)
}

pub(super) fn qicut_workspace_inspector_panel_percent_tenths(wide: bool) -> i32 {
    let _ = qicut_workspace_splitter_initialize();
    if wide {
        QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS.load(Ordering::Relaxed)
    } else {
        QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS.load(Ordering::Relaxed)
    }
}

pub(super) fn qicut_workspace_splitter_hit_test(
    x: i32,
    y: i32,
    workspace_top: i32,
    timeline_top: i32,
    media_panel_width: i32,
    inspector_panel_left: i32,
) -> Option<QiCutWorkspaceSplitter> {
    if !(workspace_top..timeline_top).contains(&y) {
        return None;
    }
    if x.abs_diff(media_panel_width) <= QICUT_WORKSPACE_PANEL_SPLITTER_HIT_SLOP_PX as u32 {
        Some(QiCutWorkspaceSplitter::Media)
    } else if x.abs_diff(inspector_panel_left) <= QICUT_WORKSPACE_PANEL_SPLITTER_HIT_SLOP_PX as u32
    {
        Some(QiCutWorkspaceSplitter::Inspector)
    } else {
        None
    }
}

pub(super) fn qicut_workspace_splitter_begin(
    splitter: QiCutWorkspaceSplitter,
    wide_inspector: bool,
) -> bool {
    let drag = match splitter {
        QiCutWorkspaceSplitter::Media => QICUT_WORKSPACE_SPLITTER_MEDIA,
        QiCutWorkspaceSplitter::Inspector if wide_inspector => {
            QICUT_WORKSPACE_SPLITTER_WIDE_INSPECTOR
        }
        QiCutWorkspaceSplitter::Inspector => QICUT_WORKSPACE_SPLITTER_INSPECTOR,
    };
    QICUT_WORKSPACE_SPLITTER_DRAG
        .compare_exchange(
            QICUT_WORKSPACE_SPLITTER_IDLE,
            drag,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
}

pub(super) fn qicut_workspace_splitter_active() -> bool {
    QICUT_WORKSPACE_SPLITTER_DRAG.load(Ordering::Acquire) != QICUT_WORKSPACE_SPLITTER_IDLE
}

pub(super) fn qicut_workspace_splitter_update(
    cursor_x: i32,
    client_width: i32,
    media_panel_width: i32,
    inspector_panel_width: i32,
) -> bool {
    let client_width = client_width.max(1);
    match QICUT_WORKSPACE_SPLITTER_DRAG.load(Ordering::Acquire) {
        QICUT_WORKSPACE_SPLITTER_MEDIA => {
            let maximum_width = client_width
                .saturating_sub(inspector_panel_width)
                .saturating_sub(QICUT_WORKSPACE_PANEL_MIN_CENTER_WIDTH_PX)
                .min(760)
                .min(client_width.saturating_mul(450) / 1_000)
                .clamp(1, 760);
            let panel_width = cursor_x.clamp(300.min(maximum_width), maximum_width);
            let percent_tenths = (panel_width.saturating_mul(1_000) / client_width).clamp(50, 450);
            QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS.store(percent_tenths, Ordering::Relaxed);
            true
        }
        QICUT_WORKSPACE_SPLITTER_INSPECTOR | QICUT_WORKSPACE_SPLITTER_WIDE_INSPECTOR => {
            let wide = QICUT_WORKSPACE_SPLITTER_DRAG.load(Ordering::Relaxed)
                == QICUT_WORKSPACE_SPLITTER_WIDE_INSPECTOR;
            let minimum_width = if wide { 400 } else { 280 };
            let maximum_percent_tenths = if wide { 500 } else { 420 };
            let maximum_width = client_width
                .saturating_sub(media_panel_width)
                .saturating_sub(QICUT_WORKSPACE_PANEL_MIN_CENTER_WIDTH_PX)
                .min(client_width.saturating_sub(390))
                .min(if wide { 540 } else { 600 })
                .min(client_width.saturating_mul(maximum_percent_tenths) / 1_000)
                .clamp(1, if wide { 540 } else { 600 });
            let panel_width = client_width
                .saturating_sub(cursor_x)
                .clamp(minimum_width.min(maximum_width), maximum_width);
            let percent_tenths = (panel_width.saturating_mul(1_000) / client_width)
                .clamp(50, maximum_percent_tenths);
            if wide {
                QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS
                    .store(percent_tenths, Ordering::Relaxed);
            } else {
                QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS
                    .store(percent_tenths, Ordering::Relaxed);
            }
            true
        }
        _ => false,
    }
}

pub(super) fn qicut_workspace_splitter_finish() -> Result<(), String> {
    let drag = QICUT_WORKSPACE_SPLITTER_DRAG.swap(QICUT_WORKSPACE_SPLITTER_IDLE, Ordering::AcqRel);
    if drag == QICUT_WORKSPACE_SPLITTER_IDLE {
        return Ok(());
    }
    qicut_workspace_splitter_save()?;
    Ok(())
}

pub(super) fn qicut_workspace_splitter_save_timeline_panel_height(
    height_px: i32,
) -> Result<(), String> {
    QICUT_WORKSPACE_TIMELINE_PANEL_HEIGHT_PX.store(height_px.clamp(150, 16_384), Ordering::Relaxed);
    qicut_workspace_splitter_save()
}

fn qicut_workspace_splitter_save() -> Result<(), String> {
    let store = QiCutWorkspaceLayoutStore::for_current_user()
        .map_err(|error| format!("workspace layout preferences unavailable: {error}"))?;
    store
        .save(QiCutWorkspaceLayoutPreferences {
            media_panel_percent_tenths: QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS
                .load(Ordering::Relaxed) as u16,
            inspector_panel_percent_tenths: QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS
                .load(Ordering::Relaxed) as u16,
            wide_inspector_panel_percent_tenths: QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS
                .load(Ordering::Relaxed) as u16,
            timeline_panel_height_px: match QICUT_WORKSPACE_TIMELINE_PANEL_HEIGHT_PX
                .load(Ordering::Relaxed)
            {
                0 => None,
                height => Some(height as u16),
            },
        })
        .map_err(|error| format!("workspace layout preferences could not be saved: {error}"))
}

fn qicut_workspace_splitter_store_percentages(preferences: QiCutWorkspaceLayoutPreferences) {
    QICUT_WORKSPACE_MEDIA_PANEL_PERCENT_TENTHS.store(
        i32::from(preferences.media_panel_percent_tenths),
        Ordering::Relaxed,
    );
    QICUT_WORKSPACE_INSPECTOR_PANEL_PERCENT_TENTHS.store(
        i32::from(preferences.inspector_panel_percent_tenths),
        Ordering::Relaxed,
    );
    QICUT_WORKSPACE_WIDE_INSPECTOR_PANEL_PERCENT_TENTHS.store(
        i32::from(preferences.wide_inspector_panel_percent_tenths),
        Ordering::Relaxed,
    );
    QICUT_WORKSPACE_TIMELINE_PANEL_HEIGHT_PX.store(
        i32::from(preferences.timeline_panel_height_px.unwrap_or_default()),
        Ordering::Relaxed,
    );
}

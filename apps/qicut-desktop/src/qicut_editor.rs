use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use qicut_core::{
    QICUT_DESKTOP_CONTEXT_FILE_NAME, QiCutClipDuplicateTarget, QiCutClipMoveTarget,
    QiCutEditCommand, QiCutMediaImportRequest, QiCutProjectStore,
};
use qicut_ipc::{
    QICUT_DESKTOP_IPC_SCHEMA_VERSION, QICUT_DESKTOP_PLAYBACK_SOLO_TRACK_LIMIT,
    QiCutDesktopIpcEndpoint, QiCutPlaybackAction, QiCutPlaybackControlRequest,
    QiCutPlaybackControlResponse, QiCutPlaybackRange, qicut_read_playback_control_request,
    qicut_write_playback_control_response,
};
use qicut_media::{QiCutBuiltinSound, QiCutMediaProbe, qicut_builtin_sound};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAsset, QiCutAssetKind, QiCutAssetProvenance, QiCutBlendMode,
    QiCutCanvasAuthor, QiCutCanvasBoard, QiCutCanvasColor, QiCutCanvasEdge, QiCutCanvasEdit,
    QiCutCanvasGeneration, QiCutCanvasMediaKind, QiCutCanvasNode, QiCutCanvasNodeKind,
    QiCutCaptionCue, QiCutCaptionVisualStyle, QiCutClip, QiCutClipSource, QiCutClipVisual,
    QiCutColorAdjust, QiCutColorWheels, QiCutEasing, QiCutEffect, QiCutKeyframe, QiCutMask,
    QiCutMaskFade, QiCutMaskShape, QiCutMaskStroke, QiCutMaskStrokePosition, QiCutProject,
    QiCutRational, QiCutReviewAnnotation, QiCutReviewRegion, QiCutReviewReply, QiCutSequence,
    QiCutTextAnimation, QiCutTrack, QiCutTrackKind, QiCutTransformAnchor, QiCutValue,
    qicut_caption_cue_id, qicut_caption_visual_style_from_styles, qicut_parse_webvtt_document,
    qicut_snap_clip_start_excluding, qicut_update_caption_visual_styles,
};
use qicut_render::{
    QiCutAudioPcmStream, QiCutRenderEngine, QiCutRenderOptions, QiCutRenderSession,
    QiCutVideoFrame, QiCutVideoFrameStream, QiCutWaveformPoint,
};
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};

use super::qicut_audio_output::{
    QICUT_AUDIO_BUFFER_BYTES, QICUT_AUDIO_BUFFER_COUNT, QICUT_AUDIO_SAMPLE_RATE,
    QiCutWaveAudioOutput,
};
use crate::qicut_window::QICUT_WM_REFRESH;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::InvalidateRect,
    UI::WindowsAndMessaging::{GetClientRect, PostMessageW},
};

pub(super) static QICUT_STATE: OnceLock<Mutex<QiCutDesktopState>> = OnceLock::new();
static QICUT_DESKTOP_IPC: OnceLock<QiCutDesktopIpcEndpoint> = OnceLock::new();
static QICUT_WAVEFORM_QUEUE: OnceLock<Mutex<QiCutWaveformQueue>> = OnceLock::new();
static QICUT_CANVAS_THUMBNAIL_QUEUE: OnceLock<Mutex<QiCutCanvasThumbnailQueue>> = OnceLock::new();

const QICUT_CANVAS_THUMBNAIL_WIDTH: u32 = 256;
const QICUT_CANVAS_THUMBNAIL_HEIGHT: u32 = 144;
const QICUT_CANVAS_THUMBNAIL_CACHE_LIMIT: usize = 96;
const QICUT_CANVAS_THUMBNAIL_QUEUE_LIMIT: usize = 64;
const QICUT_CANVAS_THUMBNAIL_REQUEST_BATCH: usize = 16;

pub(super) const QICUT_INSPECTOR_EFFECTS_TOP: i32 = 444;
pub(super) const QICUT_INSPECTOR_MODE_TOP: i32 = 414;
pub(super) const QICUT_INSPECTOR_MODE_TAB_WIDTH: i32 = 26;
pub(super) const QICUT_INSPECTOR_PANEL_TOP: i32 = 444;
pub(super) const QICUT_INSPECTOR_COLOR_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_COLOR_ROW_HEIGHT: i32 = 22;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y: i32 = 552;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_RADIUS: i32 = 54;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP: i32 = 612;
pub(super) const QICUT_INSPECTOR_EFFECT_ADD_TOP: i32 = 466;
pub(super) const QICUT_INSPECTOR_EFFECT_LIST_TOP: i32 = 494;
pub(super) const QICUT_INSPECTOR_EFFECT_ROW_HEIGHT: i32 = 22;
pub(super) const QICUT_INSPECTOR_CURVE_GRAPH_TOP: i32 = 494;
pub(super) const QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT: i32 = 80;
pub(super) const QICUT_INSPECTOR_CURVE_LIST_TOP: i32 = 580;
pub(super) const QICUT_INSPECTOR_BLEND_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_BLEND_ROW_HEIGHT: i32 = 22;
pub(super) const QICUT_INSPECTOR_CROP_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_CROP_ROW_HEIGHT: i32 = 24;
pub(super) const QICUT_INSPECTOR_MASK_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_MASK_ROW_HEIGHT: i32 = 24;
pub(super) const QICUT_INSPECTOR_MASK_ROW_COUNT: usize = 7;
pub(super) const QICUT_INSPECTOR_ANCHOR_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT: i32 = 24;
pub(super) const QICUT_CANVAS_ORIGIN_X: i32 = 236;
pub(super) const QICUT_CANVAS_ORIGIN_Y: i32 = 96;
pub(super) const QICUT_CANVAS_CARD_WIDTH: i32 = 224;
pub(super) const QICUT_CANVAS_CARD_HEIGHT: i32 = 120;

pub(super) fn qicut_start_playback_control_server(hwnd: HWND) -> Result<(), String> {
    if QICUT_DESKTOP_IPC.get().is_some() {
        return Ok(());
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|error| format!("Could not start QiCut desktop playback IPC: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("Could not configure QiCut desktop playback IPC: {error}"))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("Could not read QiCut desktop IPC address: {error}"))?;
    if !address.ip().is_loopback() {
        return Err("QiCut desktop playback IPC did not bind to loopback".to_owned());
    }
    let endpoint = QiCutDesktopIpcEndpoint {
        address: address.to_string(),
        token: qicut_desktop_ipc_token()?,
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Could not create QiCut desktop IPC runtime: {error}"))?;
    let server_endpoint = endpoint.clone();
    let window_handle = hwnd as isize;
    thread::Builder::new()
        .name("qicut-playback-ipc".to_owned())
        .spawn(move || {
            runtime.block_on(async move {
                let listener = match TcpListener::from_std(listener) {
                    Ok(listener) => listener,
                    Err(_) => return,
                };
                let connection_limit = Arc::new(Semaphore::new(16));
                loop {
                    let Ok((stream, _)) = listener.accept().await else {
                        continue;
                    };
                    let Ok(connection_permit) = Arc::clone(&connection_limit).try_acquire_owned()
                    else {
                        continue;
                    };
                    let endpoint = server_endpoint.clone();
                    tokio::spawn(async move {
                        let _connection_permit = connection_permit;
                        qicut_serve_playback_control(stream, endpoint, window_handle).await;
                    });
                }
            });
        })
        .map_err(|error| format!("Could not launch QiCut desktop IPC worker: {error}"))?;
    QICUT_DESKTOP_IPC
        .set(endpoint)
        .map_err(|_| "QiCut desktop playback IPC was already initialized".to_owned())?;
    Ok(())
}

fn qicut_desktop_ipc_token() -> Result<String, String> {
    let mut random_bytes = [0_u8; 16];
    getrandom::fill(&mut random_bytes)
        .map_err(|error| format!("Could not create a QiCut desktop IPC session token: {error}"))?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut token = String::with_capacity(32);
    for byte in random_bytes {
        token.push(HEX[usize::from(byte >> 4)] as char);
        token.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    Ok(token)
}

async fn qicut_serve_playback_control(
    mut stream: tokio::net::TcpStream,
    endpoint: QiCutDesktopIpcEndpoint,
    window_handle: isize,
) {
    let Ok(Ok(request)) = timeout(
        Duration::from_secs(2),
        qicut_read_playback_control_request(&mut stream),
    )
    .await
    else {
        return;
    };
    if request.schema_version != QICUT_DESKTOP_IPC_SCHEMA_VERSION
        || !qicut_desktop_ipc_secret_matches(&endpoint.token, &request.token)
        || request.request_id.is_empty()
        || request.request_id.len() > 96
        || !request
            .request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        || request.project_id.is_empty()
        || request.project_id.len() > 256
    {
        return;
    }
    let response = qicut_apply_desktop_playback_control(&request, window_handle);
    let _ = timeout(
        Duration::from_secs(2),
        qicut_write_playback_control_response(&mut stream, &response),
    )
    .await;
}

fn qicut_desktop_ipc_secret_matches(expected: &str, actual: &str) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    expected
        .bytes()
        .zip(actual.bytes())
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

fn qicut_apply_desktop_playback_control(
    request: &QiCutPlaybackControlRequest,
    window_handle: isize,
) -> QiCutPlaybackControlResponse {
    let identity = qicut_lock_state().and_then(|state| {
        let project = state.project.as_ref()?;
        let sequence_id = state.selected_sequence_id.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| &sequence.id == sequence_id)?;
        Some((
            project.project_id.clone(),
            sequence.id.clone(),
            qicut_sequence_duration_us(sequence),
            state.playhead_us,
            state.playback.is_some(),
            state.busy,
        ))
    });
    let Some((project_id, sequence_id, duration_us, _, _, _)) = identity.as_ref() else {
        return qicut_playback_control_error(
            request,
            "QiCut desktop project or sequence is unavailable",
        );
    };
    if project_id != &request.project_id {
        return qicut_playback_control_error(
            request,
            "The active QiCut desktop project does not match the request",
        );
    }
    if request
        .sequence_id
        .as_ref()
        .is_some_and(|requested| requested != sequence_id)
    {
        return qicut_playback_control_error(
            request,
            "The requested sequence is not selected in the QiCut desktop",
        );
    }
    let (sequence_id, duration_us, playing, busy) = (
        sequence_id.clone(),
        *duration_us,
        identity.as_ref().is_some_and(|identity| identity.4),
        identity.as_ref().is_some_and(|identity| identity.5),
    );
    let command_result = match &request.action {
        QiCutPlaybackAction::Play if busy => {
            Err("Wait for the current render or import to finish".to_owned())
        }
        QiCutPlaybackAction::Play if !playing => qicut_toggle_playback().map(|_| ()),
        QiCutPlaybackAction::Play => Ok(()),
        QiCutPlaybackAction::Pause if busy && playing => {
            Err("Wait for the current render or import to finish".to_owned())
        }
        QiCutPlaybackAction::Pause if playing => qicut_toggle_playback().map(|_| ()),
        QiCutPlaybackAction::Pause => Ok(()),
        QiCutPlaybackAction::Seek { time_us } if *time_us > duration_us => Err(format!(
            "Seek time {time_us} exceeds the selected sequence duration {duration_us}"
        )),
        QiCutPlaybackAction::Seek { time_us } => {
            qicut_set_playhead(*time_us);
            Ok(())
        }
        QiCutPlaybackAction::SetSoloTracks { track_ids } => {
            qicut_set_playback_solo_tracks(&sequence_id, track_ids.clone()).map(|_| ())
        }
        QiCutPlaybackAction::SetRange { start_us, end_us } => {
            qicut_set_marked_timeline_range(*start_us, *end_us).map(|_| ())
        }
        QiCutPlaybackAction::ClearRange => {
            qicut_clear_marked_timeline_range(&sequence_id);
            Ok(())
        }
        QiCutPlaybackAction::PlayRange if busy => {
            Err("Wait for the current render or import to finish".to_owned())
        }
        QiCutPlaybackAction::PlayRange => qicut_play_marked_timeline_range().map(|_| ()),
    };
    if let Err(message) = command_result {
        return qicut_playback_control_error(request, &message);
    }
    unsafe {
        PostMessageW(window_handle as HWND, QICUT_WM_REFRESH, 0, 0);
    }
    let state = qicut_lock_state();
    QiCutPlaybackControlResponse {
        schema_version: QICUT_DESKTOP_IPC_SCHEMA_VERSION,
        request_id: request.request_id.clone(),
        project_id: request.project_id.clone(),
        sequence_id: Some(sequence_id.clone()),
        ok: true,
        playing: state.as_ref().is_some_and(|state| state.playback.is_some()),
        playhead_us: state.as_ref().map_or(0, |state| state.playhead_us),
        solo_track_ids: state.as_ref().map_or_else(Vec::new, |state| {
            qicut_ordered_playback_solo_track_ids(state)
        }),
        marked_range: state.as_ref().and_then(|state| {
            state
                .timeline_range
                .as_ref()
                .filter(|(range_sequence_id, _)| range_sequence_id == &sequence_id)
                .map(|(_, range)| range.clone())
        }),
        error: None,
    }
}

fn qicut_playback_control_error(
    request: &QiCutPlaybackControlRequest,
    message: &str,
) -> QiCutPlaybackControlResponse {
    let state = qicut_lock_state();
    QiCutPlaybackControlResponse {
        schema_version: QICUT_DESKTOP_IPC_SCHEMA_VERSION,
        request_id: request.request_id.clone(),
        project_id: request.project_id.clone(),
        sequence_id: state
            .as_ref()
            .and_then(|state| state.selected_sequence_id.clone()),
        ok: false,
        playing: state.as_ref().is_some_and(|state| state.playback.is_some()),
        playhead_us: state.as_ref().map_or(0, |state| state.playhead_us),
        solo_track_ids: state.as_ref().map_or_else(Vec::new, |state| {
            qicut_ordered_playback_solo_track_ids(state)
        }),
        marked_range: state.as_ref().and_then(|state| {
            state
                .timeline_range
                .as_ref()
                .filter(|(range_sequence_id, _)| {
                    Some(range_sequence_id) == state.selected_sequence_id.as_ref()
                })
                .map(|(_, range)| range.clone())
        }),
        error: Some(message.to_owned()),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutDesktopInspectorMode {
    #[default]
    Animation,
    TextAnimation,
    Color,
    ColorScopes,
    ColorWheels,
    Effects,
    Blend,
    Crop,
    Mask,
    Transform,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutDesktopColorScopeView {
    Histogram,
    #[default]
    Waveform,
    RgbParade,
    Vectorscope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutDesktopColorScopeTarget {
    #[default]
    Sequence,
    Clip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QiCutDesktopColorScopeKey {
    pub(super) project_path: PathBuf,
    pub(super) project_revision: u64,
    pub(super) sequence_id: String,
    pub(super) clip_id: Option<String>,
    pub(super) time_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopMaskField {
    PositionX,
    PositionY,
    Width,
    Height,
    Rotation,
    Feather,
    Radius,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopMaskFadeSide {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutDesktopColorWheelZone {
    Shadows,
    #[default]
    Midtones,
    Highlights,
}

impl QiCutDesktopColorWheelZone {
    pub(super) fn qicut_label(self) -> &'static str {
        match self {
            Self::Shadows => "Shadows",
            Self::Midtones => "Midtones",
            Self::Highlights => "Highlights",
        }
    }

    pub(super) fn qicut_short_label(self) -> &'static str {
        match self {
            Self::Shadows => "SHAD",
            Self::Midtones => "MID",
            Self::Highlights => "HIGH",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutRgbCurveChannel {
    #[default]
    Master,
    Red,
    Green,
    Blue,
}

impl QiCutRgbCurveChannel {
    pub(super) fn qicut_label(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutHueCurveChannel {
    #[default]
    HueHue,
    HueSat,
    HueLum,
    LumSat,
    SatSat,
    LumLum,
    SatLum,
    HueFx,
}

impl QiCutHueCurveChannel {
    pub(super) fn qicut_label(self) -> &'static str {
        match self {
            Self::HueHue => "Hue-Hue",
            Self::HueSat => "Hue-Sat",
            Self::HueLum => "Hue-Lum",
            Self::LumSat => "Lum-Sat",
            Self::SatSat => "Sat-Sat",
            Self::LumLum => "Lum-Lum",
            Self::SatLum => "Sat-Lum",
            Self::HueFx => "Hue-Fx",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum QiCutDesktopCropEdge {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum QiCutDesktopAnchorAxis {
    X,
    Y,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutDesktopColorProperty {
    Temperature,
    Tint,
    Exposure,
    Contrast,
    Highlights,
    Shadows,
    Saturation,
}

#[derive(Default)]
pub(super) struct QiCutDesktopState {
    pub(super) store: Option<QiCutProjectStore>,
    pub(super) project: Option<QiCutProject>,
    pub(super) manifest_path: Option<PathBuf>,
    pub(super) selected_sequence_id: Option<String>,
    pub(super) selected_track_id: Option<String>,
    pub(super) selected_clip_id: Option<String>,
    pub(super) selected_clip_ids: Vec<String>,
    pub(super) selected_composition_layer_id: Option<String>,
    pub(super) selected_caption_id: Option<String>,
    pub(super) selected_review_annotation_id: Option<String>,
    pub(super) selected_review_reply_id: Option<String>,
    pub(super) review_panel_open: bool,
    pub(super) canvas_panel_open: bool,
    pub(super) selected_canvas_board_id: Option<String>,
    pub(super) selected_canvas_node_ids: Vec<String>,
    pub(super) canvas_pan_x: i32,
    pub(super) canvas_pan_y: i32,
    canvas_drag: Option<QiCutCanvasDrag>,
    pub(super) review_annotation_scroll: usize,
    pub(super) review_annotation_wheel_remainder: i32,
    pub(super) review_reply_scroll: usize,
    pub(super) review_reply_wheel_remainder: i32,
    pub(super) review_region_preview: Option<(String, QiCutReviewRegion)>,
    review_region_drag: Option<QiCutReviewRegionDrag>,
    pub(super) selected_asset_id: Option<String>,
    pub(super) sequence_settings_open: bool,
    pub(super) media_search: String,
    pub(super) media_asset_scroll: usize,
    pub(super) media_wheel_remainder: i32,
    pub(super) timeline_drag: Option<QiCutTimelineDrag>,
    pub(super) timeline_marquee: Option<super::qicut_timeline_selection::QiCutTimelineMarquee>,
    pub(super) timeline_snap_guide_us: Option<u64>,
    pub(super) timeline_scrub: Option<QiCutTimelineScrub>,
    pub(super) timeline_range_drag: Option<QiCutTimelineRangeDrag>,
    pub(super) timeline_range: Option<(String, QiCutPlaybackRange)>,
    pub(super) timeline_zoom: f64,
    pub(super) timeline_snap_enabled: bool,
    pub(super) timeline_scroll_us: u64,
    pub(super) timeline_track_scroll: usize,
    pub(super) timeline_vertical_wheel_remainder: i32,
    pub(super) timeline_horizontal_wheel_remainder: i32,
    pub(super) inspector_effect_wheel_remainder: i32,
    pub(super) inspector_effect_scroll: usize,
    pub(super) inspector_curve_effect_index: Option<usize>,
    pub(super) inspector_curve_graph_drag: Option<QiCutCurveGraphDrag>,
    pub(super) inspector_rgb_curve_channel: QiCutRgbCurveChannel,
    pub(super) inspector_hue_curve_channel: QiCutHueCurveChannel,
    pub(super) inspector_color_wheel_zone: QiCutDesktopColorWheelZone,
    pub(super) inspector_color_scope_view: QiCutDesktopColorScopeView,
    pub(super) inspector_color_scope_target: QiCutDesktopColorScopeTarget,
    pub(super) color_scope_result: Option<qicut_render::QiCutColorScopesResult>,
    pub(super) color_scope_result_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_pending_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_attempted_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_error: Option<String>,
    pub(super) inspector_blend_scroll: usize,
    pub(super) inspector_mode: QiCutDesktopInspectorMode,
    pub(super) playhead_us: u64,
    pub(super) playback_solo_track_ids: HashSet<String>,
    pub(super) preview: Option<QiCutPreviewFrame>,
    playback: Option<QiCutPlaybackState>,
    pub(super) canvas_thumbnail_cache: HashMap<(String, String), QiCutPreviewFrame>,
    canvas_thumbnail_order: VecDeque<(String, String)>,
    canvas_thumbnail_pending: HashSet<(String, String)>,
    pub(super) canvas_thumbnail_failed: HashSet<(String, String)>,
    pub(super) waveform_cache: HashMap<(PathBuf, String, String), Vec<QiCutWaveformPoint>>,
    waveform_pending: HashSet<(PathBuf, String, String, u64, u64)>,
    waveform_completed: HashSet<(PathBuf, String, String, u64, u64)>,
    pub(super) status: String,
    pub(super) busy: bool,
    last_external_sync_ms: u128,
    last_context_json: Option<String>,
    last_context_write_ms: u128,
}

fn qicut_prune_playback_solo_track_ids(state: &mut QiCutDesktopState) {
    let valid_track_ids = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .map(|sequence| {
            sequence
                .tracks
                .iter()
                .filter(|track| track.kind != QiCutTrackKind::Captions)
                .map(|track| track.id.clone())
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default();
    state
        .playback_solo_track_ids
        .retain(|track_id| valid_track_ids.contains(track_id));
}

fn qicut_prune_marked_timeline_range(state: &mut QiCutDesktopState) {
    let Some((range_sequence_id, range)) = state.timeline_range.as_ref() else {
        return;
    };
    let valid = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == *range_sequence_id)
        })
        .is_some_and(|sequence| {
            let duration_us = qicut_sequence_duration_us(sequence);
            range.start_us < range.end_us && range.end_us <= duration_us
        });
    if !valid {
        state.timeline_range = None;
    }
}

fn qicut_ordered_playback_solo_track_ids(state: &QiCutDesktopState) -> Vec<String> {
    state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .map(|sequence| {
            sequence
                .tracks
                .iter()
                .filter(|track| state.playback_solo_track_ids.contains(&track.id))
                .map(|track| track.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

struct QiCutWaveformJob {
    project_path: PathBuf,
    asset_id: String,
    relative_path: String,
    ranges: Vec<(u64, u64)>,
    store: QiCutProjectStore,
    project: QiCutProject,
}

#[derive(Default)]
struct QiCutWaveformQueue {
    jobs: VecDeque<QiCutWaveformJob>,
    worker_running: bool,
}

struct QiCutCanvasThumbnailJob {
    project_path: PathBuf,
    asset_id: String,
    relative_path: String,
    store: QiCutProjectStore,
    project: Arc<QiCutProject>,
}

#[derive(Default)]
struct QiCutCanvasThumbnailQueue {
    jobs: VecDeque<QiCutCanvasThumbnailJob>,
    worker_running: bool,
}

struct QiCutCanvasDrag {
    board_id: String,
    node_id: String,
    start_x: i32,
    start_y: i32,
    original_x: f64,
    original_y: f64,
    member_positions: Vec<(String, f64, f64)>,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutCurveChannelSelection {
    Rgb(QiCutRgbCurveChannel),
    Hue(QiCutHueCurveChannel),
}

pub(super) struct QiCutCurveGraphDrag {
    pub(super) clip_id: String,
    pub(super) effect_index: usize,
    pub(super) point_index: usize,
    pub(super) expected_revision: u64,
    pub(super) channel: QiCutCurveChannelSelection,
    pub(super) y_min: f64,
    pub(super) y_max: f64,
    pub(super) original_effects: Vec<QiCutEffect>,
    pub(super) preview_effects: Vec<QiCutEffect>,
}

pub(super) struct QiCutTimelineDrag {
    clip_id: String,
    move_targets: Vec<QiCutClipMoveTarget>,
    moving_clip_ids: BTreeSet<String>,
    preview_start_us: Option<u64>,
    kind: QiCutTimelineDragKind,
    start_x: i32,
    original_start_us: u64,
    original_source_in_us: u64,
    original_source_out_us: u64,
    source_limit_us: Option<u64>,
    playback_rate: QiCutRational,
    timeline_duration_us: u64,
    timeline_width_px: f64,
    snap_enabled: bool,
    snap_tolerance_us: u64,
}

#[derive(Clone)]
struct QiCutReviewRegionDrag {
    annotation_id: String,
    start_x: f64,
    start_y: f64,
    image_width: u32,
    image_height: u32,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutTimelineDragKind {
    Move,
    TrimStart,
    TrimEnd,
}

pub(super) struct QiCutTimelineDragStart {
    pub(super) clip_id: String,
    pub(super) additive_selection: bool,
    pub(super) start_us: u64,
    pub(super) source_in_us: u64,
    pub(super) source_out_us: u64,
    pub(super) playback_rate: QiCutRational,
    pub(super) kind: QiCutTimelineDragKind,
    pub(super) start_x: i32,
    pub(super) timeline_duration_us: u64,
    pub(super) timeline_width_px: f64,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutTimelineScrub {
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
}

pub(super) struct QiCutTimelineRangeDrag {
    pub(super) sequence_id: String,
    pub(super) anchor_us: u64,
    pub(super) current_us: u64,
    start_x: i32,
    pub(super) dragged: bool,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
}

pub(super) struct QiCutTimelineRangeDragStart {
    pub(super) sequence_id: String,
    pub(super) frame_rate: QiCutRational,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutDesktopClipProperty {
    PositionX,
    PositionY,
    Opacity,
    Rotation,
    Size,
    PlaybackRate,
    AudioGain,
    AudioPan,
    FadeIn,
    FadeOut,
    Enabled,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutDesktopTrackState {
    Enabled,
    Muted,
    Locked,
}

pub(super) struct QiCutPreviewFrame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra_pixels: Vec<u8>,
}

struct QiCutPlaybackState {
    receiver: Receiver<Result<QiCutPlaybackFrame, String>>,
    cancel: Arc<AtomicBool>,
    clock_us: Arc<AtomicU64>,
    audio_started: Arc<AtomicBool>,
}

struct QiCutPlaybackFrame {
    preview: QiCutPreviewFrame,
}

struct QiCutPlaybackJob {
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    start_us: u64,
    duration_us: u64,
    frame_rate: QiCutRational,
    cancel: Arc<AtomicBool>,
    clock_us: Arc<AtomicU64>,
    audio_started: Arc<AtomicBool>,
    sender: SyncSender<Result<QiCutPlaybackFrame, String>>,
}

pub(super) fn qicut_initial_state(
    manifest_path: Option<PathBuf>,
) -> Result<QiCutDesktopState, String> {
    let Some(path) = manifest_path else {
        return Ok(QiCutDesktopState {
            status: "Create a project or open a QiCut.project.json file.".to_owned(),
            ..QiCutDesktopState::default()
        });
    };
    qicut_open_project_state(path)
}

pub(super) fn qicut_lock_state() -> Option<MutexGuard<'static, QiCutDesktopState>> {
    QICUT_STATE.get()?.lock().ok()
}

pub(super) fn qicut_sync_external_project() -> bool {
    let now_ms = qicut_unix_time_ms();
    let store = {
        let Some(mut state) = qicut_lock_state() else {
            return false;
        };
        if now_ms.saturating_sub(state.last_external_sync_ms) < 250 {
            return false;
        }
        state.last_external_sync_ms = now_ms;
        let Some(store) = state.store.clone() else {
            return false;
        };
        store
    };
    let Ok(project) = store.snapshot() else {
        return false;
    };
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state
        .project
        .as_ref()
        .is_some_and(|current| current.revision == project.revision)
    {
        return false;
    }
    qicut_stop_playback_locked(&mut state);
    if !project
        .sequences
        .iter()
        .any(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    {
        state.selected_sequence_id = project
            .sequences
            .first()
            .map(|sequence| sequence.id.clone());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref());
    if !sequence.is_some_and(|sequence| {
        sequence
            .tracks
            .iter()
            .any(|track| Some(&track.id) == state.selected_track_id.as_ref())
    }) {
        state.selected_track_id = sequence
            .and_then(|sequence| sequence.tracks.first())
            .map(|track| track.id.clone());
    }
    if state.selected_clip_id.as_ref().is_some_and(|id| {
        !sequence.is_some_and(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.clips.iter().any(|clip| &clip.id == id))
        })
    }) {
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
    }
    if state.selected_caption_id.as_ref().is_some_and(|id| {
        !sequence.is_some_and(|sequence| {
            sequence
                .tracks
                .iter()
                .any(|track| track.captions.iter().any(|caption| &caption.id == id))
        })
    }) {
        state.selected_caption_id = None;
    }
    if state
        .selected_review_annotation_id
        .as_ref()
        .is_some_and(|id| {
            !project
                .review_annotations
                .iter()
                .any(|annotation| &annotation.id == id)
        })
    {
        state.selected_review_annotation_id = None;
        state.review_region_preview = None;
    }
    if state
        .selected_asset_id
        .as_ref()
        .is_some_and(|id| !project.assets.iter().any(|asset| &asset.id == id))
    {
        state.selected_asset_id = None;
    }
    if state
        .selected_canvas_board_id
        .as_ref()
        .is_some_and(|id| !project.canvases.iter().any(|board| &board.id == id))
    {
        state.selected_canvas_board_id = project.canvases.first().map(|board| board.id.clone());
    }
    let selected_board = state
        .selected_canvas_board_id
        .as_deref()
        .and_then(|board_id| project.canvases.iter().find(|board| board.id == board_id));
    state.selected_canvas_node_ids.retain(|node_id| {
        selected_board.is_some_and(|board| board.nodes.iter().any(|node| node.id == *node_id))
    });
    state.project = Some(project);
    qicut_prune_playback_solo_track_ids(&mut state);
    qicut_prune_marked_timeline_range(&mut state);
    state.preview = None;
    state.status = "Project updated by another QiCut client".to_owned();
    true
}

pub(super) fn qicut_publish_desktop_context() {
    let now_ms = qicut_unix_time_ms();
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let (Some(project), Some(manifest_path)) =
        (state.project.as_ref(), state.manifest_path.as_ref())
    else {
        return;
    };
    let Some(project_root) = manifest_path.parent() else {
        return;
    };
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref());
    let clip_context = sequence.and_then(|sequence| {
        sequence.tracks.iter().find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| Some(&clip.id) == state.selected_clip_id.as_ref())
                .map(|clip| {
                    serde_json::json!({
                        "id": clip.id,
                        "track_id": track.id,
                        "asset_id": match &clip.source {
                            QiCutClipSource::Asset { asset_id } => Some(asset_id),
                            QiCutClipSource::Composition { .. } => None,
                        },
                        "source": clip.source,
                        "start_us": clip.start_us,
                        "end_us": clip.start_us.saturating_add(clip.timeline_duration_us().unwrap_or_default()),
                        "source_in_us": clip.source_in_us,
                        "source_out_us": clip.source_out_us,
                    })
                })
        })
    });
    let caption_context = sequence.and_then(|sequence| {
        sequence.tracks.iter().find_map(|track| {
            track
                .captions
                .iter()
                .find(|caption| Some(&caption.id) == state.selected_caption_id.as_ref())
                .map(|caption| {
                    serde_json::json!({
                        "id": caption.id,
                        "track_id": track.id,
                        "start_us": caption.start_us,
                        "end_us": caption.end_us,
                        "text": caption.text,
                    })
                })
        })
    });
    let annotation_context = project
        .review_annotations
        .iter()
        .find(|annotation| Some(&annotation.id) == state.selected_review_annotation_id.as_ref())
        .map(|annotation| {
            serde_json::json!({
                "id": annotation.id,
                "sequence_id": annotation.sequence_id,
                "start_us": annotation.start_us,
                "end_us": annotation.end_us,
                "body": annotation.body,
                "resolved": annotation.resolved,
                "region": annotation.region,
            })
        });
    let asset_context = project
        .assets
        .iter()
        .find(|asset| Some(&asset.id) == state.selected_asset_id.as_ref())
        .map(|asset| {
            serde_json::json!({
                "id": asset.id,
                "relative_path": asset.relative_path,
                "kind": asset.kind,
                "duration_us": asset.duration_us,
            })
        });
    let sequence_context = sequence.map(|sequence| {
        serde_json::json!({
            "id": sequence.id,
            "name": sequence.name,
            "width": sequence.width,
            "height": sequence.height,
            "frame_rate": sequence.frame_rate,
        })
    });
    let canvas_nodes = state
        .selected_canvas_node_ids
        .iter()
        .take(200)
        .cloned()
        .collect::<Vec<_>>();
    let context = serde_json::json!({
        "product": "QiCut",
        "schema_version": 1,
        "project_id": project.project_id,
        "project_revision": project.revision,
        "workspace": if state.canvas_panel_open { "canvas" } else if state.review_panel_open { "review" } else { "edit" },
        "sequence": sequence_context,
        "playhead_us": state.playhead_us,
        "playback": {
            "playing": state.playback.is_some(),
            "solo_track_ids": qicut_ordered_playback_solo_track_ids(&state),
            "marked_range": sequence.and_then(|sequence| {
                state
                    .timeline_range
                    .as_ref()
                    .filter(|(range_sequence_id, _)| range_sequence_id == &sequence.id)
                    .map(|(_, range)| range.clone())
            }),
        },
        "playback_control_endpoint": QICUT_DESKTOP_IPC.get(),
        "selection": {
            "track_id": state.selected_track_id,
            "clip": clip_context,
            "caption": caption_context,
            "review_annotation": annotation_context,
            "asset": asset_context,
            "canvas": {
                "board_id": state.selected_canvas_board_id,
                "node_ids": canvas_nodes,
            }
        }
    });
    let Ok(fingerprint) = serde_json::to_string(&context) else {
        return;
    };
    let context_unchanged = state.last_context_json.as_deref() == Some(fingerprint.as_str());
    let elapsed_ms = now_ms.saturating_sub(state.last_context_write_ms);
    if (context_unchanged && elapsed_ms < 1_000) || (!context_unchanged && elapsed_ms < 250) {
        return;
    }
    let mut context = context;
    context["updated_at_unix_ms"] = serde_json::json!(now_ms);
    let Ok(serialized) = serde_json::to_string_pretty(&context) else {
        return;
    };
    let destination = project_root.join(QICUT_DESKTOP_CONTEXT_FILE_NAME);
    let Ok(mut temporary) = tempfile::Builder::new()
        .prefix(".qicut_desktop_context_")
        .tempfile_in(project_root)
    else {
        return;
    };
    if temporary.write_all(serialized.as_bytes()).is_err()
        || temporary.write_all(b"\n").is_err()
        || temporary.as_file().sync_all().is_err()
        || temporary.persist(destination).is_err()
    {
        return;
    }
    state.last_context_json = Some(fingerprint);
    state.last_context_write_ms = now_ms;
}

fn qicut_unix_time_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(super) fn qicut_visible_media_assets() -> Vec<QiCutAsset> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let filter = state.media_search.trim().to_lowercase();
    project
        .assets
        .iter()
        .filter(|asset| qicut_asset_matches_search(asset, &filter))
        .cloned()
        .collect()
}

pub(super) fn qicut_request_media_thumbnails(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (project_path, mut jobs) = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        let Some(project_path) = state.manifest_path.clone() else {
            return;
        };
        let Some(store) = state.store.clone() else {
            return;
        };
        let Some(project) = state.project.as_ref() else {
            return;
        };
        let mut seen_assets = HashSet::new();
        let mut candidates = Vec::new();
        let media_panel_bottom = if state.canvas_panel_open {
            client.bottom
        } else {
            super::qicut_timeline::qicut_timeline_top(client.bottom)
        };
        let media_list_bottom = media_panel_bottom - super::QICUT_MEDIA_BOTTOM_RESERVE;
        let visible_media_rows = ((media_list_bottom - super::QICUT_MEDIA_LIST_TOP).max(0)
            / super::QICUT_MEDIA_ROW_HEIGHT) as usize;
        let media_start = state.media_asset_scroll.min(project.assets.len());
        let media_filter = state.media_search.trim().to_lowercase();
        for asset in project
            .assets
            .iter()
            .filter(|asset| qicut_asset_matches_search(asset, &media_filter))
            .skip(media_start)
            .take(visible_media_rows)
        {
            if matches!(asset.kind, QiCutAssetKind::Image | QiCutAssetKind::Video) {
                let key = (asset.id.clone(), asset.relative_path.clone());
                if seen_assets.insert(key.clone()) {
                    candidates.push(key);
                }
            }
        }

        if state.canvas_panel_open
            && let Some(board_id) = state.selected_canvas_board_id.as_deref()
            && let Some(board) = project.canvases.iter().find(|board| board.id == board_id)
        {
            let content = RECT {
                left: 220,
                top: 46,
                right: (client.right - 280).max(400),
                bottom: (client.bottom - 24).max(100),
            };
            for node in &board.nodes {
                let asset_id = match &node.kind {
                    QiCutCanvasNodeKind::Asset { asset_id, .. } => Some(asset_id.as_str()),
                    QiCutCanvasNodeKind::Generation { task } => task.active_asset_id.as_deref(),
                    _ => None,
                };
                let Some(asset_id) = asset_id else {
                    continue;
                };
                let left = QICUT_CANVAS_ORIGIN_X
                    .saturating_add(state.canvas_pan_x)
                    .saturating_add(node.x_px.round() as i32);
                let top = QICUT_CANVAS_ORIGIN_Y
                    .saturating_add(state.canvas_pan_y)
                    .saturating_add(node.y_px.round() as i32);
                let width = node
                    .width_px
                    .unwrap_or(f64::from(QICUT_CANVAS_CARD_WIDTH))
                    .round()
                    .clamp(160.0, 360.0) as i32;
                let height = node
                    .height_px
                    .unwrap_or(f64::from(QICUT_CANVAS_CARD_HEIGHT))
                    .round()
                    .clamp(96.0, 240.0) as i32;
                if left.saturating_add(width) <= content.left
                    || left >= content.right
                    || top.saturating_add(height) <= content.top
                    || top >= content.bottom
                {
                    continue;
                }
                let Some(asset) = project.assets.iter().find(|asset| asset.id == asset_id) else {
                    continue;
                };
                if !matches!(asset.kind, QiCutAssetKind::Image | QiCutAssetKind::Video) {
                    continue;
                }
                let key = (asset.id.clone(), asset.relative_path.clone());
                if seen_assets.insert(key.clone()) {
                    candidates.push(key);
                }
            }
        }
        let candidates = candidates
            .into_iter()
            .filter(|key| {
                !state.canvas_thumbnail_cache.contains_key(key)
                    && !state.canvas_thumbnail_pending.contains(key)
                    && !state.canvas_thumbnail_failed.contains(key)
            })
            .take(QICUT_CANVAS_THUMBNAIL_REQUEST_BATCH)
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return;
        }
        let project = Arc::new(project.clone());
        let jobs = candidates
            .into_iter()
            .map(|(asset_id, relative_path)| {
                state
                    .canvas_thumbnail_pending
                    .insert((asset_id.clone(), relative_path.clone()));
                QiCutCanvasThumbnailJob {
                    project_path: project_path.clone(),
                    asset_id,
                    relative_path,
                    store: store.clone(),
                    project: Arc::clone(&project),
                }
            })
            .collect::<Vec<_>>();
        (project_path, jobs)
    };
    if jobs.is_empty() {
        return;
    }

    let mut dropped = Vec::new();
    let start_worker = {
        let queue = QICUT_CANVAS_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutCanvasThumbnailQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            if let Some(mut state) = qicut_lock_state() {
                for job in &jobs {
                    state
                        .canvas_thumbnail_pending
                        .remove(&(job.asset_id.clone(), job.relative_path.clone()));
                }
            }
            return;
        };
        queue.jobs.retain(|job| job.project_path == project_path);
        let room = QICUT_CANVAS_THUMBNAIL_QUEUE_LIMIT.saturating_sub(queue.jobs.len());
        if jobs.len() > room {
            dropped = jobs.split_off(room);
        }
        queue.jobs.extend(jobs);
        if queue.worker_running || queue.jobs.is_empty() {
            false
        } else {
            queue.worker_running = true;
            true
        }
    };
    if !dropped.is_empty()
        && let Some(mut state) = qicut_lock_state()
    {
        for job in dropped {
            state
                .canvas_thumbnail_pending
                .remove(&(job.asset_id, job.relative_path));
        }
    }
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_canvas_thumbnail_worker(hwnd_token));
    }
}

pub(super) fn qicut_update_media_search(search: String) {
    let search: String = search.chars().take(256).collect();
    if let Some(mut state) = qicut_lock_state() {
        state.media_search = search;
        state.media_asset_scroll = 0;
        let filter = state.media_search.trim().to_lowercase();
        let selected_is_visible = state
            .project
            .as_ref()
            .and_then(|project| {
                let selected_id = state.selected_asset_id.as_ref()?;
                project.assets.iter().find(|asset| &asset.id == selected_id)
            })
            .is_some_and(|asset| qicut_asset_matches_search(asset, &filter));
        if !selected_is_visible {
            state.selected_asset_id = None;
        }
    }
}

pub(super) fn qicut_select_media_asset(asset_id: String) {
    if let Some(mut state) = qicut_lock_state() {
        let filter = state.media_search.trim().to_lowercase();
        let visible = state.project.as_ref().is_some_and(|project| {
            project
                .assets
                .iter()
                .any(|asset| asset.id == asset_id && qicut_asset_matches_search(asset, &filter))
        });
        if visible {
            state.selected_asset_id = Some(asset_id);
        }
    }
}

pub(super) fn qicut_scroll_media_assets(steps: i32, visible_rows: usize) {
    if steps == 0 {
        return;
    }
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let filter = state.media_search.trim().to_lowercase();
    let visible_count = state.project.as_ref().map_or(0, |project| {
        project
            .assets
            .iter()
            .filter(|asset| qicut_asset_matches_search(asset, &filter))
            .count()
    });
    if steps > 0 {
        state.media_asset_scroll = state.media_asset_scroll.saturating_add(steps as usize);
    } else {
        state.media_asset_scroll = state
            .media_asset_scroll
            .saturating_sub(steps.unsigned_abs() as usize);
    }
    state.media_asset_scroll = state
        .media_asset_scroll
        .min(visible_count.saturating_sub(visible_rows));
}

pub(super) fn qicut_media_wheel_steps(delta: i32) -> i32 {
    let Some(mut state) = qicut_lock_state() else {
        return delta / 120;
    };
    let accumulated_delta = state.media_wheel_remainder.saturating_add(delta);
    let steps = accumulated_delta / 120;
    state.media_wheel_remainder = accumulated_delta % 120;
    steps
}

pub(super) fn qicut_asset_matches_search(asset: &QiCutAsset, filter: &str) -> bool {
    filter.is_empty()
        || asset.id.to_lowercase().contains(filter)
        || asset.relative_path.to_lowercase().contains(filter)
        || format!("{:?}", asset.kind).to_lowercase().contains(filter)
}

pub(super) fn qicut_request_audio_waveforms(hwnd: HWND) {
    const MAX_RANGE_US: u64 = 300_000_000;
    const MAX_PENDING_RANGES: usize = 64;

    let mut jobs_by_asset: HashMap<(String, String), Vec<(u64, u64)>> = HashMap::new();
    let mut queued_jobs = Vec::new();
    {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        let (Some(project), Some(store), Some(project_path), Some(sequence_id)) = (
            state.project.clone(),
            state.store.clone(),
            state.manifest_path.clone(),
            state.selected_sequence_id.clone(),
        ) else {
            return;
        };
        let Some(sequence) = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
        else {
            return;
        };
        let mut pending_count = state.waveform_pending.len();

        for track in sequence
            .tracks
            .iter()
            .skip(state.timeline_track_scroll)
            .take(4)
            .filter(|track| track.kind == QiCutTrackKind::Audio)
        {
            for clip in &track.clips {
                let QiCutClipSource::Asset { asset_id } = &clip.source else {
                    continue;
                };
                if clip.source_in_us >= clip.source_out_us {
                    continue;
                }
                let Some(asset) = project.assets.iter().find(|asset| asset.id == *asset_id) else {
                    continue;
                };
                if asset.kind == QiCutAssetKind::Image {
                    continue;
                }
                jobs_by_asset
                    .entry((asset.id.clone(), asset.relative_path.clone()))
                    .or_default()
                    .push((clip.source_in_us, clip.source_out_us));
            }
        }

        for ((asset_id, relative_path), mut ranges) in jobs_by_asset {
            ranges.sort_unstable();
            let mut merged_ranges: Vec<(u64, u64)> = Vec::new();
            for (start_us, end_us) in ranges {
                if let Some(last) = merged_ranges.last_mut()
                    && start_us <= last.1
                {
                    last.1 = last.1.max(end_us);
                    continue;
                }
                merged_ranges.push((start_us, end_us));
            }

            let mut missing_ranges = Vec::new();
            for (range_start_us, range_end_us) in merged_ranges {
                let mut start_us = range_start_us;
                while start_us < range_end_us && pending_count < MAX_PENDING_RANGES {
                    let end_us = start_us.saturating_add(MAX_RANGE_US).min(range_end_us);
                    let request_key = (
                        project_path.clone(),
                        asset_id.clone(),
                        relative_path.clone(),
                        start_us,
                        end_us,
                    );
                    if !state.waveform_completed.contains(&request_key)
                        && state.waveform_pending.insert(request_key)
                    {
                        missing_ranges.push((start_us, end_us));
                        pending_count += 1;
                    }
                    start_us = end_us;
                }
            }
            if !missing_ranges.is_empty() {
                queued_jobs.push(QiCutWaveformJob {
                    project_path: project_path.clone(),
                    asset_id,
                    relative_path,
                    ranges: missing_ranges,
                    store: store.clone(),
                    project: project.clone(),
                });
            }
            if pending_count >= MAX_PENDING_RANGES {
                break;
            }
        }
    }

    if queued_jobs.is_empty() {
        return;
    }
    let start_worker = {
        let queue = QICUT_WAVEFORM_QUEUE.get_or_init(|| Mutex::new(QiCutWaveformQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            return;
        };
        let current_project_path = queued_jobs[0].project_path.clone();
        queue
            .jobs
            .retain(|job| job.project_path == current_project_path);
        queue.jobs.extend(queued_jobs);
        if queue.worker_running {
            false
        } else {
            queue.worker_running = true;
            true
        }
    };
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_waveform_worker(hwnd_token));
    }
}

fn qicut_run_waveform_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue =
                QICUT_WAVEFORM_QUEUE.get_or_init(|| Mutex::new(QiCutWaveformQueue::default()));
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.jobs.pop_front() else {
                queue.worker_running = false;
                return;
            };
            job
        };

        let is_current_project = qicut_lock_state()
            .is_some_and(|state| state.manifest_path.as_ref() == Some(&job.project_path));
        if !is_current_project {
            continue;
        }

        let mut analyzed = Vec::new();
        let mut succeeded = true;
        for (start_us, end_us) in &job.ranges {
            let result = match &runtime {
                Ok(runtime) => runtime.block_on(engine.analyze_asset_waveform(
                    &job.store,
                    &job.project,
                    &job.asset_id,
                    *start_us,
                    *end_us,
                    20,
                )),
                Err(_) => {
                    succeeded = false;
                    break;
                }
            };
            match result {
                Ok(result) => analyzed.extend(result.points),
                Err(_) => succeeded = false,
            }
        }

        if let Some(mut state) = qicut_lock_state() {
            for (start_us, end_us) in &job.ranges {
                let key = (
                    job.project_path.clone(),
                    job.asset_id.clone(),
                    job.relative_path.clone(),
                    *start_us,
                    *end_us,
                );
                state.waveform_pending.remove(&key);
                state.waveform_completed.insert(key);
            }
            if succeeded && !analyzed.is_empty() {
                let points = state
                    .waveform_cache
                    .entry((
                        job.project_path.clone(),
                        job.asset_id.clone(),
                        job.relative_path.clone(),
                    ))
                    .or_default();
                points.extend(analyzed);
                points.sort_by_key(|point| point.start_us);
                points.dedup_by(|left, right| {
                    left.start_us == right.start_us && left.end_us == right.end_us
                });
            }
        }
        // PostMessage is safe here because it only asks the native window to repaint.
        unsafe {
            PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0);
        }
    }
}

fn qicut_run_canvas_thumbnail_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue = QICUT_CANVAS_THUMBNAIL_QUEUE
                .get_or_init(|| Mutex::new(QiCutCanvasThumbnailQueue::default()));
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.jobs.pop_front() else {
                queue.worker_running = false;
                return;
            };
            job
        };

        let result = match &runtime {
            Ok(runtime) => runtime
                .block_on(engine.render_asset_thumbnail(
                    &job.store,
                    &job.project,
                    &job.asset_id,
                    0,
                    QICUT_CANVAS_THUMBNAIL_WIDTH,
                    QICUT_CANVAS_THUMBNAIL_HEIGHT,
                ))
                .map_err(|error| error.to_string())
                .and_then(|thumbnail| {
                    let file_name = Path::new(&thumbnail.cache_relative_path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or_else(|| "The thumbnail cache returned an invalid path".to_owned())?;
                    let path = job
                        .store
                        .resolve_thumbnail_cache_path(file_name)
                        .map_err(|error| error.to_string())?;
                    qicut_load_thumbnail_preview(&path)
                }),
            Err(error) => Err(error.to_string()),
        };

        if let Some(mut state) = qicut_lock_state()
            && state.manifest_path.as_ref() == Some(&job.project_path)
        {
            let key = (job.asset_id.clone(), job.relative_path.clone());
            state.canvas_thumbnail_pending.remove(&key);
            let source_still_matches = state.project.as_ref().is_some_and(|project| {
                project.assets.iter().any(|asset| {
                    asset.id == job.asset_id && asset.relative_path == job.relative_path
                })
            });
            if source_still_matches {
                match result {
                    Ok(preview) => {
                        state.canvas_thumbnail_failed.remove(&key);
                        state.canvas_thumbnail_cache.insert(key.clone(), preview);
                        state.canvas_thumbnail_order.push_back(key);
                        while state.canvas_thumbnail_order.len()
                            > QICUT_CANVAS_THUMBNAIL_CACHE_LIMIT
                        {
                            if let Some(expired) = state.canvas_thumbnail_order.pop_front() {
                                state.canvas_thumbnail_cache.remove(&expired);
                            }
                        }
                    }
                    Err(_) => {
                        state.canvas_thumbnail_failed.insert(key);
                    }
                }
            }
        }
        // Request a native repaint after a thumbnail becomes ready or fails.
        unsafe {
            PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0);
        }
    }
}

pub(super) fn qicut_open_project(path: PathBuf) -> Result<(), String> {
    if qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let next_state = qicut_open_project_state(path)?;
    let Some(mutex) = QICUT_STATE.get() else {
        return Err("QiCut editor state is not initialized".to_owned());
    };
    let mut state = mutex
        .lock()
        .map_err(|_| "QiCut editor state is unavailable".to_owned())?;
    qicut_stop_playback_locked(&mut state);
    let status = format!(
        "Opened {}",
        next_state
            .project
            .as_ref()
            .map_or("QiCut project", |p| p.name.as_str())
    );
    *state = next_state;
    state.status = status;
    Ok(())
}

fn qicut_open_project_state(path: PathBuf) -> Result<QiCutDesktopState, String> {
    let store = QiCutProjectStore::open(&path).map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let selected_sequence_id = project
        .sequences
        .first()
        .map(|sequence| sequence.id.clone());
    let selected_track_id = project
        .sequences
        .first()
        .and_then(|sequence| sequence.tracks.first())
        .map(|track| track.id.clone());
    let selected_canvas_board_id = project.canvases.first().map(|board| board.id.clone());
    Ok(QiCutDesktopState {
        store: Some(store),
        project: Some(project),
        manifest_path: Some(path),
        selected_sequence_id,
        selected_track_id,
        selected_canvas_board_id,
        timeline_snap_enabled: true,
        status: "Project opened".to_owned(),
        ..QiCutDesktopState::default()
    })
}

pub(super) fn qicut_create_project(path: PathBuf) -> Result<(), String> {
    if qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if path.file_name().is_none() {
        return Err("Choose a file path for QiCut.project.json".to_owned());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let stamp = qicut_timestamp();
    let project = QiCutProject::empty(format!("qicut-{stamp:x}"), "QiCut Project");
    let store = QiCutProjectStore::create(&path, project).map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let selected_sequence_id = project
        .sequences
        .first()
        .map(|sequence| sequence.id.clone());
    let selected_track_id = project
        .sequences
        .first()
        .and_then(|sequence| sequence.tracks.first())
        .map(|track| track.id.clone());
    let selected_canvas_board_id = project.canvases.first().map(|board| board.id.clone());
    let Some(mutex) = QICUT_STATE.get() else {
        return Err("QiCut editor state is not initialized".to_owned());
    };
    let mut state = mutex
        .lock()
        .map_err(|_| "QiCut editor state is unavailable".to_owned())?;
    qicut_stop_playback_locked(&mut state);
    *state = QiCutDesktopState {
        store: Some(store),
        project: Some(project),
        manifest_path: Some(path),
        selected_sequence_id,
        selected_track_id,
        selected_canvas_board_id,
        timeline_snap_enabled: true,
        status: "Created QiCut project".to_owned(),
        ..QiCutDesktopState::default()
    };
    Ok(())
}

pub(super) fn qicut_create_sequence() -> Result<(), String> {
    let (_, project, selected_sequence_id) = qicut_operation_context()?;
    let template = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == selected_sequence_id)
        .or_else(|| project.sequences.first())
        .ok_or_else(|| "The project has no sequence settings to copy".to_owned())?;
    let stamp = qicut_timestamp();
    let sequence_id = format!("sequence_{stamp:x}");
    let ordinal = project.sequences.len() + 1;
    let sequence_name = format!("Sequence {ordinal}");
    let sequence = QiCutSequence {
        id: sequence_id.clone(),
        name: sequence_name.clone(),
        width: template.width,
        height: template.height,
        frame_rate: template.frame_rate,
        audio_sample_rate: template.audio_sample_rate,
        tracks: vec![
            QiCutTrack {
                id: format!("track_video_{stamp:x}"),
                name: "Video 1".to_owned(),
                kind: QiCutTrackKind::Video,
                enabled: true,
                muted: false,
                locked: false,
                clips: Vec::new(),
                captions: Vec::new(),
                caption_header: None,
                caption_language: None,
                caption_label: None,
                caption_notes: Vec::new(),
                caption_regions: Vec::new(),
                caption_styles: Vec::new(),
            },
            QiCutTrack {
                id: format!("track_audio_{stamp:x}"),
                name: "Audio 1".to_owned(),
                kind: QiCutTrackKind::Audio,
                enabled: true,
                muted: false,
                locked: false,
                clips: Vec::new(),
                captions: Vec::new(),
                caption_header: None,
                caption_language: None,
                caption_label: None,
                caption_notes: Vec::new(),
                caption_regions: Vec::new(),
                caption_styles: Vec::new(),
            },
        ],
    };
    qicut_apply_command(
        QiCutEditCommand::CreateSequence { sequence },
        format!("Created {sequence_name}"),
    )?;
    qicut_switch_sequence_by_id(&sequence_id)
}

pub(super) fn qicut_switch_sequence(index: usize) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .project
        .as_ref()
        .and_then(|project| project.sequences.get(index))
        .map(|sequence| sequence.id.clone())
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    drop(state);
    qicut_switch_sequence_by_id(&sequence_id)
}

pub(super) fn qicut_sequence_deletion_summary() -> Result<(String, usize), String> {
    if qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let (_, project, sequence_id) = qicut_operation_context()?;
    if project.sequences.len() <= 1 {
        return Err("A project must retain at least one sequence".to_owned());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let item_count = sequence
        .tracks
        .iter()
        .map(|track| track.clips.len() + track.captions.len())
        .sum();
    Ok((sequence.name.clone(), item_count))
}

pub(super) fn qicut_set_sequence_settings_open(open: bool) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state.project.is_none() || state.selected_sequence_id.is_none() {
        return Err("Create or open a project and select a sequence first".to_owned());
    }
    state.sequence_settings_open = open;
    if open {
        state.review_panel_open = false;
        state.canvas_panel_open = false;
    }
    state.status = if open {
        "Editing sequence settings".to_owned()
    } else {
        "Closed sequence settings".to_owned()
    };
    Ok(())
}

pub(super) fn qicut_toggle_review_panel() {
    if let Some(mut state) = qicut_lock_state() {
        state.review_panel_open = !state.review_panel_open;
        state.sequence_settings_open = false;
        state.canvas_panel_open = false;
        if state.review_panel_open {
            state.selected_clip_id = None;
            state.selected_clip_ids.clear();
            state.selected_caption_id = None;
            state.review_region_drag = None;
            state.review_region_preview = None;
        }
        state.status = if state.review_panel_open {
            "Review workspace opened".to_owned()
        } else {
            "Review workspace closed".to_owned()
        };
    }
}

pub(super) fn qicut_toggle_canvas_panel() {
    if let Some(mut state) = qicut_lock_state() {
        state.canvas_panel_open = !state.canvas_panel_open;
        state.review_panel_open = false;
        state.sequence_settings_open = false;
        state.canvas_drag = None;
        if state.canvas_panel_open {
            let selected_exists = state.project.as_ref().is_some_and(|project| {
                project
                    .canvases
                    .iter()
                    .any(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
            });
            if !selected_exists {
                state.selected_canvas_board_id = state
                    .project
                    .as_ref()
                    .and_then(|project| project.canvases.first())
                    .map(|board| board.id.clone());
            }
            state.selected_clip_id = None;
            state.selected_clip_ids.clear();
            state.selected_caption_id = None;
        }
        state.status = if state.canvas_panel_open {
            "Canvas workspace opened".to_owned()
        } else {
            "Canvas workspace closed".to_owned()
        };
    }
}

pub(super) fn qicut_switch_canvas_board(index: usize) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let (board_id, board_name) = state
        .project
        .as_ref()
        .and_then(|project| project.canvases.get(index))
        .map(|board| (board.id.clone(), board.name.clone()))
        .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
    state.selected_canvas_board_id = Some(board_id);
    state.selected_canvas_node_ids.clear();
    state.canvas_drag = None;
    state.status = format!("Canvas board: {board_name}");
    Ok(())
}

pub(super) fn qicut_create_canvas_board() -> Result<(), String> {
    let (board_id, name) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = format!("canvas_board_{:x}", qicut_timestamp());
        let name = format!("Canvas {}", project.canvases.len() + 1);
        (board_id, name)
    };
    qicut_apply_command(
        QiCutEditCommand::CreateCanvasBoard {
            board: QiCutCanvasBoard::empty(board_id.clone(), name.clone()),
        },
        format!("Created {name}"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_board_id = Some(board_id);
        state.selected_canvas_node_ids.clear();
        state.canvas_pan_x = 0;
        state.canvas_pan_y = 0;
    }
    Ok(())
}

pub(super) fn qicut_canvas_board_deletion_summary() -> Result<(String, usize), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    if project.canvases.len() <= 1 {
        return Err("A project must retain at least one Canvas board".to_owned());
    }
    let board = project
        .canvases
        .iter()
        .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
        .ok_or_else(|| "Select a Canvas board first".to_owned())?;
    Ok((board.name.clone(), board.nodes.len()))
}

pub(super) fn qicut_delete_selected_canvas_board() -> Result<(), String> {
    let board_id = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?
    };
    qicut_apply_command(
        QiCutEditCommand::DeleteCanvasBoard {
            board_id: board_id.clone(),
        },
        "Deleted Canvas board".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_board_id = state
            .project
            .as_ref()
            .and_then(|project| project.canvases.first())
            .map(|board| board.id.clone());
        state.selected_canvas_node_ids.clear();
        state.canvas_pan_x = 0;
        state.canvas_pan_y = 0;
    }
    Ok(())
}

fn qicut_canvas_edit_position(index: usize) -> (f64, f64) {
    let column = index % 3;
    let row = index / 3;
    (24.0 + column as f64 * 252.0, 24.0 + row as f64 * 148.0)
}

pub(super) fn qicut_create_canvas_note() -> Result<(), String> {
    let (board_id, node) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let (x_px, y_px) = qicut_canvas_edit_position(board.nodes.len());
        let stamp = qicut_timestamp();
        let node = QiCutCanvasNode {
            id: format!("canvas_note_{stamp:x}"),
            x_px,
            y_px,
            width_px: Some(f64::from(QICUT_CANVAS_CARD_WIDTH)),
            height_px: Some(f64::from(QICUT_CANVAS_CARD_HEIGHT)),
            z_index: None,
            parent_id: None,
            created_by: Some(QiCutCanvasAuthor {
                agent: "qicut-desktop".to_owned(),
                session: None,
            }),
            kind: QiCutCanvasNodeKind::Note {
                title: Some("New note".to_owned()),
                text: "Write a shot idea, story beat, or editing note.".to_owned(),
                color: Some(QiCutCanvasColor::Yellow),
                versions: Vec::new(),
            },
        };
        (board_id, node)
    };
    let node_id = node.id.clone();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::AddNode { node }],
        },
        "Added a Canvas note".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids = vec![node_id];
    }
    Ok(())
}

pub(super) fn qicut_create_canvas_cut() -> Result<(), String> {
    let (board_id, node) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let (x_px, y_px) = qicut_canvas_edit_position(board.nodes.len());
        let stamp = qicut_timestamp();
        let node = QiCutCanvasNode {
            id: format!("canvas_cut_{stamp:x}"),
            x_px,
            y_px,
            width_px: Some(f64::from(QICUT_CANVAS_CARD_WIDTH)),
            height_px: Some(f64::from(QICUT_CANVAS_CARD_HEIGHT)),
            z_index: None,
            parent_id: None,
            created_by: Some(QiCutCanvasAuthor {
                agent: "qicut-desktop".to_owned(),
                session: None,
            }),
            kind: QiCutCanvasNodeKind::Cut,
        };
        (board_id, node)
    };
    let node_id = node.id.clone();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::AddNode { node }],
        },
        "Added a cut-order node".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids = vec![node_id];
    }
    Ok(())
}

pub(super) fn qicut_create_canvas_generation() -> Result<(), String> {
    let (board_id, node) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let (x_px, y_px) = qicut_canvas_edit_position(board.nodes.len());
        let stamp = qicut_timestamp();
        let task = QiCutCanvasGeneration {
            media_kind: QiCutCanvasMediaKind::Image,
            prompt: "Describe the image to generate.".to_owned(),
            title: Some("New image".to_owned()),
            provider_id: None,
            model_id: None,
            options: None,
            output_asset_ids: Vec::new(),
            active_asset_id: None,
        };
        let node = QiCutCanvasNode {
            id: format!("canvas_generation_{stamp:x}"),
            x_px,
            y_px,
            width_px: Some(f64::from(QICUT_CANVAS_CARD_WIDTH)),
            height_px: Some(f64::from(QICUT_CANVAS_CARD_HEIGHT)),
            z_index: None,
            parent_id: None,
            created_by: Some(QiCutCanvasAuthor {
                agent: "qicut-desktop".to_owned(),
                session: None,
            }),
            kind: QiCutCanvasNodeKind::Generation {
                task: Box::new(task),
            },
        };
        (board_id, node)
    };
    let node_id = node.id.clone();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::AddNode { node }],
        },
        "Added an image generation brief".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids = vec![node_id];
    }
    Ok(())
}

pub(super) fn qicut_toggle_canvas_group() -> Result<(), String> {
    let (board_id, edits, status, next_selection) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let selected = state
            .selected_canvas_node_ids
            .iter()
            .filter_map(|id| board.nodes.iter().find(|node| &node.id == id))
            .collect::<Vec<_>>();
        if selected.len() != state.selected_canvas_node_ids.len() {
            return Err("Canvas selection changed; select the nodes again".to_owned());
        }

        if selected.len() == 1 && matches!(&selected[0].kind, QiCutCanvasNodeKind::Group { .. }) {
            let group_id = selected[0].id.clone();
            let children = board
                .nodes
                .iter()
                .filter(|node| node.parent_id.as_deref() == Some(group_id.as_str()))
                .map(|node| node.id.clone())
                .collect::<Vec<_>>();
            (
                board_id,
                vec![QiCutCanvasEdit::DeleteNode { node_id: group_id }],
                "Ungrouped Canvas nodes".to_owned(),
                children,
            )
        } else {
            if selected.len() < 2 {
                return Err("Select at least two ungrouped nodes to create a group".to_owned());
            }
            if selected.iter().any(|node| {
                node.parent_id.is_some() || matches!(&node.kind, QiCutCanvasNodeKind::Group { .. })
            }) {
                return Err(
                    "Canvas groups cannot be nested; ungroup selected nodes first".to_owned(),
                );
            }
            let min_x = selected
                .iter()
                .map(|node| node.x_px)
                .fold(f64::INFINITY, f64::min);
            let min_y = selected
                .iter()
                .map(|node| node.y_px)
                .fold(f64::INFINITY, f64::min);
            let max_x = selected
                .iter()
                .map(|node| {
                    node.x_px
                        + node
                            .width_px
                            .unwrap_or(f64::from(QICUT_CANVAS_CARD_WIDTH))
                            .clamp(160.0, 360.0)
                })
                .fold(f64::NEG_INFINITY, f64::max);
            let max_y = selected
                .iter()
                .map(|node| {
                    node.y_px
                        + node
                            .height_px
                            .unwrap_or(f64::from(QICUT_CANVAS_CARD_HEIGHT))
                            .clamp(96.0, 240.0)
                })
                .fold(f64::NEG_INFINITY, f64::max);
            let group_x = min_x - 24.0;
            let group_y = min_y - 42.0;
            let group_width = max_x - min_x + 48.0;
            let group_height = max_y - min_y + 66.0;
            if group_x < -1_000_000.0
                || group_y < -1_000_000.0
                || group_width > 8_000.0
                || group_height > 8_000.0
            {
                return Err("Move these nodes closer together before grouping".to_owned());
            }
            let group_count = board
                .nodes
                .iter()
                .filter(|node| matches!(&node.kind, QiCutCanvasNodeKind::Group { .. }))
                .count();
            let stamp = qicut_timestamp();
            let group_id = format!("canvas_group_{stamp:x}");
            let group = QiCutCanvasNode {
                id: group_id.clone(),
                x_px: group_x,
                y_px: group_y,
                width_px: Some(group_width.max(200.0)),
                height_px: Some(group_height.max(112.0)),
                z_index: None,
                parent_id: None,
                created_by: Some(QiCutCanvasAuthor {
                    agent: "qicut-desktop".to_owned(),
                    session: None,
                }),
                kind: QiCutCanvasNodeKind::Group {
                    name: format!("Group {}", group_count + 1),
                    color: QiCutCanvasColor::Gray,
                },
            };
            let mut edits = vec![QiCutCanvasEdit::AddNode { node: group }];
            edits.extend(selected.into_iter().map(|node| {
                let mut node = node.clone();
                node.parent_id = Some(group_id.clone());
                QiCutCanvasEdit::ReplaceNode { node }
            }));
            (
                board_id,
                edits,
                "Grouped selected Canvas nodes".to_owned(),
                vec![group_id],
            )
        }
    };
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard { board_id, edits },
        status,
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids = next_selection;
    }
    Ok(())
}

pub(super) fn qicut_add_selected_asset_to_canvas_at(x_px: f64, y_px: f64) -> Result<(), String> {
    let (board_id, asset_id, node) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let asset_id = state
            .selected_asset_id
            .clone()
            .ok_or_else(|| "Select a media item in the left panel first".to_owned())?;
        if !project.assets.iter().any(|asset| asset.id == asset_id) {
            return Err("The selected media item is no longer registered".to_owned());
        }
        let stamp = qicut_timestamp();
        let node = QiCutCanvasNode {
            id: format!("canvas_asset_{stamp:x}"),
            x_px: x_px.clamp(-1_000_000.0, 1_000_000.0),
            y_px: y_px.clamp(-1_000_000.0, 1_000_000.0),
            width_px: Some(f64::from(QICUT_CANVAS_CARD_WIDTH)),
            height_px: Some(f64::from(QICUT_CANVAS_CARD_HEIGHT)),
            z_index: None,
            parent_id: None,
            created_by: Some(QiCutCanvasAuthor {
                agent: "qicut-desktop".to_owned(),
                session: None,
            }),
            kind: QiCutCanvasNodeKind::Asset {
                asset_id: asset_id.clone(),
                title: None,
            },
        };
        (board_id, asset_id, node)
    };
    let node_id = node.id.clone();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::AddNode { node }],
        },
        format!("Added media asset {asset_id} to Canvas"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids = vec![node_id];
    }
    Ok(())
}

pub(super) fn qicut_select_canvas_node(node_id: String, extend_selection: bool) {
    if let Some(mut state) = qicut_lock_state() {
        if !extend_selection {
            state.selected_canvas_node_ids.clear();
        }
        if let Some(index) = state
            .selected_canvas_node_ids
            .iter()
            .position(|selected| selected == &node_id)
        {
            if extend_selection {
                state.selected_canvas_node_ids.remove(index);
            }
        } else {
            state.selected_canvas_node_ids.push(node_id);
        }
    }
}

pub(super) fn qicut_clear_canvas_selection() {
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids.clear();
        state.canvas_drag = None;
    }
}

pub(super) fn qicut_canvas_node_at(screen_x: i32, screen_y: i32) -> Option<String> {
    let state = qicut_lock_state()?;
    if !state.canvas_panel_open {
        return None;
    }
    let project = state.project.as_ref()?;
    let board = project
        .canvases
        .iter()
        .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())?;
    board.nodes.iter().rev().find_map(|node| {
        let left = QICUT_CANVAS_ORIGIN_X + state.canvas_pan_x + node.x_px.round() as i32;
        let top = QICUT_CANVAS_ORIGIN_Y + state.canvas_pan_y + node.y_px.round() as i32;
        let is_group = matches!(&node.kind, QiCutCanvasNodeKind::Group { .. });
        let width = node
            .width_px
            .unwrap_or(f64::from(QICUT_CANVAS_CARD_WIDTH))
            .round()
            .clamp(160.0, if is_group { 8_000.0 } else { 360.0 }) as i32;
        let height = node
            .height_px
            .unwrap_or(f64::from(QICUT_CANVAS_CARD_HEIGHT))
            .round()
            .clamp(96.0, if is_group { 8_000.0 } else { 240.0 }) as i32;
        let group_header = screen_y >= top && screen_y < top.saturating_add(38);
        (screen_x >= left
            && screen_x < left.saturating_add(width)
            && screen_y >= top
            && screen_y < top.saturating_add(height)
            && (!is_group || group_header))
            .then(|| node.id.clone())
    })
}

pub(super) fn qicut_canvas_group_button_label() -> &'static str {
    let Some(state) = qicut_lock_state() else {
        return "Group";
    };
    let Some(project) = state.project.as_ref() else {
        return "Group";
    };
    if state.selected_canvas_node_ids.len() != 1 {
        return "Group";
    }
    let selected_id = &state.selected_canvas_node_ids[0];
    let is_group = state
        .selected_canvas_board_id
        .as_ref()
        .and_then(|board_id| project.canvases.iter().find(|board| &board.id == board_id))
        .and_then(|board| board.nodes.iter().find(|node| &node.id == selected_id))
        .is_some_and(|node| matches!(&node.kind, QiCutCanvasNodeKind::Group { .. }));
    if is_group { "Ungroup" } else { "Group" }
}

pub(super) fn qicut_begin_canvas_drag(node_id: String, screen_x: i32, screen_y: i32) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let board_id = state.selected_canvas_board_id.clone();
    let Some((board_id, node, member_positions)) = board_id.and_then(|board_id| {
        let board = state
            .project
            .as_ref()?
            .canvases
            .iter()
            .find(|board| board.id == board_id)?;
        let node = board.nodes.iter().find(|node| node.id == node_id)?.clone();
        let member_positions = board
            .nodes
            .iter()
            .filter(|member| member.parent_id.as_deref() == Some(node_id.as_str()))
            .map(|member| (member.id.clone(), member.x_px, member.y_px))
            .collect::<Vec<_>>();
        Some((board_id, node, member_positions))
    }) else {
        return false;
    };
    state.canvas_drag = Some(QiCutCanvasDrag {
        board_id,
        node_id,
        start_x: screen_x,
        start_y: screen_y,
        original_x: node.x_px,
        original_y: node.y_px,
        member_positions,
    });
    true
}

pub(super) fn qicut_canvas_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.canvas_drag.is_some())
}

pub(super) fn qicut_update_canvas_drag(screen_x: i32, screen_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.canvas_drag.as_ref() else {
        return;
    };
    let (board_id, node_id) = (drag.board_id.clone(), drag.node_id.clone());
    let delta_x = f64::from(screen_x.saturating_sub(drag.start_x));
    let delta_y = f64::from(screen_y.saturating_sub(drag.start_y));
    let x_px = (drag.original_x + f64::from(screen_x.saturating_sub(drag.start_x)))
        .clamp(-1_000_000.0, 1_000_000.0);
    let y_px = (drag.original_y + f64::from(screen_y.saturating_sub(drag.start_y)))
        .clamp(-1_000_000.0, 1_000_000.0);
    let members = drag.member_positions.clone();
    if let Some(board) = state.project.as_mut().and_then(|project| {
        project
            .canvases
            .iter_mut()
            .find(|board| board.id == board_id)
    }) {
        for node in &mut board.nodes {
            if node.id == node_id {
                node.x_px = x_px;
                node.y_px = y_px;
            } else if let Some((_, original_x, original_y)) = members
                .iter()
                .find(|(member_id, _, _)| member_id == &node.id)
            {
                node.x_px = (original_x + delta_x).clamp(-1_000_000.0, 1_000_000.0);
                node.y_px = (original_y + delta_y).clamp(-1_000_000.0, 1_000_000.0);
            }
        }
    }
}

pub(super) fn qicut_finish_canvas_drag() -> Result<(), String> {
    let (board_id, nodes) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let Some(drag) = state.canvas_drag.take() else {
            return Ok(());
        };
        let board = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .canvases
                    .iter()
                    .find(|board| board.id == drag.board_id)
            })
            .ok_or_else(|| "The dragged Canvas board no longer exists".to_owned())?;
        let nodes = board
            .nodes
            .iter()
            .filter(|node| {
                node.id == drag.node_id
                    || drag
                        .member_positions
                        .iter()
                        .any(|(member_id, _, _)| member_id == &node.id)
            })
            .cloned()
            .collect::<Vec<_>>();
        let Some(node) = nodes.iter().find(|node| node.id == drag.node_id) else {
            return Err("The dragged Canvas node no longer exists".to_owned());
        };
        if (node.x_px - drag.original_x).abs() < f64::EPSILON
            && (node.y_px - drag.original_y).abs() < f64::EPSILON
        {
            return Ok(());
        }
        (drag.board_id, nodes)
    };
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: nodes
                .into_iter()
                .map(|node| QiCutCanvasEdit::ReplaceNode { node })
                .collect(),
        },
        "Moved Canvas node group".to_owned(),
    )
}

pub(super) fn qicut_scroll_canvas(steps: i32, horizontal: bool) {
    if let Some(mut state) = qicut_lock_state()
        && state.canvas_panel_open
    {
        let offset = steps.saturating_mul(64);
        if horizontal {
            state.canvas_pan_x = state.canvas_pan_x.saturating_sub(offset);
        } else {
            state.canvas_pan_y = state.canvas_pan_y.saturating_sub(offset);
        }
    }
}

pub(super) fn qicut_connect_canvas_selection() -> Result<(), String> {
    let (board_id, cut_id, source_ids, next_order, stamp) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let selected = state.selected_canvas_node_ids.clone();
        if selected.len() < 2 {
            return Err(
                "Shift-click one or more nodes and one cut node to connect them".to_owned(),
            );
        }
        let cuts = selected
            .iter()
            .filter(|id| {
                board
                    .nodes
                    .iter()
                    .find(|node| &node.id == *id)
                    .is_some_and(|node| matches!(&node.kind, QiCutCanvasNodeKind::Cut))
            })
            .collect::<Vec<_>>();
        if cuts.len() != 1 {
            return Err("Select exactly one cut node and at least one source node".to_owned());
        }
        let cut_id = cuts[0].clone();
        let source_ids = selected
            .into_iter()
            .filter(|id| id != &cut_id)
            .filter(|id| {
                !board
                    .edges
                    .iter()
                    .any(|edge| edge.from == *id && edge.to == cut_id)
            })
            .collect::<Vec<_>>();
        if source_ids.is_empty() {
            return Err("The selected source nodes are already connected to this cut".to_owned());
        }
        let order = board
            .edges
            .iter()
            .enumerate()
            .filter(|(_, edge)| edge.to == cut_id)
            .map(|(index, edge)| edge.order.unwrap_or(index))
            .max()
            .map_or(0, |maximum| maximum.saturating_add(1));
        (board_id, cut_id, source_ids, order, qicut_timestamp())
    };
    let edits = source_ids
        .into_iter()
        .enumerate()
        .map(|(ordinal, source_id)| {
            let edge = QiCutCanvasEdge {
                id: format!("canvas_edge_{stamp:x}_{ordinal:x}"),
                from: source_id,
                to: cut_id.clone(),
                order: Some(next_order.saturating_add(ordinal)),
            };
            QiCutCanvasEdit::AddEdge { edge }
        })
        .collect();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard { board_id, edits },
        "Connected Canvas inputs to cut order".to_owned(),
    )
}

pub(super) fn qicut_delete_selected_canvas_nodes() -> Result<(), String> {
    let (board_id, selected) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let selected = state.selected_canvas_node_ids.clone();
        if selected.is_empty() {
            return Err("Select one or more Canvas nodes first".to_owned());
        }
        (board_id, selected)
    };
    let edits = selected
        .iter()
        .cloned()
        .map(|node_id| QiCutCanvasEdit::DeleteNode { node_id })
        .collect();
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard { board_id, edits },
        format!("Deleted {} Canvas node(s)", selected.len()),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_canvas_node_ids.clear();
    }
    Ok(())
}

pub(super) fn qicut_save_selected_canvas_content(
    title: String,
    text: String,
) -> Result<(), String> {
    let (board_id, mut node) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        if state.selected_canvas_node_ids.len() != 1 {
            return Err("Select one note or generation brief to edit".to_owned());
        }
        let node_id = &state.selected_canvas_node_ids[0];
        let node = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .and_then(|board| board.nodes.iter().find(|node| &node.id == node_id))
            .cloned()
            .ok_or_else(|| "The selected Canvas node no longer exists".to_owned())?;
        (board_id, node)
    };
    let title = title.trim().chars().take(120).collect::<String>();
    let text = text.chars().take(20_000).collect::<String>();
    let status = match &mut node.kind {
        QiCutCanvasNodeKind::Note {
            text: previous_text,
            title: previous_title,
            versions,
            ..
        } => {
            let mut note_versions = versions.clone();
            if *previous_text != text {
                note_versions.push(previous_text.clone());
                if note_versions.len() > 50 {
                    note_versions.remove(0);
                }
            }
            *previous_text = text;
            *previous_title = (!title.is_empty()).then_some(title.clone());
            *versions = note_versions;
            format!(
                "Saved Canvas note: {}",
                if title.is_empty() { "Note" } else { &title }
            )
        }
        QiCutCanvasNodeKind::Generation { task } => {
            task.prompt = text;
            task.title = (!title.is_empty()).then_some(title.clone());
            format!(
                "Saved generation brief: {}",
                if title.is_empty() {
                    format!("{:?}", task.media_kind)
                } else {
                    title
                }
            )
        }
        _ => return Err("Select a note or generation brief to edit".to_owned()),
    };
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::ReplaceNode { node }],
        },
        status,
    )
}

pub(super) fn qicut_canvas_send_selected_cut_to_timeline() -> Result<(), String> {
    let (board_id, cut_node_id, sequence_id, track_id, start_us) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let board_id = state
            .selected_canvas_board_id
            .clone()
            .ok_or_else(|| "Select a Canvas board first".to_owned())?;
        let selected = state
            .selected_canvas_node_ids
            .first()
            .ok_or_else(|| "Select a cut node first".to_owned())?;
        if state.selected_canvas_node_ids.len() != 1 {
            return Err("Select one cut node to send to the timeline".to_owned());
        }
        let board = project
            .canvases
            .iter()
            .find(|board| board.id == board_id)
            .ok_or_else(|| "The selected Canvas board no longer exists".to_owned())?;
        let cut = board
            .nodes
            .iter()
            .find(|node| &node.id == selected)
            .filter(|node| matches!(&node.kind, QiCutCanvasNodeKind::Cut))
            .ok_or_else(|| "Select a cut-order node".to_owned())?;
        let mut media_kinds = Vec::new();
        for edge in board.edges.iter().filter(|edge| edge.to == cut.id) {
            let source = board
                .nodes
                .iter()
                .find(|node| node.id == edge.from)
                .ok_or_else(|| "A Canvas edge references a missing source node".to_owned())?;
            let asset_id = match &source.kind {
                QiCutCanvasNodeKind::Asset { asset_id, .. } => asset_id,
                QiCutCanvasNodeKind::Generation { task } => task
                    .active_asset_id
                    .as_ref()
                    .ok_or_else(|| "A generation node has no active output asset".to_owned())?,
                _ => {
                    return Err(
                        "Only media and completed generation nodes can enter a cut".to_owned()
                    );
                }
            };
            let asset = project
                .assets
                .iter()
                .find(|asset| asset.id == *asset_id)
                .ok_or_else(|| format!("Canvas asset is missing: {asset_id}"))?;
            media_kinds.push(asset.kind);
        }
        if media_kinds.is_empty() {
            return Err("Connect one or more media nodes to the cut first".to_owned());
        }
        let audio_only = media_kinds
            .iter()
            .all(|kind| *kind == QiCutAssetKind::Audio);
        if !audio_only && media_kinds.contains(&QiCutAssetKind::Audio) {
            return Err("An audio-only cut and a video cut must use separate tracks".to_owned());
        }
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a timeline sequence first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected timeline sequence no longer exists".to_owned())?;
        let compatible = |track: &QiCutTrack| {
            !track.locked
                && if audio_only {
                    track.kind == QiCutTrackKind::Audio
                } else {
                    matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                }
        };
        let track_id = state
            .selected_track_id
            .as_ref()
            .and_then(|id| sequence.tracks.iter().find(|track| &track.id == id))
            .filter(|track| compatible(track))
            .or_else(|| sequence.tracks.iter().find(|track| compatible(track)))
            .map(|track| track.id.clone())
            .ok_or_else(|| {
                "The selected sequence has no unlocked compatible media track".to_owned()
            })?;
        (
            board_id,
            cut.id.clone(),
            sequence_id,
            track_id,
            state.playhead_us,
        )
    };
    qicut_apply_command(
        QiCutEditCommand::AddCanvasCutToTimeline {
            board_id,
            cut_node_id,
            sequence_id: sequence_id.clone(),
            track_id: track_id.clone(),
            start_us,
            still_duration_us: 3_000_000,
        },
        "Sent Canvas cut to the timeline".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id.clone());
        state.selected_clip_id = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
                .and_then(|track| track.clips.last())
                .map(|clip| clip.id.clone())
        });
        state.canvas_panel_open = false;
        state.selected_canvas_node_ids.clear();
    }
    Ok(())
}

pub(super) fn qicut_create_review_annotation() -> Result<(), String> {
    let (_, _, sequence_id) = qicut_operation_context()?;
    let start_us = qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or(0);
    let annotation = QiCutReviewAnnotation {
        id: format!("review_{:x}", qicut_timestamp()),
        sequence_id,
        start_us,
        end_us: None,
        region: None,
        body: "New review note".to_owned(),
        author: None,
        resolved: false,
        replies: Vec::new(),
    };
    let annotation_id = annotation.id.clone();
    qicut_apply_command(
        QiCutEditCommand::SetReviewAnnotation { annotation },
        "Added review note at the playhead".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.review_panel_open = true;
        state.selected_review_annotation_id = Some(annotation_id);
        state.selected_review_reply_id = None;
        state.review_reply_scroll = 0;
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
        let note_count = state.project.as_ref().map_or(0, |project| {
            project
                .review_annotations
                .iter()
                .filter(|note| Some(&note.sequence_id) == state.selected_sequence_id.as_ref())
                .count()
        });
        state.review_annotation_scroll = note_count.saturating_sub(3);
    }
    Ok(())
}

pub(super) fn qicut_select_review_annotation(annotation_id: String) -> Result<u64, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let (annotation_sequence_id, start_us) = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .review_annotations
                .iter()
                .find(|annotation| annotation.id == annotation_id)
                .map(|annotation| (annotation.sequence_id.clone(), annotation.start_us))
        })
        .ok_or_else(|| "Selected review note no longer exists".to_owned())?;
    if Some(annotation_sequence_id.as_str()) != state.selected_sequence_id.as_deref() {
        return Err("Select the note's sequence before opening it".to_owned());
    }
    state.selected_review_annotation_id = Some(annotation_id);
    state.selected_review_reply_id = None;
    state.review_reply_scroll = 0;
    state.selected_clip_id = None;
    state.selected_clip_ids.clear();
    state.selected_caption_id = None;
    state.review_region_drag = None;
    state.review_region_preview = None;
    state.playhead_us = start_us;
    state.preview = None;
    state.timeline_drag = None;
    state.status = format!("Review note at {:.3}s", start_us as f64 / 1_000_000.0);
    Ok(start_us)
}

pub(super) fn qicut_save_selected_review_annotation(
    body: String,
    start_us: u64,
    end_us: Option<u64>,
) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let annotation_id = state
        .selected_review_annotation_id
        .clone()
        .ok_or_else(|| "Select a review note before saving".to_owned())?;
    let annotation = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .review_annotations
                .iter()
                .find(|annotation| annotation.id == annotation_id)
        })
        .cloned()
        .ok_or_else(|| "Selected review note no longer exists".to_owned())?;
    drop(state);
    let annotation = QiCutReviewAnnotation {
        body,
        start_us,
        end_us,
        ..annotation
    };
    qicut_apply_command(
        QiCutEditCommand::SetReviewAnnotation { annotation },
        "Updated review note".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.playhead_us = start_us;
    }
    Ok(())
}

pub(super) fn qicut_add_review_reply(body: String) -> Result<(), String> {
    let annotation_id = qicut_lock_state()
        .and_then(|state| state.selected_review_annotation_id.clone())
        .ok_or_else(|| "Select a review note before replying".to_owned())?;
    let reply = QiCutReviewReply {
        id: format!("review_reply_{:x}", qicut_timestamp()),
        body,
        author: None,
    };
    qicut_apply_command(
        QiCutEditCommand::SetReviewReply {
            annotation_id: annotation_id.clone(),
            reply,
        },
        "Added review reply".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_review_reply_id = None;
        state.review_reply_scroll = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .review_annotations
                    .iter()
                    .find(|annotation| annotation.id == annotation_id)
            })
            .map_or(0, |annotation| annotation.replies.len().saturating_sub(2));
    }
    Ok(())
}

pub(super) fn qicut_select_review_reply(reply_id: String) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let annotation_id = state
        .selected_review_annotation_id
        .as_ref()
        .ok_or_else(|| "Select a review note before selecting a reply".to_owned())?;
    let exists = state.project.as_ref().is_some_and(|project| {
        project
            .review_annotations
            .iter()
            .find(|annotation| &annotation.id == annotation_id)
            .is_some_and(|annotation| annotation.replies.iter().any(|reply| reply.id == reply_id))
    });
    if !exists {
        return Err("Selected review reply no longer exists".to_owned());
    }
    state.selected_review_reply_id = Some(reply_id);
    Ok(())
}

pub(super) fn qicut_selected_review_reply_body() -> Option<String> {
    let state = qicut_lock_state()?;
    let annotation_id = state.selected_review_annotation_id.as_ref()?;
    let reply_id = state.selected_review_reply_id.as_ref()?;
    state
        .project
        .as_ref()?
        .review_annotations
        .iter()
        .find(|annotation| &annotation.id == annotation_id)?
        .replies
        .iter()
        .find(|reply| &reply.id == reply_id)
        .map(|reply| reply.body.clone())
}

pub(super) fn qicut_save_selected_review_reply(body: String) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let annotation_id = state
        .selected_review_annotation_id
        .clone()
        .ok_or_else(|| "Select a review note before saving a reply".to_owned())?;
    let reply_id = state
        .selected_review_reply_id
        .clone()
        .ok_or_else(|| "Select a reply before saving changes".to_owned())?;
    let reply = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .review_annotations
                .iter()
                .find(|annotation| annotation.id == annotation_id)
        })
        .and_then(|annotation| annotation.replies.iter().find(|reply| reply.id == reply_id))
        .cloned()
        .ok_or_else(|| "Selected review reply no longer exists".to_owned())?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SetReviewReply {
            annotation_id,
            reply: QiCutReviewReply { body, ..reply },
        },
        "Updated review reply".to_owned(),
    )?;
    Ok(())
}

pub(super) fn qicut_delete_selected_review_reply() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let annotation_id = state
        .selected_review_annotation_id
        .clone()
        .ok_or_else(|| "Select a review note before deleting a reply".to_owned())?;
    let reply_id = state
        .selected_review_reply_id
        .clone()
        .ok_or_else(|| "Select a reply before deleting it".to_owned())?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::DeleteReviewReply {
            annotation_id: annotation_id.clone(),
            reply_id,
        },
        "Deleted review reply".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_review_reply_id = None;
        state.review_reply_scroll = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .review_annotations
                    .iter()
                    .find(|annotation| annotation.id == annotation_id)
            })
            .map_or(0, |annotation| {
                state
                    .review_reply_scroll
                    .min(annotation.replies.len().saturating_sub(2))
            });
    }
    Ok(())
}

pub(super) fn qicut_toggle_selected_review_resolved() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let annotation_id = state
        .selected_review_annotation_id
        .as_deref()
        .ok_or_else(|| "Select a review note first".to_owned())?;
    let mut annotation = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .review_annotations
                .iter()
                .find(|annotation| annotation.id == annotation_id)
        })
        .cloned()
        .ok_or_else(|| "Selected review note no longer exists".to_owned())?;
    drop(state);
    annotation.resolved = !annotation.resolved;
    let status = if annotation.resolved {
        "Resolved review note"
    } else {
        "Reopened review note"
    };
    qicut_apply_command(
        QiCutEditCommand::SetReviewAnnotation { annotation },
        status.to_owned(),
    )
}

pub(super) fn qicut_delete_selected_review_annotation() -> Result<(), String> {
    let annotation_id = qicut_lock_state()
        .and_then(|state| state.selected_review_annotation_id.clone())
        .ok_or_else(|| "Select a review note first".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::DeleteReviewAnnotation { annotation_id },
        "Deleted review note".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_review_annotation_id = None;
        state.selected_review_reply_id = None;
        state.review_reply_scroll = 0;
    }
    Ok(())
}

pub(super) fn qicut_begin_review_region_drag(
    image_rect: (i32, i32, i32, i32),
    x: i32,
    y: i32,
) -> bool {
    let (left, top, right, bottom) = image_rect;
    let image_width = right.saturating_sub(left).max(1) as u32;
    let image_height = bottom.saturating_sub(top).max(1) as u32;
    if x < left || x >= right || y < top || y >= bottom {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.busy || !state.review_panel_open {
        return false;
    }
    qicut_stop_playback_locked(&mut state);
    let Some(annotation_id) = state.selected_review_annotation_id.clone() else {
        return false;
    };
    let annotation_exists = state.project.as_ref().is_some_and(|project| {
        project
            .review_annotations
            .iter()
            .any(|annotation| annotation.id == annotation_id)
    });
    if !annotation_exists {
        return false;
    }
    let start_x = (x - left) as f64 / image_width as f64;
    let start_y = (y - top) as f64 / image_height as f64;
    state.review_region_drag = Some(QiCutReviewRegionDrag {
        annotation_id: annotation_id.clone(),
        start_x,
        start_y,
        image_width,
        image_height,
    });
    state.review_region_preview = Some((
        annotation_id,
        QiCutReviewRegion {
            x: start_x,
            y: start_y,
            width: 1.0 / image_width as f64,
            height: 1.0 / image_height as f64,
        },
    ));
    true
}

pub(super) fn qicut_update_review_region_drag(image_rect: (i32, i32, i32, i32), x: i32, y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.review_region_drag.clone() else {
        return;
    };
    let (left, top, right, bottom) = image_rect;
    let width = right.saturating_sub(left).max(1) as f64;
    let height = bottom.saturating_sub(top).max(1) as f64;
    let end_x = ((x - left) as f64 / width).clamp(0.0, 1.0);
    let end_y = ((y - top) as f64 / height).clamp(0.0, 1.0);
    let region_left = drag.start_x.min(end_x);
    let region_top = drag.start_y.min(end_y);
    let region_right = drag
        .start_x
        .max(end_x)
        .max(region_left + 1.0 / drag.image_width as f64)
        .min(1.0);
    let region_bottom = drag
        .start_y
        .max(end_y)
        .max(region_top + 1.0 / drag.image_height as f64)
        .min(1.0);
    state.review_region_preview = Some((
        drag.annotation_id,
        QiCutReviewRegion {
            x: region_left,
            y: region_top,
            width: region_right - region_left,
            height: region_bottom - region_top,
        },
    ));
}

pub(super) fn qicut_review_region_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.review_region_drag.is_some())
}

pub(super) fn qicut_finish_review_region_drag() -> Result<bool, String> {
    let (drag, region, mut annotation) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let Some(drag) = state.review_region_drag.take() else {
            return Ok(false);
        };
        let region = state
            .review_region_preview
            .take()
            .filter(|(annotation_id, _)| annotation_id == &drag.annotation_id)
            .map(|(_, region)| region)
            .ok_or_else(|| "Review region selection was lost".to_owned())?;
        let annotation = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .review_annotations
                    .iter()
                    .find(|annotation| annotation.id == drag.annotation_id)
            })
            .cloned()
            .ok_or_else(|| "Selected review note no longer exists".to_owned())?;
        (drag, region, annotation)
    };
    if region.width * (drag.image_width as f64) < 4.0
        || region.height * (drag.image_height as f64) < 4.0
    {
        return Err("Drag a slightly larger box to mark a review region".to_owned());
    }
    annotation.region = Some(region);
    qicut_apply_command(
        QiCutEditCommand::SetReviewAnnotation { annotation },
        "Marked a review region".to_owned(),
    )?;
    Ok(true)
}

pub(super) fn qicut_scroll_review_annotations(direction: i32, visible_rows: usize) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let count = state.project.as_ref().map_or(0, |project| {
        project
            .review_annotations
            .iter()
            .filter(|annotation| {
                Some(&annotation.sequence_id) == state.selected_sequence_id.as_ref()
            })
            .count()
    });
    let max_scroll = count.saturating_sub(visible_rows.max(1));
    state.review_annotation_scroll = if direction < 0 {
        state
            .review_annotation_scroll
            .saturating_sub(direction.unsigned_abs() as usize)
    } else {
        state
            .review_annotation_scroll
            .saturating_add(direction as usize)
            .min(max_scroll)
    };
}

pub(super) fn qicut_review_annotation_wheel_steps(delta: i32) -> i32 {
    let Some(mut state) = qicut_lock_state() else {
        return delta / 120;
    };
    let accumulated_delta = state
        .review_annotation_wheel_remainder
        .saturating_add(delta);
    let steps = accumulated_delta / 120;
    state.review_annotation_wheel_remainder = accumulated_delta % 120;
    steps
}

pub(super) fn qicut_scroll_review_replies(direction: i32, visible_rows: usize) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let count = state
        .project
        .as_ref()
        .and_then(|project| {
            let annotation_id = state.selected_review_annotation_id.as_ref()?;
            project
                .review_annotations
                .iter()
                .find(|annotation| &annotation.id == annotation_id)
                .map(|annotation| annotation.replies.len())
        })
        .unwrap_or(0);
    let max_scroll = count.saturating_sub(visible_rows.max(1));
    state.review_reply_scroll = if direction < 0 {
        state
            .review_reply_scroll
            .saturating_sub(direction.unsigned_abs() as usize)
    } else {
        state
            .review_reply_scroll
            .saturating_add(direction as usize)
            .min(max_scroll)
    };
}

pub(super) fn qicut_review_reply_wheel_steps(delta: i32) -> i32 {
    let Some(mut state) = qicut_lock_state() else {
        return delta / 120;
    };
    let accumulated_delta = state.review_reply_wheel_remainder.saturating_add(delta);
    let steps = accumulated_delta / 120;
    state.review_reply_wheel_remainder = accumulated_delta % 120;
    steps
}

pub(super) fn qicut_update_selected_sequence_settings(
    name: String,
    width: u32,
    height: u32,
    frame_rate: QiCutRational,
    audio_sample_rate: u32,
) -> Result<(), String> {
    let (_, _, sequence_id) = qicut_operation_context()?;
    qicut_apply_command(
        QiCutEditCommand::UpdateSequence {
            sequence_id,
            name,
            width,
            height,
            frame_rate,
            audio_sample_rate,
        },
        "Updated sequence settings".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.sequence_settings_open = false;
    }
    Ok(())
}

pub(super) fn qicut_delete_selected_sequence() -> Result<(), String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    if project.sequences.len() <= 1 {
        return Err("A project must retain at least one sequence".to_owned());
    }
    let removed_index = project
        .sequences
        .iter()
        .position(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::DeleteSequence { sequence_id },
        "Deleted sequence".to_owned(),
    )?;
    qicut_switch_sequence(removed_index.min(project.sequences.len() - 2))
}

fn qicut_switch_sequence_by_id(sequence_id: &str) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    qicut_stop_playback_locked(&mut state);
    let (track_id, sequence_name) = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .map(|sequence| {
            (
                sequence.tracks.first().map(|track| track.id.clone()),
                sequence.name.clone(),
            )
        })
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    state.selected_sequence_id = Some(sequence_id.to_owned());
    state.selected_track_id = track_id;
    state.playback_solo_track_ids.clear();
    state.selected_clip_id = None;
    state.selected_clip_ids.clear();
    state.selected_caption_id = None;
    state.selected_review_annotation_id = None;
    state.review_annotation_scroll = 0;
    state.review_region_drag = None;
    state.review_region_preview = None;
    state.sequence_settings_open = false;
    state.timeline_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.timeline_scroll_us = 0;
    state.timeline_track_scroll = 0;
    state.playhead_us = 0;
    state.preview = None;
    state.status = format!("Selected sequence: {sequence_name}");
    Ok(())
}

pub(super) fn qicut_set_playhead(playhead_us: u64) {
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        state.playhead_us = playhead_us;
        state.timeline_drag = None;
        state.timeline_marquee = None;
        state.timeline_scrub = None;
        state.selected_caption_id = None;
        state.status = format!("Playhead: {:.3} seconds", playhead_us as f64 / 1_000_000.0);
    }
}

pub(super) fn qicut_toggle_timeline_snap() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_snap_enabled = !state.timeline_snap_enabled;
        state.status = format!(
            "Timeline snapping {}",
            if state.timeline_snap_enabled {
                "enabled"
            } else {
                "disabled"
            }
        );
    }
}

fn qicut_clamp_timeline_track_scroll(state: &mut QiCutDesktopState) {
    let track_count = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .map_or(0, |sequence| sequence.tracks.len());
    state.timeline_track_scroll = state
        .timeline_track_scroll
        .min(track_count.saturating_sub(4));
}

pub(super) fn qicut_select_track(track_id: String, preserve_clip_selection: bool) {
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        if !preserve_clip_selection {
            state.selected_clip_id = None;
            state.selected_clip_ids.clear();
        }
        state.selected_caption_id = None;
    }
}

pub(super) fn qicut_select_caption(caption_id: String, start_us: u64) {
    if let Some(mut state) = qicut_lock_state() {
        state.selected_caption_id = Some(caption_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.playhead_us = start_us;
        state.timeline_drag = None;
        state.timeline_marquee = None;
    }
}

pub(super) fn qicut_selected_caption_styles() -> Option<(String, Vec<String>, bool)> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let track = state
        .selected_caption_id
        .as_ref()
        .and_then(|caption_id| {
            sequence.tracks.iter().find(|track| {
                track
                    .captions
                    .iter()
                    .any(|caption| &caption.id == caption_id)
            })
        })
        .or_else(|| {
            sequence
                .tracks
                .iter()
                .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
        })?;
    (track.kind == QiCutTrackKind::Captions)
        .then(|| (track.id.clone(), track.caption_styles.clone(), track.locked))
}

pub(super) fn qicut_selected_caption_visual_values() -> Option<[String; 10]> {
    let (_, styles, _) = qicut_selected_caption_styles()?;
    let visual = qicut_caption_visual_style_from_styles(&styles);
    Some([
        visual.font_family.unwrap_or_default(),
        visual
            .font_size_px
            .map_or_else(String::new, |size| size.to_string()),
        visual.text_color.unwrap_or_default(),
        visual.background_color.unwrap_or_default(),
        visual
            .font_weight
            .map_or_else(String::new, |weight| weight.to_string()),
        visual
            .italic
            .map_or_else(String::new, |italic| italic.to_string()),
        visual
            .underline
            .map_or_else(String::new, |underline| underline.to_string()),
        visual
            .strike
            .map_or_else(String::new, |strike| strike.to_string()),
        visual
            .outline_width_px
            .map_or_else(String::new, |width| width.to_string()),
        visual.outline_color.unwrap_or_default(),
    ])
}

pub(super) fn qicut_apply_selected_caption_visual_style(
    values: [String; 10],
) -> Result<(), String> {
    let [
        font_family,
        font_size,
        text_color,
        background_color,
        font_weight,
        italic,
        underline,
        strike,
        outline_width,
        outline_color,
    ] = values;
    let font_family = font_family.trim();
    let font_family = (!font_family.is_empty()).then(|| font_family.to_owned());
    let font_size = font_size.trim();
    let font_size = if font_size.is_empty() {
        None
    } else {
        let number = font_size.strip_suffix("px").unwrap_or(font_size);
        let parsed = number
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (6.0..=400.0).contains(value))
            .ok_or_else(|| "Font size must be from 6 to 400 pixels".to_owned())?;
        Some(parsed.round() as u32)
    };
    let text_color = text_color.trim();
    let text_color = (!text_color.is_empty()).then(|| text_color.to_owned());
    let background_color = background_color.trim();
    let background_color = (!background_color.is_empty()).then(|| background_color.to_owned());
    let font_weight = font_weight.trim();
    let font_weight = if font_weight.is_empty() {
        None
    } else {
        Some(
            font_weight
                .parse::<u16>()
                .ok()
                .filter(|weight| (100..=900).contains(weight) && weight % 100 == 0)
                .ok_or_else(|| "Font weight must be a 100-step value from 100 to 900".to_owned())?,
        )
    };
    let parse_optional_bool = |value: &str, label: &str| -> Result<Option<bool>, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" => Ok(None),
            "true" => Ok(Some(true)),
            "false" => Ok(Some(false)),
            _ => Err(format!("{label} must be true or false")),
        }
    };
    let italic = parse_optional_bool(&italic, "Italic")?;
    let underline = parse_optional_bool(&underline, "Underline")?;
    let strike = parse_optional_bool(&strike, "Strike")?;
    let outline_width = outline_width.trim();
    let outline_width_px = if outline_width.is_empty() {
        None
    } else {
        let value = outline_width
            .strip_suffix("px")
            .unwrap_or(outline_width)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (0.0..=16.0).contains(value))
            .ok_or_else(|| "Outline width must be from 0 to 16 pixels".to_owned())?;
        Some(value.round() as u8)
    };
    let outline_color = outline_color.trim();
    let outline_color = (!outline_color.is_empty()).then(|| outline_color.to_owned());

    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let track = state
        .selected_caption_id
        .as_ref()
        .and_then(|caption_id| {
            sequence.tracks.iter().find(|track| {
                track
                    .captions
                    .iter()
                    .any(|caption| &caption.id == caption_id)
            })
        })
        .or_else(|| {
            sequence
                .tracks
                .iter()
                .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
        })
        .filter(|track| track.kind == QiCutTrackKind::Captions)
        .ok_or_else(|| "Select a captions track or one of its cues first".to_owned())?;
    if track.locked {
        return Err(format!("Captions track is locked: {}", track.id));
    }
    let sequence_id = sequence.id.clone();
    let track_id = track.id.clone();
    let styles = qicut_update_caption_visual_styles(
        &track.caption_styles,
        &QiCutCaptionVisualStyle {
            font_family,
            font_size_px: font_size,
            text_color,
            background_color,
            font_weight,
            italic,
            underline,
            strike,
            outline_width_px,
            outline_color,
        },
    )?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        },
        "Updated visual caption style".to_owned(),
    )
}

pub(super) fn qicut_save_selected_caption_styles(css: String) -> Result<(), String> {
    let css = css.replace("\r\n", "\n").replace('\r', "\n");
    let styles = css
        .split("\n\n")
        .map(str::trim)
        .filter(|style| !style.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let total_bytes = styles
        .iter()
        .fold(0_usize, |total, style| total.saturating_add(style.len()));
    if styles.len() > 256
        || total_bytes > 1_048_576
        || styles.iter().any(|style| {
            style.len() > 65_536
                || style.chars().any(|character| {
                    character == '\0'
                        || (character.is_control() && character != '\n' && character != '\t')
                })
        })
    {
        return Err(
            "Caption CSS exceeds WebVTT style limits or contains invalid characters".to_owned(),
        );
    }
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let track = state
        .selected_caption_id
        .as_ref()
        .and_then(|caption_id| {
            sequence.tracks.iter().find(|track| {
                track
                    .captions
                    .iter()
                    .any(|caption| &caption.id == caption_id)
            })
        })
        .or_else(|| {
            sequence
                .tracks
                .iter()
                .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
        })
        .filter(|track| track.kind == QiCutTrackKind::Captions)
        .ok_or_else(|| {
            "Select a captions track or one of its cues before editing styles".to_owned()
        })?;
    if track.locked {
        return Err(format!("Captions track is locked: {}", track.id));
    }
    let sequence_id = sequence.id.clone();
    let track_id = track.id.clone();
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        },
        "Updated captions track CSS".to_owned(),
    )
}

pub(super) fn qicut_create_caption_at_playhead() -> Result<(), String> {
    let (_, mut project, sequence_id) = qicut_operation_context()?;
    let selected_track_id = qicut_lock_state().and_then(|state| state.selected_track_id.clone());
    let mut caption_track_id = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            selected_track_id
                .as_ref()
                .and_then(|selected_id| {
                    sequence.tracks.iter().find(|track| {
                        track.id == *selected_id && track.kind == QiCutTrackKind::Captions
                    })
                })
                .or_else(|| {
                    sequence
                        .tracks
                        .iter()
                        .find(|track| track.kind == QiCutTrackKind::Captions)
                })
                .map(|track| track.id.clone())
        });
    if caption_track_id.is_none() {
        qicut_create_track(QiCutTrackKind::Captions)?;
        let (_, refreshed_project, refreshed_sequence_id) = qicut_operation_context()?;
        project = refreshed_project;
        caption_track_id = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == refreshed_sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.kind == QiCutTrackKind::Captions)
                    .map(|track| track.id.clone())
            });
    }
    let track_id =
        caption_track_id.ok_or_else(|| "Could not create a captions track".to_owned())?;
    let start_us = qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or(0);
    let end_us = start_us
        .checked_add(3_000_000)
        .ok_or_else(|| "Caption end time overflows the project time range".to_owned())?;
    let cue = QiCutCaptionCue {
        id: format!("caption_{:x}", qicut_timestamp()),
        webvtt_id: None,
        start_us,
        end_us,
        text: "New caption".to_owned(),
        settings: String::new(),
    };
    let caption_id = cue.id.clone();
    qicut_apply_command(
        QiCutEditCommand::SetCaptionCue {
            sequence_id,
            track_id: track_id.clone(),
            cue,
        },
        "Added caption cue at the playhead".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = Some(caption_id);
    }
    Ok(())
}

pub(super) fn qicut_save_selected_caption(
    text: String,
    start_us: u64,
    end_us: u64,
) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Caption text cannot be empty".to_owned());
    }
    if text.chars().count() > 16_384
        || text.chars().any(|character| {
            character == '\0' || (character.is_control() && character != '\n' && character != '\t')
        })
    {
        return Err("Caption text is invalid or exceeds 16384 characters".to_owned());
    }
    if end_us <= start_us {
        return Err("Caption end time must be after its start time".to_owned());
    }
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let caption_id = state
        .selected_caption_id
        .clone()
        .ok_or_else(|| "Select a caption cue before saving".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let (sequence_id, track_id, settings) = project
        .sequences
        .iter()
        .find_map(|sequence| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .captions
                    .iter()
                    .find(|cue| cue.id == caption_id)
                    .map(|cue| (sequence.id.clone(), track.id.clone(), cue.settings.clone()))
            })
        })
        .ok_or_else(|| "Selected caption cue no longer exists".to_owned())?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SetCaptionCue {
            sequence_id,
            track_id,
            cue: QiCutCaptionCue {
                id: caption_id,
                webvtt_id: None,
                start_us,
                end_us,
                text,
                settings,
            },
        },
        "Updated caption cue".to_owned(),
    )
}

pub(super) fn qicut_create_track(kind: QiCutTrackKind) -> Result<(), String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (kind_name, id_suffix) = match kind {
        QiCutTrackKind::Video => ("Video", "video"),
        QiCutTrackKind::Audio => ("Audio", "audio"),
        QiCutTrackKind::Overlay => ("Overlay", "overlay"),
        QiCutTrackKind::Captions => ("Captions", "captions"),
    };
    let ordinal = sequence
        .tracks
        .iter()
        .filter(|track| track.kind == kind)
        .count()
        + 1;
    let stamp = qicut_timestamp();
    let track_id = format!("track_{id_suffix}_{stamp:x}");
    qicut_apply_command(
        QiCutEditCommand::CreateTrack {
            sequence_id,
            track_id: track_id.clone(),
            name: format!("{kind_name} {ordinal}"),
            kind,
            index: None,
        },
        format!("Created {kind_name} {ordinal} track"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_toggle_visible_track_state(
    visible_row: usize,
    property: QiCutDesktopTrackState,
) -> Result<(), String> {
    let (track_id, enabled, muted, locked) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            .ok_or_else(|| "Select a sequence before editing track state".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        (track.id.clone(), track.enabled, track.muted, track.locked)
    };
    let command = match property {
        QiCutDesktopTrackState::Enabled => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: Some(!enabled),
            muted: None,
            locked: None,
        },
        QiCutDesktopTrackState::Muted => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: None,
            muted: Some(!muted),
            locked: None,
        },
        QiCutDesktopTrackState::Locked => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: None,
            muted: None,
            locked: Some(!locked),
        },
    };
    let (status, selected_track_id) = match property {
        QiCutDesktopTrackState::Enabled => (
            if enabled {
                "Disabled track"
            } else {
                "Enabled track"
            },
            track_id,
        ),
        QiCutDesktopTrackState::Muted => (
            if muted {
                "Unmuted track"
            } else {
                "Muted track"
            },
            track_id,
        ),
        QiCutDesktopTrackState::Locked => (
            if locked {
                "Unlocked track"
            } else {
                "Locked track"
            },
            track_id,
        ),
    };
    qicut_apply_command(command, status.to_owned())?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(selected_track_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_toggle_solo_track(visible_row: usize, solo_only: bool) -> Result<(), String> {
    let (sequence_id, track_id, mut solo_track_ids) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .as_ref()
            .ok_or_else(|| "Select a sequence before soloing a track".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| &sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        if track.kind == QiCutTrackKind::Captions {
            return Err("Caption tracks do not contain audio to solo".to_owned());
        }
        (
            sequence.id.clone(),
            track.id.clone(),
            state.playback_solo_track_ids.clone(),
        )
    };
    if solo_only {
        if solo_track_ids.len() == 1 && solo_track_ids.contains(&track_id) {
            solo_track_ids.clear();
        } else {
            solo_track_ids.clear();
            solo_track_ids.insert(track_id);
        }
    } else if !solo_track_ids.remove(&track_id) {
        solo_track_ids.insert(track_id);
    }
    qicut_set_playback_solo_tracks(&sequence_id, solo_track_ids.into_iter().collect())?;
    Ok(())
}

fn qicut_set_playback_solo_tracks(
    sequence_id: &str,
    track_ids: Vec<String>,
) -> Result<Vec<String>, String> {
    if track_ids.len() > QICUT_DESKTOP_PLAYBACK_SOLO_TRACK_LIMIT {
        return Err(format!(
            "Solo selection exceeds the {}-track limit",
            QICUT_DESKTOP_PLAYBACK_SOLO_TRACK_LIMIT
        ));
    }
    let mut requested = HashSet::with_capacity(track_ids.len());
    for track_id in track_ids {
        if track_id.is_empty() || track_id.len() > 128 {
            return Err("Solo track IDs must contain 1-128 bytes".to_owned());
        }
        if !requested.insert(track_id.clone()) {
            return Err(format!("Solo track ID is duplicated: {track_id}"));
        }
    }

    let (ordered_track_ids, previous_solo_track_ids, restart_playback) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        if state.selected_sequence_id.as_deref() != Some(sequence_id) {
            return Err("The requested sequence is no longer selected".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let mut ordered_track_ids = Vec::with_capacity(requested.len());
        for track in &sequence.tracks {
            if requested.contains(&track.id) {
                if track.kind == QiCutTrackKind::Captions {
                    return Err(format!(
                        "Caption track '{}' does not contain audio to solo",
                        track.id
                    ));
                }
                ordered_track_ids.push(track.id.clone());
            }
        }
        if ordered_track_ids.len() != requested.len() {
            let unknown = requested
                .iter()
                .find(|track_id| !ordered_track_ids.contains(track_id))
                .cloned()
                .unwrap_or_else(|| "unknown track".to_owned());
            return Err(format!(
                "Solo track does not exist in the active sequence: {unknown}"
            ));
        }
        if requested == state.playback_solo_track_ids {
            return Ok(ordered_track_ids);
        }
        let previous_solo_track_ids = state.playback_solo_track_ids.clone();
        let restart_playback = state.playback.is_some();
        state.playback_solo_track_ids = requested;
        if restart_playback {
            qicut_stop_playback_locked(&mut state);
        }
        state.status = format!("Playback-only solo: {} track(s)", ordered_track_ids.len());
        (ordered_track_ids, previous_solo_track_ids, restart_playback)
    };

    if restart_playback && let Err(error) = qicut_start_playback() {
        if let Some(mut state) = qicut_lock_state() {
            if state.playback.is_none() {
                state.playback_solo_track_ids = previous_solo_track_ids;
            }
            state.status = format!("Could not restart playback after solo change: {error}");
        }
        return Err(error);
    }
    Ok(ordered_track_ids)
}

pub(super) fn qicut_place_selected_asset() -> Result<(), String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    let (asset_id, selected_track_id, start_us) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        (
            state
                .selected_asset_id
                .clone()
                .ok_or_else(|| "Select a media asset first".to_owned())?,
            state.selected_track_id.clone(),
            state.playhead_us,
        )
    };
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| "Selected media asset no longer exists".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let target_kind = if asset.kind == QiCutAssetKind::Audio {
        QiCutTrackKind::Audio
    } else {
        QiCutTrackKind::Video
    };
    let editable_track = |track: &&qicut_project::QiCutTrack| {
        track.enabled
            && !track.locked
            && (track.kind == target_kind
                || (target_kind == QiCutTrackKind::Video && track.kind == QiCutTrackKind::Overlay))
    };
    let mut track_id = selected_track_id
        .as_ref()
        .and_then(|selected_id| {
            sequence
                .tracks
                .iter()
                .find(|track| &track.id == selected_id)
        })
        .filter(editable_track)
        .or_else(|| sequence.tracks.iter().find(editable_track))
        .map(|track| track.id.clone());
    if track_id.is_none() {
        qicut_create_track(target_kind)?;
        track_id = qicut_lock_state().and_then(|state| state.selected_track_id.clone());
    }
    let track_id = track_id.ok_or_else(|| "Could not select a destination track".to_owned())?;
    let duration_us = asset.duration_us.unwrap_or(5_000_000).max(1);
    start_us
        .checked_add(duration_us)
        .ok_or_else(|| "Media clip end time overflows the sequence time range".to_owned())?;
    let clip_id = format!("clip_{:x}", qicut_timestamp());
    qicut_apply_command(
        QiCutEditCommand::AddClip {
            sequence_id,
            track_id: track_id.clone(),
            clip: QiCutClip {
                id: clip_id.clone(),
                source: QiCutClipSource::Asset { asset_id },
                start_us,
                source_in_us: 0,
                source_out_us: duration_us,
                playback_rate: QiCutRational::ONE,
                enabled: true,
                audio_gain: 1.0,
                audio_pan: 0.0,
                audio_fade_in_us: 0,
                audio_fade_out_us: 0,
                audio_fade_origin_duration_us: 0,
                audio_fade_offset_us: 0,
                visual_fade_in_us: 0,
                visual_fade_out_us: 0,
                visual_fade_origin_duration_us: 0,
                visual_fade_offset_us: 0,
                visual: Default::default(),
                animations: Vec::new(),
                animation_offset_us: 0,
            },
        },
        format!("Placed media at {:.3}s", start_us as f64 / 1_000_000.0),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        state.selected_clip_id = Some(clip_id.clone());
        state.selected_clip_ids = vec![clip_id];
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_undo() -> Result<(), String> {
    qicut_apply_command(QiCutEditCommand::Undo, "Undid the last edit".to_owned())?;
    qicut_reset_selection_after_history();
    Ok(())
}

pub(super) fn qicut_redo() -> Result<(), String> {
    qicut_apply_command(QiCutEditCommand::Redo, "Redid the last edit".to_owned())?;
    qicut_reset_selection_after_history();
    Ok(())
}

fn qicut_reset_selection_after_history() {
    if let Some(mut state) = qicut_lock_state() {
        let selected_sequence_id = state.project.as_ref().and_then(|project| {
            state
                .selected_sequence_id
                .as_ref()
                .filter(|selected| {
                    project
                        .sequences
                        .iter()
                        .any(|sequence| &sequence.id == *selected)
                })
                .cloned()
                .or_else(|| {
                    project
                        .sequences
                        .first()
                        .map(|sequence| sequence.id.clone())
                })
        });
        state.selected_sequence_id = selected_sequence_id.clone();
        qicut_clamp_timeline_track_scroll(&mut state);
        state.selected_track_id = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == selected_sequence_id.as_ref())
                .and_then(|sequence| sequence.tracks.first())
                .map(|track| track.id.clone())
        });
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
        state.timeline_drag = None;
        state.timeline_marquee = None;
    }
}

pub(super) fn qicut_delete_selected_track() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let track_id = state
        .selected_track_id
        .clone()
        .ok_or_else(|| "Select an empty track before deleting it".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before deleting a track".to_owned())?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::DeleteTrack {
            sequence_id: sequence_id.clone(),
            track_id,
        },
        "Deleted empty track".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
            })
            .and_then(|sequence| sequence.tracks.first())
            .map(|track| track.id.clone());
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_move_selected_track(delta: isize) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let track_id = state
        .selected_track_id
        .clone()
        .ok_or_else(|| "Select a track before reordering it".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before reordering a track".to_owned())?;
    let track_count = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?
        .tracks
        .len();
    let source_index = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .and_then(|sequence| {
            sequence
                .tracks
                .iter()
                .position(|track| track.id == track_id)
        })
        .ok_or_else(|| "The selected track no longer exists".to_owned())?;
    let destination_index = source_index as isize + delta;
    if !(0..track_count as isize).contains(&destination_index) {
        return Err("The selected track is already at that edge".to_owned());
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::MoveTrack {
            sequence_id,
            track_id,
            destination_index: destination_index as usize,
        },
        "Reordered track".to_owned(),
    )
}

pub(super) fn qicut_begin_clip_drag(drag_start: QiCutTimelineDragStart) -> bool {
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        if matches!(drag_start.kind, QiCutTimelineDragKind::Move) {
            if drag_start.additive_selection {
                if let Some(selected_index) = state
                    .selected_clip_ids
                    .iter()
                    .position(|clip_id| clip_id == &drag_start.clip_id)
                {
                    state.selected_clip_ids.remove(selected_index);
                    state.selected_clip_id = state.selected_clip_ids.last().cloned();
                    if let Some(primary_clip_id) = state.selected_clip_id.as_ref()
                        && let Some(track_id) = state.project.as_ref().and_then(|project| {
                            project
                                .sequences
                                .iter()
                                .find(|sequence| {
                                    Some(&sequence.id) == state.selected_sequence_id.as_ref()
                                })
                                .and_then(|sequence| {
                                    sequence
                                        .tracks
                                        .iter()
                                        .find(|track| {
                                            track
                                                .clips
                                                .iter()
                                                .any(|clip| &clip.id == primary_clip_id)
                                        })
                                        .map(|track| track.id.clone())
                                })
                        })
                    {
                        state.selected_track_id = Some(track_id);
                    }
                    state.status = if state.selected_clip_ids.is_empty() {
                        "Cleared clip selection".to_owned()
                    } else {
                        format!(
                            "Selected {} clips · Ctrl-click to add or remove",
                            state.selected_clip_ids.len()
                        )
                    };
                    state.timeline_drag = None;
                    state.timeline_snap_guide_us = None;
                    return true;
                }
                state.selected_clip_ids.push(drag_start.clip_id.clone());
            } else {
                state.selected_clip_ids = vec![drag_start.clip_id.clone()];
            }
        } else {
            state.selected_clip_ids = vec![drag_start.clip_id.clone()];
        }
        state.selected_clip_id = Some(drag_start.clip_id.clone());
        let source_limit_us = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == drag_start.clip_id)
                .and_then(|clip| match &clip.source {
                    QiCutClipSource::Asset { asset_id } => project
                        .assets
                        .iter()
                        .find(|asset| asset.id == *asset_id)
                        .and_then(|asset| asset.duration_us),
                    QiCutClipSource::Composition { composition_id } => project
                        .compositions
                        .iter()
                        .find(|composition| composition.id == *composition_id)
                        .map(|composition| composition.duration_us),
                })
        });
        let move_targets = if matches!(drag_start.kind, QiCutTimelineDragKind::Move) {
            let Some(sequence) = state.project.as_ref().and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            }) else {
                state.status = "The selected sequence is unavailable".to_owned();
                return true;
            };
            let mut targets = Vec::with_capacity(state.selected_clip_ids.len());
            for clip_id in &state.selected_clip_ids {
                let Some((track, clip)) = sequence.tracks.iter().find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| &clip.id == clip_id)
                        .map(|clip| (track, clip))
                }) else {
                    state.status = "Selection changed; select the clips again".to_owned();
                    return true;
                };
                if track.locked {
                    state.status =
                        format!("Cannot move selection: track is locked ({})", track.name);
                    return true;
                }
                targets.push(QiCutClipMoveTarget {
                    clip_id: clip.id.clone(),
                    start_us: clip.start_us,
                });
            }
            targets
        } else {
            vec![QiCutClipMoveTarget {
                clip_id: drag_start.clip_id.clone(),
                start_us: drag_start.start_us,
            }]
        };
        let moving_clip_ids = move_targets
            .iter()
            .map(|target| target.clip_id.clone())
            .collect();
        if move_targets.len() > 1 {
            state.status = format!(
                "Selected {} clips · drag to move · Ctrl-click to remove",
                move_targets.len()
            );
        }
        state.selected_caption_id = None;
        state.timeline_scrub = None;
        state.playhead_us = drag_start.start_us;
        let snap_enabled = state.timeline_snap_enabled;
        state.timeline_snap_guide_us = None;
        state.timeline_drag = Some(QiCutTimelineDrag {
            clip_id: drag_start.clip_id,
            move_targets,
            moving_clip_ids,
            preview_start_us: None,
            kind: drag_start.kind,
            start_x: drag_start.start_x,
            original_start_us: drag_start.start_us,
            original_source_in_us: drag_start.source_in_us,
            original_source_out_us: drag_start.source_out_us,
            source_limit_us,
            playback_rate: drag_start.playback_rate,
            timeline_duration_us: drag_start.timeline_duration_us,
            timeline_width_px: drag_start.timeline_width_px,
            snap_enabled,
            snap_tolerance_us: if drag_start.timeline_width_px > 0.0 {
                (drag_start.timeline_duration_us as f64 / drag_start.timeline_width_px * 8.0)
                    .round() as u64
            } else {
                0
            },
        });
        return true;
    }
    false
}

pub(super) fn qicut_update_clip_drag(cursor_x: i32) {
    if let Some(mut state) = qicut_lock_state() {
        let update = state.timeline_drag.as_ref().map(|drag| {
            let (label, delta_us) = match drag.kind {
                QiCutTimelineDragKind::Move => (
                    if drag.move_targets.len() > 1 {
                        "Move selection"
                    } else {
                        "Move"
                    },
                    qicut_drag_delta(drag, cursor_x),
                ),
                QiCutTimelineDragKind::TrimStart => {
                    ("Trim start", qicut_drag_source_delta(drag, cursor_x))
                }
                QiCutTimelineDragKind::TrimEnd => {
                    ("Trim end", qicut_drag_source_delta(drag, cursor_x))
                }
            };
            if matches!(drag.kind, QiCutTimelineDragKind::Move) && drag.snap_enabled {
                let requested_start_us = qicut_drag_start_us(drag, cursor_x);
                let snapped_start_us = state
                    .project
                    .as_ref()
                    .and_then(|project| {
                        project.sequences.iter().find(|sequence| {
                            Some(&sequence.id) == state.selected_sequence_id.as_ref()
                        })
                    })
                    .and_then(|sequence| {
                        qicut_snap_clip_start_excluding(
                            sequence,
                            &drag.clip_id,
                            &drag.moving_clip_ids,
                            requested_start_us,
                            drag.snap_tolerance_us,
                        )
                    });
                if let Some(snapped_start_us) = snapped_start_us {
                    return (
                        format!(
                            "{} · snap {:.3}s → {:.3}s",
                            label,
                            requested_start_us as f64 / 1_000_000.0,
                            snapped_start_us as f64 / 1_000_000.0
                        ),
                        Some(snapped_start_us),
                        Some(snapped_start_us),
                    );
                }
            }
            (
                format!("{label} by {:.3} seconds", delta_us as f64 / 1_000_000.0),
                None,
                matches!(drag.kind, QiCutTimelineDragKind::Move)
                    .then(|| qicut_drag_start_us(drag, cursor_x)),
            )
        });
        if let Some((status, guide_us, preview_start_us)) = update {
            state.status = status;
            state.timeline_snap_guide_us = guide_us;
            if let Some(drag) = state.timeline_drag.as_mut() {
                drag.preview_start_us = preview_start_us;
            }
        }
    }
}

pub(super) fn qicut_timeline_preview_start(
    state: &QiCutDesktopState,
    clip_id: &str,
) -> Option<u64> {
    let drag = state.timeline_drag.as_ref()?;
    if !matches!(drag.kind, QiCutTimelineDragKind::Move) {
        return None;
    }
    let preview_anchor_us = drag.preview_start_us?;
    let target = drag
        .move_targets
        .iter()
        .find(|target| target.clip_id == clip_id)?;
    let delta_us = preview_anchor_us.abs_diff(drag.original_start_us);
    Some(if preview_anchor_us >= drag.original_start_us {
        target.start_us.saturating_add(delta_us)
    } else {
        target.start_us.saturating_sub(delta_us)
    })
}

pub(super) fn qicut_finish_clip_drag(cursor_x: i32) -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let drag = state.timeline_drag.take();
        state.timeline_snap_guide_us = None;
        drag
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    match drag.kind {
        QiCutTimelineDragKind::Move => {
            let requested_start_us = qicut_drag_start_us(&drag, cursor_x);
            let predicted_start = if drag.snap_enabled {
                let (_, project, sequence_id) = qicut_operation_context()?;
                let sequence = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
                    .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
                qicut_snap_clip_start_excluding(
                    sequence,
                    &drag.clip_id,
                    &drag.moving_clip_ids,
                    requested_start_us,
                    drag.snap_tolerance_us,
                )
                .unwrap_or(requested_start_us)
            } else {
                requested_start_us
            };
            if predicted_start == drag.original_start_us {
                return Ok(());
            }
            if drag.move_targets.len() > 1 {
                let (_, _, sequence_id) = qicut_operation_context()?;
                let delta_forward = predicted_start >= drag.original_start_us;
                let delta_us = predicted_start.abs_diff(drag.original_start_us);
                let targets = drag
                    .move_targets
                    .iter()
                    .map(|target| QiCutClipMoveTarget {
                        clip_id: target.clip_id.clone(),
                        start_us: if delta_forward {
                            target.start_us.saturating_add(delta_us)
                        } else {
                            target.start_us.saturating_sub(delta_us)
                        },
                    })
                    .collect();
                return qicut_apply_command(
                    QiCutEditCommand::MoveClips {
                        sequence_id,
                        targets,
                    },
                    if predicted_start != requested_start_us {
                        format!(
                            "Snapped {} selected clips to {:.3} seconds",
                            drag.move_targets.len(),
                            predicted_start as f64 / 1_000_000.0
                        )
                    } else {
                        format!(
                            "Moved {} selected clips to {:.3} seconds",
                            drag.move_targets.len(),
                            predicted_start as f64 / 1_000_000.0
                        )
                    },
                );
            }
            let command = if drag.snap_enabled {
                QiCutEditCommand::MoveClipSnapped {
                    clip_id: drag.clip_id,
                    start_us: requested_start_us,
                    tolerance_us: drag.snap_tolerance_us,
                }
            } else {
                QiCutEditCommand::MoveClip {
                    clip_id: drag.clip_id,
                    start_us: requested_start_us,
                }
            };
            qicut_apply_command(
                command,
                if predicted_start != requested_start_us {
                    format!(
                        "Snapped clip to {:.3} seconds",
                        predicted_start as f64 / 1_000_000.0
                    )
                } else {
                    format!(
                        "Moved clip to {:.3} seconds",
                        predicted_start as f64 / 1_000_000.0
                    )
                },
            )
        }
        QiCutTimelineDragKind::TrimStart => {
            let source_delta_us = qicut_drag_source_delta(&drag, cursor_x);
            let source_in_us = if source_delta_us < 0 {
                drag.original_source_in_us
                    .saturating_sub(source_delta_us.unsigned_abs())
            } else {
                drag.original_source_in_us
                    .saturating_add(source_delta_us as u64)
            }
            .min(drag.original_source_out_us.saturating_sub(1));
            if source_in_us == drag.original_source_in_us {
                return Ok(());
            }
            qicut_apply_command(
                QiCutEditCommand::TrimClipStart {
                    clip_id: drag.clip_id,
                    source_in_us,
                },
                format!(
                    "Trimmed clip start to source {:.3} seconds",
                    source_in_us as f64 / 1_000_000.0
                ),
            )
        }
        QiCutTimelineDragKind::TrimEnd => {
            let source_delta_us = qicut_drag_source_delta(&drag, cursor_x);
            let source_out_us = if source_delta_us < 0 {
                drag.original_source_out_us
                    .saturating_sub(source_delta_us.unsigned_abs())
            } else {
                drag.original_source_out_us
                    .saturating_add(source_delta_us as u64)
            }
            .max(drag.original_source_in_us.saturating_add(1));
            let source_out_us = drag
                .source_limit_us
                .map_or(source_out_us, |limit| source_out_us.min(limit));
            if source_out_us <= drag.original_source_in_us
                || source_out_us == drag.original_source_out_us
            {
                return Ok(());
            }
            qicut_apply_command(
                QiCutEditCommand::TrimClip {
                    clip_id: drag.clip_id,
                    source_in_us: drag.original_source_in_us,
                    source_out_us,
                },
                format!(
                    "Trimmed clip end to source {:.3} seconds",
                    source_out_us as f64 / 1_000_000.0
                ),
            )
        }
    }
}

fn qicut_drag_delta(drag: &QiCutTimelineDrag, cursor_x: i32) -> i64 {
    let pixel_delta = i64::from(cursor_x) - i64::from(drag.start_x);
    (pixel_delta as f64 * drag.timeline_duration_us as f64 / drag.timeline_width_px)
        .round()
        .clamp(i64::MIN as f64, i64::MAX as f64) as i64
}

fn qicut_drag_start_us(drag: &QiCutTimelineDrag, cursor_x: i32) -> u64 {
    let delta_us = qicut_drag_delta(drag, cursor_x);
    if delta_us < 0 {
        drag.original_start_us
            .saturating_sub(delta_us.unsigned_abs())
    } else {
        drag.original_start_us.saturating_add(delta_us as u64)
    }
}

fn qicut_drag_source_delta(drag: &QiCutTimelineDrag, cursor_x: i32) -> i64 {
    let timeline_delta_us = qicut_drag_delta(drag, cursor_x) as f64;
    let source_delta_us = timeline_delta_us * f64::from(drag.playback_rate.numerator)
        / f64::from(drag.playback_rate.denominator);
    source_delta_us
        .round()
        .clamp(i64::MIN as f64, i64::MAX as f64) as i64
}

pub(super) fn qicut_begin_timeline_scrub(
    cursor_x: i32,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
) -> bool {
    if timeline_width_px <= 0.0 || view_duration_us == 0 {
        return false;
    }
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        state.timeline_drag = None;
        state.timeline_marquee = None;
        state.selected_caption_id = None;
        state.timeline_scrub = Some(QiCutTimelineScrub {
            timeline_left,
            timeline_width_px,
            view_start_us,
            view_duration_us,
            sequence_duration_us: sequence_duration_us.max(1),
        });
        qicut_update_timeline_scrub_locked(&mut state, cursor_x);
        true
    } else {
        false
    }
}

pub(super) fn qicut_update_timeline_scrub(cursor_x: i32) {
    if let Some(mut state) = qicut_lock_state() {
        qicut_update_timeline_scrub_locked(&mut state, cursor_x);
    }
}

fn qicut_update_timeline_scrub_locked(state: &mut QiCutDesktopState, cursor_x: i32) {
    let Some(scrub) = state.timeline_scrub else {
        return;
    };
    let elapsed_px = (cursor_x - scrub.timeline_left).clamp(0, scrub.timeline_width_px as i32);
    let elapsed_fraction = elapsed_px as f64 / scrub.timeline_width_px;
    state.playhead_us = scrub
        .view_start_us
        .saturating_add((elapsed_fraction * scrub.view_duration_us as f64).round() as u64)
        .min(scrub.sequence_duration_us.saturating_sub(1));
    state.status = format!(
        "Playhead: {:.3} seconds",
        state.playhead_us as f64 / 1_000_000.0
    );
}

pub(super) fn qicut_finish_timeline_scrub() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_scrub = None;
    }
}

pub(super) fn qicut_begin_timeline_range_drag(start: QiCutTimelineRangeDragStart) -> bool {
    let QiCutTimelineRangeDragStart {
        sequence_id,
        frame_rate,
        cursor_x,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
    } = start;
    if timeline_width_px <= 0.0 || view_duration_us == 0 || sequence_duration_us == 0 {
        return false;
    }
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        state.timeline_scrub = None;
        state.timeline_drag = None;
        state.timeline_marquee = None;
        state.selected_caption_id = None;
        let anchor_us = qicut_timeline_range_time_at_x(
            cursor_x,
            timeline_left,
            timeline_width_px,
            view_start_us,
            view_duration_us,
            sequence_duration_us,
            frame_rate,
        );
        state.timeline_range_drag = Some(QiCutTimelineRangeDrag {
            sequence_id,
            anchor_us,
            current_us: anchor_us,
            start_x: cursor_x,
            dragged: false,
            timeline_left,
            timeline_width_px,
            view_start_us,
            view_duration_us,
            sequence_duration_us,
            frame_rate,
        });
        true
    } else {
        false
    }
}

fn qicut_timeline_range_time_at_x(
    cursor_x: i32,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
) -> u64 {
    let elapsed_px = (cursor_x - timeline_left).clamp(0, timeline_width_px as i32);
    let elapsed_fraction = elapsed_px as f64 / timeline_width_px;
    let time_us = view_start_us
        .saturating_add((elapsed_fraction * view_duration_us as f64).round() as u64)
        .min(sequence_duration_us);
    qicut_snap_timeline_time_us(time_us, frame_rate, sequence_duration_us)
}

pub(super) fn qicut_update_timeline_range_drag(cursor_x: i32) {
    if let Some(mut state) = qicut_lock_state()
        && let Some(drag) = state.timeline_range_drag.as_mut()
    {
        drag.dragged |= (cursor_x - drag.start_x).abs() >= 4;
        drag.current_us = qicut_timeline_range_time_at_x(
            cursor_x,
            drag.timeline_left,
            drag.timeline_width_px,
            drag.view_start_us,
            drag.view_duration_us,
            drag.sequence_duration_us,
            drag.frame_rate,
        );
    }
}

pub(super) fn qicut_finish_timeline_range_drag(cursor_x: i32) {
    let range = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        let Some(drag) = state.timeline_range_drag.take() else {
            return;
        };
        if !drag.dragged {
            return;
        }
        let end_us = qicut_timeline_range_time_at_x(
            cursor_x,
            drag.timeline_left,
            drag.timeline_width_px,
            drag.view_start_us,
            drag.view_duration_us,
            drag.sequence_duration_us,
            drag.frame_rate,
        );
        Some((
            drag.sequence_id,
            drag.anchor_us.min(end_us),
            drag.anchor_us.max(end_us),
        ))
    };
    if let Some((sequence_id, start_us, end_us)) = range
        && start_us < end_us
        && qicut_lock_state().is_some_and(|state| {
            state.selected_sequence_id.as_deref() == Some(sequence_id.as_str())
        })
        && let Err(error) = qicut_set_marked_timeline_range(start_us, end_us)
        && let Some(mut state) = qicut_lock_state()
    {
        state.status = format!("Could not mark timeline range: {error}");
    }
}

pub(super) fn qicut_cancel_timeline_range_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_range_drag = None;
    }
}

pub(super) fn qicut_timeline_range_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_range_drag.is_some())
}

pub(super) fn qicut_split_selected_clip() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before splitting".to_owned())?;
    let split_at_us = state.playhead_us;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SplitClip {
            clip_id,
            split_at_us,
            right_clip_id: format!("clip_{:x}", qicut_timestamp()),
        },
        format!(
            "Split clip at {:.3} seconds",
            split_at_us as f64 / 1_000_000.0
        ),
    )
}

pub(super) fn qicut_delete_selected_clip() -> Result<(), String> {
    qicut_delete_selected_clip_with_ripple(false)
}

pub(super) fn qicut_ripple_delete_selected_clip() -> Result<(), String> {
    qicut_delete_selected_clip_with_ripple(true)
}

fn qicut_delete_selected_clip_with_ripple(ripple: bool) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if let Some(caption_id) = state.selected_caption_id.clone() {
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before deleting a caption".to_owned())?;
        let track_id = state
            .selected_track_id
            .clone()
            .ok_or_else(|| "Select a caption track before deleting a caption".to_owned())?;
        drop(state);
        qicut_apply_command(
            QiCutEditCommand::DeleteCaptionCue {
                sequence_id,
                track_id,
                caption_id,
            },
            "Deleted selected caption".to_owned(),
        )?;
        if let Some(mut state) = qicut_lock_state() {
            state.selected_caption_id = None;
        }
        return Ok(());
    }
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before deleting".to_owned())?;
    let selected_clip_ids = if state.selected_clip_ids.len() > 1 {
        state.selected_clip_ids.clone()
    } else {
        vec![clip_id.clone()]
    };
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before deleting clips".to_owned())?;
    drop(state);
    let status = if ripple {
        qicut_apply_command(
            QiCutEditCommand::RippleDeleteClips {
                sequence_id,
                clip_ids: selected_clip_ids.clone(),
            },
            format!("Ripple-deleted {} selected clips", selected_clip_ids.len()),
        )
    } else if selected_clip_ids.len() > 1 {
        qicut_apply_command(
            QiCutEditCommand::DeleteClips {
                sequence_id,
                clip_ids: selected_clip_ids.clone(),
            },
            format!("Deleted {} selected clips", selected_clip_ids.len()),
        )
    } else {
        qicut_apply_command(
            QiCutEditCommand::DeleteClip { clip_id },
            "Deleted selected clip".to_owned(),
        )
    };
    status?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_duplicate_selected_clip() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before duplicating".to_owned())?;
    if state.selected_clip_ids.len() > 1 {
        let selected_clip_ids = state.selected_clip_ids.clone();
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before duplicating clips".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let mut selected = Vec::with_capacity(selected_clip_ids.len());
        let mut group_start_us = u64::MAX;
        let mut group_end_us = 0_u64;
        let mut primary_track_id = None;
        for selected_clip_id in &selected_clip_ids {
            let (track, clip) = sequence
                .tracks
                .iter()
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| &clip.id == selected_clip_id)
                        .map(|clip| (track, clip))
                })
                .ok_or_else(|| "A selected clip no longer exists".to_owned())?;
            let end_us = clip
                .timeline_duration_us()
                .and_then(|duration| clip.start_us.checked_add(duration))
                .ok_or_else(|| "A selected clip has an invalid timeline range".to_owned())?;
            group_start_us = group_start_us.min(clip.start_us);
            group_end_us = group_end_us.max(end_us);
            if selected_clip_id == &clip_id {
                primary_track_id = Some(track.id.clone());
            }
            selected.push((clip.id.clone(), clip.start_us));
        }
        let group_duration_us = group_end_us
            .checked_sub(group_start_us)
            .filter(|duration_us| *duration_us > 0)
            .ok_or_else(|| "The selected clips have no valid timeline span".to_owned())?;
        let stamp = qicut_timestamp();
        let mut duplicate_clip_ids = Vec::with_capacity(selected.len());
        let mut targets = Vec::with_capacity(selected.len());
        for (index, (source_clip_id, source_start_us)) in selected.into_iter().enumerate() {
            let duplicate_clip_id = format!("clip_dup_{stamp:x}_{index:x}");
            let start_us = source_start_us
                .checked_add(group_duration_us)
                .ok_or_else(|| {
                    "Duplicated clip position exceeds the supported time range".to_owned()
                })?;
            duplicate_clip_ids.push(duplicate_clip_id.clone());
            targets.push(QiCutClipDuplicateTarget {
                clip_id: source_clip_id,
                duplicate_clip_id,
                start_us,
            });
        }
        drop(state);
        qicut_apply_command(
            QiCutEditCommand::DuplicateClips {
                sequence_id,
                targets,
            },
            format!("Duplicated {} selected clips", duplicate_clip_ids.len()),
        )?;
        if let Some(mut state) = qicut_lock_state() {
            state.selected_clip_id = duplicate_clip_ids.last().cloned();
            state.selected_clip_ids = duplicate_clip_ids;
            if let Some(track_id) = primary_track_id {
                state.selected_track_id = Some(track_id);
            }
            state.selected_caption_id = None;
            state.playhead_us = group_end_us;
        }
        return Ok(());
    }
    let start_us = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
                .and_then(|clip| {
                    clip.timeline_duration_us()
                        .and_then(|duration| clip.start_us.checked_add(duration))
                })
        })
        .ok_or_else(|| "Selected clip has an invalid or overflowing timeline range".to_owned())?;
    drop(state);
    let duplicate_clip_id = format!("clip_dup_{:x}", qicut_timestamp());
    qicut_apply_command(
        QiCutEditCommand::DuplicateClip {
            clip_id,
            duplicate_clip_id: duplicate_clip_id.clone(),
            start_us,
        },
        format!(
            "Duplicated clip at {:.3} seconds",
            start_us as f64 / 1_000_000.0
        ),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_clip_id = Some(duplicate_clip_id.clone());
        state.selected_clip_ids = vec![duplicate_clip_id];
        state.playhead_us = start_us;
    }
    Ok(())
}

pub(super) fn qicut_nudge_selected_clip(dx_px: f64, dy_px: f64) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before editing its position".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let visual = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .map(|clip| QiCutClipVisual {
            x_px: clip.visual.x_px + dx_px,
            y_px: clip.visual.y_px + dy_px,
            ..clip.visual.clone()
        })
        .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
    let position_keyframes = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .and_then(|clip| {
            clip.animations
                .iter()
                .find(|track| track.property == QiCutAnimatedProperty::Position)
        })
        .filter(|track| !track.keyframes.is_empty())
        .map(|track| track.keyframes.clone());
    drop(state);
    if let Some(mut keyframes) = position_keyframes {
        for keyframe in &mut keyframes {
            if let QiCutValue::Vector2 { x, y } = &mut keyframe.value {
                *x += dx_px;
                *y += dy_px;
            }
        }
        return qicut_apply_command(
            QiCutEditCommand::SetClipKeyframes {
                clip_id,
                property: QiCutAnimatedProperty::Position,
                keyframes,
            },
            "Offset clip position keyframes".to_owned(),
        );
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual { clip_id, visual },
        "Updated clip position".to_owned(),
    )
}

pub(super) fn qicut_adjust_selected_clip_property(
    property: QiCutDesktopClipProperty,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let direction = f64::from(direction.signum());
    let (clip, sequence_width, sequence_height, track_kind) = qicut_selected_clip_context()?;

    if matches!(property, QiCutDesktopClipProperty::Enabled) {
        let enabled = !clip.enabled;
        return qicut_apply_command(
            QiCutEditCommand::SetClipState {
                clip_id: clip.id,
                enabled: Some(enabled),
                audio_gain: None,
                audio_pan: None,
            },
            if enabled {
                "Enabled clip".to_owned()
            } else {
                "Disabled clip".to_owned()
            },
        );
    }
    if matches!(property, QiCutDesktopClipProperty::AudioGain) {
        let audio_gain = (clip.audio_gain + direction * 0.1).clamp(0.0, 100.0);
        if (audio_gain - clip.audio_gain).abs() < f64::EPSILON {
            return Ok(());
        }
        return qicut_apply_command(
            QiCutEditCommand::SetClipState {
                clip_id: clip.id,
                enabled: None,
                audio_gain: Some(audio_gain),
                audio_pan: None,
            },
            format!("Set clip audio gain to {audio_gain:.2}×"),
        );
    }
    if matches!(property, QiCutDesktopClipProperty::AudioPan) {
        let audio_pan = (clip.audio_pan + direction * 0.1).clamp(-1.0, 1.0);
        if (audio_pan - clip.audio_pan).abs() < f64::EPSILON {
            return Ok(());
        }
        return qicut_apply_command(
            QiCutEditCommand::SetClipState {
                clip_id: clip.id,
                enabled: None,
                audio_gain: None,
                audio_pan: Some(audio_pan),
            },
            format!("Set clip audio pan to {audio_pan:+.1}"),
        );
    }
    if matches!(property, QiCutDesktopClipProperty::PlaybackRate) {
        let current =
            f64::from(clip.playback_rate.numerator) / f64::from(clip.playback_rate.denominator);
        let step = if current < 10.0 { 0.1 } else { 1.0 };
        let next = (current + direction * step).clamp(0.1, 100.0);
        let numerator = (next * 100.0).round() as u32;
        let playback_rate = QiCutRational {
            numerator,
            denominator: 100,
        };
        if u64::from(playback_rate.numerator) * u64::from(clip.playback_rate.denominator)
            == u64::from(clip.playback_rate.numerator) * u64::from(playback_rate.denominator)
        {
            return Ok(());
        }
        return qicut_apply_command(
            QiCutEditCommand::SetClipPlaybackRate {
                clip_id: clip.id,
                playback_rate,
            },
            format!("Set clip playback rate to {next:.2}×"),
        );
    }
    if matches!(
        property,
        QiCutDesktopClipProperty::FadeIn | QiCutDesktopClipProperty::FadeOut
    ) {
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| "Selected clip has an invalid source range".to_owned())?;
        let step_us = 250_000_u64;
        let visual_track = matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay);
        let (audio_current_us, visual_current_us, label) = match property {
            QiCutDesktopClipProperty::FadeIn => {
                (clip.audio_fade_in_us, clip.visual_fade_in_us, "fade in")
            }
            QiCutDesktopClipProperty::FadeOut => {
                (clip.audio_fade_out_us, clip.visual_fade_out_us, "fade out")
            }
            _ => unreachable!(),
        };
        let current_us = if visual_track {
            if direction > 0.0 {
                audio_current_us.max(visual_current_us)
            } else {
                audio_current_us.min(visual_current_us)
            }
        } else {
            audio_current_us
        };
        let next_us = if direction > 0.0 {
            current_us.saturating_add(step_us).min(duration_us)
        } else {
            current_us.saturating_sub(step_us)
        };
        if !visual_track && next_us == audio_current_us {
            return Ok(());
        }
        if visual_track && next_us == audio_current_us && next_us == visual_current_us {
            return Ok(());
        }
        let (fade_in_us, fade_out_us) = match property {
            QiCutDesktopClipProperty::FadeIn => (Some(next_us), None),
            QiCutDesktopClipProperty::FadeOut => (None, Some(next_us)),
            _ => unreachable!(),
        };
        let target = if visual_track {
            "picture and audio"
        } else {
            "audio"
        };
        return qicut_apply_command(
            QiCutEditCommand::SetClipFades {
                clip_id: clip.id,
                fade_in_us,
                fade_out_us,
            },
            format!(
                "Set {target} {label} to {:.2}s",
                next_us as f64 / 1_000_000.0
            ),
        );
    }
    if !matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
        return Err("Visual properties can only be edited on video and overlay tracks".to_owned());
    }

    let (animated_property, step) = match property {
        QiCutDesktopClipProperty::PositionX | QiCutDesktopClipProperty::PositionY => {
            (QiCutAnimatedProperty::Position, 10.0 * direction)
        }
        QiCutDesktopClipProperty::Opacity => (QiCutAnimatedProperty::Opacity, 0.05 * direction),
        QiCutDesktopClipProperty::Rotation => (QiCutAnimatedProperty::RotationDeg, 5.0 * direction),
        QiCutDesktopClipProperty::Size => (QiCutAnimatedProperty::Scale, direction * 0.1),
        QiCutDesktopClipProperty::AudioGain
        | QiCutDesktopClipProperty::AudioPan
        | QiCutDesktopClipProperty::PlaybackRate
        | QiCutDesktopClipProperty::FadeIn
        | QiCutDesktopClipProperty::FadeOut
        | QiCutDesktopClipProperty::Enabled => unreachable!(),
    };
    if let Some(mut keyframes) = clip
        .animations
        .iter()
        .find(|track| track.property == animated_property && !track.keyframes.is_empty())
        .map(|track| track.keyframes.clone())
    {
        let mut changed = false;
        for keyframe in &mut keyframes {
            match (property, &mut keyframe.value) {
                (QiCutDesktopClipProperty::PositionX, QiCutValue::Vector2 { x, .. }) => {
                    let adjusted = (*x + step).clamp(-65_536.0, 65_536.0);
                    changed |= (adjusted - *x).abs() >= f64::EPSILON;
                    *x = adjusted;
                }
                (QiCutDesktopClipProperty::PositionY, QiCutValue::Vector2 { y, .. }) => {
                    let adjusted = (*y + step).clamp(-65_536.0, 65_536.0);
                    changed |= (adjusted - *y).abs() >= f64::EPSILON;
                    *y = adjusted;
                }
                (QiCutDesktopClipProperty::Opacity, QiCutValue::Scalar { value }) => {
                    let adjusted = (*value + step).clamp(0.0, 1.0);
                    changed |= (adjusted - *value).abs() >= f64::EPSILON;
                    *value = adjusted;
                }
                (QiCutDesktopClipProperty::Rotation, QiCutValue::Scalar { value }) => {
                    let adjusted = (*value + step).clamp(-36_000.0, 36_000.0);
                    changed |= (adjusted - *value).abs() >= f64::EPSILON;
                    *value = adjusted;
                }
                (QiCutDesktopClipProperty::Size, QiCutValue::Vector2 { x, y }) => {
                    let factor = 1.0 + step;
                    let adjusted_x = (*x * factor).clamp(0.01, 32.0);
                    let adjusted_y = (*y * factor).clamp(0.01, 32.0);
                    changed |= (adjusted_x - *x).abs() >= f64::EPSILON
                        || (adjusted_y - *y).abs() >= f64::EPSILON;
                    *x = adjusted_x;
                    *y = adjusted_y;
                }
                _ => return Err("Selected animation has an incompatible value type".to_owned()),
            }
        }
        if !changed {
            return Ok(());
        }
        return qicut_apply_command(
            QiCutEditCommand::SetClipKeyframes {
                clip_id: clip.id,
                property: animated_property,
                keyframes,
            },
            format!("Adjusted clip {animated_property:?} animation"),
        );
    }

    let mut visual = clip.visual.clone();
    let status = match property {
        QiCutDesktopClipProperty::PositionX => {
            visual.x_px = (visual.x_px + step).clamp(-65_536.0, 65_536.0);
            format!("Set clip X position to {:.1}px", visual.x_px)
        }
        QiCutDesktopClipProperty::PositionY => {
            visual.y_px = (visual.y_px + step).clamp(-65_536.0, 65_536.0);
            format!("Set clip Y position to {:.1}px", visual.y_px)
        }
        QiCutDesktopClipProperty::Opacity => {
            visual.opacity = (visual.opacity + step).clamp(0.0, 1.0);
            format!("Set clip opacity to {:.0}%", visual.opacity * 100.0)
        }
        QiCutDesktopClipProperty::Rotation => {
            visual.rotation_deg = (visual.rotation_deg + step).clamp(-36_000.0, 36_000.0);
            format!("Set clip rotation to {:.1}°", visual.rotation_deg)
        }
        QiCutDesktopClipProperty::Size => {
            let factor = 1.0 + step;
            let width = f64::from(visual.width_px.unwrap_or(sequence_width)) * factor;
            let height = f64::from(visual.height_px.unwrap_or(sequence_height)) * factor;
            let width = width.round().clamp(1.0, 16_384.0) as u32;
            let height = height.round().clamp(1.0, 16_384.0) as u32;
            visual.width_px = Some(width);
            visual.height_px = Some(height);
            format!("Set clip size to {width} × {height}px")
        }
        QiCutDesktopClipProperty::AudioGain
        | QiCutDesktopClipProperty::AudioPan
        | QiCutDesktopClipProperty::PlaybackRate
        | QiCutDesktopClipProperty::FadeIn
        | QiCutDesktopClipProperty::FadeOut
        | QiCutDesktopClipProperty::Enabled => unreachable!(),
    };
    if visual == clip.visual {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual {
            clip_id: clip.id,
            visual,
        },
        status,
    )
}

pub(super) fn qicut_selected_clip_animation_value(
    property: QiCutAnimatedProperty,
) -> Option<String> {
    let (clip, _, _, _) = qicut_selected_clip_context().ok()?;
    let playhead_us = qicut_lock_state()?.playhead_us;
    let at_us = clip
        .animation_offset_us
        .saturating_add(playhead_us.saturating_sub(clip.start_us));
    let value = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .and_then(|track| track.sample(at_us))
        .or(match property {
            QiCutAnimatedProperty::Position => Some(QiCutValue::Vector2 {
                x: clip.visual.x_px,
                y: clip.visual.y_px,
            }),
            QiCutAnimatedProperty::Scale => Some(QiCutValue::Vector2 { x: 1.0, y: 1.0 }),
            QiCutAnimatedProperty::Anchor => Some(QiCutValue::Vector2 {
                x: clip.visual.anchor.x_offset_px,
                y: clip.visual.anchor.y_offset_px,
            }),
            QiCutAnimatedProperty::RotationDeg => Some(QiCutValue::Scalar {
                value: clip.visual.rotation_deg,
            }),
            QiCutAnimatedProperty::Opacity => Some(QiCutValue::Scalar {
                value: clip.visual.opacity,
            }),
            QiCutAnimatedProperty::MaskPosition => {
                let mask = clip.visual.mask.unwrap_or_default();
                Some(QiCutValue::Vector2 {
                    x: mask.x_percent,
                    y: mask.y_percent,
                })
            }
            QiCutAnimatedProperty::MaskSize => {
                let mask = clip.visual.mask.unwrap_or_default();
                Some(QiCutValue::Vector2 {
                    x: mask.width_percent,
                    y: mask.height_percent,
                })
            }
            QiCutAnimatedProperty::MaskRotationDeg => Some(QiCutValue::Scalar {
                value: clip.visual.mask.unwrap_or_default().rotation_deg,
            }),
            QiCutAnimatedProperty::MaskFeatherPercent => Some(QiCutValue::Scalar {
                value: clip.visual.mask.unwrap_or_default().feather_percent,
            }),
            QiCutAnimatedProperty::MaskRadiusPercent => Some(QiCutValue::Scalar {
                value: clip.visual.mask.unwrap_or_default().radius_percent,
            }),
            QiCutAnimatedProperty::FilterBrightness => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterBrightness,
                ),
            }),
            QiCutAnimatedProperty::FilterContrast => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterContrast,
                ),
            }),
            QiCutAnimatedProperty::FilterSaturation => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterSaturation,
                ),
            }),
            QiCutAnimatedProperty::FilterHueDeg => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterHueDeg,
                ),
            }),
            QiCutAnimatedProperty::FilterGrayscale => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterGrayscale,
                ),
            }),
            QiCutAnimatedProperty::FilterInvert => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterInvert,
                ),
            }),
            QiCutAnimatedProperty::FilterGlowPx => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterGlowPx,
                ),
            }),
            QiCutAnimatedProperty::FilterBlurPx => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterBlurPx,
                ),
            }),
            QiCutAnimatedProperty::Text => None,
        })?;
    match value {
        QiCutValue::Vector2 { x, y } => Some(format!("{x:.3}, {y:.3}")),
        QiCutValue::Scalar { value } => Some(format!("{value:.3}")),
        QiCutValue::Text { .. } => None,
    }
}

pub(super) fn qicut_selected_clip_static_transform_value(
    property: QiCutAnimatedProperty,
) -> Option<String> {
    let (clip, sequence_width, sequence_height, _) = qicut_selected_clip_context().ok()?;
    match property {
        QiCutAnimatedProperty::Position => {
            Some(format!("{:.3}, {:.3}", clip.visual.x_px, clip.visual.y_px))
        }
        QiCutAnimatedProperty::Scale => Some(format!(
            "{:.3}, {:.3}",
            f64::from(clip.visual.width_px.unwrap_or(sequence_width)) / f64::from(sequence_width),
            f64::from(clip.visual.height_px.unwrap_or(sequence_height))
                / f64::from(sequence_height)
        )),
        QiCutAnimatedProperty::Anchor => Some(format!(
            "{:.3}, {:.3}",
            clip.visual.anchor.x_offset_px, clip.visual.anchor.y_offset_px
        )),
        QiCutAnimatedProperty::RotationDeg => Some(format!("{:.3}", clip.visual.rotation_deg)),
        QiCutAnimatedProperty::Opacity => Some(format!("{:.3}", clip.visual.opacity)),
        QiCutAnimatedProperty::MaskPosition => {
            let mask = clip.visual.mask?;
            Some(format!("{:.3}, {:.3}", mask.x_percent, mask.y_percent))
        }
        QiCutAnimatedProperty::MaskSize => {
            let mask = clip.visual.mask?;
            Some(format!(
                "{:.3}, {:.3}",
                mask.width_percent, mask.height_percent
            ))
        }
        QiCutAnimatedProperty::MaskRotationDeg => {
            Some(format!("{:.3}", clip.visual.mask?.rotation_deg))
        }
        QiCutAnimatedProperty::MaskFeatherPercent => {
            Some(format!("{:.3}", clip.visual.mask?.feather_percent))
        }
        QiCutAnimatedProperty::MaskRadiusPercent => {
            Some(format!("{:.3}", clip.visual.mask?.radius_percent))
        }
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterGlowPx
        | QiCutAnimatedProperty::FilterBlurPx => Some(format!(
            "{:.3}",
            qicut_clip_filter_effect_value(&clip.visual.effects, property)
        )),
        QiCutAnimatedProperty::Text => None,
    }
}

pub(super) fn qicut_set_selected_clip_static_transform(
    property: QiCutAnimatedProperty,
    value_text: &str,
) -> Result<(), String> {
    let (clip, sequence_width, sequence_height, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip
        .animations
        .iter()
        .any(|track| track.property == property && !track.keyframes.is_empty())
    {
        return Err(format!(
            "The {property:?} property has keyframes. Use Set to edit the animation or remove its keyframes first"
        ));
    }
    let value = qicut_parse_clip_keyframe_value(property, value_text)?;
    let mut visual = clip.visual.clone();
    let status =
        match (property, value) {
            (QiCutAnimatedProperty::Position, QiCutValue::Vector2 { x, y }) => {
                visual.x_px = x;
                visual.y_px = y;
                format!("Set clip position to {x:.3}, {y:.3}px")
            }
            (QiCutAnimatedProperty::Anchor, QiCutValue::Vector2 { x, y }) => {
                visual.anchor.x_offset_px = x;
                visual.anchor.y_offset_px = y;
                format!("Set clip transform anchor to {x:.3}, {y:.3}px")
            }
            (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y }) => {
                let width = (f64::from(sequence_width) * x).round();
                let height = (f64::from(sequence_height) * y).round();
                if !(1.0..=16_384.0).contains(&width) || !(1.0..=16_384.0).contains(&height) {
                    return Err(
                        "Static clip dimensions must be between 1 and 16384 pixels".to_owned()
                    );
                }
                visual.width_px = Some(width as u32);
                visual.height_px = Some(height as u32);
                format!("Set clip size to {} × {}px", width as u32, height as u32)
            }
            (QiCutAnimatedProperty::RotationDeg, QiCutValue::Scalar { value }) => {
                visual.rotation_deg = value;
                format!("Set clip rotation to {value:.3}°")
            }
            (QiCutAnimatedProperty::Opacity, QiCutValue::Scalar { value }) => {
                visual.opacity = value;
                format!("Set clip opacity to {:.1}%", value * 100.0)
            }
            (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask keyframes".to_owned()
                })?;
                mask.x_percent = x;
                mask.y_percent = y;
                format!("Set mask position to {x:.3}, {y:.3}%")
            }
            (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask keyframes".to_owned()
                })?;
                mask.width_percent = x;
                mask.height_percent = y;
                format!("Set mask size to {x:.3}, {y:.3}%")
            }
            (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask keyframes".to_owned()
                })?;
                mask.rotation_deg = value;
                format!("Set mask rotation to {value:.3}°")
            }
            (QiCutAnimatedProperty::MaskFeatherPercent, QiCutValue::Scalar { value }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask keyframes".to_owned()
                })?;
                mask.feather_percent = value;
                format!("Set mask feather to {value:.3}%")
            }
            (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask keyframes".to_owned()
                })?;
                mask.radius_percent = value;
                format!("Set mask radius to {value:.3}%")
            }
            (property, QiCutValue::Scalar { value })
                if matches!(
                    property,
                    QiCutAnimatedProperty::FilterBrightness
                        | QiCutAnimatedProperty::FilterContrast
                        | QiCutAnimatedProperty::FilterSaturation
                        | QiCutAnimatedProperty::FilterHueDeg
                        | QiCutAnimatedProperty::FilterGrayscale
                        | QiCutAnimatedProperty::FilterInvert
                        | QiCutAnimatedProperty::FilterBlurPx
                        | QiCutAnimatedProperty::FilterGlowPx
                ) =>
            {
                qicut_set_clip_filter_effect(&mut visual.effects, property, value)?;
                format!("Set clip {property:?} filter value to {value:.3}")
            }
            _ => return Err("The selected transform value has an incompatible type".to_owned()),
        };
    if visual == clip.visual {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual {
            clip_id: clip.id,
            visual,
        },
        status,
    )
}

pub(super) fn qicut_set_selected_clip_keyframe(
    property: QiCutAnimatedProperty,
    value_text: &str,
    easing: QiCutEasing,
) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let at_us = qicut_selected_clip_keyframe_time(&clip)?;
    let value = qicut_parse_clip_keyframe_value(property, value_text)?;
    let mut keyframes = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    if let Some(existing) = keyframes
        .iter_mut()
        .find(|keyframe| keyframe.at_us == at_us)
    {
        existing.value = value;
        existing.easing = easing;
        existing.bezier = if easing == QiCutEasing::Bezier {
            Some(existing.bezier.unwrap_or_default())
        } else {
            None
        };
    } else {
        let insertion = keyframes.partition_point(|keyframe| keyframe.at_us < at_us);
        keyframes.insert(
            insertion,
            QiCutKeyframe {
                at_us,
                value,
                easing,
                bezier: (easing == QiCutEasing::Bezier)
                    .then_some(qicut_project::QiCutBezierCurve::default()),
            },
        );
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipKeyframes {
            clip_id: clip.id,
            property,
            keyframes,
        },
        format!(
            "Set {property:?} {easing:?} keyframe at {:.3}s",
            at_us as f64 / 1_000_000.0
        ),
    )
}

pub(super) fn qicut_selected_clip_keyframe_easing(
    property: QiCutAnimatedProperty,
) -> Option<QiCutEasing> {
    let (clip, _, _, _) = qicut_selected_clip_context().ok()?;
    let at_us = qicut_selected_clip_keyframe_time(&clip).ok()?;
    clip.animations
        .iter()
        .find(|track| track.property == property)?
        .keyframes
        .iter()
        .find(|keyframe| keyframe.at_us == at_us)
        .map(|keyframe| keyframe.easing)
}

pub(super) fn qicut_selected_clip_keyframe_bezier(
    property: QiCutAnimatedProperty,
) -> Option<qicut_project::QiCutBezierCurve> {
    let (clip, _, _, _) = qicut_selected_clip_context().ok()?;
    let at_us = qicut_selected_clip_keyframe_time(&clip).ok()?;
    let keyframe = clip
        .animations
        .iter()
        .find(|track| track.property == property)?
        .keyframes
        .iter()
        .find(|keyframe| keyframe.at_us == at_us)?;
    (keyframe.easing == QiCutEasing::Bezier).then(|| keyframe.bezier.unwrap_or_default())
}

pub(super) fn qicut_set_selected_clip_keyframe_bezier(
    property: QiCutAnimatedProperty,
    curve: qicut_project::QiCutBezierCurve,
) -> Result<(), String> {
    if [curve.x1, curve.y1, curve.x2, curve.y2]
        .into_iter()
        .any(|coordinate| !coordinate.is_finite() || !(0.0..=1.0).contains(&coordinate))
    {
        return Err("Bezier control points must be finite values from 0 to 1".to_owned());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let at_us = qicut_selected_clip_keyframe_time(&clip)?;
    let mut keyframes = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let keyframe = keyframes
        .iter_mut()
        .find(|keyframe| keyframe.at_us == at_us)
        .ok_or_else(|| {
            "Set a Bezier keyframe at the playhead before editing its curve".to_owned()
        })?;
    if keyframe.easing != QiCutEasing::Bezier {
        return Err("Choose Bezier easing for this keyframe before editing its curve".to_owned());
    }
    keyframe.bezier = Some(curve);
    qicut_apply_command(
        QiCutEditCommand::SetClipKeyframes {
            clip_id: clip.id,
            property,
            keyframes,
        },
        format!(
            "Updated {property:?} Bezier curve at {:.3}s",
            at_us as f64 / 1_000_000.0
        ),
    )
}

pub(super) fn qicut_remove_selected_clip_keyframe(
    property: QiCutAnimatedProperty,
) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let at_us = qicut_selected_clip_keyframe_time(&clip)?;
    let mut keyframes = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .map_or_else(Vec::new, |track| track.keyframes.clone());
    let previous_count = keyframes.len();
    keyframes.retain(|keyframe| keyframe.at_us != at_us);
    if keyframes.len() == previous_count {
        return Err("There is no keyframe for this property at the playhead".to_owned());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipKeyframes {
            clip_id: clip.id,
            property,
            keyframes,
        },
        format!(
            "Removed {property:?} keyframe at {:.3}s",
            at_us as f64 / 1_000_000.0
        ),
    )
}

fn qicut_selected_clip_keyframe_time(clip: &QiCutClip) -> Result<u64, String> {
    let playhead_us = qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?
        .playhead_us;
    let duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "Selected clip has an invalid timeline range".to_owned())?;
    let elapsed_us = playhead_us
        .checked_sub(clip.start_us)
        .filter(|elapsed_us| *elapsed_us <= duration_us)
        .ok_or_else(|| "Move the playhead inside the selected clip first".to_owned())?;
    clip.animation_offset_us
        .checked_add(elapsed_us)
        .ok_or_else(|| "Selected clip animation time overflows".to_owned())
}

fn qicut_parse_clip_keyframe_value(
    property: QiCutAnimatedProperty,
    value_text: &str,
) -> Result<QiCutValue, String> {
    let parse_number = |field: &str| {
        field
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| "Keyframe value must contain finite numbers".to_owned())
    };
    match property {
        QiCutAnimatedProperty::Position
        | QiCutAnimatedProperty::Scale
        | QiCutAnimatedProperty::Anchor
        | QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize => {
            let mut parts = value_text.split(',');
            let x = parse_number(parts.next().unwrap_or_default())?;
            let y = parse_number(parts.next().unwrap_or_default())?;
            if parts.next().is_some() {
                return Err("Enter a vector as x, y".to_owned());
            }
            if property == QiCutAnimatedProperty::Position {
                if x.abs() > 65_536.0 || y.abs() > 65_536.0 {
                    return Err("Position keyframes must be within ±65536 px".to_owned());
                }
            } else if property == QiCutAnimatedProperty::Anchor {
                if x.abs() > 65_536.0 || y.abs() > 65_536.0 {
                    return Err("Anchor keyframes must be within ±65536 px".to_owned());
                }
            } else if matches!(property, QiCutAnimatedProperty::MaskPosition) {
                if !(-500.0..=600.0).contains(&x) || !(-500.0..=600.0).contains(&y) {
                    return Err(
                        "Mask position keyframes must be between -500 and 600 percent".to_owned(),
                    );
                }
            } else if matches!(property, QiCutAnimatedProperty::MaskSize) {
                if !(0.5..=1000.0).contains(&x) || !(0.5..=1000.0).contains(&y) {
                    return Err(
                        "Mask size keyframes must be between 0.5 and 1000 percent".to_owned()
                    );
                }
            } else if !(0.01..=32.0).contains(&x) || !(0.01..=32.0).contains(&y) {
                return Err("Scale keyframes must be between 0.01 and 32".to_owned());
            }
            Ok(QiCutValue::Vector2 { x, y })
        }
        QiCutAnimatedProperty::RotationDeg => {
            let value = parse_number(value_text)?;
            if value.abs() > 36_000.0 {
                return Err("Rotation keyframes must be within ±36000 degrees".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::MaskRotationDeg => {
            let value = parse_number(value_text)?;
            if !(-180.0..=180.0).contains(&value) {
                return Err(
                    "Mask rotation keyframes must be between -180 and 180 degrees".to_owned(),
                );
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::MaskFeatherPercent | QiCutAnimatedProperty::MaskRadiusPercent => {
            let value = parse_number(value_text)?;
            if !(0.0..=100.0).contains(&value) {
                return Err(
                    "Mask feather and radius keyframes must be between 0 and 100 percent"
                        .to_owned(),
                );
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::Opacity => {
            let value = parse_number(value_text)?;
            if !(0.0..=1.0).contains(&value) {
                return Err("Opacity keyframes must be between 0 and 1".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterBrightness | QiCutAnimatedProperty::FilterContrast => {
            let value = parse_number(value_text)?;
            if !(0.0..=4.0).contains(&value) {
                return Err(
                    "Brightness and contrast filter values must be between 0 and 4".to_owned(),
                );
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterSaturation => {
            let value = parse_number(value_text)?;
            if !(0.0..=3.0).contains(&value) {
                return Err("Saturation filter values must be between 0 and 3".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterHueDeg => {
            let value = parse_number(value_text)?;
            if value.abs() > 36_000.0 {
                return Err("Hue filter values must be within ±36000 degrees".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterGrayscale | QiCutAnimatedProperty::FilterInvert => {
            let value = parse_number(value_text)?;
            if !(0.0..=1.0).contains(&value) {
                return Err("Grayscale and invert filter values must be between 0 and 1".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterGlowPx => {
            let value = parse_number(value_text)?;
            if !(0.0..=64.0).contains(&value) {
                return Err("Glow filter values must be between 0 and 64 pixels".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            let value = parse_number(value_text)?;
            if !(0.0..=64.0).contains(&value) {
                return Err("Blur filter values must be between 0 and 64 pixels".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::Text => {
            Err("Text animation is only available on native composition layers".to_owned())
        }
    }
}

pub(super) fn qicut_add_selected_clip_effect(effect: QiCutEffect) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut effects = clip.visual.effects.clone();
    if effects.len() >= 64 {
        return Err("A clip can contain at most 64 effects".to_owned());
    }
    let curve_index = matches!(
        &effect,
        QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
    )
    .then_some(effects.len());
    let effect_name = qicut_effect_name(&effect);
    effects.push(effect);
    qicut_apply_command(
        QiCutEditCommand::SetClipEffects {
            clip_id: clip.id,
            effects,
        },
        format!("Added {effect_name} effect"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_curve_effect_index = curve_index;
        if let Some(index) = curve_index {
            state.inspector_effect_scroll = index;
        }
    }
    Ok(())
}

pub(super) fn qicut_apply_selected_clip_lut(lut_id: String) -> Result<(), String> {
    qicut_add_selected_clip_effect(QiCutEffect::Lut3d { lut_id })
}

pub(super) fn qicut_remove_registered_lut(lut_id: String) -> Result<(), String> {
    qicut_apply_command(
        QiCutEditCommand::RemoveLut { lut_id },
        "Removed unused 3D LUT".to_owned(),
    )
}

pub(super) fn qicut_spawn_lut_import(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let (store, project, _) = qicut_operation_context()?;
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.effects.len() >= 64 {
        return Err("The selected clip already has the maximum of 64 effects".to_owned());
    }
    qicut_mark_busy("Importing and applying 3D LUT…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_import_and_apply_lut(&store, &project, &clip.id, &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_import_and_apply_lut(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    clip_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    let stamp = qicut_timestamp();
    let mut lut_id = format!("desktop_lut_{stamp:x}");
    let mut suffix = 0_u32;
    while initial_project.luts.iter().any(|lut| lut.id == lut_id) {
        suffix = suffix.saturating_add(1);
        lut_id = format!("desktop_lut_{stamp:x}_{suffix}");
    }
    let (lut, _) = store
        .import_lut_file(
            path,
            &lut_id,
            initial_project.revision,
            &format!("desktop_lut_import_{stamp:x}"),
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let track = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .find(|track| track.clips.iter().any(|clip| clip.id == clip_id));
    let Some(track) = track else {
        return Err(qicut_cleanup_lut_registration(
            store,
            &lut.id,
            stamp,
            "The selected clip no longer exists",
        ));
    };
    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
        return Err(qicut_cleanup_lut_registration(
            store,
            &lut.id,
            stamp,
            "3D LUT effects require a video or overlay clip",
        ));
    }
    let clip = track
        .clips
        .iter()
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| "The selected clip no longer exists".to_owned())?;
    let mut effects = clip.visual.effects.clone();
    if effects.len() >= 64 {
        return Err(qicut_cleanup_lut_registration(
            store,
            &lut.id,
            stamp,
            "The selected clip already has the maximum of 64 effects",
        ));
    }
    effects.push(QiCutEffect::Lut3d {
        lut_id: lut.id.clone(),
    });
    if let Err(error) = store.apply(
        &format!("desktop_lut_apply_{stamp:x}"),
        project.revision,
        QiCutEditCommand::SetClipEffects {
            clip_id: clip_id.to_owned(),
            effects,
        },
    ) {
        return Err(qicut_cleanup_lut_registration(
            store,
            &lut.id,
            stamp,
            &format!("Could not apply LUT: {error}"),
        ));
    }
    let project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Imported and applied 3D LUT: {}",
            lut.title.as_deref().unwrap_or(&lut.id)
        ),
        project: Some(project),
        selected_track_id: None,
        selected_clip_id: Some(clip_id.to_owned()),
        playhead_us: None,
        preview: None,
    })
}

fn qicut_cleanup_lut_registration(
    store: &QiCutProjectStore,
    lut_id: &str,
    stamp: u128,
    operation_error: &str,
) -> String {
    let cleanup = store.snapshot().and_then(|current| {
        store
            .apply(
                &format!("desktop_lut_rollback_{stamp:x}"),
                current.revision,
                QiCutEditCommand::RemoveLut {
                    lut_id: lut_id.to_owned(),
                },
            )
            .map(|_| ())
    });
    match cleanup {
        Ok(()) => operation_error.to_owned(),
        Err(cleanup_error) => format!(
            "{operation_error}; the LUT remained registered because cleanup failed: {cleanup_error}"
        ),
    }
}

pub(super) fn qicut_set_inspector_mode(mode: QiCutDesktopInspectorMode) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_mode = mode;
        state.inspector_effect_scroll = 0;
        state.inspector_effect_wheel_remainder = 0;
        state.inspector_blend_scroll = 0;
    }
}

pub(super) fn qicut_set_color_wheel_zone(zone: QiCutDesktopColorWheelZone) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_wheel_zone = zone;
    }
}

pub(super) fn qicut_adjust_selected_clip_color_wheel_master(
    zone: QiCutDesktopColorWheelZone,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut visual = clip.visual;
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => &mut visual.color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => &mut visual.color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => &mut visual.color_wheels.highlights,
    };
    let gain = &mut wheel.master;
    let (minimum, maximum) = match zone {
        QiCutDesktopColorWheelZone::Midtones => (0.1, 1.9),
        QiCutDesktopColorWheelZone::Shadows | QiCutDesktopColorWheelZone::Highlights => (0.2, 1.8),
    };
    let next = (*gain + f64::from(direction.signum()) * 0.02).clamp(minimum, maximum);
    if (next - *gain).abs() < f64::EPSILON {
        return Ok(());
    }
    *gain = next;
    let color_wheels = *visual.color_wheels;
    qicut_apply_command(
        QiCutEditCommand::SetClipColorWheels {
            clip_id: clip.id,
            color_wheels,
        },
        format!("Set {} {} wheel to {next:.2}", zone.qicut_label(), "master"),
    )
}

pub(super) fn qicut_set_selected_clip_color_wheel_puck(
    zone: QiCutDesktopColorWheelZone,
    hue: f64,
    far: f64,
) -> Result<(), String> {
    if !hue.is_finite() || !far.is_finite() {
        return Err("Color wheel position must be finite".to_owned());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut visual = clip.visual;
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => &mut visual.color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => &mut visual.color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => &mut visual.color_wheels.highlights,
    };
    let mean = (wheel.red + wheel.green + wheel.blue) / 3.0;
    let angle = hue.rem_euclid(1.0) * std::f64::consts::TAU;
    let distance = far.clamp(0.0, 1.0) * 0.3 * (2.0 / 3.0);
    let minimum = if matches!(zone, QiCutDesktopColorWheelZone::Midtones) {
        0.1
    } else {
        0.2
    };
    let maximum = if matches!(zone, QiCutDesktopColorWheelZone::Midtones) {
        1.9
    } else {
        1.8
    };
    let gain = |axis: f64| ((mean + axis * distance) * 100_000.0).round() / 100_000.0;
    let red = gain(angle.cos()).clamp(minimum, maximum);
    let green = gain((angle - 2.0 * std::f64::consts::PI / 3.0).cos()).clamp(minimum, maximum);
    let blue = gain((angle + 2.0 * std::f64::consts::PI / 3.0).cos()).clamp(minimum, maximum);
    if (wheel.red - red).abs() < f64::EPSILON
        && (wheel.green - green).abs() < f64::EPSILON
        && (wheel.blue - blue).abs() < f64::EPSILON
    {
        return Ok(());
    }
    wheel.red = red;
    wheel.green = green;
    wheel.blue = blue;
    let color_wheels = *visual.color_wheels;
    qicut_apply_command(
        QiCutEditCommand::SetClipColorWheels {
            clip_id: clip.id,
            color_wheels,
        },
        format!("Set {} color wheel position", zone.qicut_label()),
    )
}

pub(super) fn qicut_reset_selected_clip_color_wheels() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let color_wheels = QiCutColorWheels::default();
    if *clip.visual.color_wheels == color_wheels {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipColorWheels {
            clip_id: clip.id,
            color_wheels,
        },
        "Reset clip color wheels".to_owned(),
    )
}

pub(super) fn qicut_set_selected_clip_blend_mode(mode: QiCutBlendMode) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.blend_mode == mode {
        return Ok(());
    }
    let mut visual = clip.visual;
    visual.blend_mode = mode;
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual {
            clip_id: clip.id,
            visual,
        },
        format!("Set clip blend mode to {}", mode.as_css_str()),
    )
}

pub(super) fn qicut_add_selected_clip_mask() -> Result<(), String> {
    qicut_set_selected_clip_mask(Some(QiCutMask::default()), "Add clip mask")
}

pub(super) fn qicut_clear_selected_clip_mask() -> Result<(), String> {
    qicut_set_selected_clip_mask(None, "Clear clip mask")
}

pub(super) fn qicut_selected_clip_has_mask() -> Result<bool, String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    Ok(clip.visual.mask.is_some())
}

fn qicut_set_selected_clip_mask(mask: Option<QiCutMask>, label: &str) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.mask == mask {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipMask {
            clip_id: clip.id,
            mask,
        },
        label.to_owned(),
    )
}

pub(super) fn qicut_cycle_selected_clip_mask_shape(direction: i32) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut mask = clip.visual.mask.unwrap_or_default();
    let shapes = [
        QiCutMaskShape::Linear,
        QiCutMaskShape::Mirror,
        QiCutMaskShape::Ellipse,
        QiCutMaskShape::Rect,
        QiCutMaskShape::Star,
        QiCutMaskShape::Heart,
    ];
    let current = shapes
        .iter()
        .position(|shape| *shape == mask.shape)
        .unwrap_or(0);
    let next = (current as i32 + direction.signum()).rem_euclid(shapes.len() as i32) as usize;
    let previous = mask.shape;
    let shape = shapes[next];
    let previous_is_sized = matches!(
        previous,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
    );
    let next_is_sized = matches!(
        shape,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
    );
    if !next_is_sized {
        mask.width_percent = 0.0;
        mask.height_percent = if shape == QiCutMaskShape::Mirror {
            30.0
        } else {
            0.0
        };
    } else if !previous_is_sized {
        mask.width_percent = 50.0;
        mask.height_percent = 50.0;
    }
    if shape == QiCutMaskShape::Ellipse {
        mask.rotation_deg = 0.0;
    }
    if matches!(shape, QiCutMaskShape::Star | QiCutMaskShape::Heart) {
        mask.feather_percent = 0.0;
    }
    if shape != QiCutMaskShape::Rect {
        mask.radius_percent = 0.0;
    }
    mask.shape = shape;
    qicut_apply_command(
        QiCutEditCommand::SetClipMask {
            clip_id: clip.id,
            mask: Some(mask),
        },
        format!("Set clip mask shape to {shape:?}"),
    )
}

pub(super) fn qicut_adjust_selected_clip_mask(
    field: QiCutDesktopMaskField,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut mask) = clip.visual.mask else {
        return Ok(());
    };
    let supported = match field {
        QiCutDesktopMaskField::PositionX | QiCutDesktopMaskField::PositionY => true,
        QiCutDesktopMaskField::Width => matches!(
            mask.shape,
            QiCutMaskShape::Ellipse
                | QiCutMaskShape::Rect
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
        ),
        QiCutDesktopMaskField::Height => matches!(
            mask.shape,
            QiCutMaskShape::Mirror
                | QiCutMaskShape::Ellipse
                | QiCutMaskShape::Rect
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
        ),
        QiCutDesktopMaskField::Rotation => mask.shape != QiCutMaskShape::Ellipse,
        QiCutDesktopMaskField::Feather => {
            !matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
        }
        QiCutDesktopMaskField::Radius => mask.shape == QiCutMaskShape::Rect,
    };
    if !supported {
        return Ok(());
    }
    let step = f64::from(direction.signum());
    let value = match field {
        QiCutDesktopMaskField::PositionX => &mut mask.x_percent,
        QiCutDesktopMaskField::PositionY => &mut mask.y_percent,
        QiCutDesktopMaskField::Width => &mut mask.width_percent,
        QiCutDesktopMaskField::Height => &mut mask.height_percent,
        QiCutDesktopMaskField::Rotation => &mut mask.rotation_deg,
        QiCutDesktopMaskField::Feather => &mut mask.feather_percent,
        QiCutDesktopMaskField::Radius => &mut mask.radius_percent,
    };
    let range = match field {
        QiCutDesktopMaskField::PositionX | QiCutDesktopMaskField::PositionY => -500.0..=600.0,
        QiCutDesktopMaskField::Width | QiCutDesktopMaskField::Height => 0.5..=1000.0,
        QiCutDesktopMaskField::Rotation => -180.0..=180.0,
        QiCutDesktopMaskField::Feather | QiCutDesktopMaskField::Radius => 0.0..=100.0,
    };
    let next = (*value + step).clamp(*range.start(), *range.end());
    if (*value - next).abs() < f64::EPSILON {
        return Ok(());
    }
    *value = next;
    qicut_apply_command(
        QiCutEditCommand::SetClipMask {
            clip_id: clip.id,
            mask: Some(mask),
        },
        format!("Adjust clip mask {field:?} to {next:.1}"),
    )
}

pub(super) fn qicut_toggle_selected_clip_mask_invert() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut mask = clip.visual.mask.unwrap_or_default();
    mask.invert = !mask.invert;
    qicut_apply_command(
        QiCutEditCommand::SetClipMask {
            clip_id: clip.id,
            mask: Some(mask),
        },
        format!(
            "{} clip mask",
            if mask.invert { "Invert" } else { "Uninvert" }
        ),
    )
}

fn qicut_set_selected_clip_mask_fade(
    fade: Option<QiCutMaskFade>,
    label: &str,
) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.mask_fade == fade {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipMaskFade {
            clip_id: clip.id,
            fade,
        },
        label.to_owned(),
    )
}

pub(super) fn qicut_toggle_selected_clip_mask_fade_side(
    side: QiCutDesktopMaskFadeSide,
) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut fade = clip.visual.mask_fade.unwrap_or_default();
    let enabled = match side {
        QiCutDesktopMaskFadeSide::Top => &mut fade.top,
        QiCutDesktopMaskFadeSide::Right => &mut fade.right,
        QiCutDesktopMaskFadeSide::Bottom => &mut fade.bottom,
        QiCutDesktopMaskFadeSide::Left => &mut fade.left,
    };
    *enabled = !*enabled;
    let next = (fade.top || fade.right || fade.bottom || fade.left).then_some(fade);
    qicut_set_selected_clip_mask_fade(next, "Toggle clip mask fade edge")
}

pub(super) fn qicut_adjust_selected_clip_mask_fade_size(direction: i32) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut fade) = clip.visual.mask_fade else {
        return Ok(());
    };
    let next = (fade.size_percent + f64::from(direction.signum())).clamp(0.5, 50.0);
    if (next - fade.size_percent).abs() < f64::EPSILON {
        return Ok(());
    }
    fade.size_percent = next;
    qicut_set_selected_clip_mask_fade(Some(fade), "Adjust clip mask fade size")
}

fn qicut_set_selected_clip_mask_stroke(
    stroke: Option<QiCutMaskStroke>,
    label: &str,
) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.mask_stroke == stroke {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipMaskStroke {
            clip_id: clip.id,
            stroke,
        },
        label.to_owned(),
    )
}

pub(super) fn qicut_toggle_selected_clip_mask_stroke() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if clip.visual.mask.is_none() {
        return Err("a geometric mask is required before adding its outline".to_owned());
    }
    let stroke = if clip.visual.mask_stroke.is_some() {
        None
    } else {
        Some(QiCutMaskStroke::default())
    };
    qicut_set_selected_clip_mask_stroke(stroke, "Toggle clip mask stroke")
}

pub(super) fn qicut_cycle_selected_clip_mask_stroke_position() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut stroke) = clip.visual.mask_stroke else {
        return Ok(());
    };
    stroke.position = match stroke.position {
        QiCutMaskStrokePosition::Inside => QiCutMaskStrokePosition::Center,
        QiCutMaskStrokePosition::Center => QiCutMaskStrokePosition::Outside,
        QiCutMaskStrokePosition::Outside => QiCutMaskStrokePosition::Inside,
    };
    qicut_set_selected_clip_mask_stroke(Some(stroke), "Change clip mask stroke position")
}

pub(super) fn qicut_cycle_selected_clip_mask_stroke_color() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut stroke) = clip.visual.mask_stroke else {
        return Ok(());
    };
    const PALETTE: [&str; 5] = [
        "#FFFFFFFF",
        "#FF5A5AFF",
        "#56A8FFFF",
        "#22C982FF",
        "#000000FF",
    ];
    let current = PALETTE
        .iter()
        .position(|color| color.eq_ignore_ascii_case(&stroke.color));
    stroke.color = PALETTE[(current.map_or(0, |index| index + 1)) % PALETTE.len()].to_owned();
    qicut_set_selected_clip_mask_stroke(Some(stroke), "Change clip mask stroke color")
}

pub(super) fn qicut_adjust_selected_clip_mask_stroke_width(direction: i32) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut stroke) = clip.visual.mask_stroke else {
        return Ok(());
    };
    let next = (stroke.width_percent + f64::from(direction.signum())).clamp(0.0, 100_000.0);
    if (next - stroke.width_percent).abs() < f64::EPSILON {
        return Ok(());
    }
    stroke.width_percent = next;
    qicut_set_selected_clip_mask_stroke(Some(stroke), "Adjust clip mask stroke width")
}

pub(super) fn qicut_adjust_selected_clip_crop(
    edge: QiCutDesktopCropEdge,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut crop = clip.visual.crop;
    let value = match edge {
        QiCutDesktopCropEdge::Top => &mut crop.top_percent,
        QiCutDesktopCropEdge::Right => &mut crop.right_percent,
        QiCutDesktopCropEdge::Bottom => &mut crop.bottom_percent,
        QiCutDesktopCropEdge::Left => &mut crop.left_percent,
    };
    let next = (*value + f64::from(direction.signum())).clamp(-100.0, 100.0);
    if (next - *value).abs() < f64::EPSILON {
        return Ok(());
    }
    *value = next;
    qicut_apply_command(
        QiCutEditCommand::SetClipCrop {
            clip_id: clip.id,
            crop,
        },
        format!("Set clip {edge:?} crop to {next:.1}%"),
    )
}

pub(super) fn qicut_reset_selected_clip_crop() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let crop = qicut_project::QiCutCrop::default();
    if clip.visual.crop == crop {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipCrop {
            clip_id: clip.id,
            crop,
        },
        "Reset clip crop".to_owned(),
    )
}

pub(super) fn qicut_adjust_selected_clip_anchor(
    axis: QiCutDesktopAnchorAxis,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut anchor = clip.visual.anchor;
    let value = match axis {
        QiCutDesktopAnchorAxis::X => &mut anchor.x_offset_px,
        QiCutDesktopAnchorAxis::Y => &mut anchor.y_offset_px,
    };
    let next = (*value + f64::from(direction.signum()) * 10.0).clamp(-65_536.0, 65_536.0);
    if (next - *value).abs() < f64::EPSILON {
        return Ok(());
    }
    *value = next;
    qicut_apply_command(
        QiCutEditCommand::SetClipAnchor {
            clip_id: clip.id,
            anchor,
        },
        format!(
            "Set clip {} anchor to {next:.1}px",
            match axis {
                QiCutDesktopAnchorAxis::X => "X",
                QiCutDesktopAnchorAxis::Y => "Y",
            }
        ),
    )
}

pub(super) fn qicut_reset_selected_clip_anchor() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let anchor = QiCutTransformAnchor::default();
    if clip.visual.anchor == anchor {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipAnchor {
            clip_id: clip.id,
            anchor,
        },
        "Reset clip transform anchor".to_owned(),
    )
}

pub(super) fn qicut_scroll_selected_clip_blend_modes(direction: i32, visible_rows: usize) {
    if direction == 0 {
        return;
    }
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let max_scroll = QiCutBlendMode::ALL
        .len()
        .saturating_sub(visible_rows.max(1));
    state.inspector_blend_scroll = if direction < 0 {
        state
            .inspector_blend_scroll
            .saturating_sub(direction.unsigned_abs() as usize)
    } else {
        state
            .inspector_blend_scroll
            .saturating_add(direction as usize)
            .min(max_scroll)
    };
}

pub(super) fn qicut_adjust_selected_clip_color(
    property: QiCutDesktopColorProperty,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut color_adjust = clip.visual.color_adjust;
    let (current, minimum, maximum, step, label) = match property {
        QiCutDesktopColorProperty::Temperature => {
            (color_adjust.temperature, -100.0, 100.0, 1.0, "temperature")
        }
        QiCutDesktopColorProperty::Tint => (color_adjust.tint, -100.0, 100.0, 1.0, "tint"),
        QiCutDesktopColorProperty::Exposure => (color_adjust.exposure, -4.0, 4.0, 0.05, "exposure"),
        QiCutDesktopColorProperty::Contrast => {
            (color_adjust.contrast, -100.0, 100.0, 1.0, "contrast")
        }
        QiCutDesktopColorProperty::Highlights => {
            (color_adjust.highlights, -100.0, 100.0, 1.0, "highlights")
        }
        QiCutDesktopColorProperty::Shadows => (color_adjust.shadows, -100.0, 100.0, 1.0, "shadows"),
        QiCutDesktopColorProperty::Saturation => {
            (color_adjust.saturation, -100.0, 100.0, 1.0, "saturation")
        }
    };
    let next = ((current + f64::from(direction.signum()) * step) / step).round() * step;
    let next = next.clamp(minimum, maximum);
    if (next - current).abs() < f64::EPSILON {
        return Ok(());
    }
    match property {
        QiCutDesktopColorProperty::Temperature => color_adjust.temperature = next,
        QiCutDesktopColorProperty::Tint => color_adjust.tint = next,
        QiCutDesktopColorProperty::Exposure => color_adjust.exposure = next,
        QiCutDesktopColorProperty::Contrast => color_adjust.contrast = next,
        QiCutDesktopColorProperty::Highlights => color_adjust.highlights = next,
        QiCutDesktopColorProperty::Shadows => color_adjust.shadows = next,
        QiCutDesktopColorProperty::Saturation => color_adjust.saturation = next,
    }
    let value = if matches!(property, QiCutDesktopColorProperty::Exposure) {
        format!("{next:.2} EV")
    } else {
        format!("{next:.0}")
    };
    qicut_apply_command(
        QiCutEditCommand::SetClipColorAdjust {
            clip_id: clip.id,
            color_adjust,
        },
        format!("Set clip {label} to {value}"),
    )
}

pub(super) fn qicut_reset_selected_clip_color() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let neutral = QiCutColorAdjust::default();
    if clip.visual.color_adjust == neutral {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipColorAdjust {
            clip_id: clip.id,
            color_adjust: neutral,
        },
        "Reset clip color adjustments".to_owned(),
    )
}

pub(super) fn qicut_adjust_selected_clip_effect(
    index: usize,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let rgb_curve_channel = qicut_lock_state()
        .map(|state| state.inspector_rgb_curve_channel)
        .unwrap_or_default();
    let mut effects = clip.visual.effects.clone();
    let effect = effects
        .get_mut(index)
        .ok_or_else(|| "Selected clip effect no longer exists".to_owned())?;
    let direction = f64::from(direction.signum());
    let changed = match effect {
        QiCutEffect::Brightness { value } => {
            let next = (*value + direction * 0.05).clamp(-1.0, 1.0);
            let changed = (next - *value).abs() >= f64::EPSILON;
            *value = next;
            changed
        }
        QiCutEffect::Contrast { value } => {
            let next = (*value + direction * 0.1).clamp(0.0, 4.0);
            let changed = (next - *value).abs() >= f64::EPSILON;
            *value = next;
            changed
        }
        QiCutEffect::Saturation { value } => {
            let next = (*value + direction * 0.1).clamp(0.0, 3.0);
            let changed = (next - *value).abs() >= f64::EPSILON;
            *value = next;
            changed
        }
        QiCutEffect::Gamma { value } => {
            let next = (*value + direction * 0.1).clamp(0.1, 10.0);
            let changed = (next - *value).abs() >= f64::EPSILON;
            *value = next;
            changed
        }
        QiCutEffect::Hue { degrees } => {
            let next = (*degrees + direction * 5.0).clamp(-360.0, 360.0);
            let changed = (next - *degrees).abs() >= f64::EPSILON;
            *degrees = next;
            changed
        }
        QiCutEffect::BoxBlur { radius_px } => {
            let next = (*radius_px + direction).clamp(0.0, 64.0);
            let changed = (next - *radius_px).abs() >= f64::EPSILON;
            *radius_px = next;
            changed
        }
        QiCutEffect::GaussianBlur { sigma_px } => {
            let next = (*sigma_px + direction).clamp(0.0, 64.0);
            let changed = (next - *sigma_px).abs() >= f64::EPSILON;
            *sigma_px = next;
            changed
        }
        QiCutEffect::CssGlow { sigma_px } => {
            let next = (*sigma_px + direction).clamp(0.0, 64.0);
            let changed = (next - *sigma_px).abs() >= f64::EPSILON;
            *sigma_px = next;
            changed
        }
        QiCutEffect::CssDropShadow { sigma_px, .. } => {
            let next = (*sigma_px + direction).clamp(0.0, 64.0);
            let changed = (next - *sigma_px).abs() >= f64::EPSILON;
            *sigma_px = next;
            changed
        }
        QiCutEffect::FilterBrightness { factor } | QiCutEffect::FilterContrast { factor } => {
            let next = (*factor + direction * 0.1).clamp(0.0, 4.0);
            let changed = (next - *factor).abs() >= f64::EPSILON;
            *factor = next;
            changed
        }
        QiCutEffect::FilterSaturation { factor } => {
            let next = (*factor + direction * 0.1).clamp(0.0, 3.0);
            let changed = (next - *factor).abs() >= f64::EPSILON;
            *factor = next;
            changed
        }
        QiCutEffect::FilterGrayscale { amount } | QiCutEffect::FilterInvert { amount } => {
            let next = (*amount + direction * 0.05).clamp(0.0, 1.0);
            let changed = (next - *amount).abs() >= f64::EPSILON;
            *amount = next;
            changed
        }
        QiCutEffect::ChromaKey { similarity, .. } => {
            let next = (*similarity + direction * 0.01).clamp(0.00001, 1.0);
            let changed = (next - *similarity).abs() >= f64::EPSILON;
            *similarity = next;
            changed
        }
        QiCutEffect::RgbCurves {
            master,
            red,
            green,
            blue,
        } => {
            let points = match rgb_curve_channel {
                QiCutRgbCurveChannel::Master => master,
                QiCutRgbCurveChannel::Red => red,
                QiCutRgbCurveChannel::Green => green,
                QiCutRgbCurveChannel::Blue => blue,
            };
            qicut_adjust_rgb_curve_midpoint(points, direction)?
        }
        QiCutEffect::HueCurves { curves } => {
            let (points, range, monotone) = match state_hue_curve_channel() {
                QiCutHueCurveChannel::HueHue => (&mut curves.hue_hue, (-4.0, 4.0), true),
                QiCutHueCurveChannel::HueSat => (&mut curves.hue_sat, (0.0, 4.0), false),
                QiCutHueCurveChannel::HueLum => (&mut curves.hue_lum, (0.0, 4.0), false),
                QiCutHueCurveChannel::LumSat => (&mut curves.lum_sat, (0.0, 4.0), false),
                QiCutHueCurveChannel::SatSat => (&mut curves.sat_sat, (0.0, 4.0), true),
                QiCutHueCurveChannel::LumLum => (&mut curves.lum_lum, (-4.0, 4.0), true),
                QiCutHueCurveChannel::SatLum => (&mut curves.sat_lum, (0.0, 4.0), false),
                QiCutHueCurveChannel::HueFx => (&mut curves.hue_fx, (-1.0, 1.0), false),
            };
            qicut_adjust_hue_curve_midpoint(points, direction, range, monotone)?
        }
        QiCutEffect::Lut3d { .. } => false,
    };
    if !changed {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipEffects {
            clip_id: clip.id,
            effects,
        },
        "Adjusted clip effect".to_owned(),
    )
}

pub(super) fn qicut_set_rgb_curve_channel(channel: QiCutRgbCurveChannel) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_rgb_curve_channel = channel;
    }
}

fn state_hue_curve_channel() -> QiCutHueCurveChannel {
    qicut_lock_state()
        .map(|state| state.inspector_hue_curve_channel)
        .unwrap_or_default()
}

pub(super) fn qicut_set_hue_curve_channel(channel: QiCutHueCurveChannel) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_hue_curve_channel = channel;
    }
}

pub(super) fn qicut_curve_effect_selected(
    state: &QiCutDesktopState,
    effects: &[QiCutEffect],
) -> Option<usize> {
    let index = state.inspector_curve_effect_index?;
    matches!(
        effects.get(index),
        Some(QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. })
    )
    .then_some(index)
}

pub(super) fn qicut_effect_inspector_list_top(
    state: &QiCutDesktopState,
    effects: &[QiCutEffect],
    timeline_top: i32,
) -> i32 {
    if qicut_curve_effect_selected(state, effects).is_some()
        && timeline_top >= QICUT_INSPECTOR_CURVE_LIST_TOP + 32
    {
        QICUT_INSPECTOR_CURVE_LIST_TOP
    } else {
        QICUT_INSPECTOR_EFFECT_LIST_TOP
    }
}

pub(super) fn qicut_curve_graph_plot_rect(left: i32, right: i32) -> RECT {
    RECT {
        left: left + 18,
        top: QICUT_INSPECTOR_CURVE_GRAPH_TOP + 20,
        right: right - 18,
        bottom: QICUT_INSPECTOR_CURVE_GRAPH_TOP + QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT - 12,
    }
}

pub(super) fn qicut_curve_points_for_inspector(
    effect: &QiCutEffect,
    rgb_channel: QiCutRgbCurveChannel,
    hue_channel: QiCutHueCurveChannel,
) -> Option<&[[f64; 2]]> {
    let selection = match effect {
        QiCutEffect::RgbCurves { .. } => QiCutCurveChannelSelection::Rgb(rgb_channel),
        QiCutEffect::HueCurves { .. } => QiCutCurveChannelSelection::Hue(hue_channel),
        _ => return None,
    };
    qicut_curve_points(effect, selection).map(Vec::as_slice)
}

pub(super) fn qicut_begin_curve_graph_drag(x: i32, y: i32, plot: RECT) -> Result<bool, String> {
    let (clip, effect_index, revision, channel, effect) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let clip_id = state
            .selected_clip_id
            .as_deref()
            .ok_or_else(|| "Select a clip before editing its curves".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let clip = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (clip, track.kind))
            })
            .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
        qicut_require_visual_track(clip.1)?;
        let effect_index = state
            .inspector_curve_effect_index
            .ok_or_else(|| "Select an RGB or hue curve effect first".to_owned())?;
        let effect = clip
            .0
            .visual
            .effects
            .get(effect_index)
            .filter(|effect| {
                matches!(
                    effect,
                    QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
                )
            })
            .cloned()
            .ok_or_else(|| "Selected curve effect no longer exists".to_owned())?;
        let channel = match &effect {
            QiCutEffect::RgbCurves { .. } => {
                QiCutCurveChannelSelection::Rgb(state.inspector_rgb_curve_channel)
            }
            QiCutEffect::HueCurves { .. } => {
                QiCutCurveChannelSelection::Hue(state.inspector_hue_curve_channel)
            }
            _ => return Err("Select an RGB or hue curve effect first".to_owned()),
        };
        (
            clip.0.clone(),
            effect_index,
            project.revision,
            channel,
            effect,
        )
    };
    if x <= plot.left || x >= plot.right || y <= plot.top || y >= plot.bottom {
        return Ok(false);
    }
    if let Some(state) = qicut_lock_state()
        && state.inspector_curve_graph_drag.is_some()
    {
        return Ok(true);
    }
    let Some(points) = qicut_curve_points(&effect, channel) else {
        return Err("Selected effect does not contain the current curve".to_owned());
    };
    let (y_min, y_max) = qicut_curve_y_range(points, channel);
    let original_effects = clip.visual.effects.clone();
    let mut effects = original_effects.clone();
    let preview_points = qicut_curve_points_mut(&mut effects[effect_index], channel)
        .ok_or_else(|| "Selected effect does not contain the current curve".to_owned())?;
    let point_index = preview_points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let point_x = qicut_curve_x_to_screen(point[0], plot);
            let point_y = qicut_curve_y_to_screen(point[1], y_min, y_max, plot);
            let distance = (point_x - x).pow(2) + (point_y - y).pow(2);
            (index, distance)
        })
        .min_by_key(|(_, distance)| *distance)
        .filter(|(_, distance)| *distance <= 100)
        .map(|(index, _)| index);
    let point_index = if let Some(point_index) = point_index {
        if point_index == 0 || point_index + 1 == preview_points.len() {
            return Ok(true);
        }
        point_index
    } else {
        if preview_points.len() >= 32 {
            return Err("A curve can contain at most 32 control points".to_owned());
        }
        let position_x = qicut_curve_x_from_screen(x, plot);
        let insertion = preview_points.partition_point(|point| point[0] < position_x);
        if insertion == 0 || insertion >= preview_points.len() {
            return Ok(true);
        }
        let left_x = preview_points[insertion - 1][0];
        let right_x = preview_points[insertion][0];
        if position_x - left_x < 0.005 || right_x - position_x < 0.005 {
            return Ok(true);
        }
        let position_y = qicut_curve_y_from_screen(y, y_min, y_max, plot);
        let position_y = qicut_bound_curve_point_y(preview_points, insertion, channel, position_y);
        preview_points.insert(insertion, [position_x, position_y]);
        insertion
    };
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state
        .project
        .as_ref()
        .is_none_or(|project| project.revision != revision)
        || state.selected_clip_id.as_deref() != Some(clip.id.as_str())
    {
        return Err(
            "The project changed while opening the curve editor; refresh and try again".to_owned(),
        );
    }
    state.inspector_curve_graph_drag = Some(QiCutCurveGraphDrag {
        clip_id: clip.id,
        effect_index,
        point_index,
        expected_revision: revision,
        channel,
        y_min,
        y_max,
        original_effects,
        preview_effects: effects,
    });
    Ok(true)
}

pub(super) fn qicut_curve_graph_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.inspector_curve_graph_drag.is_some())
}

pub(super) fn qicut_cancel_curve_graph_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_curve_graph_drag = None;
    }
}

pub(super) fn qicut_update_curve_graph_drag(x: i32, y: i32, plot: RECT) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.inspector_curve_graph_drag.as_mut() else {
        return;
    };
    let Some(effect) = drag.preview_effects.get_mut(drag.effect_index) else {
        return;
    };
    let Some(points) = qicut_curve_points_mut(effect, drag.channel) else {
        return;
    };
    if drag.point_index == 0 || drag.point_index + 1 >= points.len() {
        return;
    }
    let minimum_x = points[drag.point_index - 1][0] + 0.005;
    let maximum_x = points[drag.point_index + 1][0] - 0.005;
    if minimum_x >= maximum_x {
        return;
    }
    let position_x = qicut_curve_x_from_screen(x, plot).clamp(minimum_x, maximum_x);
    let position_y = qicut_curve_y_from_screen(y, drag.y_min, drag.y_max, plot);
    let position_y = qicut_bound_curve_point_y(points, drag.point_index, drag.channel, position_y);
    points[drag.point_index] = [position_x, position_y];
}

pub(super) fn qicut_finish_curve_graph_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.inspector_curve_graph_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if drag.original_effects == drag.preview_effects {
        return Ok(());
    }
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetClipEffects {
            clip_id: drag.clip_id,
            effects: drag.preview_effects,
        },
        "Edited curve control point".to_owned(),
        drag.expected_revision,
    )
}

pub(super) fn qicut_remove_curve_graph_point(x: i32, y: i32, plot: RECT) -> Result<bool, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before editing its curves".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let revision = project.revision;
    let clip = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
    let effect_index = state
        .inspector_curve_effect_index
        .ok_or_else(|| "Select an RGB or hue curve effect first".to_owned())?;
    let effects = clip.visual.effects.clone();
    let mut effects = effects;
    let effect = effects
        .get_mut(effect_index)
        .ok_or_else(|| "Selected curve effect no longer exists".to_owned())?;
    let channel = match effect {
        QiCutEffect::RgbCurves { .. } => {
            QiCutCurveChannelSelection::Rgb(state.inspector_rgb_curve_channel)
        }
        QiCutEffect::HueCurves { .. } => {
            QiCutCurveChannelSelection::Hue(state.inspector_hue_curve_channel)
        }
        _ => return Ok(false),
    };
    let Some(points) = qicut_curve_points_mut(effect, channel) else {
        return Ok(false);
    };
    if points.len() <= 2 {
        return Ok(true);
    }
    let (y_min, y_max) = qicut_curve_y_range(points, channel);
    let Some((index, distance)) = points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let point_x = qicut_curve_x_to_screen(point[0], plot);
            let point_y = qicut_curve_y_to_screen(point[1], y_min, y_max, plot);
            (index, (point_x - x).pow(2) + (point_y - y).pow(2))
        })
        .min_by_key(|(_, distance)| *distance)
    else {
        return Ok(false);
    };
    if distance > 100 {
        return Ok(false);
    }
    if index == 0 || index + 1 == points.len() {
        return Ok(true);
    }
    points.remove(index);
    drop(state);
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetClipEffects { clip_id, effects },
        "Removed curve control point".to_owned(),
        revision,
    )?;
    Ok(true)
}

pub(super) fn qicut_select_curve_effect(index: usize) {
    if let Some(mut state) = qicut_lock_state() {
        let is_curve = state
            .project
            .as_ref()
            .and_then(|project| {
                let clip_id = state.selected_clip_id.as_deref()?;
                project
                    .sequences
                    .iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == clip_id)
            })
            .and_then(|clip| clip.visual.effects.get(index))
            .is_some_and(|effect| {
                matches!(
                    effect,
                    QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
                )
            });
        state.inspector_curve_effect_index = is_curve.then_some(index);
        state.inspector_curve_graph_drag = None;
    }
}

fn qicut_curve_points(
    effect: &QiCutEffect,
    channel: QiCutCurveChannelSelection,
) -> Option<&Vec<[f64; 2]>> {
    match (effect, channel) {
        (
            QiCutEffect::RgbCurves { master, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Master),
        ) => Some(master),
        (
            QiCutEffect::RgbCurves { red, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Red),
        ) => Some(red),
        (
            QiCutEffect::RgbCurves { green, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Green),
        ) => Some(green),
        (
            QiCutEffect::RgbCurves { blue, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Blue),
        ) => Some(blue),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueHue),
        ) => Some(&curves.hue_hue),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueSat),
        ) => Some(&curves.hue_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueLum),
        ) => Some(&curves.hue_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumSat),
        ) => Some(&curves.lum_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatSat),
        ) => Some(&curves.sat_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumLum),
        ) => Some(&curves.lum_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatLum),
        ) => Some(&curves.sat_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueFx),
        ) => Some(&curves.hue_fx),
        _ => None,
    }
}

fn qicut_curve_points_mut(
    effect: &mut QiCutEffect,
    channel: QiCutCurveChannelSelection,
) -> Option<&mut Vec<[f64; 2]>> {
    match (effect, channel) {
        (
            QiCutEffect::RgbCurves { master, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Master),
        ) => Some(master),
        (
            QiCutEffect::RgbCurves { red, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Red),
        ) => Some(red),
        (
            QiCutEffect::RgbCurves { green, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Green),
        ) => Some(green),
        (
            QiCutEffect::RgbCurves { blue, .. },
            QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Blue),
        ) => Some(blue),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueHue),
        ) => Some(&mut curves.hue_hue),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueSat),
        ) => Some(&mut curves.hue_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueLum),
        ) => Some(&mut curves.hue_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumSat),
        ) => Some(&mut curves.lum_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatSat),
        ) => Some(&mut curves.sat_sat),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumLum),
        ) => Some(&mut curves.lum_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatLum),
        ) => Some(&mut curves.sat_lum),
        (
            QiCutEffect::HueCurves { curves },
            QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueFx),
        ) => Some(&mut curves.hue_fx),
        _ => None,
    }
}

pub(super) fn qicut_curve_y_range(
    points: &[[f64; 2]],
    channel: QiCutCurveChannelSelection,
) -> (f64, f64) {
    match channel {
        QiCutCurveChannelSelection::Rgb(_) => (0.0, 1.0),
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueFx) => (-1.0, 1.0),
        QiCutCurveChannelSelection::Hue(
            QiCutHueCurveChannel::HueHue
            | QiCutHueCurveChannel::SatSat
            | QiCutHueCurveChannel::LumLum,
        ) => (0.0, 1.0),
        QiCutCurveChannelSelection::Hue(_) => {
            let maximum = points.iter().map(|point| point[1]).fold(2.0, f64::max);
            (0.0, maximum.max(2.0))
        }
    }
}

fn qicut_curve_is_monotone(channel: QiCutCurveChannelSelection) -> bool {
    matches!(
        channel,
        QiCutCurveChannelSelection::Rgb(_)
            | QiCutCurveChannelSelection::Hue(
                QiCutHueCurveChannel::HueHue
                    | QiCutHueCurveChannel::SatSat
                    | QiCutHueCurveChannel::LumLum
            )
    )
}

fn qicut_bound_curve_point_y(
    points: &[[f64; 2]],
    index: usize,
    channel: QiCutCurveChannelSelection,
    value: f64,
) -> f64 {
    let (minimum, maximum) = match channel {
        QiCutCurveChannelSelection::Rgb(_) => (0.0, 1.0),
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueFx) => (-1.0, 1.0),
        QiCutCurveChannelSelection::Hue(
            QiCutHueCurveChannel::HueHue
            | QiCutHueCurveChannel::SatSat
            | QiCutHueCurveChannel::LumLum,
        ) => (0.0, 1.0),
        QiCutCurveChannelSelection::Hue(_) => (0.0, 4.0),
    };
    let mut lower: f64 = minimum;
    let mut upper: f64 = maximum;
    if qicut_curve_is_monotone(channel) {
        lower = lower.max(points[index - 1][1]);
        upper = upper.min(points[index + 1][1]);
    }
    value.clamp(lower, upper)
}

fn qicut_curve_x_to_screen(value: f64, plot: RECT) -> i32 {
    plot.left + (value.clamp(0.0, 1.0) * f64::from(plot.right - plot.left)).round() as i32
}

fn qicut_curve_x_from_screen(value: i32, plot: RECT) -> f64 {
    f64::from(value - plot.left) / f64::from((plot.right - plot.left).max(1))
}

fn qicut_curve_y_to_screen(value: f64, minimum: f64, maximum: f64, plot: RECT) -> i32 {
    let normalized = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    plot.bottom - (normalized * f64::from(plot.bottom - plot.top)).round() as i32
}

fn qicut_curve_y_from_screen(value: i32, minimum: f64, maximum: f64, plot: RECT) -> f64 {
    let normalized = f64::from(plot.bottom - value) / f64::from((plot.bottom - plot.top).max(1));
    minimum + normalized * (maximum - minimum)
}

fn qicut_adjust_hue_curve_midpoint(
    points: &mut Vec<[f64; 2]>,
    direction: f64,
    range: (f64, f64),
    monotone: bool,
) -> Result<bool, String> {
    if points.len() < 2 {
        return Err("Hue curve has fewer than two control points".to_owned());
    }
    if points.len() == 2 {
        let x = (points[0][0] + points[1][0]) * 0.5;
        let y = (points[0][1] + points[1][1]) * 0.5;
        points.insert(1, [x, y]);
    }
    let Some((index, _)) = points
        .iter()
        .enumerate()
        .skip(1)
        .take(points.len().saturating_sub(2))
        .min_by(|(_, left), (_, right)| (left[0] - 0.5).abs().total_cmp(&(right[0] - 0.5).abs()))
    else {
        return Err("Hue curve has no editable interior control point".to_owned());
    };
    let mut lower = range.0;
    let mut upper = range.1;
    if monotone {
        lower = lower.max(points[index - 1][1]);
        upper = upper.min(points[index + 1][1]);
    }
    let next = (points[index][1] + direction * 0.05).clamp(lower, upper);
    let changed = (next - points[index][1]).abs() >= f64::EPSILON;
    points[index][1] = next;
    Ok(changed)
}

fn qicut_adjust_rgb_curve_midpoint(
    points: &mut Vec<[f64; 2]>,
    direction: f64,
) -> Result<bool, String> {
    if points.len() < 2 {
        return Err("RGB curve has fewer than two control points".to_owned());
    }
    if points.len() == 2 {
        let x = 0.5;
        let y = points[0][1] + (points[1][1] - points[0][1]) * x;
        points.insert(1, [x, y]);
    }
    let Some((index, _)) = points
        .iter()
        .enumerate()
        .skip(1)
        .take(points.len().saturating_sub(2))
        .min_by(|(_, left), (_, right)| (left[0] - 0.5).abs().total_cmp(&(right[0] - 0.5).abs()))
    else {
        return Err("RGB curve has no editable interior control point".to_owned());
    };
    let lower = points[index - 1][1];
    let upper = points[index + 1][1];
    let next = (points[index][1] + direction * 0.05).clamp(lower, upper);
    let changed = (next - points[index][1]).abs() >= f64::EPSILON;
    points[index][1] = next;
    Ok(changed)
}

pub(super) fn qicut_remove_selected_clip_effect(index: usize) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut effects = clip.visual.effects.clone();
    if index >= effects.len() {
        return Err("Selected clip effect no longer exists".to_owned());
    }
    effects.remove(index);
    qicut_apply_command(
        QiCutEditCommand::SetClipEffects {
            clip_id: clip.id,
            effects,
        },
        "Removed clip effect".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_curve_effect_index = match state.inspector_curve_effect_index {
            Some(selected) if selected == index => None,
            Some(selected) if selected > index => Some(selected - 1),
            selected => selected,
        };
    }
    Ok(())
}

pub(super) fn qicut_scroll_selected_clip_effects(direction: i32, visible_rows: usize) {
    if direction == 0 {
        return;
    }
    if let Some(mut state) = qicut_lock_state() {
        let effect_count = if state.inspector_mode == QiCutDesktopInspectorMode::Color {
            7
        } else {
            state
                .project
                .as_ref()
                .and_then(|project| {
                    let clip_id = state.selected_clip_id.as_deref()?;
                    project
                        .sequences
                        .iter()
                        .flat_map(|sequence| &sequence.tracks)
                        .flat_map(|track| &track.clips)
                        .find(|clip| clip.id == clip_id)
                })
                .map_or(0, |clip| clip.visual.effects.len())
        };
        let max_scroll = effect_count.saturating_sub(visible_rows.max(1));
        state.inspector_effect_scroll = if direction < 0 {
            state
                .inspector_effect_scroll
                .saturating_sub(direction.unsigned_abs() as usize)
        } else {
            state
                .inspector_effect_scroll
                .saturating_add(direction as usize)
                .min(max_scroll)
        };
    }
}

pub(super) fn qicut_inspector_effect_wheel_steps(delta: i32) -> i32 {
    let Some(mut state) = qicut_lock_state() else {
        return delta / 120;
    };
    let accumulated_delta = state.inspector_effect_wheel_remainder.saturating_add(delta);
    let steps = accumulated_delta / 120;
    state.inspector_effect_wheel_remainder = accumulated_delta % 120;
    steps
}

fn qicut_selected_clip_context() -> Result<(QiCutClip, u32, u32, QiCutTrackKind), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a clip before editing its properties".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let (sequence, track, clip) = project
        .sequences
        .iter()
        .find_map(|sequence| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (sequence, track, clip))
            })
        })
        .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
    Ok((clip.clone(), sequence.width, sequence.height, track.kind))
}

pub(super) fn qicut_selected_composition_text_layers() -> Vec<(String, String)> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    let (Some(project), Some(clip_id)) =
        (state.project.as_ref(), state.selected_clip_id.as_deref())
    else {
        return Vec::new();
    };
    qicut_selected_composition_in_project(project, clip_id)
        .into_iter()
        .flat_map(|composition| &composition.layers)
        .filter(|layer| matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }))
        .map(|layer| (layer.id.clone(), layer.name.clone()))
        .collect()
}

pub(super) fn qicut_selected_composition_has_text_layers() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    let (Some(project), Some(clip_id)) =
        (state.project.as_ref(), state.selected_clip_id.as_deref())
    else {
        return false;
    };
    qicut_selected_composition_in_project(project, clip_id).is_some_and(|composition| {
        composition
            .layers
            .iter()
            .any(|layer| matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }))
    })
}

fn qicut_selected_composition_in_project<'a>(
    project: &'a QiCutProject,
    clip_id: &str,
) -> Option<&'a qicut_project::QiCutComposition> {
    let composition_id = project.sequences.iter().find_map(|sequence| {
        sequence.tracks.iter().find_map(|track| {
            if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return None;
            }
            track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .and_then(|clip| match &clip.source {
                    qicut_project::QiCutClipSource::Composition { composition_id } => {
                        Some(composition_id)
                    }
                    qicut_project::QiCutClipSource::Asset { .. } => None,
                })
        })
    })?;
    project
        .compositions
        .iter()
        .find(|composition| &composition.id == composition_id)
}

pub(super) fn qicut_selected_composition_text_layer_id() -> Option<String> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let layers = qicut_selected_composition_in_project(project, clip_id)?
        .layers
        .iter()
        .filter(|layer| matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }))
        .collect::<Vec<_>>();
    let selected_id = state.selected_composition_layer_id.as_ref();
    layers
        .iter()
        .find(|layer| Some(&layer.id) == selected_id)
        .or_else(|| layers.first())
        .map(|layer| layer.id.clone())
}

pub(super) fn qicut_select_composition_text_layer(index: usize) -> Result<(), String> {
    let layers = qicut_selected_composition_text_layers();
    let (layer_id, _) = layers
        .get(index)
        .ok_or_else(|| "Select a text layer from the selected composition".to_owned())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.selected_composition_layer_id = Some(layer_id.clone());
    Ok(())
}

pub(super) fn qicut_selected_composition_text_animation() -> Option<QiCutTextAnimation> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let composition = qicut_selected_composition_in_project(project, clip_id)?;
    let selected_id = state.selected_composition_layer_id.as_ref();
    composition
        .layers
        .iter()
        .find(|layer| {
            Some(&layer.id) == selected_id
                && matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. })
        })
        .or_else(|| {
            composition.layers.iter().find(|layer| {
                matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. })
            })
        })
        .and_then(|layer| layer.text_animation.clone())
}

pub(super) fn qicut_set_selected_composition_text_animation(
    animation: Option<QiCutTextAnimation>,
) -> Result<(), String> {
    let layer_id = qicut_selected_composition_text_layer_id()
        .ok_or_else(|| "Select a text layer from a composition clip first".to_owned())?;
    let enabled = animation.is_some();
    qicut_apply_command(
        QiCutEditCommand::SetTextAnimation {
            layer_id: layer_id.clone(),
            animation,
        },
        if enabled {
            format!("Updated text split animation on {layer_id}")
        } else {
            format!("Cleared text split animation on {layer_id}")
        },
    )
}

fn qicut_require_visual_track(track_kind: QiCutTrackKind) -> Result<(), String> {
    if matches!(track_kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
        Ok(())
    } else {
        Err("Visual properties and animation require a video or overlay track".to_owned())
    }
}

fn qicut_effect_name(effect: &QiCutEffect) -> &'static str {
    match effect {
        QiCutEffect::Brightness { .. } => "brightness",
        QiCutEffect::Contrast { .. } => "contrast",
        QiCutEffect::Saturation { .. } => "saturation",
        QiCutEffect::Gamma { .. } => "gamma",
        QiCutEffect::Hue { .. } => "hue",
        QiCutEffect::BoxBlur { .. } => "box blur",
        QiCutEffect::GaussianBlur { .. } => "Gaussian blur",
        QiCutEffect::CssGlow { .. } => "OpenFilm glow",
        QiCutEffect::CssDropShadow { .. } => "CSS drop shadow",
        QiCutEffect::FilterBrightness { .. } => "CSS brightness",
        QiCutEffect::FilterContrast { .. } => "CSS contrast",
        QiCutEffect::FilterSaturation { .. } => "CSS saturate",
        QiCutEffect::FilterGrayscale { .. } => "CSS grayscale",
        QiCutEffect::FilterInvert { .. } => "CSS invert",
        QiCutEffect::ChromaKey { .. } => "Chroma key",
        QiCutEffect::RgbCurves { .. } => "RGB curves",
        QiCutEffect::HueCurves { .. } => "Hue curves",
        QiCutEffect::Lut3d { .. } => "3D LUT",
    }
}

fn qicut_clip_filter_effect_value(effects: &[QiCutEffect], property: QiCutAnimatedProperty) -> f64 {
    effects
        .iter()
        .find_map(|effect| match (property, effect) {
            (
                QiCutAnimatedProperty::FilterBrightness,
                QiCutEffect::FilterBrightness { factor },
            )
            | (
                QiCutAnimatedProperty::FilterContrast,
                QiCutEffect::FilterContrast { factor },
            )
            | (
                QiCutAnimatedProperty::FilterSaturation,
                QiCutEffect::FilterSaturation { factor },
            ) => Some(*factor),
            (QiCutAnimatedProperty::FilterHueDeg, QiCutEffect::Hue { degrees }) => Some(*degrees),
            (
                QiCutAnimatedProperty::FilterGrayscale,
                QiCutEffect::FilterGrayscale { amount },
            )
            | (QiCutAnimatedProperty::FilterInvert, QiCutEffect::FilterInvert { amount }) => {
                Some(*amount)
            }
            (QiCutAnimatedProperty::FilterGlowPx, QiCutEffect::CssGlow { sigma_px }) => {
                Some(*sigma_px)
            }
            (QiCutAnimatedProperty::FilterBlurPx, QiCutEffect::GaussianBlur { sigma_px }) => {
                Some(*sigma_px)
            }
            _ => None,
        })
        .unwrap_or(match property {
            QiCutAnimatedProperty::FilterBrightness
            | QiCutAnimatedProperty::FilterContrast
            | QiCutAnimatedProperty::FilterSaturation => 1.0,
            _ => 0.0,
        })
}

fn qicut_set_clip_filter_effect(
    effects: &mut Vec<QiCutEffect>,
    property: QiCutAnimatedProperty,
    value: f64,
) -> Result<(), String> {
    let replacement = match property {
        QiCutAnimatedProperty::FilterBrightness => QiCutEffect::FilterBrightness { factor: value },
        QiCutAnimatedProperty::FilterContrast => QiCutEffect::FilterContrast { factor: value },
        QiCutAnimatedProperty::FilterSaturation => QiCutEffect::FilterSaturation { factor: value },
        QiCutAnimatedProperty::FilterHueDeg => QiCutEffect::Hue { degrees: value },
        QiCutAnimatedProperty::FilterGrayscale => QiCutEffect::FilterGrayscale { amount: value },
        QiCutAnimatedProperty::FilterInvert => QiCutEffect::FilterInvert { amount: value },
        QiCutAnimatedProperty::FilterGlowPx => QiCutEffect::CssGlow { sigma_px: value },
        QiCutAnimatedProperty::FilterBlurPx => QiCutEffect::GaussianBlur { sigma_px: value },
        _ => return Err("Selected property is not a CSS filter effect".to_owned()),
    };
    let matches = |effect: &QiCutEffect| {
        matches!(
            (property, effect),
            (
                QiCutAnimatedProperty::FilterBrightness,
                QiCutEffect::FilterBrightness { .. }
            ) | (
                QiCutAnimatedProperty::FilterContrast,
                QiCutEffect::FilterContrast { .. }
            ) | (
                QiCutAnimatedProperty::FilterSaturation,
                QiCutEffect::FilterSaturation { .. }
            ) | (QiCutAnimatedProperty::FilterHueDeg, QiCutEffect::Hue { .. })
                | (
                    QiCutAnimatedProperty::FilterGrayscale,
                    QiCutEffect::FilterGrayscale { .. }
                )
                | (
                    QiCutAnimatedProperty::FilterInvert,
                    QiCutEffect::FilterInvert { .. }
                )
                | (
                    QiCutAnimatedProperty::FilterGlowPx,
                    QiCutEffect::CssGlow { .. }
                )
                | (
                    QiCutAnimatedProperty::FilterBlurPx,
                    QiCutEffect::GaussianBlur { .. }
                )
        )
    };
    if let Some(effect) = effects.iter_mut().find(|effect| matches(effect)) {
        *effect = replacement;
    } else if effects.len() < 64 {
        effects.push(replacement);
    } else {
        return Err("A clip can contain at most 64 effects".to_owned());
    }
    Ok(())
}

pub(super) fn qicut_selected_clip_supports_visual_properties() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    let (Some(project), Some(clip_id)) = (state.project.as_ref(), state.selected_clip_id.as_ref())
    else {
        return false;
    };
    project.sequences.iter().any(|sequence| {
        sequence.tracks.iter().any(|track| {
            matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                && track.clips.iter().any(|clip| &clip.id == clip_id)
        })
    })
}

fn qicut_apply_command(command: QiCutEditCommand, status: String) -> Result<(), String> {
    let expected_revision = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        qicut_stop_playback_locked(&mut state);
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        store
            .snapshot()
            .map_err(|error| error.to_string())?
            .revision
    };
    qicut_apply_command_at_revision(command, status, expected_revision)
}

fn qicut_apply_command_at_revision(
    command: QiCutEditCommand,
    status: String,
    expected_revision: u64,
) -> Result<(), String> {
    let store = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        qicut_stop_playback_locked(&mut state);
        state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?
    };
    store
        .apply(
            &format!("desktop_edit_{:x}", qicut_timestamp()),
            expected_revision,
            command,
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.project = Some(project);
    qicut_prune_playback_solo_track_ids(&mut state);
    qicut_prune_marked_timeline_range(&mut state);
    let review_count = state.project.as_ref().map_or(0, |project| {
        project
            .review_annotations
            .iter()
            .filter(|annotation| {
                Some(&annotation.sequence_id) == state.selected_sequence_id.as_ref()
            })
            .count()
    });
    state.review_annotation_scroll = state
        .review_annotation_scroll
        .min(review_count.saturating_sub(3));
    qicut_clamp_timeline_track_scroll(&mut state);
    state.preview = None;
    state.status = status;
    Ok(())
}

pub(super) fn qicut_spawn_import(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy("Importing media…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_import_into_timeline(&store, &project, &sequence_id, &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_asset_relink(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let (store, project, asset_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let asset_id = state
            .selected_asset_id
            .clone()
            .ok_or_else(|| "Select a media asset to relink".to_owned())?;
        let project = store.snapshot().map_err(|error| error.to_string())?;
        if !project.assets.iter().any(|asset| asset.id == asset_id) {
            return Err("Selected media asset no longer exists".to_owned());
        }
        (store, project, asset_id)
    };
    let path = store
        .canonicalize_local_media_source(&path)
        .map_err(|error| error.to_string())?;
    qicut_mark_busy("Relinking media asset…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_relink_media_file(&store, &project, &asset_id, &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_relink_media_file(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let media = runtime
        .block_on(QiCutMediaProbe::from_environment().probe_file(path))
        .map_err(|error| error.to_string())?;
    let kind = qicut_media_kind(path, &media);
    let duration_us = if kind == QiCutAssetKind::Image {
        None
    } else {
        media.duration_us.filter(|duration| *duration > 0)
    };
    let stamp = qicut_timestamp();
    store
        .relink_media_file(
            path,
            asset_id,
            kind,
            duration_us,
            project.revision,
            &format!("desktop_relink_asset_{stamp:x}"),
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let name = path.file_name().map_or_else(
        || "replacement media".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    Ok(QiCutUiOperationResult {
        status: format!("Relinked asset {asset_id} to {name}"),
        project: Some(project),
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

pub(super) fn qicut_spawn_builtin_sound(
    hwnd: HWND,
    library_asset_id: String,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let sound = qicut_builtin_sound(&library_asset_id)
        .copied()
        .ok_or_else(|| "The selected CC0 library sound no longer exists".to_owned())?;
    qicut_mark_busy("Adding CC0 sound to the timeline…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_take_builtin_sound_and_place(&store, &project, &sequence_id, sound);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_take_builtin_sound_and_place(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    sound: QiCutBuiltinSound,
) -> Result<QiCutUiOperationResult, String> {
    let stamp = qicut_timestamp();
    let asset_id = format!("builtin_sfx_{stamp:x}");
    let mut temporary = tempfile::Builder::new()
        .prefix("QiCut-Library-")
        .suffix(".m4a")
        .tempfile()
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(sound.data)
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    store
        .import_media_file_with_provenance(
            temporary.path(),
            QiCutMediaImportRequest {
                asset_id: asset_id.clone(),
                kind: QiCutAssetKind::Audio,
                duration_us: Some(sound.duration_us),
                expected_revision: project.revision,
                operation_id: format!("desktop_library_import_{stamp:x}"),
                provenance: Some(QiCutAssetProvenance {
                    source: format!("qicut://library/cc0/{}", sound.id),
                    license: Some(sound.license.to_owned()),
                    attribution: Some("OpenFilm bundled CC0 sound library".to_owned()),
                    generation: None,
                }),
            },
        )
        .map_err(|error| error.to_string())?;
    qicut_place_imported_media_on_timeline(
        store,
        sequence_id,
        &asset_id,
        QiCutAssetKind::Audio,
        sound.duration_us,
        stamp,
        format!("{} (CC0)", sound.title),
    )
}

fn qicut_import_into_timeline(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    sequence_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vtt"))
    {
        return qicut_import_webvtt(store, initial_project, sequence_id, path);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let media = runtime
        .block_on(QiCutMediaProbe::from_environment().probe_file(path))
        .map_err(|error| error.to_string())?;
    let kind = qicut_media_kind(path, &media);
    let duration_us = media.duration_us.unwrap_or(5_000_000).max(1);
    let stamp = qicut_timestamp();
    let asset_id = format!("asset_{stamp:x}");
    let asset_operation = format!("desktop_import_asset_{stamp:x}");
    store
        .import_media_file(
            path,
            &asset_id,
            kind,
            Some(duration_us),
            initial_project.revision,
            &asset_operation,
        )
        .map_err(|error| error.to_string())?;
    let display_name = path.file_name().map_or_else(
        || "media".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    qicut_place_imported_media_on_timeline(
        store,
        sequence_id,
        &asset_id,
        kind,
        duration_us,
        stamp,
        display_name,
    )
}

fn qicut_place_imported_media_on_timeline(
    store: &QiCutProjectStore,
    sequence_id: &str,
    asset_id: &str,
    kind: QiCutAssetKind,
    duration_us: u64,
    stamp: u128,
    display_name: String,
) -> Result<QiCutUiOperationResult, String> {
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let target_kind = if kind == QiCutAssetKind::Audio {
        QiCutTrackKind::Audio
    } else {
        QiCutTrackKind::Video
    };
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.kind == target_kind && track.enabled && !track.locked)
        .or_else(|| {
            sequence.tracks.iter().find(|track| {
                track.kind == QiCutTrackKind::Overlay && track.enabled && !track.locked
            })
        })
        .ok_or_else(|| format!("No editable {target_kind:?} or overlay track is available"))?;
    let start_us = track
        .clips
        .iter()
        .filter_map(|clip| {
            clip.timeline_duration_us()
                .and_then(|duration| clip.start_us.checked_add(duration))
        })
        .max()
        .unwrap_or(0);
    let track_id = track.id.clone();
    let clip_id = format!("clip_{stamp:x}");
    let clip = QiCutClip {
        id: clip_id.clone(),
        source: QiCutClipSource::Asset {
            asset_id: asset_id.to_owned(),
        },
        start_us,
        source_in_us: 0,
        source_out_us: duration_us,
        playback_rate: QiCutRational {
            numerator: 1,
            denominator: 1,
        },
        enabled: true,
        audio_gain: 1.0,
        audio_pan: 0.0,
        audio_fade_in_us: 0,
        audio_fade_out_us: 0,
        audio_fade_origin_duration_us: 0,
        audio_fade_offset_us: 0,
        visual_fade_in_us: 0,
        visual_fade_out_us: 0,
        visual_fade_origin_duration_us: 0,
        visual_fade_offset_us: 0,
        visual: Default::default(),
        animations: Vec::new(),
        animation_offset_us: 0,
    };
    store
        .apply(
            &format!("desktop_add_clip_{stamp:x}"),
            project.revision,
            QiCutEditCommand::AddClip {
                sequence_id: sequence_id.to_owned(),
                track_id: track_id.clone(),
                clip,
            },
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!("Imported {display_name} to the timeline"),
        project: Some(project),
        selected_track_id: Some(track_id),
        selected_clip_id: Some(clip_id),
        playhead_us: Some(start_us),
        preview: None,
    })
}

fn qicut_import_webvtt(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    sequence_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    let mut contents = String::new();
    std::fs::File::open(path)
        .map_err(|error| error.to_string())?
        .take(1_048_577)
        .read_to_string(&mut contents)
        .map_err(|error| error.to_string())?;
    if contents.len() > 1_048_576 {
        return Err("WebVTT files are limited to 1 MiB".to_owned());
    }
    let mut document = qicut_parse_webvtt_document(&contents)?;
    let sequence = initial_project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let stamp = qicut_timestamp();
    let (track_id, revision) = if let Some(track) = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Captions && track.enabled && !track.locked)
    {
        (track.id.clone(), initial_project.revision)
    } else {
        let track_id = format!("track_captions_{stamp:x}");
        let receipt = store
            .apply(
                &format!("desktop_caption_track_{stamp:x}"),
                initial_project.revision,
                QiCutEditCommand::CreateTrack {
                    sequence_id: sequence_id.to_owned(),
                    track_id: track_id.clone(),
                    name: "Captions".to_owned(),
                    kind: QiCutTrackKind::Captions,
                    index: None,
                },
            )
            .map_err(|error| error.to_string())?;
        (track_id, receipt.revision_after)
    };
    for (index, cue) in document.cues.iter_mut().enumerate() {
        cue.id = qicut_caption_cue_id(&track_id, index + 1);
    }
    store
        .apply(
            &format!("desktop_caption_import_{stamp:x}"),
            revision,
            QiCutEditCommand::ReplaceTrackCaptions {
                sequence_id: sequence_id.to_owned(),
                track_id: track_id.clone(),
                captions: document.cues,
                caption_header: document.header,
                caption_language: None,
                caption_label: None,
                caption_notes: document.notes,
                caption_regions: document.regions,
                caption_styles: document.styles,
            },
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let cue_count = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
        .map_or(0, |track| track.captions.len());
    Ok(QiCutUiOperationResult {
        status: format!(
            "Imported {cue_count} captions from {}",
            path.file_name().map_or_else(
                || "WebVTT".to_owned(),
                |name| name.to_string_lossy().into_owned()
            )
        ),
        project: Some(project),
        selected_track_id: Some(track_id),
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_media_kind(path: &Path, media: &qicut_media::QiCutMediaInfo) -> QiCutAssetKind {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" | "avif"
    ) {
        QiCutAssetKind::Image
    } else if !media.video_streams.is_empty() {
        QiCutAssetKind::Video
    } else {
        QiCutAssetKind::Audio
    }
}

pub(super) fn qicut_spawn_preview(hwnd: HWND) -> Result<(), String> {
    qicut_stop_playback();
    let (store, project, sequence_id) = qicut_operation_context()?;
    let time_us = qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or(0);
    qicut_mark_busy("Rendering preview frame…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_render_preview(&store, &project, &sequence_id, time_us);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

/// Toggle asynchronous native audio and continuous video playback in the preview panel.
pub(super) fn qicut_toggle_playback() -> Result<bool, String> {
    let marked_range = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        if state.playback.is_some() {
            qicut_stop_playback_locked(&mut state);
            state.status = "Playback paused".to_owned();
            return Ok(false);
        }
        state
            .selected_sequence_id
            .as_ref()
            .and_then(|sequence_id| {
                state
                    .timeline_range
                    .as_ref()
                    .filter(|(range_sequence_id, _)| range_sequence_id == sequence_id)
            })
            .map(|(_, range)| range.clone())
    };
    if let Some(range) = marked_range {
        qicut_start_playback_with_range(Some(range))
    } else {
        qicut_start_playback()
    }
}

fn qicut_start_playback() -> Result<bool, String> {
    qicut_start_playback_with_range(None)
}

fn qicut_start_playback_with_range(
    marked_range: Option<QiCutPlaybackRange>,
) -> Result<bool, String> {
    let (store, mut project, sequence_id) = qicut_operation_context()?;
    let solo_track_ids = qicut_lock_state()
        .map(|state| state.playback_solo_track_ids.clone())
        .unwrap_or_default();
    if !solo_track_ids.is_empty() {
        let Some(sequence) = project
            .sequences
            .iter_mut()
            .find(|sequence| sequence.id == sequence_id)
        else {
            return Err("The selected sequence no longer exists".to_owned());
        };
        let active_solo_track_ids = sequence
            .tracks
            .iter()
            .filter(|track| {
                track.kind != QiCutTrackKind::Captions && solo_track_ids.contains(&track.id)
            })
            .map(|track| track.id.clone())
            .collect::<HashSet<_>>();
        if active_solo_track_ids.is_empty() {
            if let Some(mut state) = qicut_lock_state() {
                state.playback_solo_track_ids.clear();
            }
        } else {
            for track in &mut sequence.tracks {
                if !active_solo_track_ids.contains(&track.id) {
                    for clip in &mut track.clips {
                        clip.audio_gain = 0.0;
                    }
                }
            }
        }
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let duration_us = qicut_sequence_duration_us(sequence);
    if duration_us == 0 {
        return Err("Add a clip or caption before starting playback".to_owned());
    }
    if !sequence.frame_rate.is_valid() {
        return Err("The selected sequence has an invalid frame rate".to_owned());
    }
    let sequence_frame_rate = sequence.frame_rate;
    let playhead_us = qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or(0);
    let (start_us, playback_end_us) = if let Some(range) = marked_range {
        if range.start_us >= range.end_us || range.end_us > duration_us {
            return Err("The marked range is outside the selected sequence".to_owned());
        }
        (range.start_us, range.end_us)
    } else {
        (
            if playhead_us >= duration_us {
                0
            } else {
                playhead_us
            },
            duration_us,
        )
    };
    let (sender, receiver) = sync_channel(3);
    let cancel = Arc::new(AtomicBool::new(false));
    let clock_us = Arc::new(AtomicU64::new(start_us));
    let audio_started = Arc::new(AtomicBool::new(false));
    {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy || state.playback.is_some() {
            return Err("The editor changed while playback was starting".to_owned());
        }
        state.playhead_us = start_us;
        state.preview = None;
        state.playback = Some(QiCutPlaybackState {
            receiver,
            cancel: Arc::clone(&cancel),
            clock_us: Arc::clone(&clock_us),
            audio_started: Arc::clone(&audio_started),
        });
        state.status = format!(
            "Preparing native A/V playback at {:.3} seconds",
            start_us as f64 / 1_000_000.0
        );
    }

    thread::spawn(move || {
        qicut_playback_worker(QiCutPlaybackJob {
            store,
            project,
            sequence_id,
            start_us,
            duration_us: playback_end_us,
            frame_rate: sequence_frame_rate,
            cancel,
            clock_us,
            audio_started,
            sender,
        });
    });
    Ok(true)
}

pub(super) fn qicut_playback_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.playback.is_some())
}

pub(super) fn qicut_playback_active_for_state(state: &QiCutDesktopState) -> bool {
    state.playback.is_some()
}

pub(super) fn qicut_stop_playback() {
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
    }
}

pub(super) fn qicut_stop_playback_locked(state: &mut QiCutDesktopState) {
    if let Some(playback) = state.playback.take() {
        playback.cancel.store(true, Ordering::Release);
    }
}

/// Drain rendered frames and follow the native audio device clock on the UI thread.
pub(super) fn qicut_playback_tick() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(playback) = state.playback.take() else {
        return false;
    };
    let mut changed = false;
    let mut terminal_status = None;
    loop {
        match playback.receiver.try_recv() {
            Ok(Ok(frame)) => {
                state.preview = Some(frame.preview);
                changed = true;
            }
            Ok(Err(error)) => {
                terminal_status = Some(format!("Playback stopped: {error}"));
                break;
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                terminal_status = Some("Playback reached its end".to_owned());
                break;
            }
        }
    }
    let playback_time_us = playback.clock_us.load(Ordering::Acquire);
    if state.playhead_us != playback_time_us {
        state.playhead_us = playback_time_us;
        changed = true;
    }
    if let Some(status) = terminal_status {
        playback.cancel.store(true, Ordering::Release);
        state.status = status;
        changed = true;
    } else {
        let status = if playback.audio_started.load(Ordering::Acquire) {
            format!(
                "Playing: {:.3} seconds",
                playback_time_us as f64 / 1_000_000.0
            )
        } else {
            "Preparing native audio preview".to_owned()
        };
        if state.status != status {
            state.status = status;
            changed = true;
        }
        state.playback = Some(playback);
    }
    changed
}

fn qicut_sequence_duration_us(sequence: &QiCutSequence) -> u64 {
    sequence
        .tracks
        .iter()
        .flat_map(|track| {
            track
                .clips
                .iter()
                .filter_map(|clip| {
                    clip.timeline_duration_us()
                        .and_then(|duration_us| clip.start_us.checked_add(duration_us))
                })
                .chain(
                    track
                        .captions
                        .iter()
                        .filter(|_| track.enabled && !track.muted)
                        .map(|cue| cue.end_us),
                )
        })
        .max()
        .unwrap_or_default()
}

pub(super) fn qicut_snap_timeline_time_us(
    time_us: u64,
    frame_rate: QiCutRational,
    duration_us: u64,
) -> u64 {
    if !frame_rate.is_valid() {
        return time_us.min(duration_us);
    }
    let frame_numerator = u128::from(frame_rate.numerator);
    let frame_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_index =
        (u128::from(time_us) * frame_numerator + frame_denominator / 2) / frame_denominator;
    let snapped_us = (frame_index * frame_denominator + frame_numerator / 2) / frame_numerator;
    snapped_us.min(u128::from(duration_us)) as u64
}

fn qicut_minimum_timeline_frame_us(frame_rate: QiCutRational) -> u64 {
    if !frame_rate.is_valid() {
        return 1;
    }
    (1_000_000_u128 * u128::from(frame_rate.denominator))
        .div_ceil(u128::from(frame_rate.numerator))
        .clamp(1, u128::from(u64::MAX)) as u64
}

pub(super) fn qicut_set_marked_timeline_range(
    start_us: u64,
    end_us: u64,
) -> Result<QiCutPlaybackRange, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .ok_or_else(|| "Select a sequence before marking a timeline range".to_owned())?;
    let duration_us = qicut_sequence_duration_us(sequence);
    if duration_us == 0 || start_us >= end_us || end_us > duration_us {
        return Err(format!(
            "Timeline range must satisfy 0 ≤ start_us < end_us ≤ {duration_us}"
        ));
    }
    let sequence_id = sequence.id.clone();
    let frame_rate = sequence.frame_rate;
    let frame_us = qicut_minimum_timeline_frame_us(frame_rate);
    let mut start_us = qicut_snap_timeline_time_us(start_us, frame_rate, duration_us);
    let mut end_us = qicut_snap_timeline_time_us(end_us, frame_rate, duration_us);
    if end_us <= start_us {
        if start_us.saturating_add(frame_us) <= duration_us {
            end_us = start_us.saturating_add(frame_us);
        } else {
            start_us = duration_us.saturating_sub(frame_us);
            end_us = duration_us;
        }
    }
    if start_us >= end_us {
        return Err("Timeline range is shorter than one sequence frame".to_owned());
    }
    let range = QiCutPlaybackRange { start_us, end_us };
    state.timeline_range = Some((sequence_id, range.clone()));
    state.status = format!(
        "Marked range: {:.3}–{:.3} seconds",
        start_us as f64 / 1_000_000.0,
        end_us as f64 / 1_000_000.0
    );
    Ok(range)
}

pub(super) fn qicut_marked_timeline_range() -> Option<QiCutPlaybackRange> {
    let state = qicut_lock_state()?;
    let sequence_id = state.selected_sequence_id.as_ref()?;
    state
        .timeline_range
        .as_ref()
        .filter(|(range_sequence_id, range)| {
            range_sequence_id == sequence_id && range.start_us < range.end_us
        })
        .map(|(_, range)| range.clone())
}

pub(super) fn qicut_mark_timeline_range_in() -> Result<(), String> {
    qicut_mark_timeline_range_edge(true)
}

pub(super) fn qicut_mark_timeline_range_out() -> Result<(), String> {
    qicut_mark_timeline_range_edge(false)
}

fn qicut_mark_timeline_range_edge(mark_in: bool) -> Result<(), String> {
    let (playhead_us, duration_us, current_range) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .as_ref()
            .ok_or_else(|| "Select a sequence before marking a range".to_owned())?;
        let sequence = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| &sequence.id == sequence_id)
            })
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        (
            state.playhead_us,
            qicut_sequence_duration_us(sequence),
            state
                .timeline_range
                .as_ref()
                .filter(|(range_sequence_id, _)| range_sequence_id == sequence_id)
                .map(|(_, range)| range.clone()),
        )
    };
    if duration_us == 0 {
        return Err("Add timeline content before marking a range".to_owned());
    }
    let (start_us, end_us) = if mark_in {
        if playhead_us >= duration_us {
            return Ok(());
        }
        (
            playhead_us,
            current_range
                .filter(|range| range.end_us > playhead_us)
                .map_or(duration_us, |range| range.end_us),
        )
    } else {
        if playhead_us == 0 {
            return Ok(());
        }
        (
            current_range
                .filter(|range| range.start_us < playhead_us)
                .map_or(0, |range| range.start_us),
            playhead_us.min(duration_us),
        )
    };
    if start_us < end_us {
        qicut_set_marked_timeline_range(start_us, end_us)?;
    }
    Ok(())
}

pub(super) fn qicut_mark_range_from_selected_clips() -> Result<(), String> {
    let (start_us, end_us) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .as_ref()
            .ok_or_else(|| "Select a sequence before marking selected clips".to_owned())?;
        let sequence = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| &sequence.id == sequence_id)
            })
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let mut selected_clip_ids = state.selected_clip_ids.clone();
        if selected_clip_ids.is_empty()
            && let Some(clip_id) = state.selected_clip_id.as_ref()
        {
            selected_clip_ids.push(clip_id.clone());
        }
        let selected_clips = sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| selected_clip_ids.contains(&clip.id))
            .collect::<Vec<_>>();
        let start_us = selected_clips
            .iter()
            .map(|clip| clip.start_us)
            .min()
            .ok_or_else(|| "Select one or more timeline clips first".to_owned())?;
        let end_us = selected_clips
            .iter()
            .filter_map(|clip| {
                clip.timeline_duration_us()
                    .and_then(|duration_us| clip.start_us.checked_add(duration_us))
            })
            .max()
            .ok_or_else(|| "Selected clips have no valid timeline duration".to_owned())?;
        (start_us, end_us)
    };
    qicut_set_marked_timeline_range(start_us, end_us)?;
    Ok(())
}

pub(super) fn qicut_clear_marked_timeline_range(sequence_id: &str) {
    if let Some(mut state) = qicut_lock_state()
        && state
            .timeline_range
            .as_ref()
            .is_some_and(|(range_sequence_id, _)| range_sequence_id == sequence_id)
    {
        state.timeline_range = None;
        state.status = "Timeline range cleared".to_owned();
    }
}

pub(super) fn qicut_play_marked_timeline_range() -> Result<bool, String> {
    let range = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .as_ref()
            .ok_or_else(|| "Select a sequence before playing a marked range".to_owned())?;
        let (range_sequence_id, range) = state
            .timeline_range
            .as_ref()
            .filter(|(range_sequence_id, _)| range_sequence_id == sequence_id)
            .ok_or_else(|| "Mark a timeline range before playing it".to_owned())?;
        if range_sequence_id != sequence_id || range.start_us >= range.end_us {
            return Err("The marked range is no longer valid for the selected sequence".to_owned());
        }
        range.clone()
    };
    qicut_stop_playback();
    qicut_start_playback_with_range(Some(range))
}

fn qicut_playback_worker(job: QiCutPlaybackJob) {
    let QiCutPlaybackJob {
        store,
        project,
        sequence_id,
        start_us,
        duration_us,
        frame_rate,
        cancel,
        clock_us,
        audio_started,
        sender,
    } = job;
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            cancel.store(true, Ordering::Release);
            let _ = sender.send(Err(error.to_string()));
            return;
        }
    };
    let renderer = QiCutRenderEngine::from_environment();
    let session =
        match runtime.block_on(renderer.prepare_render_session(&store, &project, &sequence_id)) {
            Ok(session) => session,
            Err(error) => {
                cancel.store(true, Ordering::Release);
                let _ = sender.send(Err(error.to_string()));
                return;
            }
        };
    if cancel.load(Ordering::Acquire) {
        return;
    }
    let session = Arc::new(session);
    let audio_job_session = Arc::clone(&session);
    let audio_job_cancel = Arc::clone(&cancel);
    let audio_job_clock = Arc::clone(&clock_us);
    let audio_job_started = Arc::clone(&audio_started);
    let audio_job_sender = sender.clone();
    thread::spawn(move || {
        qicut_playback_audio_worker(
            audio_job_session,
            start_us,
            duration_us,
            audio_job_cancel,
            audio_job_clock,
            audio_job_started,
            audio_job_sender,
        );
    });
    let mut video_stream =
        match runtime.block_on(renderer.render_session_video_stream(session.as_ref())) {
            Ok(stream) => stream,
            Err(error) => {
                qicut_playback_audio_failure(&cancel, &sender, error.to_string());
                return;
            }
        };
    let frame_step_us = (1_000_000_u128 * u128::from(frame_rate.denominator))
        .div_ceil(u128::from(frame_rate.numerator))
        .clamp(1, u128::from(u64::MAX)) as u64;
    loop {
        let next_frame =
            match runtime.block_on(qicut_read_playback_video_frame(&mut video_stream, &cancel)) {
                Ok(Some(frame)) => frame,
                Ok(None) => {
                    while !cancel.load(Ordering::Acquire)
                        && clock_us.load(Ordering::Acquire) < duration_us
                    {
                        thread::sleep(Duration::from_millis(4));
                    }
                    break;
                }
                Err(error) => {
                    if !cancel.load(Ordering::Acquire) {
                        qicut_playback_audio_failure(&cancel, &sender, error);
                    }
                    break;
                }
            };
        let mut next_frame = next_frame;
        if next_frame.presentation_time_us < start_us {
            if start_us - next_frame.presentation_time_us > frame_step_us {
                continue;
            }
            next_frame.presentation_time_us = start_us;
        }

        loop {
            if cancel.load(Ordering::Acquire) {
                runtime.block_on(video_stream.cancel());
                return;
            }
            if !audio_started.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(4));
                continue;
            }
            let audio_time_us = clock_us.load(Ordering::Acquire);
            if audio_time_us >= duration_us {
                runtime.block_on(video_stream.cancel());
                return;
            }
            if next_frame.presentation_time_us > audio_time_us {
                let wait_us = next_frame.presentation_time_us - audio_time_us;
                thread::sleep(Duration::from_millis((wait_us / 1_000).clamp(1, 8)));
                continue;
            }
            if audio_time_us
                > next_frame
                    .presentation_time_us
                    .saturating_add(frame_step_us.saturating_mul(2))
            {
                break;
            }
            let frame = QiCutPlaybackFrame {
                preview: QiCutPreviewFrame {
                    width: next_frame.width,
                    height: next_frame.height,
                    bgra_pixels: next_frame.bgra_pixels,
                },
            };
            if sender.send(Ok(frame)).is_err() {
                cancel.store(true, Ordering::Release);
                runtime.block_on(video_stream.cancel());
                return;
            }
            break;
        }
    }
    if cancel.load(Ordering::Acquire) {
        runtime.block_on(video_stream.cancel());
    } else if let Err(error) = runtime.block_on(video_stream.finish()) {
        qicut_playback_audio_failure(&cancel, &sender, error.to_string());
    }
}

fn qicut_playback_audio_worker(
    session: Arc<QiCutRenderSession>,
    start_us: u64,
    duration_us: u64,
    cancel: Arc<AtomicBool>,
    clock_us: Arc<AtomicU64>,
    audio_started: Arc<AtomicBool>,
    sender: SyncSender<Result<QiCutPlaybackFrame, String>>,
) {
    if cancel.load(Ordering::Acquire) {
        return;
    }
    let mut output = match QiCutWaveAudioOutput::open() {
        Ok(output) => output,
        Err(error) => {
            qicut_playback_audio_failure(&cancel, &sender, error);
            return;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            qicut_playback_audio_failure(&cancel, &sender, error.to_string());
            return;
        }
    };
    let renderer = QiCutRenderEngine::from_environment();
    let mut stream = match runtime.block_on(renderer.render_session_audio_stream(
        session.as_ref(),
        start_us,
        duration_us,
    )) {
        Ok(stream) => stream,
        Err(error) => {
            qicut_playback_audio_failure(&cancel, &sender, error.to_string());
            return;
        }
    };

    let mut pending_pcm = Vec::with_capacity(QICUT_AUDIO_BUFFER_BYTES);
    let mut read_buffer = vec![0; QICUT_AUDIO_BUFFER_BYTES];
    let mut total_queued_frames = 0_u64;
    let mut stream_eof = false;
    let mut stream_finished = false;
    let mut output_started = false;

    loop {
        if cancel.load(Ordering::Acquire) {
            runtime.block_on(stream.cancel());
            return;
        }
        let queued_buffers = match output.queued_buffers() {
            Ok(queued_buffers) => queued_buffers,
            Err(error) => {
                qicut_playback_audio_failure(&cancel, &sender, error);
                return;
            }
        };
        if output_started
            && let Err(error) =
                qicut_update_playback_audio_clock(&output, start_us, duration_us, &clock_us)
        {
            qicut_playback_audio_failure(&cancel, &sender, error);
            return;
        }

        if !stream_eof && pending_pcm.len() < QICUT_AUDIO_BUFFER_BYTES {
            let Some(bytes_read) = (match runtime.block_on(qicut_read_playback_pcm(
                &mut stream,
                &mut read_buffer,
                &cancel,
            )) {
                Ok(result) => result,
                Err(error) => {
                    qicut_playback_audio_failure(&cancel, &sender, error);
                    return;
                }
            }) else {
                runtime.block_on(stream.cancel());
                return;
            };
            if bytes_read == 0 {
                stream_eof = true;
            } else {
                pending_pcm.extend_from_slice(&read_buffer[..bytes_read]);
            }
        }

        if stream_eof && !stream_finished {
            if let Err(error) = runtime.block_on(stream.finish()) {
                if !cancel.load(Ordering::Acquire) {
                    qicut_playback_audio_failure(&cancel, &sender, error.to_string());
                }
                return;
            }
            stream_finished = true;
        }

        let queue_bytes = if pending_pcm.len() >= QICUT_AUDIO_BUFFER_BYTES {
            QICUT_AUDIO_BUFFER_BYTES
        } else if stream_eof {
            pending_pcm.len()
        } else {
            0
        };
        if queue_bytes > 0 {
            if !queue_bytes.is_multiple_of(4) {
                qicut_playback_audio_failure(
                    &cancel,
                    &sender,
                    "QiCut audio stream ended on a partial stereo sample frame".to_owned(),
                );
                return;
            }
            match output.queue_pcm(&pending_pcm[..queue_bytes]) {
                Ok(true) => {
                    pending_pcm.drain(..queue_bytes);
                    total_queued_frames += (queue_bytes / 4) as u64;
                }
                Ok(false) => {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                Err(error) => {
                    qicut_playback_audio_failure(&cancel, &sender, error);
                    return;
                }
            }
        }

        if !output_started
            && (queued_buffers >= QICUT_AUDIO_BUFFER_COUNT / 2
                || (stream_eof && pending_pcm.is_empty()))
        {
            if let Err(error) = output.start() {
                qicut_playback_audio_failure(&cancel, &sender, error);
                return;
            }
            output_started = true;
            audio_started.store(true, Ordering::Release);
        }

        if stream_eof && pending_pcm.is_empty() {
            if !output_started {
                clock_us.store(duration_us, Ordering::Release);
                audio_started.store(true, Ordering::Release);
                return;
            }
            let played_frames = match qicut_update_playback_audio_clock(
                &output,
                start_us,
                duration_us,
                &clock_us,
            ) {
                Ok(frames) => frames,
                Err(error) => {
                    qicut_playback_audio_failure(&cancel, &sender, error);
                    return;
                }
            };
            if played_frames >= total_queued_frames {
                clock_us.store(duration_us, Ordering::Release);
                return;
            }
            thread::sleep(Duration::from_millis(4));
        }
    }
}

async fn qicut_read_playback_pcm(
    stream: &mut QiCutAudioPcmStream,
    buffer: &mut [u8],
    cancel: &AtomicBool,
) -> Result<Option<usize>, String> {
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        tokio::select! {
            result = stream.read_pcm(buffer) => return result.map(Some).map_err(|error| error.to_string()),
            _ = tokio::time::sleep(Duration::from_millis(20)) => {}
        }
    }
}

async fn qicut_read_playback_video_frame(
    stream: &mut QiCutVideoFrameStream,
    cancel: &AtomicBool,
) -> Result<Option<QiCutVideoFrame>, String> {
    loop {
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        tokio::select! {
            result = stream.next_frame() => return result.map_err(|error| error.to_string()),
            _ = tokio::time::sleep(Duration::from_millis(20)) => {}
        }
    }
}

fn qicut_update_playback_audio_clock(
    output: &QiCutWaveAudioOutput,
    start_us: u64,
    duration_us: u64,
    clock_us: &AtomicU64,
) -> Result<u64, String> {
    let played_frames = output.played_sample_frames()?;
    let elapsed_us = (u128::from(played_frames) * 1_000_000 / u128::from(QICUT_AUDIO_SAMPLE_RATE))
        .min(u128::from(u64::MAX)) as u64;
    clock_us.store(
        start_us.saturating_add(elapsed_us).min(duration_us),
        Ordering::Release,
    );
    Ok(played_frames)
}

fn qicut_playback_audio_failure(
    cancel: &AtomicBool,
    sender: &SyncSender<Result<QiCutPlaybackFrame, String>>,
    error: String,
) {
    if !cancel.swap(true, Ordering::AcqRel) {
        let _ = sender.send(Err(error));
    }
}

fn qicut_render_preview(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    time_us: u64,
) -> Result<QiCutUiOperationResult, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(QiCutRenderEngine::from_environment().render_frame(
            store,
            project,
            sequence_id,
            time_us,
            "exports/qicut-desktop-preview.png",
            true,
        ))
        .map_err(|error| error.to_string())?;
    let path = store
        .resolve_export_path(&result.output_relative_path)
        .map_err(|error| error.to_string())?;
    let preview = qicut_load_preview(&path)?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Preview rendered at {:.3} seconds",
            time_us as f64 / 1_000_000.0
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: Some(preview),
    })
}

pub(super) fn qicut_spawn_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(hwnd, QiCutRenderOptions::default())
}

pub(super) fn qicut_spawn_motion_blur_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(
        hwnd,
        QiCutRenderOptions {
            motion_blur: true,
            ..QiCutRenderOptions::default()
        },
    )
}

pub(super) fn qicut_spawn_selected_range_export(hwnd: HWND) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let clip_id = qicut_lock_state()
        .and_then(|state| state.selected_clip_id.clone())
        .ok_or_else(|| "Select a timeline clip to export its time range".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let clip = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| "The selected clip no longer exists in this sequence".to_owned())?;
    let duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "The selected clip has an invalid timeline duration".to_owned())?;
    let end_us = clip
        .start_us
        .checked_add(duration_us)
        .ok_or_else(|| "The selected clip end exceeds the supported time range".to_owned())?;
    let start_us = clip.start_us;
    qicut_spawn_export_with_context(
        hwnd,
        store,
        project,
        sequence_id,
        QiCutRenderOptions {
            from_us: Some(start_us),
            to_us: Some(end_us),
            ..QiCutRenderOptions::default()
        },
    )
}

pub(super) fn qicut_spawn_marked_range_export(hwnd: HWND) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let range = qicut_marked_timeline_range()
        .ok_or_else(|| "Mark a timeline range before exporting it".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let duration_us = qicut_sequence_duration_us(sequence);
    if range.start_us >= range.end_us || range.end_us > duration_us {
        return Err("The marked range is outside the selected sequence".to_owned());
    }
    qicut_spawn_export_with_context(
        hwnd,
        store,
        project,
        sequence_id,
        QiCutRenderOptions {
            from_us: Some(range.start_us),
            to_us: Some(range.end_us),
            ..QiCutRenderOptions::default()
        },
    )
}

pub(super) fn qicut_spawn_alpha_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(
        hwnd,
        QiCutRenderOptions {
            alpha: true,
            ..QiCutRenderOptions::default()
        },
    )
}

pub(super) fn qicut_spawn_4k_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(
        hwnd,
        QiCutRenderOptions {
            four_k: true,
            ..QiCutRenderOptions::default()
        },
    )
}

pub(super) fn qicut_spawn_loudness_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(
        hwnd,
        QiCutRenderOptions {
            loudness_lufs: Some(-14.0),
            ..QiCutRenderOptions::default()
        },
    )
}

fn qicut_spawn_export_mode(hwnd: HWND, render_options: QiCutRenderOptions) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_spawn_export_with_context(hwnd, store, project, sequence_id, render_options)
}

fn qicut_spawn_export_with_context(
    hwnd: HWND,
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    render_options: QiCutRenderOptions,
) -> Result<(), String> {
    qicut_mark_busy(if render_options.alpha {
        "Exporting transparent QTRLE/ARGB MOV…"
    } else if render_options.four_k {
        "Exporting 4K H.264/AAC MP4…"
    } else if render_options.motion_blur {
        "Exporting motion-blurred H.264/AAC MP4…"
    } else if render_options.from_us.is_some() {
        "Exporting timeline range as MP4…"
    } else if render_options.loudness_lufs.is_some() {
        "Measuring and normalizing audio to the selected loudness target…"
    } else {
        "Exporting H.264/AAC MP4…"
    })?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export(&store, &project, &sequence_id, render_options);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_export(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    render_options: QiCutRenderOptions,
) -> Result<QiCutUiOperationResult, String> {
    let extension = if render_options.alpha { "mov" } else { "mp4" };
    let suffix = if render_options.loudness_lufs.is_some() {
        "loudness"
    } else if render_options.motion_blur {
        "motion-blur"
    } else if render_options.four_k {
        "4k"
    } else if render_options.from_us.is_some() {
        "range"
    } else {
        "export"
    };
    let output = format!("exports/qicut-{suffix}-{:x}.{extension}", qicut_timestamp());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(
            QiCutRenderEngine::from_environment().export_sequence_with_options(
                store,
                project,
                sequence_id,
                &output,
                false,
                render_options,
            ),
        )
        .map_err(|error| error.to_string())?;
    let status = match result.loudness.as_ref() {
        Some(loudness) => {
            let integrated = loudness
                .after
                .integrated_lufs
                .map(|value| format!("{value:.1}"))
                .unwrap_or_else(|| "silent".to_owned());
            let true_peak = loudness
                .after
                .true_peak_dbfs
                .map(|value| format!("{value:.1}"))
                .unwrap_or_else(|| "silent".to_owned());
            let target_state = if loudness.within_target {
                "within target"
            } else {
                "outside target"
            };
            format!(
                "Exported {} — target {:.1} LUFS; measured {integrated} LUFS / {true_peak} dBFS true peak ({target_state})",
                result.output_relative_path, loudness.target_lufs
            )
        }
        None => format!("Exported {}", result.output_relative_path),
    };
    Ok(QiCutUiOperationResult {
        status,
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_load_preview(path: &Path) -> Result<QiCutPreviewFrame, String> {
    let image = image::ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let mut bgra_pixels = image.into_raw();
    for pixel in bgra_pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
    })
}

fn qicut_load_thumbnail_preview(path: &Path) -> Result<QiCutPreviewFrame, String> {
    let mut reader = image::ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(QICUT_CANVAS_THUMBNAIL_WIDTH);
    limits.max_image_height = Some(QICUT_CANVAS_THUMBNAIL_HEIGHT);
    limits.max_alloc = Some(
        u64::from(QICUT_CANVAS_THUMBNAIL_WIDTH) * u64::from(QICUT_CANVAS_THUMBNAIL_HEIGHT) * 4,
    );
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("The thumbnail image has invalid dimensions".to_owned());
    }
    let mut bgra_pixels = image.into_raw();
    for pixel in bgra_pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
    })
}

pub(super) fn qicut_operation_context() -> Result<(QiCutProjectStore, QiCutProject, String), String>
{
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let store = state
        .store
        .clone()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .or_else(|| {
            project
                .sequences
                .first()
                .map(|sequence| sequence.id.clone())
        })
        .ok_or_else(|| "The project has no sequences".to_owned())?;
    Ok((store, project, sequence_id))
}

fn qicut_mark_busy(status: &str) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Another media operation is still running".to_owned());
    }
    qicut_stop_playback_locked(&mut state);
    state.busy = true;
    state.status = status.to_owned();
    Ok(())
}

struct QiCutUiOperationResult {
    status: String,
    project: Option<QiCutProject>,
    selected_track_id: Option<String>,
    selected_clip_id: Option<String>,
    playhead_us: Option<u64>,
    preview: Option<QiCutPreviewFrame>,
}

fn qicut_finish_operation(hwnd: HWND, result: Result<QiCutUiOperationResult, String>) {
    if let Some(mut state) = qicut_lock_state() {
        state.busy = false;
        match result {
            Ok(result) => {
                state.status = result.status;
                if let Some(project) = result.project {
                    state.project = Some(project);
                    qicut_prune_playback_solo_track_ids(&mut state);
                    qicut_prune_marked_timeline_range(&mut state);
                    qicut_clamp_timeline_track_scroll(&mut state);
                    state.preview = None;
                }
                if let Some(track_id) = result.selected_track_id {
                    state.selected_track_id = Some(track_id);
                    state.selected_clip_id = None;
                    state.selected_clip_ids.clear();
                    state.selected_caption_id = None;
                }
                if let Some(clip_id) = result.selected_clip_id {
                    state.selected_clip_id = Some(clip_id.clone());
                    state.selected_clip_ids = vec![clip_id];
                }
                if let Some(playhead_us) = result.playhead_us {
                    state.playhead_us = playhead_us;
                }
                if let Some(preview) = result.preview {
                    state.preview = Some(preview);
                }
            }
            Err(error) => state.status = format!("Operation failed: {error}"),
        }
    }
    // The HWND is owned by the still-running message loop; this message only requests a repaint.
    unsafe {
        PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn qicut_timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
}

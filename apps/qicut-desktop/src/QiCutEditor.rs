#[path = "QiCutTimelineSpeed.rs"]
mod qicut_timeline_speed;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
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
    QICUT_DESKTOP_CONTEXT_FILE_NAME, QiCutClipMoveTarget, QiCutClipTrimEdge, QiCutClipTrimTarget,
    QiCutEditCommand, QiCutFreezeFrameMode, QiCutFreezeFrameRequest, QiCutLinkedAssetRelink,
    QiCutMediaAssetInfo, QiCutMediaImportBatchEntry, QiCutMediaImportPlacementOptions,
    QiCutMediaImportRequest, QiCutMutationResult, QiCutProjectStore, QiCutRippleTrimEdge,
    QiCutTimelineClipboard, QiCutTimelineKeyframeRef, QiCutTimelinePasteMode,
    QiCutTimelineRiderTrackPreview, QiCutUserMediaLocationStore,
    qicut_clip_asset_replacement_available, qicut_plan_media_import_timeline,
    qicut_plan_timeline_linkage_move, qicut_plan_timeline_magnet_move,
    qicut_plan_timeline_rider_track_preview, qicut_resolve_timeline_magnet_insert_us,
    qicut_timeline_clipboard_with_captions,
};
use qicut_ipc::{
    QICUT_DESKTOP_IPC_SCHEMA_VERSION, QICUT_DESKTOP_PLAYBACK_SOLO_TRACK_LIMIT,
    QiCutDesktopIpcEndpoint, QiCutPlaybackAction, QiCutPlaybackControlRequest,
    QiCutPlaybackControlResponse, QiCutPlaybackRange, qicut_read_playback_control_request,
    qicut_write_playback_control_response,
};
use qicut_media::{
    QICUT_LOCAL_MEDIA_INDEX_FILENAME, QiCutBuiltinSound, QiCutLocalMediaIndexSearchResponse,
    QiCutLocalMediaIndexSearchResult, QiCutMediaImportAnalysis, QiCutMediaProbe,
    QiCutOpenFilmFilterSearchResult, QiCutOpenFilmLibrarySearchResult, qicut_analyze_media_import,
    qicut_build_local_media_index, qicut_builtin_sound, qicut_openfilm_filter_catalog,
    qicut_openfilm_filter_effect, qicut_openfilm_library_item, qicut_search_local_media_index_page,
};
use qicut_preferences::{
    QiCutCaptionLookStore, QiCutSavedCaptionLook, QiCutStillMomentStore, QiCutTimelineLinkageStore,
    QiCutTimelineMagnetStore, QiCutTimelineSkimmingStore,
};
pub(super) use qicut_preferences::{
    QiCutVideoExportCodec, QiCutVideoExportQuality, QiCutVideoExportRange,
    QiCutVideoExportSettings as QiCutVideoExportConfiguration,
};
use qicut_project::{
    QICUT_MASK_POLYGON_VERTEX_LIMIT, QiCutAnimatedProperty, QiCutAsset, QiCutAssetDimensions,
    QiCutAssetGeneration, QiCutAssetKind, QiCutAssetMediaProbe, QiCutAssetMetadata,
    QiCutAssetProvenance, QiCutAudioRole, QiCutBlendMode, QiCutCanvasAuthor, QiCutCanvasBoard,
    QiCutCanvasColor, QiCutCanvasEdge, QiCutCanvasEdit, QiCutCanvasGeneration,
    QiCutCanvasMediaKind, QiCutCanvasNode, QiCutCanvasNodeKind, QiCutCaptionAnimationEasing,
    QiCutCaptionAnimationPreset, QiCutCaptionCue, QiCutCaptionLook, QiCutCaptionPlacementEdit,
    QiCutCaptionVisualStyle, QiCutCaptionWordEffect, QiCutChromaKeyAlgorithm, QiCutClip,
    QiCutClipColorGrade, QiCutClipMotionSlot, QiCutClipSource, QiCutClipVisual, QiCutColorAdjust,
    QiCutColorAdjustField, QiCutColorCurveChannel, QiCutColorCurveKind, QiCutColorGradeLayer,
    QiCutColorWheelPatch, QiCutColorWheels, QiCutColorWheelsPatch, QiCutCornerRadii,
    QiCutCornerRadius, QiCutEasing, QiCutEffect, QiCutFontStyle, QiCutKeyframe,
    QiCutLutSourceFormat, QiCutMask, QiCutMaskFade, QiCutMaskPoint, QiCutMaskShape,
    QiCutMaskStroke, QiCutMaskStrokePosition, QiCutProject, QiCutRational, QiCutReviewAnnotation,
    QiCutReviewRegion, QiCutReviewReply, QiCutSequence, QiCutTextAlign, QiCutTextAnimation,
    QiCutTextTransform, QiCutTimelineMarker, QiCutTimelineMarkerAnchor, QiCutTimelineMarkerColor,
    QiCutTimelineMovePreset, QiCutTimelineTransitionEdge, QiCutTimelineTransitionKind, QiCutTrack,
    QiCutTrackKind, QiCutTransformAnchor, QiCutValue, qicut_auto_time_caption_words,
    qicut_build_canvas_template, qicut_builtin_input_transform, qicut_builtin_output_transform,
    qicut_caption_cue_id, qicut_caption_visual_style_for_cue,
    qicut_caption_visual_style_from_styles, qicut_clip_motion_preset_catalog,
    qicut_convert_ctf_lut_to_cube, qicut_parse_subtitle_document, qicut_snap_clip_start_excluding,
    qicut_snap_clip_start_for_duration, qicut_timeline_marker_position_us,
    qicut_update_caption_animation_preset, qicut_update_caption_cue_placement,
    qicut_update_caption_look_for_cue, qicut_update_caption_look_for_cues,
    qicut_update_caption_look_styles, qicut_update_caption_visual_styles_for_cue,
    qicut_update_caption_visual_styles_for_cues, qicut_update_caption_visual_styles_for_track,
    qicut_update_caption_word_effect_styles,
};
use qicut_render::{
    QiCutAudioExportFormat, QiCutAudioExportOptions, QiCutAudioPcmStream,
    QiCutAudioStemExportOptions, QiCutAudioStemGrouping, QiCutColorShotThumbnailRequest,
    QiCutGifExportOptions, QiCutRenderEngine, QiCutRenderOptions, QiCutRenderQuality,
    QiCutRenderSession, QiCutStillBatchExportOptions, QiCutStillExportOptions, QiCutStillFormat,
    QiCutStillSetDelivery, QiCutVideoFrame, QiCutVideoFrameStream, QiCutWaveformPoint,
    qicut_isolate_visual_clip_project, qicut_render_openfilm_animated_sticker,
};
use qicut_services::qicut_fetch_openfilm_library_file;
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};

use super::qicut_audio_output::{
    QICUT_AUDIO_BUFFER_BYTES, QICUT_AUDIO_BUFFER_COUNT, QICUT_AUDIO_SAMPLE_RATE,
    QiCutWaveAudioOutput,
};
use super::qicut_library_preview::{
    QiCutLibraryPreview, QiCutLibraryPreviewRequest, QiCutLibraryPreviewUpdate,
};
use crate::qicut_window::QICUT_WM_REFRESH;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::InvalidateRect,
    UI::WindowsAndMessaging::{GetClientRect, PostMessageW},
};

#[path = "QiCutFontPreview.rs"]
mod qicut_font_preview;

pub(super) use qicut_font_preview::{
    qicut_cancel_font_preview, qicut_preview_caption_font_family, qicut_preview_caption_styles,
    qicut_preview_composition_font_family,
};

#[path = "QiCutColorActivity.rs"]
mod qicut_color_activity;

pub(super) use qicut_color_activity::{QiCutColorActivityActor, QiCutColorActivityEntry};

#[path = "QiCutLayerInteraction.rs"]
mod qicut_layer_interaction;

use qicut_layer_interaction::{
    QiCutClipCropDrag, QiCutClipPositionDrag, QiCutClipTransformDrag, QiCutCompositionLayerDrag,
    QiCutCompositionLayerTransformDrag,
};
pub(super) use qicut_layer_interaction::{
    QiCutClipCropOverlay, QiCutCompositionLayerMaskOverlayScreenPoints,
    QiCutCompositionLayerOverlay, qicut_begin_selected_clip_crop_drag,
    qicut_begin_selected_clip_mask_drag, qicut_begin_selected_clip_position_drag,
    qicut_begin_selected_clip_transform_drag, qicut_begin_selected_composition_layer_drag,
    qicut_begin_selected_composition_layer_transform_drag, qicut_cancel_clip_crop_drag,
    qicut_cancel_clip_position_drag, qicut_cancel_clip_transform_drag,
    qicut_cancel_composition_layer_drag, qicut_clip_crop_drag_active,
    qicut_clip_crop_overlay_screen_points, qicut_clip_position_drag_active,
    qicut_clip_transform_drag_active, qicut_composition_layer_drag_active,
    qicut_composition_layer_drag_bounds, qicut_composition_layer_overlay_screen_points,
    qicut_finish_clip_crop_drag, qicut_finish_clip_position_drag, qicut_finish_clip_transform_drag,
    qicut_finish_composition_layer_drag, qicut_hit_test_selected_composition_layer,
    qicut_nudge_selected_composition_layer, qicut_selected_clip_crop_overlay,
    qicut_selected_clip_mask_overlay, qicut_selected_clip_transform_overlay,
    qicut_selected_composition_layer_index, qicut_selected_composition_layer_overlay,
    qicut_update_clip_crop_drag, qicut_update_clip_position_drag, qicut_update_clip_transform_drag,
    qicut_update_composition_layer_drag,
};

#[path = "QiCutMotionGraph.rs"]
mod qicut_motion_graph;

pub(super) use qicut_motion_graph::{
    QiCutMotionGraphDrag, QiCutMotionGraphSelection, QiCutMotionGraphView,
    qicut_begin_motion_graph_drag, qicut_cancel_motion_graph_drag, qicut_finish_motion_graph_drag,
    qicut_motion_graph_drag_active, qicut_motion_graph_drag_property,
    qicut_motion_graph_view_for_inspector_state, qicut_update_motion_graph_drag,
};

pub(super) static QICUT_STATE: OnceLock<Mutex<QiCutDesktopState>> = OnceLock::new();
static QICUT_DESKTOP_IPC: OnceLock<QiCutDesktopIpcEndpoint> = OnceLock::new();
static QICUT_WAVEFORM_QUEUE: OnceLock<Mutex<QiCutWaveformQueue>> = OnceLock::new();
static QICUT_MEDIA_THUMBNAIL_QUEUE: OnceLock<Mutex<QiCutMediaThumbnailQueue>> = OnceLock::new();
static QICUT_COLOR_SHOT_THUMBNAIL_QUEUE: OnceLock<Mutex<QiCutColorShotThumbnailQueue>> =
    OnceLock::new();
static QICUT_COLOR_STYLE_CATALOG: OnceLock<Vec<QiCutOpenFilmFilterSearchResult>> = OnceLock::new();
static QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);
static QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE: AtomicBool = AtomicBool::new(false);
static QICUT_CAPTION_STYLE_APPLY_ALL: AtomicBool = AtomicBool::new(true);
const QICUT_CAPTION_STYLE_BATCH_LIMIT: usize = 256;
static QICUT_LOCAL_MEDIA_THUMBNAIL_QUEUE: OnceLock<Mutex<QiCutLocalMediaThumbnailQueue>> =
    OnceLock::new();
static QICUT_TIMELINE_SKIM_WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);

const QICUT_MEDIA_THUMBNAIL_WIDTH: u32 = 256;
const QICUT_MEDIA_THUMBNAIL_HEIGHT: u32 = 144;
const QICUT_MEDIA_THUMBNAIL_CACHE_LIMIT: usize = 128;
const QICUT_MEDIA_THUMBNAIL_QUEUE_LIMIT: usize = 64;
const QICUT_MEDIA_THUMBNAIL_REQUEST_BATCH: usize = 24;
const QICUT_COLOR_SHOT_THUMBNAIL_CACHE_LIMIT: usize = 64;
const QICUT_COLOR_SHOT_THUMBNAIL_QUEUE_LIMIT: usize = 32;
pub(super) const QICUT_COLOR_SHOT_THUMBNAIL_REQUEST_BATCH: usize = 16;
const QICUT_COLOR_SHOT_THUMBNAIL_WIDTH: u32 = 256;
const QICUT_COLOR_SHOT_THUMBNAIL_HEIGHT: u32 = 144;
const QICUT_LOCAL_MEDIA_THUMBNAIL_QUEUE_LIMIT: usize = 48;
const QICUT_LOCAL_MEDIA_THUMBNAIL_WIDTH: u32 = 256;
const QICUT_LOCAL_MEDIA_THUMBNAIL_HEIGHT: u32 = 144;
const QICUT_LOCAL_MEDIA_THUMBNAIL_CACHE_LIMIT: usize = 48;
const QICUT_DESKTOP_ASSET_SELECTION_LIMIT: usize = 32;

pub(super) const QICUT_INSPECTOR_EFFECTS_TOP: i32 = 444;
pub(super) const QICUT_INSPECTOR_MODE_TOP: i32 = 414;
pub(super) const QICUT_INSPECTOR_MODE_TAB_WIDTH: i32 = 17;
pub(super) const QICUT_INSPECTOR_PANEL_TOP: i32 = 444;
pub(super) const QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP: i32 = 470;
pub(super) const QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP: i32 = 500;
pub(super) const QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT: i32 = 28;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP: i32 = 470;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP: i32 = 496;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_LIST_TOP: i32 = 526;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP: i32 = 518;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_COMPARE_HEIGHT: i32 = 66;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT: i32 = 50;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH: i32 = 76;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP: i32 = 6;
pub(super) const QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT: i32 = 66;
pub(super) const QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP: i32 = 484;
pub(super) const QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT: i32 = 62;
pub(super) const QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP: i32 = 524;
pub(super) const QICUT_INSPECTOR_COLOR_STYLE_TILE_MIN_WIDTH: i32 = 112;
pub(super) const QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP: i32 = 10;
pub(super) const QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING: i32 = 20;
pub(super) const QICUT_PREVIEW_COLOR_SHOT_FILMSTRIP_HEIGHT: i32 = 88;
pub(super) const QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH: i32 = 148;
pub(super) const QICUT_PREVIEW_COLOR_SHOT_CARD_GAP: i32 = 8;
pub(super) const QICUT_INSPECTOR_COLOR_LIST_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_COLOR_ROW_HEIGHT: i32 = 22;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP: i32 = 468;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y: i32 = 552;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_RADIUS: i32 = 54;
pub(super) const QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP: i32 = 612;
pub(super) const QICUT_INSPECTOR_EFFECT_ADD_TOP: i32 = 466;
pub(super) const QICUT_INSPECTOR_EFFECT_LIST_TOP: i32 = 494;
pub(super) const QICUT_INSPECTOR_LAYER_EFFECT_ADD_TOP: i32 = 486;
pub(super) const QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP: i32 = 512;
pub(super) const QICUT_INSPECTOR_EFFECT_ROW_HEIGHT: i32 = 22;
pub(super) const QICUT_INSPECTOR_CURVE_GRAPH_TOP: i32 = 494;
pub(super) const QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT: i32 = 80;
pub(super) const QICUT_INSPECTOR_CURVE_PICKER_TOP: i32 = 466;
pub(super) const QICUT_INSPECTOR_CURVE_CHANNEL_TOP: i32 = 490;
pub(super) const QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT: i32 = 18;
pub(super) const QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH: i32 = 54;
pub(super) const QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_GAP: i32 = 6;
pub(super) const QICUT_INSPECTOR_COLOR_CURVE_RGB_GRAPH_TOP: i32 = 514;
pub(super) const QICUT_INSPECTOR_COLOR_CURVE_HUE_GRAPH_TOP: i32 = 534;
const QICUT_KEYFRAME_BEZIER_GRAPH_PANEL_TOP: i32 = 614;
pub(super) const QICUT_INSPECTOR_CURVE_LIST_TOP: i32 = 580;
const QICUT_CURVE_CONTROL_POINT_MIN_X_GAP: f64 = 0.005;
const QICUT_RGB_CURVE_FREEHAND_CONTROL_POINT_LIMIT: usize = 30;
const QICUT_RGB_CURVE_FREEHAND_SAMPLE_LIMIT: usize = 512;
const QICUT_RGB_CURVE_FREEHAND_MIN_PIXEL_DELTA: f64 = 3.0;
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
    LayerEffects,
    Color,
    ColorScopes,
    ColorWheels,
    ColorCurves,
    ColorGradeLayers,
    ColorShots,
    ColorActivity,
    ColorStyles,
    Effects,
    Blend,
    Crop,
    Mask,
    Transform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopColorShotPickMode {
    Match,
    Copy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopColorShotPickOutcome {
    NotPicking,
    SameShot,
    Match,
    Copy,
}

pub(super) fn qicut_color_desk_mode(mode: QiCutDesktopInspectorMode) -> bool {
    matches!(
        mode,
        QiCutDesktopInspectorMode::Color
            | QiCutDesktopInspectorMode::ColorScopes
            | QiCutDesktopInspectorMode::ColorWheels
            | QiCutDesktopInspectorMode::ColorCurves
            | QiCutDesktopInspectorMode::ColorGradeLayers
            | QiCutDesktopInspectorMode::ColorShots
            | QiCutDesktopInspectorMode::ColorActivity
            | QiCutDesktopInspectorMode::ColorStyles
    )
}

#[derive(Clone, Debug)]
pub(super) struct QiCutDesktopColorShot {
    pub(super) clip_id: String,
    pub(super) track_id: String,
    pub(super) track_name: String,
    pub(super) name: String,
    pub(super) start_us: u64,
    pub(super) duration_us: u64,
    pub(super) rendered_thumbnail_key: QiCutColorShotThumbnailKey,
    pub(super) has_local_grade: bool,
    pub(super) has_effects: bool,
    pub(super) shared_layer_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopCompositionLayerKind {
    Text,
    Rectangle,
    Ellipse,
    SelectedAsset,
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum QiCutDesktopMaskRadiusTarget {
    #[default]
    All,
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

impl QiCutDesktopMaskRadiusTarget {
    pub(super) fn qicut_short_label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::TopLeft => "TL",
            Self::TopRight => "TR",
            Self::BottomRight => "BR",
            Self::BottomLeft => "BL",
        }
    }

    fn qicut_cycle(self, direction: i32) -> Self {
        let targets = [
            Self::All,
            Self::TopLeft,
            Self::TopRight,
            Self::BottomRight,
            Self::BottomLeft,
        ];
        let current = targets
            .iter()
            .position(|target| *target == self)
            .unwrap_or(0) as i32;
        targets[(current + direction.signum()).rem_euclid(targets.len() as i32) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopMaskRadiusAxis {
    X,
    Y,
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
pub(super) enum QiCutChromaKeyParameter {
    Algorithm,
    Model,
    #[default]
    Similarity,
    Blend,
    Edge,
    Shrink,
    Despill,
    TemporalStability,
}

impl QiCutChromaKeyParameter {
    pub(super) fn qicut_label(self) -> &'static str {
        match self {
            Self::Algorithm => "Algorithm",
            Self::Model => "Model",
            Self::Similarity => "Similarity",
            Self::Blend => "Softness",
            Self::Edge => "Edge",
            Self::Shrink => "Shrink",
            Self::Despill => "Despill",
            Self::TemporalStability => "Temporal",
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
pub(super) enum QiCutDesktopObjectPositionAxis {
    X,
    Y,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum QiCutDesktopAnchorAxis {
    X,
    Y,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopFadeChannel {
    Audio,
    Visual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutDesktopFadeEdge {
    In,
    Out,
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
    pub(super) timeline_clipboard: Option<QiCutTimelineClipboard>,
    /// Pointer Y offset inside the timeline track viewport, used for paste track targeting.
    pub(super) timeline_hover_track_y_offset: Option<i32>,
    pub(super) selected_composition_layer_id: Option<String>,
    pub(super) composition_layer_animation_target: bool,
    pub(super) selected_caption_id: Option<String>,
    pub(super) selected_caption_batch: Option<(String, String, Vec<String>)>,
    pub(super) selected_review_annotation_id: Option<String>,
    pub(super) selected_review_reply_id: Option<String>,
    pub(super) review_panel_open: bool,
    pub(super) canvas_panel_open: bool,
    pub(super) selected_canvas_board_id: Option<String>,
    pub(super) selected_canvas_node_ids: Vec<String>,
    pub(super) canvas_generation_active: Option<String>,
    canvas_generation_result: Option<(String, Result<(), String>)>,
    pub(super) canvas_pan_x: i32,
    pub(super) canvas_pan_y: i32,
    canvas_drag: Option<QiCutCanvasDrag>,
    composition_layer_drag: Option<QiCutCompositionLayerDrag>,
    composition_layer_transform_drag: Option<QiCutCompositionLayerTransformDrag>,
    clip_crop_drag: Option<QiCutClipCropDrag>,
    clip_transform_drag: Option<QiCutClipTransformDrag>,
    clip_position_drag: Option<QiCutClipPositionDrag>,
    pub(super) review_annotation_scroll: usize,
    pub(super) review_annotation_wheel_remainder: i32,
    pub(super) review_reply_scroll: usize,
    pub(super) review_reply_wheel_remainder: i32,
    pub(super) review_region_preview: Option<(String, QiCutReviewRegion)>,
    review_region_drag: Option<QiCutReviewRegionDrag>,
    pub(super) selected_asset_id: Option<String>,
    pub(super) selected_asset_ids: Vec<String>,
    pub(super) media_selection_anchor_asset_id: Option<String>,
    pub(super) sequence_settings_open: bool,
    pub(super) media_search: String,
    pub(super) media_asset_scroll: usize,
    pub(super) media_wheel_remainder: i32,
    pub(super) local_media_grid_items: Vec<QiCutLocalMediaIndexSearchResult>,
    pub(super) local_media_grid_active: bool,
    pub(super) local_media_grid_scroll: usize,
    pub(super) local_media_grid_thumbnail_cache: HashMap<PathBuf, QiCutPreviewFrame>,
    local_media_grid_thumbnail_order: VecDeque<PathBuf>,
    local_media_grid_thumbnail_pending: HashSet<PathBuf>,
    local_media_grid_thumbnail_failed: HashSet<PathBuf>,
    local_media_grid_generation: u64,
    pub(super) timeline_drag: Option<QiCutTimelineDrag>,
    pub(super) timeline_caption_drag: Option<QiCutCaptionTimelineDrag>,
    pub(super) timeline_fade_drag: Option<QiCutTimelineFadeDrag>,
    pub(super) timeline_transition_drag: Option<QiCutTimelineTransitionDrag>,
    pub(super) timeline_audio_gain_drag: Option<QiCutTimelineAudioGainDrag>,
    pub(super) timeline_hover_audio_clip_id: Option<String>,
    pub(super) timeline_keyframe_drag: Option<QiCutTimelineKeyframeDrag>,
    pub(super) timeline_selected_keyframes: Vec<QiCutTimelineKeyframeSelection>,
    pub(super) timeline_asset_drop: Option<QiCutTimelineAssetDrop>,
    pub(super) timeline_track_resize: Option<QiCutTimelineTrackResize>,
    pub(super) timeline_track_reorder: Option<QiCutTimelineTrackReorder>,
    pub(super) timeline_panel_resize: Option<QiCutTimelinePanelResize>,
    pub(super) timeline_marquee: Option<super::qicut_timeline_selection::QiCutTimelineMarquee>,
    pub(super) timeline_snap_guide_us: Option<u64>,
    pub(super) timeline_scrub: Option<QiCutTimelineScrub>,
    pub(super) timeline_range_drag: Option<QiCutTimelineRangeDrag>,
    pub(super) timeline_marker_drag: Option<QiCutTimelineMarkerDrag>,
    pub(super) selected_timeline_marker_id: Option<String>,
    pub(super) selected_timeline_transition_id: Option<String>,
    pub(super) timeline_range: Option<(String, QiCutPlaybackRange)>,
    pub(super) timeline_zoom: f64,
    pub(super) timeline_snap_enabled: bool,
    pub(super) timeline_magnet_enabled: bool,
    pub(super) timeline_linkage_enabled: bool,
    pub(super) timeline_speed_mode_clip_id: Option<String>,
    pub(super) timeline_skimming_enabled: bool,
    pub(super) timeline_skim_preview_time_us: Option<u64>,
    pub(super) timeline_skim_preview: Option<(u64, QiCutPreviewFrame)>,
    timeline_skim_generation: u64,
    pub(super) timeline_skim_error: Option<String>,
    pub(super) timeline_scroll_us: u64,
    pub(super) timeline_track_scroll: usize,
    pub(super) timeline_vertical_wheel_remainder: i32,
    pub(super) timeline_horizontal_wheel_remainder: i32,
    pub(super) inspector_effect_wheel_remainder: i32,
    pub(super) inspector_effect_scroll: usize,
    pub(super) inspector_curve_effect_index: Option<usize>,
    pub(super) inspector_curve_graph_drag: Option<QiCutCurveGraphDrag>,
    pub(super) inspector_keyframe_property: Option<QiCutAnimatedProperty>,
    pub(super) inspector_keyframe_curve_editing: bool,
    pub(super) inspector_keyframe_curve_drag: Option<QiCutKeyframeCurveDrag>,
    pub(super) inspector_motion_graph_drag: Option<QiCutMotionGraphDrag>,
    pub(super) inspector_motion_graph_selection: Option<QiCutMotionGraphSelection>,
    pub(super) inspector_rgb_curve_channel: QiCutRgbCurveChannel,
    pub(super) inspector_chroma_key_parameter: QiCutChromaKeyParameter,
    pub(super) inspector_color_match_offset_mode: bool,
    pub(super) inspector_color_match_value_entry: Option<QiCutColorMatchValueEntry>,
    pub(super) inspector_color_match_value_drag: Option<QiCutColorMatchValueDrag>,
    pub(super) inspector_hue_curve_channel: QiCutHueCurveChannel,
    pub(super) inspector_color_wheel_zone: QiCutDesktopColorWheelZone,
    pub(super) inspector_color_grade_layer_id: Option<String>,
    pub(super) inspector_color_shot_scroll: usize,
    pub(super) inspector_color_shot_strip_scroll: usize,
    pub(super) preview_color_shot_strip_scroll: usize,
    pub(super) color_shot_pick: Option<(QiCutDesktopColorShotPickMode, String)>,
    pub(super) color_activity: VecDeque<QiCutColorActivityEntry>,
    pub(super) color_activity_scroll: usize,
    pub(super) color_style_scroll: usize,
    pub(super) color_style_strength_drag: Option<QiCutColorStyleStrengthDrag>,
    pub(super) color_style_hover_target: Option<(Option<String>, u8)>,
    pub(super) color_style_hover_preview: Option<QiCutPreviewFrame>,
    pub(super) color_style_hover_error: Option<String>,
    color_style_hover_generation: u64,
    pub(super) inspector_color_reference: Option<(String, String, String)>,
    pub(super) inspector_color_scope_view: QiCutDesktopColorScopeView,
    pub(super) inspector_color_scope_target: QiCutDesktopColorScopeTarget,
    pub(super) color_scope_result: Option<qicut_render::QiCutColorScopesResult>,
    pub(super) color_scope_result_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_pending_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_attempted_key: Option<QiCutDesktopColorScopeKey>,
    pub(super) color_scope_error: Option<String>,
    pub(super) inspector_blend_scroll: usize,
    pub(super) inspector_mode: QiCutDesktopInspectorMode,
    pub(super) inspector_mask_radius_target: QiCutDesktopMaskRadiusTarget,
    pub(super) playhead_us: u64,
    pub(super) playback_solo_track_ids: HashSet<String>,
    pub(super) preview: Option<QiCutPreviewFrame>,
    font_preview_session: Option<qicut_font_preview::QiCutFontPreviewSession>,
    font_preview_generation: u64,
    playback: Option<QiCutPlaybackState>,
    library_preview: Option<QiCutLibraryPreview>,
    pub(super) library_preview_asset_id: Option<String>,
    pub(super) library_preview_title: Option<String>,
    pub(super) library_preview_image: Option<QiCutPreviewFrame>,
    pub(super) library_preview_position_us: u64,
    pub(super) library_preview_duration_us: u64,
    pub(super) library_preview_is_audio: bool,
    pub(super) library_preview_is_animated: bool,
    pub(super) library_preview_is_local: bool,
    pub(super) library_preview_has_transport: bool,
    pub(super) library_preview_paused: bool,
    pub(super) library_preview_seeking: bool,
    pub(super) media_thumbnail_cache: HashMap<QiCutMediaThumbnailKey, QiCutPreviewFrame>,
    media_thumbnail_order: VecDeque<QiCutMediaThumbnailKey>,
    media_thumbnail_pending: HashSet<QiCutMediaThumbnailKey>,
    pub(super) media_thumbnail_failed: HashSet<QiCutMediaThumbnailKey>,
    pub(super) color_shot_thumbnail_cache: HashMap<QiCutColorShotThumbnailKey, QiCutPreviewFrame>,
    color_shot_thumbnail_order: VecDeque<QiCutColorShotThumbnailKey>,
    color_shot_thumbnail_pending: HashSet<QiCutColorShotThumbnailKey>,
    pub(super) color_shot_thumbnail_failed: HashSet<QiCutColorShotThumbnailKey>,
    pub(super) waveform_cache: HashMap<(PathBuf, String, String), Vec<QiCutWaveformPoint>>,
    waveform_pending: HashSet<(PathBuf, String, String, u64, u64)>,
    waveform_completed: HashSet<(PathBuf, String, String, u64, u64)>,
    pub(super) status: String,
    pub(super) busy: bool,
    last_external_sync_ms: u128,
    last_context_json: Option<String>,
    last_context_write_ms: u128,
}

fn qicut_record_project_color_activity(
    state: &mut QiCutDesktopState,
    before: &QiCutProject,
    after: &QiCutProject,
    actor: QiCutColorActivityActor,
    summary: &str,
) {
    let sequence_id = state.selected_sequence_id.clone();
    qicut_color_activity::qicut_record_color_activity(
        &mut state.color_activity,
        before,
        after,
        sequence_id.as_deref(),
        actor,
        summary,
        qicut_unix_time_ms(),
    );
    state.color_activity_scroll = 0;
}

pub(super) fn qicut_color_activity_age_label(at_ms: u128) -> String {
    qicut_color_activity::qicut_color_activity_age_label(at_ms, qicut_unix_time_ms())
}

pub(super) fn qicut_color_shots(state: &QiCutDesktopState) -> Vec<QiCutDesktopColorShot> {
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return Vec::new();
    };
    let mut shots = Vec::new();
    for track in &sequence.tracks {
        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            continue;
        }
        for clip in &track.clips {
            let Some(duration_us) = clip.timeline_duration_us().filter(|duration| *duration > 0)
            else {
                continue;
            };
            let name = match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let Some(asset) = project.assets.iter().find(|asset| asset.id == *asset_id)
                    else {
                        continue;
                    };
                    if asset.kind == QiCutAssetKind::Audio {
                        continue;
                    }
                    asset.metadata.display_name.clone().unwrap_or_else(|| {
                        Path::new(&asset.relative_path).file_stem().map_or_else(
                            || "Media".to_owned(),
                            |value| value.to_string_lossy().into_owned(),
                        )
                    })
                }
                QiCutClipSource::Composition { composition_id } => project
                    .compositions
                    .iter()
                    .find(|composition| composition.id == *composition_id)
                    .map_or_else(
                        || "Composition".to_owned(),
                        |composition| composition.name.clone(),
                    ),
            };
            let shared_layer_name = clip
                .visual
                .color_grade_layer_ids
                .first()
                .and_then(|layer_id| {
                    project
                        .color_grade_layers
                        .iter()
                        .find(|layer| layer.id == *layer_id)
                })
                .map(|layer| layer.name.clone());
            shots.push(QiCutDesktopColorShot {
                clip_id: clip.id.clone(),
                track_id: track.id.clone(),
                track_name: track.name.clone(),
                name,
                start_us: clip.start_us,
                duration_us,
                rendered_thumbnail_key: (
                    project.project_id.clone(),
                    project.revision,
                    sequence.id.clone(),
                    clip.id.clone(),
                    String::new(),
                    0,
                ),
                has_local_grade: clip.visual.color_adjust != QiCutColorAdjust::default()
                    || *clip.visual.color_wheels != QiCutColorWheels::default(),
                has_effects: !clip.visual.effects.is_empty(),
                shared_layer_name,
            });
        }
    }
    shots.sort_by_key(|shot| shot.start_us);
    shots
}

pub(super) fn qicut_color_reference_clip_id(state: &QiCutDesktopState) -> Option<&str> {
    let (project_id, sequence_id, clip_id) = state.inspector_color_reference.as_ref()?;
    let project = state.project.as_ref()?;
    if project.project_id != *project_id || Some(sequence_id) != state.selected_sequence_id.as_ref()
    {
        return None;
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| &sequence.id == sequence_id)?;
    sequence
        .tracks
        .iter()
        .filter(|track| matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay))
        .any(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
        .then_some(clip_id.as_str())
}

pub(super) fn qicut_color_shot_comparison_ids(
    state: &QiCutDesktopState,
    shots: &[QiCutDesktopColorShot],
) -> Option<(String, String)> {
    let reference_clip_id = qicut_color_reference_clip_id(state)?;
    let selected_clip_id = state
        .selected_clip_id
        .as_deref()
        .filter(|clip_id| *clip_id != reference_clip_id)
        .or_else(|| {
            state
                .selected_clip_ids
                .iter()
                .map(String::as_str)
                .find(|clip_id| *clip_id != reference_clip_id)
        })?;
    if !shots.iter().any(|shot| shot.clip_id == reference_clip_id)
        || !shots.iter().any(|shot| shot.clip_id == selected_clip_id)
    {
        return None;
    }
    Some((reference_clip_id.to_owned(), selected_clip_id.to_owned()))
}

pub(super) fn qicut_color_shot_list_top(has_comparison: bool) -> i32 {
    if has_comparison {
        QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP + QICUT_INSPECTOR_COLOR_SHOT_COMPARE_HEIGHT + 8
    } else {
        QICUT_INSPECTOR_COLOR_SHOT_LIST_TOP
    }
}

pub(super) fn qicut_color_shot_strip_visible_count(left: i32, right: i32) -> usize {
    let available = (right - left - 20 + QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP).max(1);
    let stride = QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH + QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP;
    (available / stride).max(1) as usize
}

pub(super) fn qicut_preview_color_shot_filmstrip_bounds(
    width: i32,
    height: i32,
) -> Option<(i32, i32, i32, i32)> {
    let preview_right = (width - qicut_inspector_panel_width(width)).max(400);
    let left = 232;
    let right = preview_right - 12;
    let bottom = super::qicut_timeline::qicut_timeline_top(height) - 6;
    let top = bottom - QICUT_PREVIEW_COLOR_SHOT_FILMSTRIP_HEIGHT;
    (right - left >= QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH && top >= 206 && bottom <= height)
        .then_some((left, top, right, bottom))
}

pub(super) fn qicut_preview_color_shot_strip_visible_count(width: i32, height: i32) -> usize {
    let Some((left, _, right, _)) = qicut_preview_color_shot_filmstrip_bounds(width, height) else {
        return 0;
    };
    let available = (right - left + QICUT_PREVIEW_COLOR_SHOT_CARD_GAP).max(1);
    let stride = QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH + QICUT_PREVIEW_COLOR_SHOT_CARD_GAP;
    (available / stride).clamp(1, QICUT_COLOR_SHOT_THUMBNAIL_REQUEST_BATCH as i32) as usize
}

pub(super) fn qicut_preview_color_shot_filmstrip_hit(
    state: &QiCutDesktopState,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
) -> Option<String> {
    let (left, top, right, bottom) = qicut_preview_color_shot_filmstrip_bounds(width, height)?;
    if x < left || x >= right || y < top + 18 || y >= bottom - 6 {
        return None;
    }
    let visible_count = qicut_preview_color_shot_strip_visible_count(width, height);
    let shots = qicut_color_shots(state);
    let first_shot = state
        .preview_color_shot_strip_scroll
        .min(shots.len().saturating_sub(visible_count));
    let relative_x = x - left;
    let stride = QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH + QICUT_PREVIEW_COLOR_SHOT_CARD_GAP;
    let visible_index = (relative_x / stride) as usize;
    if visible_index >= visible_count || relative_x % stride >= QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH
    {
        return None;
    }
    shots
        .get(first_shot + visible_index)
        .map(|shot| shot.clip_id.clone())
}

pub(super) fn qicut_color_shot_pick_target_at(
    state: &QiCutDesktopState,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
) -> Option<String> {
    if let Some(clip_id) = qicut_preview_color_shot_filmstrip_hit(state, width, height, x, y) {
        return Some(clip_id);
    }
    if state.inspector_mode != QiCutDesktopInspectorMode::ColorShots {
        return None;
    }
    let panel_left = (width - qicut_inspector_panel_width(width)).max(390);
    if x < panel_left || x >= width {
        return None;
    }
    let shots = qicut_color_shots(state);
    let list_top =
        qicut_color_shot_list_top(qicut_color_shot_comparison_ids(state, &shots).is_some());
    if (list_top + 3..list_top + 30).contains(&y) {
        let visible_count = qicut_color_shot_strip_visible_count(panel_left, width);
        let first_shot = state
            .inspector_color_shot_strip_scroll
            .min(shots.len().saturating_sub(visible_count));
        let relative_x = x - (panel_left + 12);
        if relative_x < 0 {
            return None;
        }
        let stride = QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH + QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP;
        let visible_index = (relative_x / stride) as usize;
        if visible_index >= visible_count
            || relative_x % stride >= QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH
        {
            return None;
        }
        return shots
            .get(first_shot + visible_index)
            .map(|shot| shot.clip_id.clone());
    }
    let rows_top = list_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT + 6;
    let timeline_top = super::qicut_timeline::qicut_timeline_top(height);
    let visible_rows =
        (timeline_top - 10 - rows_top).max(0) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT;
    if y < rows_top || visible_rows == 0 {
        return None;
    }
    let visible_index = ((y - rows_top) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT) as usize;
    if visible_index >= visible_rows as usize {
        return None;
    }
    let first_row = state
        .inspector_color_shot_scroll
        .min(shots.len().saturating_sub(visible_rows as usize));
    shots
        .get(first_row + visible_index)
        .map(|shot| shot.clip_id.clone())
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

pub(super) type QiCutMediaThumbnailKey = (String, String, u64);
pub(super) type QiCutColorShotThumbnailKey = (String, u64, String, String, String, u8);

struct QiCutMediaThumbnailJob {
    project_path: PathBuf,
    asset_id: String,
    relative_path: String,
    time_us: u64,
    store: QiCutProjectStore,
    project: Arc<QiCutProject>,
}

#[derive(Default)]
struct QiCutMediaThumbnailQueue {
    jobs: VecDeque<QiCutMediaThumbnailJob>,
    worker_running: bool,
}

struct QiCutColorShotThumbnailJob {
    project_path: PathBuf,
    key: QiCutColorShotThumbnailKey,
    track_id: String,
    store: QiCutProjectStore,
    project: Arc<QiCutProject>,
}

#[derive(Default)]
struct QiCutColorShotThumbnailQueue {
    jobs: VecDeque<QiCutColorShotThumbnailJob>,
    worker_running: bool,
}

struct QiCutLocalMediaThumbnailJob {
    project_path: PathBuf,
    generation: u64,
    item: QiCutLocalMediaIndexSearchResult,
}

#[derive(Default)]
struct QiCutLocalMediaThumbnailQueue {
    jobs: VecDeque<QiCutLocalMediaThumbnailJob>,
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

pub(super) struct QiCutCanvasGenerationRequest {
    pub(super) manifest_path: PathBuf,
    pub(super) expected_revision: u64,
    pub(super) node_id: String,
    pub(super) title: String,
    pub(super) prompt: String,
    pub(super) duration_description: Option<String>,
    pub(super) tool_name: String,
    pub(super) arguments: serde_json::Value,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutCurveChannelSelection {
    Rgb(QiCutRgbCurveChannel),
    Hue(QiCutHueCurveChannel),
}

fn qicut_color_curve_kind_for_effect(effect: &QiCutEffect) -> Option<QiCutColorCurveKind> {
    match effect {
        QiCutEffect::RgbCurves { .. } => Some(QiCutColorCurveKind::Rgb),
        QiCutEffect::HueCurves { .. } => Some(QiCutColorCurveKind::Hue),
        _ => None,
    }
}

fn qicut_color_curve_channel(channel: QiCutCurveChannelSelection) -> QiCutColorCurveChannel {
    match channel {
        QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Master) => {
            QiCutColorCurveChannel::RgbMaster
        }
        QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Red) => {
            QiCutColorCurveChannel::RgbRed
        }
        QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Green) => {
            QiCutColorCurveChannel::RgbGreen
        }
        QiCutCurveChannelSelection::Rgb(QiCutRgbCurveChannel::Blue) => {
            QiCutColorCurveChannel::RgbBlue
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueHue) => {
            QiCutColorCurveChannel::HueHue
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueSat) => {
            QiCutColorCurveChannel::HueSat
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueLum) => {
            QiCutColorCurveChannel::HueLum
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumSat) => {
            QiCutColorCurveChannel::LumSat
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatSat) => {
            QiCutColorCurveChannel::SatSat
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::LumLum) => {
            QiCutColorCurveChannel::LumLum
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::SatLum) => {
            QiCutColorCurveChannel::SatLum
        }
        QiCutCurveChannelSelection::Hue(QiCutHueCurveChannel::HueFx) => {
            QiCutColorCurveChannel::HueFx
        }
    }
}

pub(super) struct QiCutCurveGraphDrag {
    pub(super) clip_id: String,
    pub(super) clip_ids: Vec<String>,
    pub(super) shared_color_grade_layer_id: Option<String>,
    pub(super) effect_index: usize,
    pub(super) curve_ordinal_from_end: u32,
    pub(super) point_index: usize,
    pub(super) expected_revision: u64,
    pub(super) channel: QiCutCurveChannelSelection,
    pub(super) y_min: f64,
    pub(super) y_max: f64,
    pub(super) freehand_rgb: bool,
    pub(super) stroke_direction: i8,
    pub(super) stroke_points: Vec<[f64; 2]>,
    pub(super) original_effects: Vec<QiCutEffect>,
    pub(super) preview_effects: Vec<QiCutEffect>,
}

#[derive(Clone, Debug)]
pub(super) enum QiCutKeyframeCurveTarget {
    Clip {
        clip_id: String,
        keyframes: Vec<qicut_project::QiCutKeyframe>,
    },
    Layer {
        composition_id: String,
        layer_id: String,
        keyframes: Vec<qicut_project::QiCutKeyframe>,
    },
}

pub(super) struct QiCutKeyframeCurveDrag {
    pub(super) property: QiCutAnimatedProperty,
    pub(super) at_us: u64,
    pub(super) target: QiCutKeyframeCurveTarget,
    pub(super) expected_revision: u64,
    pub(super) manifest_path: PathBuf,
    pub(super) preview_curve: qicut_project::QiCutBezierCurve,
    pub(super) first_handle: bool,
    pub(super) dragged: bool,
    pub(super) plot: RECT,
}

#[derive(Clone)]
pub(super) struct QiCutColorMatchValueEntry {
    pub(super) clip_id: String,
    pub(super) effect_index: usize,
    pub(super) channel: QiCutRgbCurveChannel,
    pub(super) offset_mode: bool,
    pub(super) expected_revision: u64,
    pub(super) replace_on_input: bool,
    pub(super) buffer: String,
}

pub(super) struct QiCutColorMatchValueDrag {
    pub(super) clip_id: String,
    pub(super) effect_index: usize,
    pub(super) channel: QiCutRgbCurveChannel,
    pub(super) offset_mode: bool,
    pub(super) expected_revision: u64,
    pub(super) left: i32,
    pub(super) right: i32,
    pub(super) original_value: f64,
    pub(super) preview_value: f64,
    pub(super) original_effects: Vec<QiCutEffect>,
    pub(super) preview_effects: Vec<QiCutEffect>,
}

pub(super) struct QiCutColorStyleStrengthDrag {
    pub(super) filter_id: String,
    pub(super) original_amount: f64,
    pub(super) preview_amount: f64,
    pub(super) expected_revision: u64,
    pub(super) sequence_id: String,
    pub(super) clip_id: String,
    pub(super) layer_id: Option<String>,
    pub(super) left: i32,
    pub(super) right: i32,
}
pub(super) struct QiCutTimelineDrag {
    pub(super) clip_id: String,
    pub(super) source_track_id: String,
    pub(super) preview_track_id: Option<String>,
    pub(super) move_targets: Vec<QiCutClipMoveTarget>,
    preview_move_starts: HashMap<String, u64>,
    pub(super) preview_move_tracks: HashMap<String, QiCutTimelineRiderTrackPreview>,
    trim_targets: Vec<QiCutTimelineTrimTarget>,
    moving_clip_ids: BTreeSet<String>,
    preview_start_us: Option<u64>,
    preview_trim_delta_us: Option<i64>,
    preview_playback_rate: Option<QiCutRational>,
    source_duration_us: u64,
    kind: QiCutTimelineDragKind,
    start_x: i32,
    original_start_us: u64,
    pointer_us_at_start: u64,
    playback_rate: QiCutRational,
    timeline_duration_us: u64,
    timeline_width_px: f64,
    snap_enabled: bool,
    snap_tolerance_us: u64,
    magnet_enabled: bool,
    linkage_enabled: bool,
}

pub(super) struct QiCutCaptionTimelineDrag {
    sequence_id: String,
    track_id: String,
    cue: QiCutCaptionCue,
    kind: QiCutCaptionTimelineDragKind,
    expected_revision: u64,
    start_x: i32,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
    snap_enabled: bool,
    snap_tolerance_us: u64,
    snap_candidates: Vec<u64>,
    preview_start_us: u64,
    preview_end_us: u64,
    dragged: bool,
}

#[derive(Clone, Copy)]
pub(super) enum QiCutCaptionTimelineDragKind {
    Move,
    TrimStart,
    TrimEnd,
}

pub(super) struct QiCutCaptionTimelineDragStart {
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) caption_id: String,
    pub(super) kind: QiCutCaptionTimelineDragKind,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) frame_rate: QiCutRational,
}

#[derive(Clone)]
struct QiCutTimelineTrimTarget {
    clip_id: String,
    start_us: u64,
    source_in_us: u64,
    source_out_us: u64,
    source_limit_us: Option<u64>,
    playback_rate: QiCutRational,
}

#[derive(Clone)]
pub(super) struct QiCutTimelineTrackResize {
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) start_y: i32,
    pub(super) original_height_px: u16,
    pub(super) current_height_px: u16,
    minimum_height_px: u16,
}

#[derive(Clone)]
pub(super) struct QiCutTimelineTrackReorder {
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) insertion_index: Option<usize>,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) dragged: bool,
}

#[derive(Clone)]
pub(super) struct QiCutTimelineAssetDrop {
    pub(super) asset_id: String,
    pub(super) sequence_id: String,
    pub(super) preview: Option<QiCutTimelineAssetDropPreview>,
    start_x: i32,
    start_y: i32,
    pub(super) dragged: bool,
}

#[derive(Clone)]
pub(super) struct QiCutTimelineAssetDropPreview {
    pub(super) track_id: String,
    pub(super) start_us: u64,
    pub(super) duration_us: u64,
    pub(super) magnet: bool,
    pub(super) linkage: bool,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutTimelinePanelResize {
    pub(super) start_y: i32,
    pub(super) original_height_px: i32,
    pub(super) current_height_px: i32,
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
    Slip,
    TrimStart,
    TrimEnd,
    SpeedStart,
    SpeedEnd,
}

pub(super) struct QiCutTimelineDragStart {
    pub(super) clip_id: String,
    pub(super) additive_selection: bool,
    pub(super) start_us: u64,
    pub(super) playback_rate: QiCutRational,
    pub(super) source_duration_us: u64,
    pub(super) kind: QiCutTimelineDragKind,
    pub(super) start_x: i32,
    pub(super) pointer_us_at_start: u64,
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

pub(super) struct QiCutTimelineKeyframeDrag {
    sequence_id: String,
    anchor_track_id: String,
    anchor_clip_id: String,
    property: QiCutAnimatedProperty,
    original_at_us: u64,
    preview_at_us: u64,
    selected_keys: Vec<QiCutTimelineKeyframeSelection>,
    original_playhead_us: u64,
    anchor_clip_start_us: u64,
    anchor_clip_duration_us: u64,
    anchor_animation_start_us: u64,
    delta_min_us: i128,
    delta_max_us: i128,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
    start_x: i32,
    dragged: bool,
    expected_revision: u64,
    manifest_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QiCutTimelineKeyframeSelection {
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) clip_id: String,
    pub(super) property: QiCutAnimatedProperty,
    pub(super) at_us: u64,
}

pub(super) struct QiCutTimelineFadeDrag {
    sequence_id: String,
    track_id: String,
    clip_id: String,
    channel: QiCutDesktopFadeChannel,
    edge: QiCutDesktopFadeEdge,
    original_duration_us: u64,
    preview_duration_us: u64,
    opposite_duration_us: u64,
    clip_start_us: u64,
    clip_duration_us: u64,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
    start_x: i32,
    dragged: bool,
    expected_revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QiCutTimelineTransitionResizeHandle {
    Start,
    End,
}

pub(super) struct QiCutTimelineTransitionDrag {
    transition_id: String,
    sequence_id: String,
    anchor_us: u64,
    resize_mode: super::qicut_timeline::QiCutTimelineTransitionResizeMode,
    handle: QiCutTimelineTransitionResizeHandle,
    original_duration_us: u64,
    preview_duration_us: u64,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
    start_x: i32,
    dragged: bool,
    expected_revision: u64,
}

pub(super) struct QiCutTimelineTransitionDragStart {
    pub(super) transition_id: String,
    pub(super) anchor_us: u64,
    pub(super) resize_mode: super::qicut_timeline::QiCutTimelineTransitionResizeMode,
    pub(super) handle: QiCutTimelineTransitionResizeHandle,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) frame_rate: QiCutRational,
}

pub(super) struct QiCutTimelineAudioGainDrag {
    sequence_id: String,
    track_id: String,
    clip_id: String,
    original_gain: f64,
    preview_gain: f64,
    area_top_y: i32,
    area_height_px: i32,
    line_y: i32,
    start_cursor_y: i32,
    dragged: bool,
    expected_revision: u64,
}

pub(super) struct QiCutTimelineAudioGainDragStart {
    pub(super) track_id: String,
    pub(super) clip_id: String,
    pub(super) cursor_y: i32,
    pub(super) area_top_y: i32,
    pub(super) area_height_px: i32,
}

#[derive(Clone, Copy)]
pub(super) struct QiCutTimelineFadePreview {
    pub(super) channel: QiCutDesktopFadeChannel,
    pub(super) edge: QiCutDesktopFadeEdge,
    pub(super) duration_us: u64,
    pub(super) opposite_duration_us: u64,
}

pub(super) struct QiCutTimelineFadeDragStart {
    pub(super) track_id: String,
    pub(super) clip_id: String,
    pub(super) channel: QiCutDesktopFadeChannel,
    pub(super) edge: QiCutDesktopFadeEdge,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) frame_rate: QiCutRational,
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

pub(super) struct QiCutTimelineMarkerDrag {
    pub(super) sequence_id: String,
    pub(super) marker_id: String,
    original_anchor: QiCutTimelineMarkerAnchor,
    pub(super) original_time_us: u64,
    pub(super) current_time_us: u64,
    start_x: i32,
    dragged: bool,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    frame_rate: QiCutRational,
}

pub(super) struct QiCutTimelineMarkerDragStart {
    pub(super) sequence_id: String,
    pub(super) marker_id: String,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) frame_rate: QiCutRational,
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

pub(super) struct QiCutTimelineKeyframeDragStart {
    pub(super) track_id: String,
    pub(super) clip_id: String,
    pub(super) property: QiCutAnimatedProperty,
    pub(super) at_us: u64,
    pub(super) cursor_x: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) frame_rate: QiCutRational,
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
    Collapsed,
}

#[derive(Clone)]
pub(super) struct QiCutPreviewFrame {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra_pixels: Vec<u8>,
    pub(super) rendered_at_us: Option<u64>,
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
            timeline_magnet_enabled: qicut_timeline_magnet_preference(),
            timeline_linkage_enabled: qicut_timeline_linkage_preference(),
            status: "Create a project or open a QiCut.project.json file.".to_owned(),
            ..QiCutDesktopState::default()
        });
    };
    qicut_open_project_state(path)
}

pub(super) fn qicut_lock_state() -> Option<MutexGuard<'static, QiCutDesktopState>> {
    QICUT_STATE.get()?.lock().ok()
}

pub(super) fn qicut_agent_project_context() -> Result<(PathBuf, String), String> {
    let state =
        qicut_lock_state().ok_or_else(|| "QiCut project state is unavailable".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "Save or open a QiCut project before using the AI workspace".to_owned())?;
    let project_id = state
        .project
        .as_ref()
        .map(|project| project.project_id.clone())
        .filter(|project_id| !project_id.trim().is_empty())
        .ok_or_else(|| "The open QiCut project has no stable project ID".to_owned())?;
    Ok((manifest_path, project_id))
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
    state
        .selected_asset_ids
        .retain(|id| project.assets.iter().any(|asset| &asset.id == id));
    if state
        .selected_asset_id
        .as_ref()
        .is_none_or(|id| !state.selected_asset_ids.contains(id))
    {
        state.selected_asset_id = state.selected_asset_ids.last().cloned();
    }
    if state
        .media_selection_anchor_asset_id
        .as_ref()
        .is_some_and(|id| !project.assets.iter().any(|asset| &asset.id == id))
    {
        state.media_selection_anchor_asset_id = state.selected_asset_id.clone();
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
    state.timeline_track_resize = None;
    state.timeline_track_reorder = None;
    state.timeline_asset_drop = None;
    state.timeline_snap_guide_us = None;
    qicut_clear_timeline_skim_preview_locked(&mut state);
    if let Some(previous) = state.project.clone() {
        qicut_record_project_color_activity(
            &mut state,
            &previous,
            &project,
            QiCutColorActivityActor::External,
            "Updated from an external project client",
        );
    }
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
                "metadata": asset.metadata,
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

pub(super) fn qicut_selected_clip_asset_replacement_available() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    if state.selected_clip_ids.len() > 1 || state.selected_asset_ids.len() > 1 {
        return false;
    }
    let Some(clip_id) = state.selected_clip_id.as_deref() else {
        return false;
    };
    let Some(asset_id) = state
        .selected_asset_id
        .as_deref()
        .or_else(|| state.selected_asset_ids.last().map(String::as_str))
    else {
        return false;
    };
    state
        .project
        .as_ref()
        .is_some_and(|project| qicut_clip_asset_replacement_available(project, clip_id, asset_id))
}

pub(super) fn qicut_replace_selected_clip_with_selected_asset() -> Result<(), String> {
    let (clip_id, asset_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.selected_clip_ids.len() > 1 {
            return Err("Select a single timeline clip to replace its media".to_owned());
        }
        if state.selected_asset_ids.len() > 1 {
            return Err("Select a single media asset to replace the clip".to_owned());
        }
        let clip_id = state
            .selected_clip_id
            .clone()
            .ok_or_else(|| "Select a timeline clip first".to_owned())?;
        let asset_id = state
            .selected_asset_id
            .clone()
            .or_else(|| state.selected_asset_ids.last().cloned())
            .ok_or_else(|| "Select a media asset in the media bin first".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if !qicut_clip_asset_replacement_available(project, &clip_id, &asset_id) {
            return Err(
                "The selected media cannot replace this clip on its current track".to_owned(),
            );
        }
        (clip_id, asset_id)
    };
    qicut_apply_command(
        QiCutEditCommand::ReplaceClipAsset { clip_id, asset_id },
        "Replaced clip media source".to_owned(),
    )
}

pub(super) fn qicut_selected_media_asset_kind() -> Option<QiCutAssetKind> {
    let state = qicut_lock_state()?;
    let asset_id = state
        .selected_asset_id
        .as_ref()
        .or_else(|| state.selected_asset_ids.last())?;
    state
        .project
        .as_ref()?
        .assets
        .iter()
        .find(|asset| &asset.id == asset_id)
        .map(|asset| asset.kind)
}

pub(super) fn qicut_spawn_background_cutout(
    hwnd: HWND,
    target: super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget,
) -> Result<(), String> {
    let (store, project, source_asset, manifest_path) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current media operation to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let project = store.snapshot().map_err(|error| error.to_string())?;
        let asset_id = state
            .selected_asset_id
            .as_ref()
            .or_else(|| state.selected_asset_ids.last())
            .ok_or_else(|| "Select an image or video asset in the media bin".to_owned())?;
        let source_asset = project
            .assets
            .iter()
            .find(|asset| &asset.id == asset_id)
            .cloned()
            .ok_or_else(|| {
                "The selected asset is no longer registered in this project".to_owned()
            })?;
        let manifest_path = state
            .manifest_path
            .clone()
            .ok_or_else(|| "The active project path is unavailable".to_owned())?;
        (store, project, source_asset, manifest_path)
    };
    let expected_kind = match target {
        super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::StillImage => {
            QiCutAssetKind::Image
        }
        super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoFast
        | super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoPortrait
        | super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoSubject
        | super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoChromaKey
        | super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoVitMatte => {
            QiCutAssetKind::Video
        }
    };
    if source_asset.kind != expected_kind {
        return Err(match expected_kind {
            QiCutAssetKind::Image => {
                "Select an image asset for image background removal".to_owned()
            }
            QiCutAssetKind::Video => "Select a video asset for video background removal".to_owned(),
            _ => "The selected asset kind is unsupported".to_owned(),
        });
    }

    qicut_mark_busy("Removing background locally…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = super::qicut_vision_tools::qicut_create_background_cutout(
            &store,
            &project,
            &source_asset,
            target,
        )
        .map(|cutout| QiCutUiOperationResult {
            status: cutout.status,
            project: Some(cutout.project),
            selected_track_id: None,
            selected_clip_id: None,
            playhead_us: None,
            preview: None,
        });
        qicut_finish_operation_for_manifest(hwnd_token as HWND, Some(&manifest_path), result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_video_cutout_preview(
    hwnd: HWND,
    target: super::qicut_vision_tools::QiCutDesktopVisionCutoutTarget,
) -> Result<(), String> {
    let (store, project, source_asset, manifest_path, time_us) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current media operation to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let project = store.snapshot().map_err(|error| error.to_string())?;
        let asset_id = state
            .selected_asset_id
            .as_ref()
            .or_else(|| state.selected_asset_ids.last())
            .ok_or_else(|| "Select a video asset in the media bin".to_owned())?;
        let source_asset = project
            .assets
            .iter()
            .find(|asset| &asset.id == asset_id)
            .cloned()
            .ok_or_else(|| {
                "The selected asset is no longer registered in this project".to_owned()
            })?;
        if source_asset.kind != QiCutAssetKind::Video {
            return Err("Select a video asset for cutout preview".to_owned());
        }
        let manifest_path = state
            .manifest_path
            .clone()
            .ok_or_else(|| "The active project path is unavailable".to_owned())?;
        let time_us = qicut_video_cutout_source_time_us(
            &project,
            state.selected_sequence_id.as_deref(),
            &source_asset.id,
            state.selected_clip_id.as_deref(),
            state.playhead_us,
        );
        (store, project, source_asset, manifest_path, time_us)
    };

    qicut_mark_busy("Preparing local video cutout preview…")?;
    let hwnd_token = hwnd as usize;
    let spawn_result = thread::Builder::new()
        .name("qicut-video-cutout-preview".to_owned())
        .spawn(move || {
            let result = super::qicut_vision_tools::qicut_preview_background_cutout(
                &store,
                &project,
                &source_asset,
                target,
                time_us,
            )
            .map(|preview| QiCutUiOperationResult {
                status: preview.status,
                project: None,
                selected_track_id: None,
                selected_clip_id: None,
                playhead_us: None,
                preview: Some(preview.preview),
            });
            qicut_finish_operation_for_manifest(hwnd_token as HWND, Some(&manifest_path), result);
        });
    if let Err(error) = spawn_result {
        if let Some(mut state) = qicut_lock_state() {
            state.busy = false;
            state.status = format!("Could not start the cutout preview worker: {error}");
        }
        return Err(format!(
            "Could not start the cutout preview worker: {error}"
        ));
    }
    Ok(())
}

fn qicut_video_cutout_source_time_us(
    project: &QiCutProject,
    sequence_id: Option<&str>,
    asset_id: &str,
    selected_clip_id: Option<&str>,
    playhead_us: u64,
) -> u64 {
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(sequence.id.as_str()) == sequence_id)
    else {
        return 0;
    };
    let mut fallback_time_us = None;
    for track in &sequence.tracks {
        if !track.enabled {
            continue;
        }
        for clip in &track.clips {
            if !clip.enabled
                || !matches!(
                    &clip.source,
                    QiCutClipSource::Asset { asset_id: clip_asset_id }
                        if clip_asset_id == asset_id
                )
            {
                continue;
            }
            let Some(timeline_duration_us) = clip.timeline_duration_us() else {
                continue;
            };
            let Some(timeline_end_us) = clip.start_us.checked_add(timeline_duration_us) else {
                continue;
            };
            if !(clip.start_us..timeline_end_us).contains(&playhead_us) {
                continue;
            }
            let timeline_offset_us = playhead_us - clip.start_us;
            let source_offset_us = u128::from(timeline_offset_us)
                * u128::from(clip.playback_rate.numerator)
                / u128::from(clip.playback_rate.denominator);
            let source_time_us = u128::from(clip.source_in_us) + source_offset_us;
            let source_time_us = u64::try_from(source_time_us)
                .unwrap_or(clip.source_out_us.saturating_sub(1))
                .min(clip.source_out_us.saturating_sub(1));
            if selected_clip_id == Some(clip.id.as_str()) {
                return source_time_us;
            }
            fallback_time_us.get_or_insert(source_time_us);
        }
    }
    fallback_time_us.unwrap_or(0)
}
pub(super) fn qicut_publish_local_media_results(
    hwnd: HWND,
    items: Vec<QiCutLocalMediaIndexSearchResult>,
) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    state.local_media_grid_generation = state.local_media_grid_generation.wrapping_add(1);
    state.local_media_grid_items = items;
    state.local_media_grid_active = true;
    state.local_media_grid_scroll = 0;
    state.local_media_grid_thumbnail_cache.clear();
    state.local_media_grid_thumbnail_order.clear();
    state.local_media_grid_thumbnail_pending.clear();
    state.local_media_grid_thumbnail_failed.clear();
    drop(state);
    unsafe {
        PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
    }
}

pub(super) fn qicut_clear_local_media_results(hwnd: HWND) {
    if let Some(mut state) = qicut_lock_state() {
        state.local_media_grid_generation = state.local_media_grid_generation.wrapping_add(1);
        state.local_media_grid_items.clear();
        state.local_media_grid_active = false;
        state.local_media_grid_scroll = 0;
        state.local_media_grid_thumbnail_cache.clear();
        state.local_media_grid_thumbnail_order.clear();
        state.local_media_grid_thumbnail_pending.clear();
        state.local_media_grid_thumbnail_failed.clear();
    }
    unsafe {
        PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
    }
}

pub(super) fn qicut_scroll_local_media_grid(steps: i32, visible_rows: usize) {
    if let Some(mut state) = qicut_lock_state()
        && state.local_media_grid_active
    {
        let row_count = state
            .local_media_grid_items
            .len()
            .div_ceil(super::QICUT_LOCAL_MEDIA_GRID_COLUMNS);
        let max_scroll = row_count.saturating_sub(visible_rows.max(1));
        state.local_media_grid_scroll = state
            .local_media_grid_scroll
            .saturating_add_signed(steps as isize)
            .min(max_scroll);
    }
}

pub(super) fn qicut_request_local_media_grid_thumbnails(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let list_bottom = {
        let canvas_open = qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
        if canvas_open {
            client.bottom - super::QICUT_MEDIA_BOTTOM_RESERVE
        } else {
            super::qicut_timeline::qicut_timeline_top(client.bottom)
                - super::QICUT_MEDIA_BOTTOM_RESERVE
        }
    };
    let visible_rows = ((list_bottom - super::QICUT_LOCAL_MEDIA_GRID_TOP).max(0)
        / super::QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT) as usize;
    if visible_rows == 0 {
        return;
    }
    let (project_path, generation, mut jobs) = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        if !state.local_media_grid_active {
            return;
        }
        let Some(project_path) = state.manifest_path.clone() else {
            return;
        };
        let start = state
            .local_media_grid_scroll
            .saturating_mul(super::QICUT_LOCAL_MEDIA_GRID_COLUMNS);
        let visible_count = visible_rows.saturating_mul(super::QICUT_LOCAL_MEDIA_GRID_COLUMNS);
        let mut jobs = Vec::new();
        let visible_items = state
            .local_media_grid_items
            .iter()
            .skip(start)
            .take(visible_count)
            .cloned()
            .collect::<Vec<_>>();
        for item in visible_items {
            if item.stale || item.kind == QiCutAssetKind::Audio {
                continue;
            }
            let path = item.path.clone();
            if state.local_media_grid_thumbnail_cache.contains_key(&path)
                || state.local_media_grid_thumbnail_pending.contains(&path)
                || state.local_media_grid_thumbnail_failed.contains(&path)
            {
                continue;
            }
            state.local_media_grid_thumbnail_pending.insert(path);
            jobs.push(QiCutLocalMediaThumbnailJob {
                project_path: project_path.clone(),
                generation: state.local_media_grid_generation,
                item,
            });
        }
        (project_path, state.local_media_grid_generation, jobs)
    };
    if jobs.is_empty() {
        return;
    }

    let mut dropped = Vec::new();
    let start_worker = {
        let queue = QICUT_LOCAL_MEDIA_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutLocalMediaThumbnailQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            if let Some(mut state) = qicut_lock_state() {
                for job in &jobs {
                    state
                        .local_media_grid_thumbnail_pending
                        .remove(&job.item.path);
                }
            }
            return;
        };
        queue
            .jobs
            .retain(|job| job.project_path == project_path && job.generation == generation);
        let room = QICUT_LOCAL_MEDIA_THUMBNAIL_QUEUE_LIMIT.saturating_sub(queue.jobs.len());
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
                .local_media_grid_thumbnail_pending
                .remove(&job.item.path);
        }
    }
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_local_media_thumbnail_worker(hwnd_token));
    }
}

pub(super) fn qicut_request_color_shot_thumbnails(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let active_path = qicut_lock_state().and_then(|state| {
        (!qicut_color_desk_mode(state.inspector_mode))
            .then(|| state.manifest_path.clone())
            .flatten()
    });
    if let Some(project_path) = active_path {
        qicut_discard_color_shot_thumbnail_jobs(&project_path);
        return;
    }
    let (project_path, mut jobs, desired_keys, styles_visible) = {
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
        let project = Arc::new(project.clone());
        let shots = qicut_color_shots(&state);
        let styles_visible = state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles;
        let inspector_shots_visible = state.inspector_mode == QiCutDesktopInspectorMode::ColorShots;
        let comparison_ids = inspector_shots_visible
            .then(|| qicut_color_shot_comparison_ids(&state, &shots))
            .flatten();
        let list_top = qicut_color_shot_list_top(comparison_ids.is_some());
        let panel_left = (client.right - qicut_inspector_panel_width(client.right)).max(390);
        let strip_visible_count = if inspector_shots_visible {
            qicut_color_shot_strip_visible_count(panel_left, client.right)
        } else {
            0
        };
        let strip_first_shot = state
            .inspector_color_shot_strip_scroll
            .min(shots.len().saturating_sub(strip_visible_count));
        state.inspector_color_shot_strip_scroll = strip_first_shot;
        let strip_shots = shots
            .iter()
            .skip(strip_first_shot)
            .take(strip_visible_count)
            .collect::<Vec<_>>();
        let rows_top = list_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT + 6;
        let timeline_top = super::qicut_timeline::qicut_timeline_top(client.bottom);
        let visible_rows = if inspector_shots_visible {
            (timeline_top - 10 - rows_top).max(0) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT
        } else {
            0
        };
        let first_row = state
            .inspector_color_shot_scroll
            .min(shots.len().saturating_sub(visible_rows as usize));
        state.inspector_color_shot_scroll = first_row;
        let row_shots = shots
            .iter()
            .skip(first_row)
            .take(visible_rows as usize)
            .collect::<Vec<_>>();
        let preview_strip_visible_count =
            qicut_preview_color_shot_strip_visible_count(client.right, client.bottom);
        let preview_strip_first_shot = state
            .preview_color_shot_strip_scroll
            .min(shots.len().saturating_sub(preview_strip_visible_count));
        state.preview_color_shot_strip_scroll = preview_strip_first_shot;
        let preview_strip_shots = shots
            .iter()
            .skip(preview_strip_first_shot)
            .take(preview_strip_visible_count)
            .collect::<Vec<_>>();
        let mut requested_shots =
            Vec::with_capacity(strip_shots.len() + row_shots.len() + preview_strip_shots.len() + 2);
        if let Some((reference_clip_id, selected_clip_id)) = comparison_ids {
            requested_shots.extend(
                [reference_clip_id, selected_clip_id]
                    .iter()
                    .filter_map(|clip_id| shots.iter().find(|shot| shot.clip_id == **clip_id)),
            );
        }
        requested_shots.extend(strip_shots);
        requested_shots.extend(row_shots);
        requested_shots.extend(preview_strip_shots);
        let mut seen_keys = HashSet::new();
        requested_shots.retain(|shot| seen_keys.insert(shot.rendered_thumbnail_key.clone()));
        let desired_keys = requested_shots
            .iter()
            .map(|shot| shot.rendered_thumbnail_key.clone())
            .collect::<HashSet<_>>();
        let mut jobs = Vec::new();
        for shot in requested_shots {
            let key = shot.rendered_thumbnail_key.clone();
            if state.color_shot_thumbnail_cache.contains_key(&key)
                || state.color_shot_thumbnail_pending.contains(&key)
                || state.color_shot_thumbnail_failed.contains(&key)
            {
                continue;
            }
            if jobs.len() >= QICUT_COLOR_SHOT_THUMBNAIL_REQUEST_BATCH {
                break;
            }
            state.color_shot_thumbnail_pending.insert(key.clone());
            jobs.push(QiCutColorShotThumbnailJob {
                project_path: project_path.clone(),
                key,
                track_id: shot.track_id.clone(),
                store: store.clone(),
                project: Arc::clone(&project),
            });
        }
        (project_path, jobs, desired_keys, styles_visible)
    };

    let mut dropped = Vec::new();
    let mut stale_keys = Vec::new();
    let start_worker = {
        let queue = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutColorShotThumbnailQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            if let Some(mut state) = qicut_lock_state() {
                for job in &jobs {
                    state.color_shot_thumbnail_pending.remove(&job.key);
                }
            }
            return;
        };
        queue.jobs.retain(|job| {
            let keep = job.project_path == project_path
                && (desired_keys.contains(&job.key) || (styles_visible && job.key.5 > 0));
            if !keep && job.project_path == project_path {
                stale_keys.push(job.key.clone());
            }
            keep
        });
        let room = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE_LIMIT.saturating_sub(queue.jobs.len());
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
    if (!dropped.is_empty() || !stale_keys.is_empty())
        && let Some(mut state) = qicut_lock_state()
        && state.manifest_path.as_ref() == Some(&project_path)
    {
        for job in dropped {
            state.color_shot_thumbnail_pending.remove(&job.key);
        }
        for key in stale_keys {
            state.color_shot_thumbnail_pending.remove(&key);
        }
    }
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_color_shot_thumbnail_worker(hwnd_token));
    }
    qicut_request_color_style_thumbnails(hwnd);
}

fn qicut_discard_color_shot_thumbnail_jobs(project_path: &Path) {
    let queue = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE
        .get_or_init(|| Mutex::new(QiCutColorShotThumbnailQueue::default()));
    let Ok(mut queue) = queue.lock() else {
        return;
    };
    let mut discarded_keys = Vec::new();
    queue.jobs.retain(|job| {
        let keep = job.project_path.as_path() != project_path;
        if !keep {
            discarded_keys.push(job.key.clone());
        }
        keep
    });
    drop(queue);
    if !discarded_keys.is_empty()
        && let Some(mut state) = qicut_lock_state()
        && state.manifest_path.as_deref() == Some(project_path)
    {
        for key in discarded_keys {
            state.color_shot_thumbnail_pending.remove(&key);
        }
    }
}

pub(super) fn qicut_request_media_thumbnails(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (project_path, mut jobs, desired_keys) = {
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
        let mut candidates =
            super::qicut_timeline::qicut_timeline_thumbnail_candidates(&state, &client);
        let mut seen_thumbnails = candidates.iter().cloned().collect::<HashSet<_>>();
        let media_panel_bottom = if state.canvas_panel_open {
            client.bottom
        } else {
            super::qicut_timeline::qicut_timeline_top(client.bottom)
        };
        let media_list_bottom = media_panel_bottom - super::QICUT_MEDIA_BOTTOM_RESERVE;
        if !state.local_media_grid_active {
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
                    let key = (asset.id.clone(), asset.relative_path.clone(), 0);
                    if seen_thumbnails.insert(key.clone()) {
                        candidates.push(key);
                    }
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
                right: (client.right - qicut_inspector_panel_width(client.right)).max(400),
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
                let key = (asset.id.clone(), asset.relative_path.clone(), 0);
                if seen_thumbnails.insert(key.clone()) {
                    candidates.push(key);
                }
            }
        }
        let desired_keys = candidates.iter().cloned().collect::<HashSet<_>>();
        let candidates = candidates
            .into_iter()
            .filter(|key| {
                !state.media_thumbnail_cache.contains_key(key)
                    && !state.media_thumbnail_pending.contains(key)
                    && !state.media_thumbnail_failed.contains(key)
            })
            .take(QICUT_MEDIA_THUMBNAIL_REQUEST_BATCH)
            .collect::<Vec<_>>();
        let project = Arc::new(project.clone());
        let jobs = candidates
            .into_iter()
            .map(|(asset_id, relative_path, time_us)| {
                state.media_thumbnail_pending.insert((
                    asset_id.clone(),
                    relative_path.clone(),
                    time_us,
                ));
                QiCutMediaThumbnailJob {
                    project_path: project_path.clone(),
                    asset_id,
                    relative_path,
                    time_us,
                    store: store.clone(),
                    project: Arc::clone(&project),
                }
            })
            .collect::<Vec<_>>();
        (project_path, jobs, desired_keys)
    };

    let mut dropped = Vec::new();
    let mut stale_keys = Vec::new();
    let start_worker = {
        let queue = QICUT_MEDIA_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutMediaThumbnailQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            if let Some(mut state) = qicut_lock_state() {
                for job in &jobs {
                    state.media_thumbnail_pending.remove(&(
                        job.asset_id.clone(),
                        job.relative_path.clone(),
                        job.time_us,
                    ));
                }
            }
            return;
        };
        queue.jobs.retain(|job| {
            let key = (job.asset_id.clone(), job.relative_path.clone(), job.time_us);
            let keep = job.project_path == project_path && desired_keys.contains(&key);
            if !keep && job.project_path == project_path {
                stale_keys.push(key);
            }
            keep
        });
        let room = QICUT_MEDIA_THUMBNAIL_QUEUE_LIMIT.saturating_sub(queue.jobs.len());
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
    if (!dropped.is_empty() || !stale_keys.is_empty())
        && let Some(mut state) = qicut_lock_state()
        && state.manifest_path.as_ref() == Some(&project_path)
    {
        for job in dropped {
            state
                .media_thumbnail_pending
                .remove(&(job.asset_id, job.relative_path, job.time_us));
        }
        for key in stale_keys {
            state.media_thumbnail_pending.remove(&key);
        }
    }
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_media_thumbnail_worker(hwnd_token));
    }
}

pub(super) fn qicut_update_media_search(search: String) {
    let search: String = search.chars().take(256).collect();
    if let Some(mut state) = qicut_lock_state() {
        state.media_search = search;
        state.media_asset_scroll = 0;
        let filter = state.media_search.trim().to_lowercase();
        let visible_ids = state
            .project
            .as_ref()
            .map(|project| {
                project
                    .assets
                    .iter()
                    .filter(|asset| qicut_asset_matches_search(asset, &filter))
                    .map(|asset| asset.id.clone())
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default();
        state
            .selected_asset_ids
            .retain(|asset_id| visible_ids.contains(asset_id));
        if state.selected_asset_id.as_ref().is_none_or(|asset_id| {
            !visible_ids.contains(asset_id) || !state.selected_asset_ids.contains(asset_id)
        }) {
            state.selected_asset_id = state.selected_asset_ids.last().cloned();
        }
        if state
            .media_selection_anchor_asset_id
            .as_ref()
            .is_some_and(|anchor_id| !visible_ids.contains(anchor_id))
        {
            state.media_selection_anchor_asset_id = state.selected_asset_id.clone();
        }
    }
}

pub(super) fn qicut_select_media_asset(asset_id: String, control: bool, shift: bool) {
    if let Some(mut state) = qicut_lock_state() {
        let filter = state.media_search.trim().to_lowercase();
        let visible_ids = state
            .project
            .as_ref()
            .map(|project| {
                project
                    .assets
                    .iter()
                    .filter(|asset| qicut_asset_matches_search(asset, &filter))
                    .map(|asset| asset.id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let Some(clicked_index) = visible_ids.iter().position(|id| id == &asset_id) else {
            return;
        };
        if shift {
            let anchor_id = state
                .media_selection_anchor_asset_id
                .as_ref()
                .or(state.selected_asset_id.as_ref());
            let anchor_index =
                anchor_id.and_then(|id| visible_ids.iter().position(|item| item == id));
            if let Some(anchor_index) = anchor_index {
                let start = anchor_index.min(clicked_index);
                let end = anchor_index.max(clicked_index);
                let range = &visible_ids[start..=end];
                let mut next = if control {
                    state.selected_asset_ids.clone()
                } else {
                    Vec::new()
                };
                for id in range {
                    if !next.contains(id) {
                        next.push(id.clone());
                    }
                }
                if next.len() > QICUT_DESKTOP_ASSET_SELECTION_LIMIT {
                    state.status = format!(
                        "Select at most {QICUT_DESKTOP_ASSET_SELECTION_LIMIT} assets for one batch operation"
                    );
                    return;
                }
                state.selected_asset_ids = next;
                state.selected_asset_id = Some(asset_id);
            } else {
                state.selected_asset_ids = vec![asset_id.clone()];
                state.selected_asset_id = Some(asset_id.clone());
                state.media_selection_anchor_asset_id = Some(asset_id);
            }
        } else if control {
            if let Some(index) = state
                .selected_asset_ids
                .iter()
                .position(|selected_id| selected_id == &asset_id)
            {
                state.selected_asset_ids.remove(index);
                if state.selected_asset_id.as_deref() == Some(&asset_id) {
                    state.selected_asset_id = state.selected_asset_ids.last().cloned();
                }
            } else if state.selected_asset_ids.len() < QICUT_DESKTOP_ASSET_SELECTION_LIMIT {
                state.selected_asset_ids.push(asset_id.clone());
                state.selected_asset_id = Some(asset_id.clone());
            } else {
                state.status = format!(
                    "Select at most {QICUT_DESKTOP_ASSET_SELECTION_LIMIT} assets for one batch operation"
                );
                return;
            }
            state.media_selection_anchor_asset_id = Some(asset_id);
        } else {
            state.selected_asset_ids = vec![asset_id.clone()];
            state.selected_asset_id = Some(asset_id.clone());
            state.media_selection_anchor_asset_id = Some(asset_id);
        }
    }
}

pub(super) fn qicut_selected_asset_link_labels() -> Vec<(String, String)> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let selected_ids = if state.selected_asset_ids.is_empty() {
        state.selected_asset_id.iter().cloned().collect::<Vec<_>>()
    } else {
        state.selected_asset_ids.clone()
    };
    selected_ids
        .iter()
        .filter_map(|asset_id| {
            let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
            let name = asset.metadata.display_name.clone().unwrap_or_else(|| {
                asset
                    .linked_source_path
                    .as_deref()
                    .and_then(|path| Path::new(path).file_name())
                    .or_else(|| Path::new(&asset.relative_path).file_name())
                    .map_or_else(
                        || asset.relative_path.clone(),
                        |name| name.to_string_lossy().into_owned(),
                    )
            });
            Some((asset.id.clone(), name))
        })
        .collect()
}

pub(super) fn qicut_selected_asset_display_name() -> Option<String> {
    let state = qicut_lock_state()?;
    if !state.selected_asset_ids.is_empty() && state.selected_asset_ids.len() != 1 {
        return None;
    }
    let asset_id = state.selected_asset_id.as_ref()?;
    let asset = state
        .project
        .as_ref()?
        .assets
        .iter()
        .find(|asset| &asset.id == asset_id)?;
    Some(asset.metadata.display_name.clone().unwrap_or_else(|| {
        asset
            .linked_source_path
            .as_deref()
            .and_then(|path| Path::new(path).file_name())
            .or_else(|| Path::new(&asset.relative_path).file_name())
            .map_or_else(
                || asset.relative_path.clone(),
                |name| name.to_string_lossy().into_owned(),
            )
    }))
}

pub(super) struct QiCutAssetMetadataSnapshot {
    pub(super) manifest_path: PathBuf,
    pub(super) project_id: String,
    pub(super) revision: u64,
    pub(super) asset_id: String,
    pub(super) metadata: QiCutAssetMetadata,
}

pub(super) fn qicut_selected_asset_metadata_snapshot() -> Result<QiCutAssetMetadataSnapshot, String>
{
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if !state.selected_asset_ids.is_empty() && state.selected_asset_ids.len() != 1 {
        return Err("Select exactly one media asset to edit its metadata".to_owned());
    }
    let asset_id = state
        .selected_asset_id
        .clone()
        .ok_or_else(|| "Select one media asset first".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "Save the project before editing asset metadata".to_owned())?;
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| "The selected media asset no longer exists".to_owned())?;
    Ok(QiCutAssetMetadataSnapshot {
        manifest_path,
        project_id: project.project_id.clone(),
        revision: project.revision,
        asset_id,
        metadata: asset.metadata.clone(),
    })
}

#[derive(Clone)]
pub(super) struct QiCutAssetMediaInfoSnapshot {
    pub(super) title: String,
    pub(super) asset_id: String,
    pub(super) project_id: String,
    pub(super) manifest_path: PathBuf,
    pub(super) revision: u64,
    pub(super) relative_path: String,
    pub(super) kind: QiCutAssetKind,
    pub(super) duration_us: Option<u64>,
    pub(super) dimensions: Option<QiCutAssetDimensions>,
    pub(super) linked_source: bool,
    pub(super) media_probe: Option<QiCutAssetMediaProbe>,
}

pub(super) fn qicut_selected_asset_media_info_snapshot()
-> Result<QiCutAssetMediaInfoSnapshot, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if !state.selected_asset_ids.is_empty() && state.selected_asset_ids.len() != 1 {
        return Err("Select exactly one media asset to inspect its details".to_owned());
    }
    let asset_id = state
        .selected_asset_id
        .clone()
        .ok_or_else(|| "Select one media asset first".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let asset = project
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)
        .ok_or_else(|| "The selected media asset no longer exists".to_owned())?;
    let title = asset.metadata.display_name.clone().unwrap_or_else(|| {
        asset
            .linked_source_path
            .as_deref()
            .and_then(|path| Path::new(path).file_name())
            .or_else(|| Path::new(&asset.relative_path).file_name())
            .map_or_else(
                || asset.relative_path.clone(),
                |name| name.to_string_lossy().into_owned(),
            )
    });
    Ok(QiCutAssetMediaInfoSnapshot {
        title,
        asset_id,
        project_id: project.project_id.clone(),
        manifest_path: state
            .manifest_path
            .clone()
            .ok_or_else(|| "Save the project before refreshing asset media details".to_owned())?,
        revision: project.revision,
        relative_path: asset.relative_path.clone(),
        kind: asset.kind,
        duration_us: asset.duration_us,
        dimensions: asset.media_dimensions,
        linked_source: asset.linked_source_path.is_some(),
        media_probe: asset.media_probe.clone(),
    })
}

pub(super) fn qicut_persist_asset_media_probe(
    snapshot: &QiCutAssetMediaInfoSnapshot,
    analysis: &QiCutMediaImportAnalysis,
) -> Result<u64, String> {
    if analysis.kind != snapshot.kind {
        return Err(
            "The current source no longer matches this asset kind; relink it instead".to_owned(),
        );
    }
    {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.manifest_path.as_deref() != Some(snapshot.manifest_path.as_path())
            || state
                .project
                .as_ref()
                .is_none_or(|project| project.project_id != snapshot.project_id)
        {
            return Err("The active project changed while the media probe was running".to_owned());
        }
    }
    let media_dimensions = analysis
        .media_info
        .video_streams
        .first()
        .and_then(|stream| {
            stream
                .width
                .zip(stream.height)
                .map(|(width, height)| QiCutAssetDimensions { width, height })
        });
    let mutation = qicut_apply_command_at_revision_with_result(
        QiCutEditCommand::SetAssetMediaProbe {
            asset_id: snapshot.asset_id.clone(),
            media_probe: (&analysis.media_info).into(),
            duration_us: analysis.duration_us.filter(|duration| *duration > 0),
            media_dimensions,
        },
        format!("Refreshed media probe for {}", snapshot.asset_id),
        snapshot.revision,
    )?;
    Ok(mutation.revision_after)
}

pub(super) fn qicut_resolve_asset_media_info_path(asset_id: &str) -> Result<PathBuf, String> {
    let (store, relative_path) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Open a QiCut project before refreshing media details".to_owned())?;
        let asset = state
            .project
            .as_ref()
            .and_then(|project| project.assets.iter().find(|asset| asset.id == asset_id))
            .ok_or_else(|| "The media asset no longer exists in the active project".to_owned())?;
        (store, asset.relative_path.clone())
    };
    store
        .resolve_asset_path(&relative_path)
        .map_err(|error| format!("Could not resolve the authorized media source: {error}"))
}

pub(super) fn qicut_set_asset_metadata_for_revision(
    manifest_path: &Path,
    project_id: &str,
    revision: u64,
    asset_id: String,
    metadata: QiCutAssetMetadata,
) -> Result<(), String> {
    metadata.validate()?;
    {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.manifest_path.as_deref() != Some(manifest_path)
            || state
                .project
                .as_ref()
                .is_none_or(|project| project.project_id != project_id)
        {
            return Err(
                "The active project changed while asset metadata was being edited".to_owned(),
            );
        }
        if state
            .project
            .as_ref()
            .is_none_or(|project| !project.assets.iter().any(|asset| asset.id == asset_id))
        {
            return Err("The media asset no longer exists in the active project".to_owned());
        }
    }
    qicut_apply_command_for_project_at_revision(
        manifest_path,
        QiCutEditCommand::SetAssetMetadata { asset_id, metadata },
        "Updated media library metadata".to_owned(),
        revision,
        "desktop_asset_metadata",
    )
}

pub(super) fn qicut_set_selected_asset_display_name(display_name: String) -> Result<(), String> {
    let (asset_id, mut metadata) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if !state.selected_asset_ids.is_empty() && state.selected_asset_ids.len() != 1 {
            return Err("Select exactly one asset to change its library name".to_owned());
        }
        let asset_id = state
            .selected_asset_id
            .clone()
            .ok_or_else(|| "Select one media asset first".to_owned())?;
        let asset = state
            .project
            .as_ref()
            .and_then(|project| project.assets.iter().find(|asset| asset.id == asset_id))
            .ok_or_else(|| "The selected media asset no longer exists".to_owned())?;
        (asset_id, asset.metadata.clone())
    };
    metadata.display_name = if display_name.trim().is_empty() {
        None
    } else {
        Some(display_name)
    };
    qicut_apply_command(
        QiCutEditCommand::SetAssetMetadata { asset_id, metadata },
        "Updated media library metadata".to_owned(),
    )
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
        || asset
            .metadata
            .display_name
            .as_ref()
            .is_some_and(|name| name.to_lowercase().contains(filter))
        || asset
            .metadata
            .notes
            .as_ref()
            .is_some_and(|notes| notes.to_lowercase().contains(filter))
        || asset
            .metadata
            .tags
            .iter()
            .any(|tag| tag.to_lowercase().contains(filter))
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

        let height_override = state
            .timeline_track_resize
            .as_ref()
            .map(|drag| (drag.track_id.as_str(), drag.current_height_px));
        for row in super::qicut_timeline::qicut_visible_track_rows_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            height_override,
        ) {
            let Some(track) = sequence.tracks.get(row.track_index) else {
                continue;
            };
            if track.kind != QiCutTrackKind::Audio {
                continue;
            }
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

fn qicut_run_media_thumbnail_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue = QICUT_MEDIA_THUMBNAIL_QUEUE
                .get_or_init(|| Mutex::new(QiCutMediaThumbnailQueue::default()));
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
                    job.time_us,
                    QICUT_MEDIA_THUMBNAIL_WIDTH,
                    QICUT_MEDIA_THUMBNAIL_HEIGHT,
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
            let key = (job.asset_id.clone(), job.relative_path.clone(), job.time_us);
            state.media_thumbnail_pending.remove(&key);
            let source_still_matches = state.project.as_ref().is_some_and(|project| {
                project.assets.iter().any(|asset| {
                    asset.id == job.asset_id && asset.relative_path == job.relative_path
                })
            });
            if source_still_matches {
                match result {
                    Ok(preview) => {
                        state.media_thumbnail_failed.remove(&key);
                        if state
                            .media_thumbnail_cache
                            .insert(key.clone(), preview)
                            .is_none()
                        {
                            state.media_thumbnail_order.push_back(key.clone());
                        }
                        while state.media_thumbnail_order.len() > QICUT_MEDIA_THUMBNAIL_CACHE_LIMIT
                        {
                            if let Some(expired) = state.media_thumbnail_order.pop_front() {
                                state.media_thumbnail_cache.remove(&expired);
                                state.media_thumbnail_failed.remove(&expired);
                            }
                        }
                    }
                    Err(_) => {
                        if state.media_thumbnail_failed.insert(key.clone()) {
                            state.media_thumbnail_order.push_back(key);
                        }
                        while state.media_thumbnail_order.len() > QICUT_MEDIA_THUMBNAIL_CACHE_LIMIT
                        {
                            if let Some(expired) = state.media_thumbnail_order.pop_front() {
                                state.media_thumbnail_cache.remove(&expired);
                                state.media_thumbnail_failed.remove(&expired);
                            }
                        }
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

fn qicut_request_color_style_thumbnails(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let setup = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        if state.inspector_mode != QiCutDesktopInspectorMode::ColorStyles {
            return;
        }
        let (Some(project_path), Some(store), Some(project), Some(sequence_id), Some(clip_id)) = (
            state.manifest_path.clone(),
            state.store.clone(),
            state.project.clone(),
            state.selected_sequence_id.clone(),
            state.selected_clip_id.clone(),
        ) else {
            return;
        };
        let Some(track_id) = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .map(|track| track.id.clone())
        else {
            return;
        };
        let style_layer_id = state
            .inspector_color_grade_layer_id
            .as_deref()
            .filter(|layer_id| {
                project
                    .color_grade_layers
                    .iter()
                    .any(|layer| layer.id == **layer_id)
            })
            .map(str::to_owned);
        let panel_width = qicut_inspector_panel_width(client.right);
        let visible_rows = qicut_color_style_visible_rows(
            super::qicut_timeline::qicut_timeline_top(client.bottom),
            panel_width,
        );
        let columns = qicut_color_style_grid_columns(panel_width);
        let visible_count = visible_rows * columns;
        if visible_count == 0 {
            return;
        }
        let total_count = qicut_color_style_catalog().len() + 1;
        let first = qicut_color_style_scroll_offset(
            state.color_style_scroll,
            total_count,
            visible_rows,
            columns,
        );
        state.color_style_scroll = first;
        let last = first.saturating_add(visible_count).min(total_count);
        let mut jobs = Vec::new();
        let mut desired_keys = HashSet::new();
        for style_index in first..last {
            let filter_id = style_index
                .checked_sub(1)
                .and_then(|index| qicut_color_style_catalog().get(index))
                .map(|filter| filter.id.clone());
            let key = (
                project.project_id.clone(),
                project.revision,
                sequence_id.clone(),
                clip_id.clone(),
                filter_id.clone().unwrap_or_default(),
                100,
            );
            desired_keys.insert(key.clone());
            if state.color_shot_thumbnail_cache.contains_key(&key)
                || state.color_shot_thumbnail_pending.contains(&key)
                || state.color_shot_thumbnail_failed.contains(&key)
            {
                continue;
            }
            let mut preview_project = project.clone();
            if let Some(layer_id) = style_layer_id.as_deref() {
                let Some(layer) = preview_project
                    .color_grade_layers
                    .iter_mut()
                    .find(|layer| layer.id == layer_id)
                else {
                    continue;
                };
                let selected_effect = match filter_id.as_deref() {
                    Some(filter_id) => match qicut_openfilm_filter_effect(filter_id, 1.0) {
                        Ok(effect) => Some(effect),
                        Err(_) => continue,
                    },
                    None => None,
                };
                if !qicut_replace_openfilm_filter_effect(
                    &mut layer.grade.color_effects,
                    selected_effect,
                ) {
                    continue;
                }
            } else {
                let Some(clip) = preview_project
                    .sequences
                    .iter_mut()
                    .find(|sequence| sequence.id == sequence_id)
                    .and_then(|sequence| {
                        sequence
                            .tracks
                            .iter_mut()
                            .find(|track| track.id == track_id)
                    })
                    .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
                else {
                    continue;
                };
                let selected_effect = match filter_id.as_deref() {
                    Some(filter_id) => match qicut_openfilm_filter_effect(filter_id, 1.0) {
                        Ok(effect) => Some(effect),
                        Err(_) => continue,
                    },
                    None => None,
                };
                if !qicut_replace_openfilm_filter_effect(&mut clip.visual.effects, selected_effect)
                {
                    continue;
                }
            }
            state.color_shot_thumbnail_pending.insert(key.clone());
            jobs.push(QiCutColorShotThumbnailJob {
                project_path: project_path.clone(),
                key,
                track_id: track_id.clone(),
                store: store.clone(),
                project: Arc::new(preview_project),
            });
        }
        (project_path, jobs, desired_keys)
    };

    let (project_path, mut jobs, desired_keys) = setup;
    let mut dropped = Vec::new();
    let mut stale_keys = Vec::new();
    let start_worker = {
        let queue = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE
            .get_or_init(|| Mutex::new(QiCutColorShotThumbnailQueue::default()));
        let Ok(mut queue) = queue.lock() else {
            if let Some(mut state) = qicut_lock_state() {
                for job in &jobs {
                    state.color_shot_thumbnail_pending.remove(&job.key);
                }
            }
            return;
        };
        queue.jobs.retain(|job| {
            if job.project_path == project_path && job.key.5 > 0 {
                let keep = desired_keys.contains(&job.key);
                if !keep {
                    stale_keys.push(job.key.clone());
                }
                keep
            } else {
                true
            }
        });
        let room = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE_LIMIT.saturating_sub(queue.jobs.len());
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
    if (!dropped.is_empty() || !stale_keys.is_empty())
        && let Some(mut state) = qicut_lock_state()
        && state.manifest_path.as_ref() == Some(&project_path)
    {
        for job in dropped {
            state.color_shot_thumbnail_pending.remove(&job.key);
        }
        for key in stale_keys {
            state.color_shot_thumbnail_pending.remove(&key);
        }
    }
    if start_worker {
        let hwnd_token = hwnd as usize;
        thread::spawn(move || qicut_run_color_shot_thumbnail_worker(hwnd_token));
    }
}

fn qicut_run_color_shot_thumbnail_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue = QICUT_COLOR_SHOT_THUMBNAIL_QUEUE
                .get_or_init(|| Mutex::new(QiCutColorShotThumbnailQueue::default()));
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
                .block_on(engine.render_color_shot_thumbnail_png(
                    &job.store,
                    &job.project,
                    QiCutColorShotThumbnailRequest {
                        sequence_id: &job.key.2,
                        track_id: &job.track_id,
                        clip_id: &job.key.3,
                        max_width: QICUT_COLOR_SHOT_THUMBNAIL_WIDTH,
                        max_height: QICUT_COLOR_SHOT_THUMBNAIL_HEIGHT,
                    },
                ))
                .map_err(|error| error.to_string())
                .and_then(|bytes| qicut_load_thumbnail_preview_bytes(&bytes)),
            Err(error) => Err(error.to_string()),
        };

        if let Some(mut state) = qicut_lock_state()
            && state.manifest_path.as_ref() == Some(&job.project_path)
        {
            state.color_shot_thumbnail_pending.remove(&job.key);
            let project_is_current = state.project.as_ref().is_some_and(|project| {
                project.project_id == job.key.0 && project.revision == job.key.1
            });
            if project_is_current {
                match result {
                    Ok(preview) => {
                        state.color_shot_thumbnail_failed.remove(&job.key);
                        if state
                            .color_shot_thumbnail_cache
                            .insert(job.key.clone(), preview)
                            .is_none()
                        {
                            state.color_shot_thumbnail_order.push_back(job.key.clone());
                        }
                    }
                    Err(_) => {
                        if state.color_shot_thumbnail_failed.insert(job.key.clone()) {
                            state.color_shot_thumbnail_order.push_back(job.key.clone());
                        }
                    }
                }
                while state.color_shot_thumbnail_order.len()
                    > QICUT_COLOR_SHOT_THUMBNAIL_CACHE_LIMIT
                {
                    if let Some(expired) = state.color_shot_thumbnail_order.pop_front() {
                        state.color_shot_thumbnail_cache.remove(&expired);
                        state.color_shot_thumbnail_failed.remove(&expired);
                    }
                }
            }
        }
        unsafe {
            PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0);
        }
    }
}

fn qicut_run_local_media_thumbnail_worker(hwnd_token: usize) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let engine = QiCutRenderEngine::from_environment();
    loop {
        let job = {
            let queue = QICUT_LOCAL_MEDIA_THUMBNAIL_QUEUE
                .get_or_init(|| Mutex::new(QiCutLocalMediaThumbnailQueue::default()));
            let Ok(mut queue) = queue.lock() else {
                return;
            };
            let Some(job) = queue.jobs.pop_front() else {
                queue.worker_running = false;
                return;
            };
            job
        };

        let still_current = qicut_lock_state().is_some_and(|state| {
            state.manifest_path.as_ref() == Some(&job.project_path)
                && state.local_media_grid_active
                && state.local_media_grid_generation == job.generation
                && state
                    .local_media_grid_items
                    .iter()
                    .any(|item| item.path == job.item.path && !item.stale)
        });
        if !still_current {
            continue;
        }

        let result = match &runtime {
            Ok(runtime) => runtime
                .block_on(engine.render_local_media_thumbnail(
                    &job.item.path,
                    0,
                    QICUT_LOCAL_MEDIA_THUMBNAIL_WIDTH,
                    QICUT_LOCAL_MEDIA_THUMBNAIL_HEIGHT,
                ))
                .map_err(|error| error.to_string())
                .and_then(|bytes| super::qicut_library_preview::qicut_decode_library_image(&bytes)),
            Err(error) => Err(error.to_string()),
        };

        if let Some(mut state) = qicut_lock_state()
            && state.manifest_path.as_ref() == Some(&job.project_path)
            && state.local_media_grid_generation == job.generation
        {
            state
                .local_media_grid_thumbnail_pending
                .remove(&job.item.path);
            let source_still_matches = state.local_media_grid_items.iter().any(|item| {
                item.path == job.item.path && item.kind == job.item.kind && !item.stale
            });
            if source_still_matches {
                match result {
                    Ok(preview) => {
                        state
                            .local_media_grid_thumbnail_failed
                            .remove(&job.item.path);
                        if state
                            .local_media_grid_thumbnail_cache
                            .insert(job.item.path.clone(), preview)
                            .is_none()
                        {
                            state
                                .local_media_grid_thumbnail_order
                                .push_back(job.item.path.clone());
                        }
                        while state.local_media_grid_thumbnail_order.len()
                            > QICUT_LOCAL_MEDIA_THUMBNAIL_CACHE_LIMIT
                        {
                            if let Some(expired) =
                                state.local_media_grid_thumbnail_order.pop_front()
                            {
                                state.local_media_grid_thumbnail_cache.remove(&expired);
                            }
                        }
                    }
                    Err(_) => {
                        state
                            .local_media_grid_thumbnail_failed
                            .insert(job.item.path);
                    }
                }
            }
        }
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
        timeline_magnet_enabled: qicut_timeline_magnet_preference(),
        timeline_linkage_enabled: qicut_timeline_linkage_preference(),
        timeline_skimming_enabled: qicut_timeline_skimming_preference(),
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
        timeline_magnet_enabled: qicut_timeline_magnet_preference(),
        timeline_linkage_enabled: qicut_timeline_linkage_preference(),
        timeline_skimming_enabled: qicut_timeline_skimming_preference(),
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
                timeline_height_px: None,
                collapsed: false,
                audio_role_override: None,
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
                timeline_height_px: None,
                collapsed: false,
                audio_role_override: None,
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
        markers: Vec::new(),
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

pub(super) fn qicut_create_canvas_template(template_id: &str) -> Result<(), String> {
    let board_id = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        if state.project.is_none() {
            return Err("Create or open a project first".to_owned());
        }
        format!("qicut_canvas_template_{:x}", qicut_timestamp())
    };
    let board = qicut_build_canvas_template(template_id, &board_id, None)?;
    let board_name = board.name.clone();
    qicut_apply_command(
        QiCutEditCommand::CreateCanvasBoard { board },
        format!("Created {board_name} template board"),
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

pub(super) fn qicut_create_canvas_generation(
    media_kind: QiCutCanvasMediaKind,
) -> Result<(), String> {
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
        let (title, prompt) = match media_kind {
            QiCutCanvasMediaKind::Image => ("New image", "Describe the image to generate."),
            QiCutCanvasMediaKind::Video => ("New video", "Describe the video to generate."),
            QiCutCanvasMediaKind::Speech => ("New speech", "Write the narration text to speak."),
            QiCutCanvasMediaKind::Music => (
                "New music",
                "Describe the music, mood, instruments, and arrangement.",
            ),
            QiCutCanvasMediaKind::SoundEffect => {
                ("New sound effect", "Describe the sound effect to generate.")
            }
        };
        let task = QiCutCanvasGeneration {
            media_kind,
            prompt: prompt.to_owned(),
            title: Some(title.to_owned()),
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
    let kind_label = match media_kind {
        QiCutCanvasMediaKind::Image => "image",
        QiCutCanvasMediaKind::Video => "video",
        QiCutCanvasMediaKind::Speech => "speech",
        QiCutCanvasMediaKind::Music => "music",
        QiCutCanvasMediaKind::SoundEffect => "sound effect",
    };
    qicut_apply_command(
        QiCutEditCommand::EditCanvasBoard {
            board_id,
            edits: vec![QiCutCanvasEdit::AddNode { node }],
        },
        format!("Added a {kind_label} generation brief"),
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
    service_id: String,
    model_id: String,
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
    let service_id = service_id.trim().to_owned();
    let model_id = model_id.trim().to_owned();
    if service_id.len() > 64 || service_id.chars().any(char::is_control) {
        return Err(
            "Canvas provider service IDs must contain at most 64 printable characters".to_owned(),
        );
    }
    if model_id.len() > 256 || model_id.chars().any(char::is_control) {
        return Err(
            "Canvas provider model IDs must contain at most 256 printable characters".to_owned(),
        );
    }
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
            task.provider_id = (!service_id.is_empty()).then_some(service_id);
            task.model_id = (!model_id.is_empty()).then_some(model_id);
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

pub(super) fn qicut_canvas_generation_selection_available() -> bool {
    qicut_lock_state().is_some_and(|state| {
        if state.busy
            || state.canvas_generation_active.is_some()
            || state.selected_canvas_node_ids.len() != 1
        {
            return false;
        }
        state
            .project
            .as_ref()
            .and_then(|project| {
                let board_id = state.selected_canvas_board_id.as_deref()?;
                let node_id = state.selected_canvas_node_ids.first()?;
                project
                    .canvases
                    .iter()
                    .find(|board| board.id == board_id)?
                    .nodes
                    .iter()
                    .find(|node| node.id == *node_id)
            })
            .is_some_and(|node| matches!(&node.kind, QiCutCanvasNodeKind::Generation { .. }))
    })
}

pub(super) fn qicut_prepare_canvas_generation() -> Result<QiCutCanvasGenerationRequest, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state.canvas_generation_active.is_some() {
        return Err("A Canvas provider request is already running".to_owned());
    }
    if state.selected_canvas_node_ids.len() != 1 {
        return Err("Select one generation brief before running it".to_owned());
    }
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "Save the project before running a Canvas provider".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let board_id = state
        .selected_canvas_board_id
        .as_deref()
        .ok_or_else(|| "Select a Canvas board first".to_owned())?;
    let node_id = &state.selected_canvas_node_ids[0];
    let node = project
        .canvases
        .iter()
        .find(|board| board.id == board_id)
        .and_then(|board| board.nodes.iter().find(|node| &node.id == node_id))
        .ok_or_else(|| "The selected Canvas node no longer exists".to_owned())?;
    let QiCutCanvasNodeKind::Generation { task } = &node.kind else {
        return Err("Select one generation brief before running it".to_owned());
    };
    if task.prompt.trim().is_empty() {
        return Err("Add a prompt to the generation brief before running it".to_owned());
    }
    let tool_name = match task.media_kind {
        QiCutCanvasMediaKind::Image => "canvas.generate_image",
        QiCutCanvasMediaKind::Video => "canvas.generate_video",
        QiCutCanvasMediaKind::Speech => "canvas.generate_speech",
        QiCutCanvasMediaKind::Music | QiCutCanvasMediaKind::SoundEffect => "canvas.generate_audio",
    }
    .to_owned();
    let revision = project.revision;
    let operation_id = qicut_canvas_generation_operation_id(board_id, node_id, revision);
    let mut arguments = serde_json::json!({
        "project_id": project.project_id,
        "expected_revision": revision,
        "operation_id": operation_id,
        "board_id": board_id,
        "node_id": node_id,
    });
    if let Some(service_id) = task.provider_id.as_deref() {
        arguments["service_id"] = serde_json::json!(service_id);
    }
    if let Some(model_id) = task.model_id.as_deref() {
        arguments["model"] = serde_json::json!(model_id);
    }
    let duration_description = (task.media_kind == QiCutCanvasMediaKind::Video).then(|| {
        task.options
            .as_ref()
            .and_then(|options| options.duration_us)
            .map(|duration_us| {
                format!(
                    "{} seconds (saved in this brief)",
                    (duration_us.saturating_add(500_000) / 1_000_000).clamp(1, 600)
                )
            })
            .unwrap_or_else(|| {
                "not specified (provider/model default; source-driven modes use connected media duration)"
                    .to_owned()
            })
    });
    Ok(QiCutCanvasGenerationRequest {
        manifest_path,
        expected_revision: revision,
        node_id: node_id.clone(),
        title: task
            .title
            .clone()
            .unwrap_or_else(|| format!("{:?} brief", task.media_kind)),
        prompt: task.prompt.clone(),
        duration_description,
        tool_name,
        arguments,
    })
}

fn qicut_canvas_generation_operation_id(board_id: &str, node_id: &str, revision: u64) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in board_id
        .bytes()
        .chain(std::iter::once(0xff))
        .chain(node_id.bytes())
        .chain(revision.to_le_bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("qicut-canvas-{hash:016x}-{revision:x}")
}

pub(super) fn qicut_begin_canvas_generation(
    request: &QiCutCanvasGenerationRequest,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state.canvas_generation_active.is_some() {
        return Err("A Canvas provider request is already running".to_owned());
    }
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    if project.revision != request.expected_revision
        || state.selected_canvas_node_ids.len() != 1
        || state.selected_canvas_node_ids.first().map(String::as_str)
            != Some(request.node_id.as_str())
    {
        return Err(
            "The selected brief or project changed; prepare the provider request again".to_owned(),
        );
    }
    state.canvas_generation_active = Some(request.node_id.clone());
    state.canvas_generation_result = None;
    state.status = format!("Running Canvas brief through {}", request.tool_name);
    Ok(())
}

pub(super) fn qicut_store_canvas_generation_result(node_id: String, result: Result<(), String>) {
    if let Some(mut state) = qicut_lock_state() {
        state.canvas_generation_result = Some((node_id, result));
    }
}

pub(super) fn qicut_take_canvas_generation_result() -> Option<(String, Result<(), String>)> {
    qicut_lock_state()?.canvas_generation_result.take()
}

pub(super) fn qicut_finish_canvas_generation(node_id: &str, result: Result<(), String>) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    if state.canvas_generation_active.as_deref() != Some(node_id) {
        return;
    }
    state.canvas_generation_active = None;
    state.status = match result {
        Ok(()) => "Canvas provider generation completed".to_owned(),
        Err(error) => {
            let detail = error
                .chars()
                .filter(|character| !character.is_control())
                .take(280)
                .collect::<String>();
            format!("Canvas provider generation failed: {detail}")
        }
    };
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
    state.selected_timeline_marker_id = None;
    state.selected_caption_id = None;
    state.review_region_drag = None;
    state.review_region_preview = None;
    state.playhead_us = start_us;
    state.preview = None;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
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
    state.color_shot_pick = None;
    state.selected_track_id = track_id;
    state.playback_solo_track_ids.clear();
    state.selected_clip_id = None;
    state.selected_clip_ids.clear();
    state.selected_timeline_marker_id = None;
    state.selected_caption_id = None;
    state.selected_review_annotation_id = None;
    state.review_annotation_scroll = 0;
    state.review_region_drag = None;
    state.review_region_preview = None;
    state.timeline_hover_audio_clip_id = None;
    state.sequence_settings_open = false;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.timeline_marker_drag = None;
    state.timeline_scroll_us = 0;
    state.timeline_track_scroll = 0;
    state.playhead_us = 0;
    state.preview = None;
    qicut_clear_timeline_skim_preview_locked(&mut state);
    state.status = format!("Selected sequence: {sequence_name}");
    Ok(())
}

pub(super) fn qicut_set_playhead(playhead_us: u64) {
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        qicut_clear_timeline_skim_preview_locked(&mut state);
        state.playhead_us = playhead_us;
        state.timeline_drag = None;
        state.timeline_caption_drag = None;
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

fn qicut_timeline_magnet_preference() -> bool {
    QiCutTimelineMagnetStore::for_current_user()
        .and_then(|store| store.load())
        .unwrap_or(true)
}

fn qicut_timeline_linkage_preference() -> bool {
    QiCutTimelineLinkageStore::for_current_user()
        .and_then(|store| store.load())
        .unwrap_or(true)
}

fn qicut_timeline_magnet_applies_to_clip(clip_id: &str) -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    if !state.timeline_magnet_enabled {
        return false;
    }
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    }) else {
        return false;
    };
    let main_track_id = sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
        .map(|track| track.id.as_str());
    let source_track_id = sequence
        .tracks
        .iter()
        .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        .map(|track| track.id.as_str());
    main_track_id.is_some() && main_track_id == source_track_id
}

fn qicut_timeline_magnet_applies_to_track(sequence_id: &str, track_id: &str) -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    if !state.timeline_magnet_enabled {
        return false;
    }
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
    }) else {
        return false;
    };
    sequence
        .tracks
        .iter()
        .find(|track| track.kind == QiCutTrackKind::Video)
        .is_some_and(|main_track| main_track.id == track_id)
}

pub(super) fn qicut_toggle_timeline_magnet() {
    let enabled = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        state.timeline_magnet_enabled = !state.timeline_magnet_enabled;
        state.status = format!(
            "Main-track magnet {}",
            if state.timeline_magnet_enabled {
                "enabled"
            } else {
                "disabled"
            }
        );
        state.timeline_magnet_enabled
    };
    if let Err(error) =
        QiCutTimelineMagnetStore::for_current_user().and_then(|store| store.save(enabled))
        && let Some(mut state) = qicut_lock_state()
    {
        state.status = format!(
            "Main-track magnet {} for this session; preference could not be saved: {error}",
            if enabled { "enabled" } else { "disabled" }
        );
    }
}

pub(super) fn qicut_toggle_timeline_linkage() {
    let enabled = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        state.timeline_linkage_enabled = !state.timeline_linkage_enabled;
        state.status = format!(
            "Main-track linkage {}",
            if state.timeline_linkage_enabled {
                "enabled"
            } else {
                "disabled"
            }
        );
        state.timeline_linkage_enabled
    };
    if let Err(error) =
        QiCutTimelineLinkageStore::for_current_user().and_then(|store| store.save(enabled))
        && let Some(mut state) = qicut_lock_state()
    {
        state.status = format!(
            "Main-track linkage {} for this session; preference could not be saved: {error}",
            if enabled { "enabled" } else { "disabled" }
        );
    }
}

fn qicut_timeline_skimming_preference() -> bool {
    QiCutTimelineSkimmingStore::for_current_user()
        .and_then(|store| store.load())
        .unwrap_or(false)
}

pub(super) fn qicut_toggle_timeline_skimming() {
    let enabled = {
        let Some(mut state) = qicut_lock_state() else {
            return;
        };
        state.timeline_skimming_enabled = !state.timeline_skimming_enabled;
        if !state.timeline_skimming_enabled {
            qicut_clear_timeline_skim_preview_locked(&mut state);
        }
        state.status = format!(
            "Timeline mouse preview {}",
            if state.timeline_skimming_enabled {
                "enabled"
            } else {
                "disabled"
            }
        );
        state.timeline_skimming_enabled
    };
    if let Err(error) =
        QiCutTimelineSkimmingStore::for_current_user().and_then(|store| store.save(enabled))
        && let Some(mut state) = qicut_lock_state()
    {
        state.status = format!(
            "Timeline mouse preview {} for this session; preference could not be saved: {error}",
            if enabled { "enabled" } else { "disabled" }
        );
    }
}

fn qicut_clear_timeline_skim_preview_locked(state: &mut QiCutDesktopState) {
    state.timeline_skim_preview_time_us = None;
    state.timeline_skim_preview = None;
    state.timeline_skim_error = None;
    state.timeline_skim_generation = state.timeline_skim_generation.wrapping_add(1);
}

pub(super) fn qicut_clear_timeline_skim_preview() -> bool {
    if let Some(mut state) = qicut_lock_state() {
        if state.timeline_skim_preview_time_us.is_none()
            && state.timeline_skim_preview.is_none()
            && state.timeline_skim_error.is_none()
        {
            return false;
        }
        qicut_clear_timeline_skim_preview_locked(&mut state);
        true
    } else {
        false
    }
}

pub(super) fn qicut_timeline_skim_preview_enabled() -> bool {
    qicut_lock_state().is_some_and(|state| {
        state.timeline_skimming_enabled
            && !state.busy
            && state.playback.is_none()
            && !state.canvas_panel_open
    })
}

pub(super) fn qicut_timeline_skimming_is_enabled() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_skimming_enabled)
}

pub(super) fn qicut_update_timeline_skim_preview(hwnd: HWND, time_us: u64) -> bool {
    let should_start = {
        let Some(mut state) = qicut_lock_state() else {
            return false;
        };
        if !state.timeline_skimming_enabled
            || state.busy
            || state.playback.is_some()
            || state.canvas_panel_open
            || state.project.is_none()
            || state.selected_sequence_id.is_none()
        {
            qicut_clear_timeline_skim_preview_locked(&mut state);
            return true;
        }
        if state.timeline_skim_preview_time_us == Some(time_us) {
            return false;
        }
        state.timeline_skim_preview_time_us = Some(time_us);
        state.timeline_skim_preview = None;
        state.timeline_skim_error = None;
        state.timeline_skim_generation = state.timeline_skim_generation.wrapping_add(1);
        true
    };
    if should_start {
        qicut_start_timeline_skim_worker(hwnd);
    }
    true
}

fn qicut_start_timeline_skim_worker(hwnd: HWND) {
    if QICUT_TIMELINE_SKIM_WORKER_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let job = {
        let Some(state) = qicut_lock_state() else {
            QICUT_TIMELINE_SKIM_WORKER_ACTIVE.store(false, Ordering::Release);
            return;
        };
        if !state.timeline_skimming_enabled || state.busy || state.playback.is_some() {
            QICUT_TIMELINE_SKIM_WORKER_ACTIVE.store(false, Ordering::Release);
            return;
        }
        let (Some(time_us), Some(store), Some(project), Some(sequence_id)) = (
            state.timeline_skim_preview_time_us,
            state.store.clone(),
            state.project.clone(),
            state.selected_sequence_id.clone(),
        ) else {
            QICUT_TIMELINE_SKIM_WORKER_ACTIVE.store(false, Ordering::Release);
            return;
        };
        (
            state.timeline_skim_generation,
            time_us,
            store,
            project,
            sequence_id,
        )
    };
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let (generation, time_us, store, project, sequence_id) = job;
        let output_path = format!(
            "exports/qicut-timeline-skim-{:x}-{:x}.png",
            qicut_timestamp(),
            generation
        );
        let result =
            qicut_render_timeline_skim_frame(&store, &project, &sequence_id, time_us, &output_path);
        let restart = {
            let Some(mut state) = qicut_lock_state() else {
                QICUT_TIMELINE_SKIM_WORKER_ACTIVE.store(false, Ordering::Release);
                return;
            };
            let current_project = state.project.as_ref();
            let is_current = state.timeline_skimming_enabled
                && !state.busy
                && state.playback.is_none()
                && state.timeline_skim_preview_time_us == Some(time_us)
                && state.timeline_skim_generation == generation
                && state.selected_sequence_id.as_deref() == Some(sequence_id.as_str())
                && current_project.is_some_and(|current| {
                    current.project_id == project.project_id && current.revision == project.revision
                });
            if is_current {
                match result {
                    Ok(preview) => state.timeline_skim_preview = Some((time_us, preview)),
                    Err(error) => state.timeline_skim_error = Some(error),
                }
            }
            !is_current
                && state.timeline_skimming_enabled
                && !state.busy
                && state.playback.is_none()
                && state.timeline_skim_preview_time_us.is_some()
        };
        QICUT_TIMELINE_SKIM_WORKER_ACTIVE.store(false, Ordering::Release);
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        if restart {
            qicut_start_timeline_skim_worker(hwnd_token as HWND);
        }
    });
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
        .min(track_count.saturating_sub(1));
}

#[derive(Clone, Copy)]
pub(super) struct QiCutTimelineClipContextState {
    pub(super) selected_clip_count: usize,
    pub(super) can_edit: bool,
    pub(super) can_split: bool,
    pub(super) can_link: bool,
    pub(super) can_unlink: bool,
    pub(super) can_change_speed: bool,
}

pub(super) fn qicut_selected_timeline_clip_context_state()
-> Result<QiCutTimelineClipContextState, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .ok_or_else(|| "Select a sequence before opening the clip menu".to_owned())?;
    let primary_clip_id = state
        .selected_clip_id
        .as_ref()
        .ok_or_else(|| "Select a clip before opening the clip menu".to_owned())?;
    let mut clip_ids = state.selected_clip_ids.clone();
    if clip_ids.is_empty() {
        clip_ids.push(primary_clip_id.clone());
    }
    clip_ids.sort();
    clip_ids.dedup();
    let mut can_edit = !state.busy;
    let mut can_split = false;
    let mut can_change_speed = clip_ids.len() == 1 && !state.busy;
    let mut linked_clip_count = 0_usize;
    let mut linked_group_ids = HashSet::new();
    for clip_id in &clip_ids {
        let (track, clip) = sequence
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == *clip_id)
                    .map(|clip| (track, clip))
            })
            .ok_or_else(|| format!("Selected clip {clip_id} no longer exists"))?;
        can_edit &= !track.locked;
        can_change_speed &= !track.locked
            && clip.source_out_us > clip.source_in_us
            && matches!(
                &clip.source,
                QiCutClipSource::Asset { asset_id }
                    if state.project.as_ref().is_some_and(|project| {
                        project.assets.iter().any(|asset| {
                            asset.id == *asset_id
                                && matches!(asset.kind, QiCutAssetKind::Video | QiCutAssetKind::Audio)
                        })
                    })
            );
        if let Some(link_group_id) = clip.link_group_id.as_ref() {
            linked_clip_count += 1;
            linked_group_ids.insert(link_group_id.clone());
        }
        if clip_ids.len() == 1 && clip.id == *primary_clip_id && can_edit && !track.locked {
            let duration_us = clip
                .timeline_duration_us()
                .ok_or_else(|| format!("Clip has an invalid source range: {}", clip.id))?;
            let end_us = clip
                .start_us
                .checked_add(duration_us)
                .ok_or_else(|| format!("Clip timeline range overflows: {}", clip.id))?;
            can_split = state.playhead_us > clip.start_us && state.playhead_us < end_us;
        }
    }
    let can_link = can_edit
        && clip_ids.len() > 1
        && !(linked_clip_count == clip_ids.len() && linked_group_ids.len() == 1);
    let can_unlink = can_edit && linked_clip_count > 0;
    Ok(QiCutTimelineClipContextState {
        selected_clip_count: clip_ids.len(),
        can_edit,
        can_split,
        can_link,
        can_unlink,
        can_change_speed,
    })
}

pub(super) fn qicut_selected_clip_speed_mode_enabled() -> bool {
    qicut_lock_state().is_some_and(|state| {
        state.timeline_speed_mode_clip_id.as_deref() == state.selected_clip_id.as_deref()
    })
}

pub(super) fn qicut_toggle_selected_clip_speed_mode() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select one video or audio clip before enabling Speed mode".to_owned())?;
    let selected_count = if state.selected_clip_ids.is_empty() {
        1
    } else {
        state.selected_clip_ids.len()
    };
    if selected_count != 1 {
        return Err("Speed mode requires one selected clip".to_owned());
    }
    if state.timeline_speed_mode_clip_id.as_deref() == Some(clip_id.as_str()) {
        state.timeline_speed_mode_clip_id = None;
        state.status = "Speed edge editing disabled".to_owned();
        return Ok(());
    }
    let can_change_speed = state.project.as_ref().is_some_and(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            .and_then(|sequence| {
                sequence.tracks.iter().find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == clip_id)
                        .map(|clip| {
                            !track.locked
                                && clip.source_out_us > clip.source_in_us
                                && matches!(
                                    &clip.source,
                                    QiCutClipSource::Asset { asset_id }
                                        if project.assets.iter().any(|asset| {
                                            asset.id == *asset_id
                                                && matches!(
                                                    asset.kind,
                                                    QiCutAssetKind::Video | QiCutAssetKind::Audio
                                                )
                                        })
                                )
                        })
                })
            })
            .unwrap_or(false)
    });
    if !can_change_speed {
        return Err("Speed mode is available for unlocked video and audio clips".to_owned());
    }
    state.timeline_speed_mode_clip_id = Some(clip_id);
    state.status = "Speed edge editing enabled · drag a clip edge to change speed".to_owned();
    Ok(())
}

pub(super) fn qicut_selected_clip_gaps_available() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    }) else {
        return false;
    };
    let clip_ids = if state.selected_clip_ids.is_empty() {
        state.selected_clip_id.iter().cloned().collect::<Vec<_>>()
    } else {
        state.selected_clip_ids.clone()
    };
    clip_ids.iter().any(|clip_id| {
        sequence.tracks.iter().any(|track| {
            if track.locked {
                return false;
            }
            let Some(clip) = track.clips.iter().find(|clip| clip.id == *clip_id) else {
                return false;
            };
            let Some(duration_us) = clip.timeline_duration_us() else {
                return false;
            };
            let end_us = clip.start_us.saturating_add(duration_us);
            track
                .clips
                .iter()
                .filter(|candidate| candidate.start_us > clip.start_us)
                .map(|candidate| candidate.start_us)
                .min()
                .is_some_and(|next_start_us| next_start_us.saturating_sub(end_us) > 1_000)
        })
    })
}

pub(super) fn qicut_select_timeline_context_clip(track_id: String, clip_id: String) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let context_clip_ids = state.project.as_ref().and_then(|project| {
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
        let track = sequence.tracks.iter().find(|track| track.id == track_id)?;
        let clip = track.clips.iter().find(|clip| clip.id == clip_id)?;
        Some(if let Some(link_group_id) = clip.link_group_id.as_deref() {
            sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|candidate| candidate.link_group_id.as_deref() == Some(link_group_id))
                .map(|linked_clip| linked_clip.id.clone())
                .collect::<Vec<_>>()
        } else {
            vec![clip.id.clone()]
        })
    });
    let Some(context_clip_ids) = context_clip_ids else {
        return false;
    };

    qicut_stop_playback_locked(&mut state);
    state.selected_timeline_transition_id = None;
    if !state
        .selected_clip_ids
        .iter()
        .any(|selected_id| selected_id == &clip_id)
    {
        state.selected_clip_ids = context_clip_ids;
    }
    state.selected_clip_id = Some(clip_id.clone());
    state.selected_track_id = Some(track_id);
    state.selected_caption_id = None;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_selected_keyframes.clear();
    state.timeline_marquee = None;
    state.timeline_snap_guide_us = None;
    state.status = if state.selected_clip_ids.len() > 1 {
        format!("Selected {} clips", state.selected_clip_ids.len())
    } else {
        "Selected clip for timeline actions".to_owned()
    };
    true
}
pub(super) fn qicut_select_track(track_id: String, preserve_clip_selection: bool) {
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        state.timeline_keyframe_drag = None;
        state.timeline_selected_keyframes.clear();
        if !preserve_clip_selection {
            state.selected_clip_id = None;
            state.selected_clip_ids.clear();
        }
        state.selected_caption_id = None;
    }
}

pub(super) fn qicut_select_clip_keyframe(
    track_id: String,
    clip_id: String,
    playhead_us: u64,
) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let is_keyframe = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        })
        .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
        .and_then(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        .is_some_and(|clip| {
            let clip_start_us =
                qicut_timeline_preview_start(&state, &clip.id).unwrap_or(clip.start_us);
            clip.timeline_duration_us().is_some_and(|duration_us| {
                playhead_us >= clip_start_us
                    && playhead_us <= clip_start_us.saturating_add(duration_us)
                    && clip.animations.iter().any(|animation| {
                        animation.keyframes.iter().any(|keyframe| {
                            qicut_timeline_keyframe_global_time_us(
                                clip_start_us,
                                clip,
                                keyframe.at_us,
                            ) == Some(playhead_us)
                        })
                    })
            })
        });
    if !is_keyframe {
        return false;
    }
    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(track_id);
    state.selected_clip_id = Some(clip_id.clone());
    state.selected_clip_ids = vec![clip_id];
    state.selected_caption_id = None;
    state.playhead_us = playhead_us;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.status = format!(
        "Selected animation keyframe at {:.3} seconds",
        playhead_us as f64 / 1_000_000.0
    );
    true
}

pub(super) fn qicut_timeline_keyframe_global_time_us(
    clip_start_us: u64,
    clip: &QiCutClip,
    keyframe_at_us: u64,
) -> Option<u64> {
    let elapsed_us = keyframe_at_us.checked_sub(clip.animation_offset_us)?;
    let duration_us = clip.timeline_duration_us()?;
    if elapsed_us > duration_us {
        return None;
    }
    clip_start_us.checked_add(elapsed_us)
}

pub(super) fn qicut_select_timeline_keyframe(
    track_id: String,
    clip_id: String,
    property: QiCutAnimatedProperty,
    at_us: u64,
    additive: bool,
) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let selection = QiCutTimelineKeyframeSelection {
        sequence_id: sequence_id.clone(),
        track_id,
        clip_id,
        property,
        at_us,
    };
    if !additive {
        if state.timeline_selected_keyframes.contains(&selection) {
            return true;
        }
        state.timeline_selected_keyframes.clear();
        state.timeline_selected_keyframes.push(selection);
        state.status = format!("Selected {property:?} keyframe");
        return true;
    }
    state
        .timeline_selected_keyframes
        .retain(|selected| selected.sequence_id == sequence_id);
    if let Some(index) = state
        .timeline_selected_keyframes
        .iter()
        .position(|selected| {
            selected.track_id == selection.track_id
                && selected.clip_id == selection.clip_id
                && selected.property == property
                && selected.at_us == at_us
        })
    {
        state.timeline_selected_keyframes.remove(index);
        state.status = format!(
            "Deselected {property:?} keyframe · {} remain",
            state.timeline_selected_keyframes.len()
        );
        false
    } else if state.timeline_selected_keyframes.len() < 2048 {
        state.timeline_selected_keyframes.push(selection);
        state.status = format!(
            "Selected {} keyframe(s) across clips · drag any selected point to move the group",
            state.timeline_selected_keyframes.len()
        );
        true
    } else {
        state.status = "Keyframe selection is limited to 2048 points".to_owned();
        false
    }
}

pub(super) fn qicut_select_timeline_keyframes_for_property(
    track_id: String,
    clip_id: String,
    property: QiCutAnimatedProperty,
) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let Some(keyframes) = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
                .and_then(|track| track.clips.iter().find(|clip| clip.id == clip_id))
        })
        .and_then(|clip| {
            clip.animations
                .iter()
                .find(|animation| animation.property == property)
        })
        .map(|animation| animation.keyframes.clone())
    else {
        return false;
    };
    if keyframes.len() > 2048 {
        state.status = "Keyframe selection is limited to 2048 points".to_owned();
        return false;
    }
    state.timeline_selected_keyframes = keyframes
        .iter()
        .map(|keyframe| QiCutTimelineKeyframeSelection {
            sequence_id: sequence_id.clone(),
            track_id: track_id.clone(),
            clip_id: clip_id.clone(),
            property,
            at_us: keyframe.at_us,
        })
        .collect();
    state.status = format!(
        "Selected {} {property:?} keyframe(s)",
        state.timeline_selected_keyframes.len()
    );
    true
}

pub(super) fn qicut_begin_timeline_keyframe_drag(start: QiCutTimelineKeyframeDragStart) -> bool {
    let QiCutTimelineKeyframeDragStart {
        track_id,
        clip_id,
        property,
        at_us,
        cursor_x,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
    } = start;
    if !timeline_width_px.is_finite() || timeline_width_px <= 0.0 || view_duration_us == 0 {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let Some(snapshot) = state.store.as_ref().and_then(|store| store.snapshot().ok()) else {
        return false;
    };
    let expected_revision = snapshot.revision;
    let Some(sequence) = snapshot
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        return false;
    };
    let Some(anchor_track) = sequence.tracks.iter().find(|track| track.id == track_id) else {
        return false;
    };
    if anchor_track.locked {
        return false;
    }
    let Some(anchor_clip) = anchor_track.clips.iter().find(|clip| clip.id == clip_id) else {
        return false;
    };
    let Some(anchor_clip_duration_us) = anchor_clip.timeline_duration_us() else {
        return false;
    };
    let anchor_animation_start_us = anchor_clip.animation_offset_us;
    let anchor_animation_end_us = anchor_animation_start_us.saturating_add(anchor_clip_duration_us);
    let has_anchor = anchor_clip.animations.iter().any(|animation| {
        animation.property == property
            && animation.keyframes.iter().any(|keyframe| {
                keyframe.at_us == at_us
                    && (anchor_animation_start_us..=anchor_animation_end_us).contains(&at_us)
            })
    });
    if !has_anchor {
        return false;
    }

    let mut selected_keys = Vec::new();
    let mut delta_min_us = i128::MIN;
    let mut delta_max_us = i128::MAX;
    for selected in &state.timeline_selected_keyframes {
        if selected.sequence_id != sequence_id {
            continue;
        }
        let Some(track) = sequence
            .tracks
            .iter()
            .find(|track| track.id == selected.track_id)
        else {
            continue;
        };
        if track.locked {
            return false;
        }
        let Some(clip) = track.clips.iter().find(|clip| clip.id == selected.clip_id) else {
            continue;
        };
        let Some(duration_us) = clip.timeline_duration_us() else {
            continue;
        };
        let minimum_at_us = clip.animation_offset_us;
        let maximum_at_us = minimum_at_us.saturating_add(duration_us);
        let is_valid_keyframe = (minimum_at_us..=maximum_at_us).contains(&selected.at_us)
            && clip.animations.iter().any(|animation| {
                animation.property == selected.property
                    && animation
                        .keyframes
                        .iter()
                        .any(|keyframe| keyframe.at_us == selected.at_us)
            });
        if !is_valid_keyframe {
            continue;
        }
        delta_min_us = delta_min_us.max(i128::from(minimum_at_us) - i128::from(selected.at_us));
        delta_max_us = delta_max_us.min(i128::from(maximum_at_us) - i128::from(selected.at_us));
        selected_keys.push(selected.clone());
    }

    let anchor_selection = QiCutTimelineKeyframeSelection {
        sequence_id: sequence_id.clone(),
        track_id: track_id.clone(),
        clip_id: clip_id.clone(),
        property,
        at_us,
    };
    if !selected_keys.contains(&anchor_selection) {
        selected_keys.clear();
        selected_keys.push(anchor_selection);
        delta_min_us = i128::from(anchor_animation_start_us) - i128::from(at_us);
        delta_max_us = i128::from(anchor_animation_end_us) - i128::from(at_us);
    }
    if selected_keys.is_empty() || delta_min_us > delta_max_us {
        return false;
    }
    let Some(manifest_path) = state.manifest_path.clone() else {
        return false;
    };

    state.timeline_keyframe_drag = Some(QiCutTimelineKeyframeDrag {
        sequence_id,
        anchor_track_id: track_id,
        anchor_clip_id: clip_id,
        property,
        original_at_us: at_us,
        preview_at_us: at_us,
        selected_keys,
        original_playhead_us: state.playhead_us,
        anchor_clip_start_us: anchor_clip.start_us,
        anchor_clip_duration_us,
        anchor_animation_start_us,
        delta_min_us,
        delta_max_us,
        timeline_left,
        timeline_width_px: timeline_width_px.max(1.0),
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
        start_x: cursor_x,
        dragged: false,
        expected_revision,
        manifest_path,
    });
    true
}

pub(super) fn qicut_timeline_keyframe_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_keyframe_drag.is_some())
}

pub(super) fn qicut_update_timeline_keyframe_drag(cursor_x: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let update = state.timeline_keyframe_drag.as_mut().map(|drag| {
        drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
        if !drag.dragged {
            return (
                drag.original_playhead_us,
                format!("Selected {:?} keyframe · drag to reposition", drag.property),
            );
        }
        let timeline_time_us = qicut_timeline_range_time_at_x(
            cursor_x,
            drag.timeline_left,
            drag.timeline_width_px,
            drag.view_start_us,
            drag.view_duration_us,
            drag.sequence_duration_us,
            drag.frame_rate,
        );
        let timeline_elapsed_us = timeline_time_us
            .saturating_sub(drag.anchor_clip_start_us)
            .min(drag.anchor_clip_duration_us);
        let target_at_us = drag
            .anchor_animation_start_us
            .saturating_add(timeline_elapsed_us);
        let raw_delta = i128::from(target_at_us) - i128::from(drag.original_at_us);
        let snapped_delta = i128::from(qicut_snap_timeline_time_us(
            raw_delta.unsigned_abs().min(u128::from(u64::MAX)) as u64,
            drag.frame_rate,
            u64::MAX,
        )) * raw_delta.signum();
        let delta_us = snapped_delta.clamp(drag.delta_min_us, drag.delta_max_us);
        drag.preview_at_us = (i128::from(drag.original_at_us) + delta_us) as u64;
        let clip_count = drag
            .selected_keys
            .iter()
            .map(|selected| selected.clip_id.as_str())
            .collect::<HashSet<_>>()
            .len();
        (
            drag.anchor_clip_start_us.saturating_add(
                drag.preview_at_us
                    .saturating_sub(drag.anchor_animation_start_us),
            ),
            format!(
                "Move {} selected keyframe(s) across {} clip(s) to {:.3}s",
                drag.selected_keys.len(),
                clip_count,
                drag.preview_at_us as f64 / 1_000_000.0
            ),
        )
    });
    if let Some((playhead_us, status)) = update {
        state.playhead_us = playhead_us;
        state.status = status;
    }
}

pub(super) fn qicut_timeline_keyframe_preview_at(
    state: &QiCutDesktopState,
    track_id: &str,
    clip_id: &str,
    property: QiCutAnimatedProperty,
    original_at_us: u64,
) -> Option<u64> {
    let drag = state.timeline_keyframe_drag.as_ref()?;
    if !drag.selected_keys.iter().any(|selected| {
        selected.track_id == track_id
            && selected.clip_id == clip_id
            && selected.property == property
            && selected.at_us == original_at_us
    }) {
        return None;
    }
    let delta_us = i128::from(drag.preview_at_us) - i128::from(drag.original_at_us);
    u64::try_from(i128::from(original_at_us) + delta_us).ok()
}

pub(super) fn qicut_finish_timeline_keyframe_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.timeline_keyframe_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged || drag.preview_at_us == drag.original_at_us {
        if let Some(mut state) = qicut_lock_state()
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
        {
            state.playhead_us = drag.original_playhead_us;
        }
        return Ok(());
    }
    let delta_us = i128::from(drag.preview_at_us) - i128::from(drag.original_at_us);
    let Ok(delta_us_i64) = i64::try_from(delta_us) else {
        if let Some(mut state) = qicut_lock_state()
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
        {
            state.playhead_us = drag.original_playhead_us;
        }
        return Err("The keyframe movement exceeds the supported time range".to_owned());
    };
    let keyframe_count = drag.selected_keys.len();
    let mut selected_clip_ids = drag
        .selected_keys
        .iter()
        .map(|selected| selected.clip_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    selected_clip_ids.sort_unstable();
    let command = QiCutEditCommand::MoveTimelineKeyframes {
        sequence_id: drag.sequence_id.clone(),
        keyframes: drag
            .selected_keys
            .iter()
            .map(|selected| QiCutTimelineKeyframeRef {
                track_id: selected.track_id.clone(),
                clip_id: selected.clip_id.clone(),
                property: selected.property,
                at_us: selected.at_us,
            })
            .collect(),
        delta_us: delta_us_i64,
    };
    if let Err(error) = qicut_apply_command_for_project_at_revision(
        &drag.manifest_path,
        command,
        format!(
            "Moved {keyframe_count} timeline keyframe(s) across {} clip(s)",
            selected_clip_ids.len()
        ),
        drag.expected_revision,
        "desktop_timeline_keyframe_drag",
    ) {
        if let Some(mut state) = qicut_lock_state()
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
        {
            state.playhead_us = drag.original_playhead_us;
        }
        return Err(error);
    }
    if let Some(mut state) = qicut_lock_state()
        && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
    {
        for selected in &mut state.timeline_selected_keyframes {
            if let Some(moved) = drag.selected_keys.iter().find(|moved| {
                moved.sequence_id == selected.sequence_id
                    && moved.track_id == selected.track_id
                    && moved.clip_id == selected.clip_id
                    && moved.property == selected.property
                    && moved.at_us == selected.at_us
            }) {
                selected.at_us = (i128::from(moved.at_us) + delta_us) as u64;
            }
        }
        state.playhead_us = drag.anchor_clip_start_us.saturating_add(
            drag.preview_at_us
                .saturating_sub(drag.anchor_animation_start_us),
        );
        state.selected_track_id = Some(drag.anchor_track_id);
        state.selected_clip_id = Some(drag.anchor_clip_id);
        state.selected_clip_ids = selected_clip_ids;
    }
    Ok(())
}

pub(super) fn qicut_cancel_timeline_keyframe_drag() {
    if let Some(mut state) = qicut_lock_state()
        && let Some(drag) = state.timeline_keyframe_drag.take()
        && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
    {
        state.playhead_us = drag.original_playhead_us;
    }
}

pub(super) fn qicut_begin_timeline_audio_gain_drag(start: QiCutTimelineAudioGainDragStart) -> bool {
    if start.area_height_px < 8 {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.busy {
        return false;
    }
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let Some(snapshot) = state.store.as_ref().and_then(|store| store.snapshot().ok()) else {
        return false;
    };
    let Some(clip) = snapshot
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .tracks
                .iter()
                .find(|track| track.id == start.track_id && !track.locked)
                .filter(|track| matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Video))
                .and_then(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == start.clip_id)
                        .filter(|clip| {
                            super::qicut_timeline_audio_gain::qicut_clip_has_timeline_audio(
                                &snapshot, track, clip,
                            )
                        })
                })
        })
    else {
        return false;
    };
    let original_gain = clip.audio_gain;
    let line_y = start.area_top_y
        + super::qicut_timeline_audio_gain::qicut_audio_gain_line_offset(
            original_gain,
            start.area_height_px,
        );
    state.selected_track_id = Some(start.track_id.clone());
    state.selected_clip_id = Some(start.clip_id.clone());
    state.selected_clip_ids = vec![start.clip_id.clone()];
    state.selected_caption_id = None;
    state.timeline_audio_gain_drag = Some(QiCutTimelineAudioGainDrag {
        sequence_id,
        track_id: start.track_id,
        clip_id: start.clip_id,
        original_gain,
        preview_gain: original_gain,
        area_top_y: start.area_top_y,
        area_height_px: start.area_height_px,
        line_y,
        start_cursor_y: start.cursor_y,
        dragged: false,
        expected_revision: snapshot.revision,
    });
    true
}

pub(super) fn qicut_timeline_audio_gain_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_audio_gain_drag.is_some())
}

pub(super) fn qicut_timeline_audio_gain_preview(
    state: &QiCutDesktopState,
    clip_id: &str,
) -> Option<f64> {
    state
        .timeline_audio_gain_drag
        .as_ref()
        .filter(|drag| drag.clip_id == clip_id)
        .map(|drag| drag.preview_gain)
}

pub(super) fn qicut_update_timeline_audio_gain_drag(cursor_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let update = state.timeline_audio_gain_drag.as_mut().map(|drag| {
        drag.dragged |= cursor_y.abs_diff(drag.start_cursor_y) >= 4;
        if drag.dragged {
            let line_offset = drag
                .line_y
                .saturating_add(cursor_y.saturating_sub(drag.start_cursor_y))
                .saturating_sub(drag.area_top_y);
            drag.preview_gain = super::qicut_timeline_audio_gain::qicut_audio_gain_from_line_offset(
                line_offset,
                drag.area_height_px,
            );
        }
        (drag.preview_gain, drag.dragged)
    });
    if let Some((gain, dragged)) = update {
        state.status = if dragged {
            format!(
                "Audio gain · {:.2}× · {}",
                gain,
                super::qicut_timeline_audio_gain::qicut_audio_gain_label(gain)
            )
        } else {
            "Drag up or down to adjust audio gain".to_owned()
        };
    }
}

pub(super) fn qicut_finish_timeline_audio_gain_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.timeline_audio_gain_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged || (drag.preview_gain - drag.original_gain).abs() < f64::EPSILON {
        return Ok(());
    }
    let label = super::qicut_timeline_audio_gain::qicut_audio_gain_label(drag.preview_gain);
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetClipState {
            clip_id: drag.clip_id.clone(),
            enabled: None,
            audio_gain: Some(drag.preview_gain),
            audio_pan: None,
        },
        format!(
            "Adjusted clip audio gain to {:.2}× ({label})",
            drag.preview_gain
        ),
        drag.expected_revision,
    )?;
    if let Some(mut state) = qicut_lock_state()
        && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
    {
        state.selected_track_id = Some(drag.track_id);
        state.selected_clip_id = Some(drag.clip_id.clone());
        state.selected_clip_ids = vec![drag.clip_id];
    }
    Ok(())
}

pub(super) fn qicut_cancel_timeline_audio_gain_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_audio_gain_drag = None;
    }
}

pub(super) fn qicut_begin_timeline_fade_drag(start: QiCutTimelineFadeDragStart) -> bool {
    let QiCutTimelineFadeDragStart {
        track_id,
        clip_id,
        channel,
        edge,
        cursor_x,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
    } = start;
    if !timeline_width_px.is_finite() || timeline_width_px <= 0.0 || view_duration_us == 0 {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let Some(snapshot) = state.store.as_ref().and_then(|store| store.snapshot().ok()) else {
        return false;
    };
    let Some((clip_start_us, clip_duration_us, original_fade_in_us, original_fade_out_us)) =
        snapshot
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.id == track_id && !track.locked)
                    .filter(|track| match channel {
                        QiCutDesktopFadeChannel::Audio => {
                            matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Video)
                        }
                        QiCutDesktopFadeChannel::Visual => {
                            matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                        }
                    })
                    .and_then(|track| track.clips.iter().find(|clip| clip.id == clip_id))
                    .and_then(|clip| {
                        let clip_duration_us = clip.timeline_duration_us()?;
                        let (audio_fade_in_us, audio_fade_out_us) = qicut_effective_clip_fades(
                            clip.audio_fade_in_us,
                            clip.audio_fade_out_us,
                            clip.audio_fade_origin_duration_us,
                            clip.audio_fade_offset_us,
                            clip_duration_us,
                        );
                        let (visual_fade_in_us, visual_fade_out_us) = qicut_effective_clip_fades(
                            clip.visual_fade_in_us,
                            clip.visual_fade_out_us,
                            clip.visual_fade_origin_duration_us,
                            clip.visual_fade_offset_us,
                            clip_duration_us,
                        );
                        let (fade_in_us, fade_out_us) = match channel {
                            QiCutDesktopFadeChannel::Audio => (audio_fade_in_us, audio_fade_out_us),
                            QiCutDesktopFadeChannel::Visual => {
                                (visual_fade_in_us, visual_fade_out_us)
                            }
                        };
                        Some((clip.start_us, clip_duration_us, fade_in_us, fade_out_us))
                    })
            })
    else {
        return false;
    };
    if state.selected_clip_id.as_deref() != Some(clip_id.as_str())
        && !state
            .selected_clip_ids
            .iter()
            .any(|selected| selected == &clip_id)
    {
        return false;
    }
    let (original_duration_us, opposite_duration_us) = match edge {
        QiCutDesktopFadeEdge::In => (original_fade_in_us, original_fade_out_us),
        QiCutDesktopFadeEdge::Out => (original_fade_out_us, original_fade_in_us),
    };
    state.selected_track_id = Some(track_id.clone());
    state.selected_clip_id = Some(clip_id.clone());
    state.selected_clip_ids = vec![clip_id.clone()];
    state.timeline_fade_drag = Some(QiCutTimelineFadeDrag {
        sequence_id,
        track_id,
        clip_id,
        channel,
        edge,
        original_duration_us,
        preview_duration_us: original_duration_us,
        opposite_duration_us,
        clip_start_us,
        clip_duration_us,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
        start_x: cursor_x,
        dragged: false,
        expected_revision: snapshot.revision,
    });
    true
}

fn qicut_effective_clip_fades(
    fade_in_us: u64,
    fade_out_us: u64,
    origin_duration_us: u64,
    offset_us: u64,
    clip_duration_us: u64,
) -> (u64, u64) {
    let fade_in_us = fade_in_us.saturating_sub(offset_us).min(clip_duration_us);
    if fade_out_us == 0 {
        return (fade_in_us, 0);
    }
    let origin_duration_us = if origin_duration_us == 0 {
        clip_duration_us.saturating_add(offset_us)
    } else {
        origin_duration_us
    };
    let fade_out_end_us = origin_duration_us
        .saturating_sub(offset_us)
        .min(clip_duration_us);
    let fade_out_start_us = origin_duration_us
        .saturating_sub(fade_out_us)
        .saturating_sub(offset_us)
        .min(clip_duration_us);
    (
        fade_in_us,
        fade_out_end_us.saturating_sub(fade_out_start_us),
    )
}

pub(super) fn qicut_timeline_fade_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_fade_drag.is_some())
}

pub(super) fn qicut_timeline_fade_preview(
    state: &QiCutDesktopState,
    clip_id: &str,
) -> Option<QiCutTimelineFadePreview> {
    let drag = state
        .timeline_fade_drag
        .as_ref()
        .filter(|drag| drag.clip_id == clip_id)?;
    Some(QiCutTimelineFadePreview {
        channel: drag.channel,
        edge: drag.edge,
        duration_us: drag.preview_duration_us,
        opposite_duration_us: drag.opposite_duration_us,
    })
}

pub(super) fn qicut_update_timeline_fade_drag(cursor_x: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let update = state.timeline_fade_drag.as_mut().map(|drag| {
        drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
        if drag.dragged {
            let timeline_time_us = qicut_timeline_range_time_at_x(
                cursor_x,
                drag.timeline_left,
                drag.timeline_width_px,
                drag.view_start_us,
                drag.view_duration_us,
                drag.sequence_duration_us,
                drag.frame_rate,
            );
            let clip_local_us = timeline_time_us
                .saturating_sub(drag.clip_start_us)
                .min(drag.clip_duration_us);
            drag.preview_duration_us = match drag.edge {
                QiCutDesktopFadeEdge::In => clip_local_us,
                QiCutDesktopFadeEdge::Out => drag.clip_duration_us.saturating_sub(clip_local_us),
            };
        }
        (
            drag.preview_duration_us,
            drag.channel,
            drag.edge,
            drag.dragged,
        )
    });
    if let Some((duration_us, channel, edge, dragged)) = update {
        state.status = if dragged {
            format!(
                "Adjust {channel:?} fade {edge:?} · {:.3}s",
                duration_us as f64 / 1_000_000.0
            )
        } else {
            format!("Drag to adjust {channel:?} fade {edge:?}")
        };
    }
}

pub(super) fn qicut_finish_timeline_fade_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.timeline_fade_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged || drag.preview_duration_us == drag.original_duration_us {
        return Ok(());
    }
    let (fade_in_us, fade_out_us) = match drag.edge {
        QiCutDesktopFadeEdge::In => (drag.preview_duration_us, drag.opposite_duration_us),
        QiCutDesktopFadeEdge::Out => (drag.opposite_duration_us, drag.preview_duration_us),
    };
    let command = match drag.channel {
        QiCutDesktopFadeChannel::Audio => QiCutEditCommand::SetClipAudioFades {
            clip_id: drag.clip_id.clone(),
            fade_in_us: Some(fade_in_us),
            fade_out_us: Some(fade_out_us),
        },
        QiCutDesktopFadeChannel::Visual => QiCutEditCommand::SetClipVisualFades {
            clip_id: drag.clip_id.clone(),
            fade_in_us: Some(fade_in_us),
            fade_out_us: Some(fade_out_us),
        },
    };
    qicut_apply_command_at_revision(
        command,
        format!(
            "Adjusted {:?} fade {:?} to {:.3}s",
            drag.channel,
            drag.edge,
            drag.preview_duration_us as f64 / 1_000_000.0
        ),
        drag.expected_revision,
    )?;
    if let Some(mut state) = qicut_lock_state()
        && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
    {
        state.selected_track_id = Some(drag.track_id);
        state.selected_clip_id = Some(drag.clip_id.clone());
        state.selected_clip_ids = vec![drag.clip_id];
    }
    Ok(())
}

pub(super) fn qicut_cancel_timeline_fade_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_fade_drag = None;
    }
}

pub(super) fn qicut_clear_deleted_caption_selection(caption_ids: &[String]) {
    if let Some(mut state) = qicut_lock_state() {
        if state
            .selected_caption_batch
            .as_ref()
            .is_some_and(|(_, _, selected_ids)| {
                selected_ids
                    .iter()
                    .any(|selected_id| caption_ids.iter().any(|id| id == selected_id))
            })
        {
            state.selected_caption_batch = None;
        }
        if state
            .selected_caption_id
            .as_ref()
            .is_some_and(|selected_id| {
                caption_ids
                    .iter()
                    .any(|caption_id| caption_id == selected_id)
            })
        {
            state.selected_caption_id = None;
        }
    }
}

pub(super) fn qicut_select_caption(caption_id: String, start_us: u64) {
    if let Some(mut state) = qicut_lock_state() {
        state.selected_caption_batch = None;
        state.selected_caption_id = Some(caption_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.timeline_keyframe_drag = None;
        state.playhead_us = start_us;
        state.timeline_drag = None;
        state.timeline_caption_drag = None;
        state.timeline_marquee = None;
    }
}

pub(super) fn qicut_begin_caption_timeline_drag(start: QiCutCaptionTimelineDragStart) -> bool {
    if start.timeline_width_px <= 0.0
        || start.view_duration_us == 0
        || start.sequence_duration_us == 0
    {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.busy {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == start.sequence_id)
    else {
        return false;
    };
    let Some(track) = sequence
        .tracks
        .iter()
        .find(|track| track.id == start.track_id && track.kind == QiCutTrackKind::Captions)
    else {
        return false;
    };
    if track.locked {
        state.status = format!("Captions track is locked: {}", track.name);
        return false;
    }
    let Some(cue) = track
        .captions
        .iter()
        .find(|cue| cue.id == start.caption_id)
        .cloned()
    else {
        return false;
    };
    let expected_revision = project.revision;
    let snap_candidates = qicut_caption_timeline_snap_candidates(
        sequence,
        &start.caption_id,
        start.sequence_duration_us,
    );
    qicut_stop_playback_locked(&mut state);
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_scrub = None;
    state.timeline_range_drag = None;
    state.timeline_marquee = None;
    state.timeline_snap_guide_us = None;
    state.selected_sequence_id = Some(start.sequence_id.clone());
    state.selected_track_id = Some(start.track_id.clone());
    state.selected_caption_batch = None;
    state.selected_caption_id = Some(start.caption_id);
    state.selected_clip_id = None;
    state.selected_clip_ids.clear();
    state.playhead_us = cue.start_us;
    let snap_enabled = state.timeline_snap_enabled;
    let snap_tolerance_us =
        (start.view_duration_us as f64 / start.timeline_width_px * 8.0).round() as u64;
    state.timeline_caption_drag = Some(QiCutCaptionTimelineDrag {
        sequence_id: start.sequence_id,
        track_id: start.track_id,
        cue: cue.clone(),
        kind: start.kind,
        expected_revision,
        start_x: start.cursor_x,
        timeline_left: start.timeline_left,
        timeline_width_px: start.timeline_width_px,
        view_start_us: start.view_start_us,
        view_duration_us: start.view_duration_us,
        sequence_duration_us: start.sequence_duration_us,
        frame_rate: start.frame_rate,
        snap_enabled,
        snap_tolerance_us,
        snap_candidates,
        preview_start_us: cue.start_us,
        preview_end_us: cue.end_us,
        dragged: false,
    });
    true
}

fn qicut_caption_timeline_snap_candidates(
    sequence: &QiCutSequence,
    caption_id: &str,
    sequence_duration_us: u64,
) -> Vec<u64> {
    let mut candidates = vec![0, sequence_duration_us];
    for track in &sequence.tracks {
        for clip in &track.clips {
            if let Some(end_us) = clip
                .timeline_duration_us()
                .and_then(|duration| clip.start_us.checked_add(duration))
            {
                candidates.extend([clip.start_us, end_us]);
            }
        }
        for cue in &track.captions {
            if cue.id != caption_id {
                candidates.extend([cue.start_us, cue.end_us]);
            }
        }
    }
    candidates.extend(
        sequence
            .markers
            .iter()
            .filter_map(|marker| qicut_timeline_marker_position_us(sequence, marker)),
    );
    candidates.sort_unstable();
    candidates.dedup();
    candidates
}

fn qicut_caption_timeline_time_at_x(drag: &QiCutCaptionTimelineDrag, cursor_x: i32) -> u64 {
    let width = drag.timeline_width_px.max(1.0);
    let elapsed_px = (cursor_x - drag.timeline_left).max(0) as f64;
    drag.view_start_us
        .saturating_add((elapsed_px / width * drag.view_duration_us as f64).round() as u64)
        .min(
            drag.sequence_duration_us
                .saturating_add(drag.view_duration_us),
        )
}

fn qicut_caption_snap_candidate(
    time_us: u64,
    candidates: &[u64],
    tolerance_us: u64,
) -> Option<u64> {
    candidates
        .iter()
        .copied()
        .map(|candidate| (time_us.abs_diff(candidate), candidate))
        .filter(|(distance, _)| *distance <= tolerance_us)
        .min_by_key(|(distance, candidate)| (*distance, *candidate))
        .map(|(_, candidate)| candidate)
}

fn qicut_caption_timeline_preview(
    drag: &QiCutCaptionTimelineDrag,
    cursor_x: i32,
) -> (u64, u64, Option<u64>) {
    let original_duration_us = drag.cue.end_us.saturating_sub(drag.cue.start_us).max(1);
    let mut snap_guide_us = None;
    let (start_us, end_us, snap_guide_us) = match drag.kind {
        QiCutCaptionTimelineDragKind::Move => {
            let delta_us = ((cursor_x - drag.start_x) as f64 / drag.timeline_width_px.max(1.0)
                * drag.view_duration_us as f64)
                .round() as i128;
            let start = (i128::from(drag.cue.start_us) + delta_us)
                .clamp(0, i128::from(drag.sequence_duration_us)) as u64;
            let mut snapped_start = if drag.snap_enabled {
                qicut_snap_timeline_time_us(start, drag.frame_rate, drag.sequence_duration_us)
            } else {
                start
            };
            if drag.snap_enabled {
                let base_start = snapped_start;
                let mut best: Option<(u64, u64, u64)> = None;
                for boundary in &drag.snap_candidates {
                    for candidate_start in
                        [Some(*boundary), boundary.checked_sub(original_duration_us)]
                            .into_iter()
                            .flatten()
                    {
                        let distance = base_start.abs_diff(candidate_start);
                        if distance <= drag.snap_tolerance_us
                            && best.is_none_or(|current| {
                                (distance, *boundary) < (current.0, current.1)
                            })
                        {
                            best = Some((distance, *boundary, candidate_start));
                        }
                    }
                }
                if let Some((_, boundary, candidate_start)) = best {
                    snapped_start = candidate_start;
                    snap_guide_us = Some(boundary);
                }
            }
            let end = snapped_start.saturating_add(original_duration_us);
            (snapped_start, end, snap_guide_us)
        }
        QiCutCaptionTimelineDragKind::TrimStart => {
            let proposed = qicut_caption_timeline_time_at_x(drag, cursor_x);
            let mut start = if drag.snap_enabled {
                qicut_snap_timeline_time_us(proposed, drag.frame_rate, drag.sequence_duration_us)
            } else {
                proposed
            };
            if drag.snap_enabled
                && let Some(boundary) = qicut_caption_snap_candidate(
                    start,
                    &drag.snap_candidates,
                    drag.snap_tolerance_us,
                )
            {
                start = boundary;
                snap_guide_us = Some(boundary);
            }
            let minimum_frame_us = qicut_minimum_timeline_frame_us(drag.frame_rate);
            let latest_start = drag.cue.end_us.saturating_sub(minimum_frame_us);
            let clamped_start = start.min(latest_start);
            let guide_us = (clamped_start == start).then_some(snap_guide_us).flatten();
            (clamped_start, drag.cue.end_us, guide_us)
        }
        QiCutCaptionTimelineDragKind::TrimEnd => {
            let proposed = qicut_caption_timeline_time_at_x(drag, cursor_x);
            let mut end = if drag.snap_enabled {
                qicut_snap_timeline_time_us(
                    proposed,
                    drag.frame_rate,
                    drag.sequence_duration_us
                        .saturating_add(drag.view_duration_us),
                )
            } else {
                proposed
            };
            if drag.snap_enabled
                && let Some(boundary) =
                    qicut_caption_snap_candidate(end, &drag.snap_candidates, drag.snap_tolerance_us)
            {
                end = boundary;
                snap_guide_us = Some(boundary);
            }
            let minimum_frame_us = qicut_minimum_timeline_frame_us(drag.frame_rate);
            let earliest_end = drag.cue.start_us.saturating_add(minimum_frame_us);
            let clamped_end = end.max(earliest_end);
            let guide_us = (clamped_end == end).then_some(snap_guide_us).flatten();
            (drag.cue.start_us, clamped_end, guide_us)
        }
    };
    (start_us, end_us, snap_guide_us)
}

pub(super) fn qicut_update_caption_timeline_drag(cursor_x: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some((kind, start_us, end_us, guide_us)) =
        state.timeline_caption_drag.as_mut().map(|drag| {
            drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
            let (start_us, end_us, guide_us) = qicut_caption_timeline_preview(drag, cursor_x);
            drag.preview_start_us = start_us;
            drag.preview_end_us = end_us;
            (drag.kind, start_us, end_us, guide_us)
        })
    else {
        return;
    };
    state.timeline_snap_guide_us = guide_us;
    state.status = match kind {
        QiCutCaptionTimelineDragKind::Move => format!(
            "Move caption to {:.3} seconds",
            start_us as f64 / 1_000_000.0
        ),
        QiCutCaptionTimelineDragKind::TrimStart => format!(
            "Trim caption start to {:.3} seconds",
            start_us as f64 / 1_000_000.0
        ),
        QiCutCaptionTimelineDragKind::TrimEnd => format!(
            "Trim caption end to {:.3} seconds",
            end_us as f64 / 1_000_000.0
        ),
    };
}

pub(super) fn qicut_finish_caption_timeline_drag(cursor_x: i32) -> Result<(), String> {
    let drag = {
        let Some(mut state) = qicut_lock_state() else {
            return Err("QiCut editor state is unavailable".to_owned());
        };
        let Some(mut drag) = state.timeline_caption_drag.take() else {
            return Ok(());
        };
        drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
        let (start_us, end_us, _) = qicut_caption_timeline_preview(&drag, cursor_x);
        drag.preview_start_us = start_us;
        drag.preview_end_us = end_us;
        state.timeline_snap_guide_us = None;
        drag
    };
    if !drag.dragged
        || (drag.preview_start_us == drag.cue.start_us && drag.preview_end_us == drag.cue.end_us)
    {
        return Ok(());
    }
    let mut cue = drag.cue.clone();
    cue.start_us = drag.preview_start_us;
    cue.end_us = drag.preview_end_us;
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetCaptionCue {
            sequence_id: drag.sequence_id,
            track_id: drag.track_id,
            cue,
        },
        "Moved or trimmed caption cue".to_owned(),
        drag.expected_revision,
    )
}

pub(super) fn qicut_cancel_caption_timeline_drag() {
    if let Some(mut state) = qicut_lock_state()
        && state.timeline_caption_drag.take().is_some()
    {
        state.timeline_snap_guide_us = None;
        state.status = "Caption drag cancelled".to_owned();
    }
}

pub(super) fn qicut_caption_timeline_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_caption_drag.is_some())
}

pub(super) fn qicut_timeline_preview_caption_range(
    state: &QiCutDesktopState,
    cue: &QiCutCaptionCue,
) -> Option<(u64, u64)> {
    let drag = state.timeline_caption_drag.as_ref()?;
    (drag.cue.id == cue.id).then_some((drag.preview_start_us, drag.preview_end_us))
}

pub(super) fn qicut_apply_selected_caption_animation_preset(
    preset: QiCutCaptionAnimationPreset,
) -> Result<(), String> {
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
    let caption_id = state
        .selected_caption_id
        .as_deref()
        .ok_or_else(|| "Select a caption cue first".to_owned())?;
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.captions.iter().any(|cue| cue.id == caption_id))
        .ok_or_else(|| "The selected caption cue no longer exists".to_owned())?;
    if track.kind != QiCutTrackKind::Captions {
        return Err("The selected cue does not belong to a captions track".to_owned());
    }
    if track.locked {
        return Err(format!("Captions track is locked: {}", track.id));
    }
    let sequence_id = sequence.id.clone();
    let track_id = track.id.clone();
    let (cue, styles) = qicut_update_caption_animation_preset(
        track,
        caption_id,
        preset,
        600,
        0,
        QiCutCaptionAnimationEasing::EaseOut,
    )?;
    drop(state);
    let status = match preset {
        QiCutCaptionAnimationPreset::None => "Removed caption animation preset".to_owned(),
        _ => format!("Applied caption animation preset {preset:?}"),
    };
    qicut_apply_command(
        QiCutEditCommand::SetCaptionCueAndStyles {
            sequence_id,
            track_id,
            cue,
            styles,
        },
        status,
    )
}

pub(super) fn qicut_apply_selected_caption_word_effect(
    effect: QiCutCaptionWordEffect,
) -> Result<(), String> {
    let (sequence_id, track, _) = qicut_selected_caption_track_snapshot()?;
    let styles = qicut_update_caption_word_effect_styles(
        &track.caption_styles,
        effect,
        Some(qicut_project::QICUT_CAPTION_WORD_EFFECT_DEFAULT_COLOR),
    )?;
    let track_id = track.id.clone();
    qicut_apply_command(
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        },
        format!("Applied caption word effect {}", effect.id()),
    )
}

pub(super) fn qicut_auto_time_selected_caption_words() -> Result<(), String> {
    let (sequence_id, track, _) = qicut_selected_caption_track_snapshot()?;
    let (captions, timed_word_count) = qicut_auto_time_caption_words(&track.captions)?;
    if timed_word_count == 0 {
        return Err("The captions track has no untimed words to estimate".to_owned());
    }
    let track_id = track.id.clone();
    qicut_apply_command(
        QiCutEditCommand::ReplaceTrackCaptions {
            sequence_id,
            track_id,
            captions,
            caption_header: track.caption_header,
            caption_language: track.caption_language,
            caption_label: track.caption_label,
            caption_notes: track.caption_notes,
            caption_regions: track.caption_regions,
            caption_styles: track.caption_styles,
        },
        format!("Estimated timestamps for {timed_word_count} caption words"),
    )
}

pub(super) fn qicut_apply_selected_caption_placement(
    placement: QiCutCaptionPlacementEdit,
    apply_to_track: bool,
) -> Result<(), String> {
    let (sequence_id, track, selected_cue_id) = qicut_selected_caption_track_snapshot()?;
    let track_id = track.id.clone();
    if apply_to_track {
        if track.captions.is_empty() {
            return Err("The captions track has no cues to update".to_owned());
        }
        let captions = track
            .captions
            .iter()
            .map(|cue| qicut_update_caption_cue_placement(cue, &placement))
            .collect::<Result<Vec<_>, _>>()?;
        qicut_apply_command(
            QiCutEditCommand::ReplaceTrackCaptions {
                sequence_id,
                track_id,
                captions,
                caption_header: track.caption_header,
                caption_language: track.caption_language,
                caption_label: track.caption_label,
                caption_notes: track.caption_notes,
                caption_regions: track.caption_regions,
                caption_styles: track.caption_styles,
            },
            "Updated placement for all captions".to_owned(),
        )
    } else {
        let caption_id = selected_cue_id.ok_or_else(|| {
            "Select one caption cue or apply the placement to the track".to_owned()
        })?;
        let cue = track
            .captions
            .iter()
            .find(|cue| cue.id == caption_id)
            .ok_or_else(|| "Selected caption cue no longer exists".to_owned())?;
        let cue = qicut_update_caption_cue_placement(cue, &placement)?;
        qicut_apply_command(
            QiCutEditCommand::SetCaptionCue {
                sequence_id,
                track_id,
                cue,
            },
            "Updated caption placement".to_owned(),
        )
    }
}

fn qicut_selected_caption_track_snapshot() -> Result<(String, QiCutTrack, Option<String>), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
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
    let selected_cue_id = state
        .selected_caption_id
        .as_ref()
        .filter(|caption_id| track.captions.iter().any(|cue| &cue.id == *caption_id))
        .cloned();
    Ok((sequence.id.clone(), track.clone(), selected_cue_id))
}

pub(super) fn qicut_saved_caption_looks() -> Result<Vec<QiCutSavedCaptionLook>, String> {
    QiCutCaptionLookStore::for_current_user()
        .and_then(|store| store.list())
        .map_err(|error| error.to_string())
}

pub(super) fn qicut_caption_style_apply_all() -> bool {
    QICUT_CAPTION_STYLE_APPLY_ALL.load(Ordering::Relaxed)
}

fn qicut_caption_style_batch_ids<'a>(
    state: &'a QiCutDesktopState,
    sequence_id: &str,
    track: &QiCutTrack,
) -> Option<&'a [String]> {
    let (batch_sequence_id, batch_track_id, caption_ids) = state.selected_caption_batch.as_ref()?;
    if batch_sequence_id != sequence_id
        || batch_track_id != &track.id
        || state.selected_caption_id.as_deref() != caption_ids.first().map(String::as_str)
        || caption_ids
            .iter()
            .any(|caption_id| !track.captions.iter().any(|cue| cue.id == *caption_id))
    {
        return None;
    }
    Some(caption_ids)
}

fn qicut_active_caption_style_batch_ids(
    sequence_id: &str,
    track: &QiCutTrack,
) -> Option<Vec<String>> {
    if qicut_caption_style_apply_all() {
        return None;
    }
    let state = qicut_lock_state()?;
    qicut_caption_style_batch_ids(&state, sequence_id, track).map(<[String]>::to_vec)
}

pub(super) fn qicut_caption_style_selection_count() -> usize {
    let Some(state) = qicut_lock_state() else {
        return 0;
    };
    let Some(project) = state.project.as_ref() else {
        return 0;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return 0;
    };
    let track = state
        .selected_caption_id
        .as_ref()
        .and_then(|caption_id| {
            sequence
                .tracks
                .iter()
                .find(|track| track.captions.iter().any(|cue| &cue.id == caption_id))
        })
        .or_else(|| {
            sequence
                .tracks
                .iter()
                .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
        });
    let Some(track) = track.filter(|track| track.kind == QiCutTrackKind::Captions) else {
        return 0;
    };
    qicut_caption_style_batch_ids(&state, &sequence.id, track).map_or_else(
        || {
            if state
                .selected_caption_id
                .as_ref()
                .is_some_and(|caption_id| track.captions.iter().any(|cue| &cue.id == caption_id))
            {
                1
            } else {
                0
            }
        },
        <[String]>::len,
    )
}

pub(super) fn qicut_select_caption_batch_for_visual_style(
    sequence_id: String,
    track_id: String,
    caption_ids: Vec<String>,
) -> Result<(), String> {
    if caption_ids.is_empty() || caption_ids.len() > QICUT_CAPTION_STYLE_BATCH_LIMIT {
        return Err(format!(
            "Select between 1 and {QICUT_CAPTION_STYLE_BATCH_LIMIT} caption cues for visual styling"
        ));
    }
    let mut unique_caption_ids = BTreeSet::new();
    for caption_id in &caption_ids {
        if !unique_caption_ids.insert(caption_id.as_str()) {
            return Err(format!(
                "A caption cue was selected more than once: {caption_id}"
            ));
        }
    }

    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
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
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id && track.kind == QiCutTrackKind::Captions)
        .ok_or_else(|| "The selected captions track no longer exists".to_owned())?;
    if track.locked {
        return Err(format!("Captions track is locked: {}", track.name));
    }
    for caption_id in &caption_ids {
        if !track.captions.iter().any(|cue| cue.id == *caption_id) {
            return Err(format!("Caption cue no longer exists: {caption_id}"));
        }
    }

    state.selected_sequence_id = Some(sequence_id.clone());
    state.selected_track_id = Some(track_id.clone());
    state.selected_caption_id = caption_ids.first().cloned();
    state.selected_caption_batch = Some((sequence_id, track_id, caption_ids));
    state.selected_clip_id = None;
    state.selected_clip_ids.clear();
    QICUT_CAPTION_STYLE_APPLY_ALL.store(false, Ordering::Relaxed);
    Ok(())
}

fn qicut_caption_style_target_cue(
    selected_cue_id: Option<String>,
) -> Result<Option<String>, String> {
    if qicut_caption_style_apply_all() {
        Ok(None)
    } else {
        selected_cue_id
            .map(Some)
            .ok_or_else(|| "Select a caption cue or switch the visual scope to all cues".to_owned())
    }
}

pub(super) fn qicut_set_caption_style_apply_all(apply_all: bool) -> Result<(), String> {
    if !apply_all {
        let (_, _, selected_cue_id) = qicut_selected_caption_track_snapshot()?;
        qicut_caption_style_target_cue(selected_cue_id)?;
    }
    QICUT_CAPTION_STYLE_APPLY_ALL.store(apply_all, Ordering::Relaxed);
    Ok(())
}

pub(super) fn qicut_save_selected_caption_look() -> Result<QiCutSavedCaptionLook, String> {
    let (_, track, selected_cue_id) = qicut_selected_caption_track_snapshot()?;
    let selected_cue_id = qicut_caption_style_target_cue(selected_cue_id)?;
    let style = selected_cue_id.as_deref().map_or_else(
        || qicut_caption_visual_style_from_styles(&track.caption_styles),
        |caption_id| qicut_caption_visual_style_for_cue(&track.caption_styles, caption_id),
    );
    let store = QiCutCaptionLookStore::for_current_user().map_err(|error| error.to_string())?;
    let looks = store.list().map_err(|error| error.to_string())?;
    let mut suffix = 1_u32;
    let name = loop {
        let candidate = format!("My Look {suffix}");
        if !looks.iter().any(|look| look.name == candidate) {
            break candidate;
        }
        suffix = suffix
            .checked_add(1)
            .ok_or_else(|| "No available saved-look name remains".to_owned())?;
    };
    store.save(&name, style).map_err(|error| error.to_string())
}

pub(super) fn qicut_apply_selected_saved_caption_look(look_id: &str) -> Result<(), String> {
    let look = QiCutCaptionLookStore::for_current_user()
        .and_then(|store| store.get(look_id))
        .map_err(|error| error.to_string())?;
    let (sequence_id, track, selected_cue_id) = qicut_selected_caption_track_snapshot()?;
    let selected_caption_batch = qicut_active_caption_style_batch_ids(&sequence_id, &track);
    let selected_cue_id = qicut_caption_style_target_cue(selected_cue_id)?;
    let track_id = track.id.clone();
    let command = if let Some(caption_ids) = selected_caption_batch {
        let (cues, styles) =
            qicut_update_caption_visual_styles_for_cues(&track, &caption_ids, &look.style)?;
        QiCutEditCommand::SetCaptionCuesAndStyles {
            sequence_id,
            track_id,
            cues,
            styles,
        }
    } else if let Some(caption_id) = selected_cue_id {
        let (cue, styles) =
            qicut_update_caption_visual_styles_for_cue(&track, &caption_id, &look.style)?;
        QiCutEditCommand::SetCaptionCueAndStyles {
            sequence_id,
            track_id,
            cue,
            styles,
        }
    } else {
        let styles = qicut_update_caption_visual_styles_for_track(&track, &look.style)?;
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        }
    };
    qicut_apply_command(command, format!("Applied saved caption look {}", look.name))
}

pub(super) fn qicut_delete_saved_caption_look(look_id: &str) -> Result<(), String> {
    QiCutCaptionLookStore::for_current_user()
        .and_then(|store| store.delete(look_id))
        .map_err(|error| error.to_string())
}

pub(super) fn qicut_apply_selected_caption_look(look: QiCutCaptionLook) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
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
    let selected_caption_batch = if qicut_caption_style_apply_all() {
        None
    } else {
        qicut_caption_style_batch_ids(&state, &sequence_id, track).map(<[String]>::to_vec)
    };
    let selected_cue = qicut_caption_style_target_cue(
        state
            .selected_caption_id
            .as_deref()
            .filter(|caption_id| {
                track
                    .captions
                    .iter()
                    .any(|cue| cue.id.as_str() == *caption_id)
            })
            .map(str::to_owned),
    )?;
    let command = if let Some(caption_ids) = selected_caption_batch {
        let (cues, styles) = qicut_update_caption_look_for_cues(track, &caption_ids, look)?;
        QiCutEditCommand::SetCaptionCuesAndStyles {
            sequence_id,
            track_id,
            cues,
            styles,
        }
    } else if let Some(caption_id) = selected_cue {
        let (cue, styles) = qicut_update_caption_look_for_cue(track, &caption_id, look)?;
        QiCutEditCommand::SetCaptionCueAndStyles {
            sequence_id,
            track_id,
            cue,
            styles,
        }
    } else {
        let styles = qicut_update_caption_look_styles(&track.caption_styles, look)?;
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        }
    };
    drop(state);
    qicut_apply_command(command, format!("Applied caption look {}", look.id()))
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

pub(super) struct QiCutCaptionTranscriptSnapshot {
    pub(super) manifest_path: PathBuf,
    pub(super) project_id: String,
    pub(super) revision: u64,
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) track: QiCutTrack,
}

pub(super) fn qicut_selected_caption_transcript_snapshot()
-> Result<QiCutCaptionTranscriptSnapshot, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .as_deref()
        .ok_or_else(|| "Select a sequence before opening transcript cutting".to_owned())?;
    let sequence = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let track_id = state
        .selected_caption_id
        .as_ref()
        .and_then(|caption_id| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .captions
                    .iter()
                    .any(|caption| &caption.id == caption_id)
                    .then_some(track.id.as_str())
            })
        })
        .or_else(|| state.selected_track_id.as_deref())
        .ok_or_else(|| "Select a captions track before opening transcript cutting".to_owned())?;
    qicut_caption_transcript_snapshot(&state, sequence_id, track_id)
}

pub(super) fn qicut_caption_transcript_snapshot_for_identity(
    manifest_path: &Path,
    project_id: &str,
    sequence_id: &str,
    track_id: &str,
) -> Result<QiCutCaptionTranscriptSnapshot, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.manifest_path.as_deref() != Some(manifest_path) {
        return Err(
            "The active QiCut project changed while transcript cutting was open".to_owned(),
        );
    }
    let active_project_id = state
        .project
        .as_ref()
        .map(|project| project.project_id.as_str())
        .ok_or_else(|| "No QiCut project is open".to_owned())?;
    if active_project_id != project_id {
        return Err(
            "The active QiCut project identity changed while transcript cutting was open"
                .to_owned(),
        );
    }
    qicut_caption_transcript_snapshot(&state, sequence_id, track_id)
}

fn qicut_caption_transcript_snapshot(
    state: &QiCutDesktopState,
    sequence_id: &str,
    track_id: &str,
) -> Result<QiCutCaptionTranscriptSnapshot, String> {
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "Save the project before opening transcript cutting".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id)
        .ok_or_else(|| "The selected captions track no longer exists".to_owned())?;
    if track.kind != QiCutTrackKind::Captions {
        return Err("Select a captions track before opening transcript cutting".to_owned());
    }
    Ok(QiCutCaptionTranscriptSnapshot {
        manifest_path,
        project_id: project.project_id.clone(),
        revision: project.revision,
        sequence_id: sequence.id.clone(),
        track_id: track.id.clone(),
        track: track.clone(),
    })
}

pub(super) fn qicut_selected_caption_visual_values() -> Option<[String; 18]> {
    let (track_id, styles, _) = qicut_selected_caption_styles()?;
    let state = qicut_lock_state()?;
    let sequence_id = state.selected_sequence_id.as_deref()?;
    let track = state
        .project
        .as_ref()?
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)?
        .tracks
        .iter()
        .find(|track| track.id == track_id)?;
    let selected_caption_id = if qicut_caption_style_apply_all() {
        None
    } else {
        qicut_caption_style_batch_ids(&state, sequence_id, track)
            .and_then(|caption_ids| caption_ids.first().cloned())
            .or_else(|| state.selected_caption_id.clone())
    };
    let visual = selected_caption_id.as_deref().map_or_else(
        || qicut_caption_visual_style_from_styles(&styles),
        |caption_id| qicut_caption_visual_style_for_cue(&styles, caption_id),
    );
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
        visual.outline_width_px.map_or_else(
            || {
                visual
                    .outline_width_em
                    .map_or_else(String::new, |width| format!("{width:.3}em"))
            },
            |width| width.to_string(),
        ),
        visual.outline_color.unwrap_or_default(),
        visual
            .opacity_percent
            .map_or_else(String::new, |opacity| opacity.to_string()),
        visual.letter_spacing_px.map_or_else(
            || {
                visual
                    .letter_spacing_em
                    .map_or_else(String::new, |spacing| format!("{spacing:.3}em"))
            },
            |spacing| format!("{spacing:.2}"),
        ),
        visual.shadow_offset_x_px.map_or_else(
            || {
                visual
                    .shadow_offset_x_em
                    .map_or_else(String::new, |offset| format!("{offset:.3}em"))
            },
            |offset| offset.to_string(),
        ),
        visual.shadow_offset_y_px.map_or_else(
            || {
                visual
                    .shadow_offset_y_em
                    .map_or_else(String::new, |offset| format!("{offset:.3}em"))
            },
            |offset| offset.to_string(),
        ),
        visual.shadow_blur_px.map_or_else(
            || {
                visual
                    .shadow_blur_em
                    .map_or_else(String::new, |blur| format!("{blur:.3}em"))
            },
            |blur| blur.to_string(),
        ),
        visual.shadow_color.unwrap_or_default(),
        visual
            .line_height_multiplier
            .map_or_else(String::new, |multiplier| format!("{multiplier:.3}")),
        visual
            .font_stretch_percent
            .map_or_else(String::new, |percent| percent.to_string()),
    ])
}

pub(super) fn qicut_apply_selected_caption_visual_style(
    values: [String; 18],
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
        opacity_percent,
        letter_spacing,
        shadow_offset_x,
        shadow_offset_y,
        shadow_blur,
        shadow_color,
        line_height_multiplier,
        font_stretch,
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
    let opacity_percent = opacity_percent.trim();
    let opacity_percent = if opacity_percent.is_empty() {
        None
    } else {
        Some(
            opacity_percent
                .parse::<u8>()
                .ok()
                .filter(|opacity| *opacity <= 100)
                .ok_or_else(|| "Caption opacity must be from 0 to 100 percent".to_owned())?,
        )
    };
    let letter_spacing = letter_spacing.trim();
    let (letter_spacing_px, letter_spacing_em) = if letter_spacing.is_empty() {
        (None, None)
    } else if let Some(number) = letter_spacing.strip_suffix("em") {
        let number = number
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (-1.0..=1.0).contains(value))
            .ok_or_else(|| "Letter spacing must be from -1 to 1 em".to_owned())?;
        (None, Some(number))
    } else {
        let number = letter_spacing
            .strip_suffix("px")
            .unwrap_or(letter_spacing)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (-64.0..=64.0).contains(value))
            .ok_or_else(|| {
                "Letter spacing must be from -64 to 64 pixels or -1 to 1 em".to_owned()
            })?;
        (Some(number), None)
    };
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
    let (outline_width_px, outline_width_em) = if outline_width.is_empty() {
        (None, None)
    } else if let Some(value) = outline_width.strip_suffix("em") {
        let value = value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (0.0..=0.4).contains(value))
            .ok_or_else(|| "Outline width must be from 0 to 0.4 em".to_owned())?;
        (None, Some(value))
    } else {
        let value = outline_width
            .strip_suffix("px")
            .unwrap_or(outline_width)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (0.0..=16.0).contains(value))
            .ok_or_else(|| "Outline width must be from 0 to 16 pixels or 0 to 0.4 em".to_owned())?;
        (Some(value.round() as u8), None)
    };
    let outline_color = outline_color.trim();
    let outline_color = (!outline_color.is_empty()).then(|| outline_color.to_owned());
    let parse_shadow_offset =
        |value: &str, label: &str| -> Result<(Option<i8>, Option<f64>), String> {
            let value = value.trim();
            if value.is_empty() {
                return Ok((None, None));
            }
            if let Some(number) = value.strip_suffix("em") {
                let number = number
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite() && (-2.0..=2.0).contains(value))
                    .ok_or_else(|| format!("{label} must be from -2 to 2 em"))?;
                return Ok((None, Some(number)));
            }
            let value = value
                .strip_suffix("px")
                .unwrap_or(value)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (-8.0..=8.0).contains(value))
                .ok_or_else(|| format!("{label} must be from -8 to 8 pixels or -2 to 2 em"))?;
            Ok((Some(value.round() as i8), None))
        };
    let parse_shadow_blur = |value: &str| -> Result<(Option<u8>, Option<f64>), String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok((None, None));
        }
        if let Some(number) = value.strip_suffix("em") {
            let number = number
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (0.0..=2.0).contains(value))
                .ok_or_else(|| "Shadow blur must be from 0 to 2 em".to_owned())?;
            return Ok((None, Some(number)));
        }
        let value = value
            .strip_suffix("px")
            .unwrap_or(value)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && (0.0..=8.0).contains(value))
            .ok_or_else(|| "Shadow blur must be from 0 to 8 pixels or 0 to 2 em".to_owned())?;
        Ok((Some(value.round() as u8), None))
    };
    let (shadow_offset_x_px, shadow_offset_x_em) =
        parse_shadow_offset(&shadow_offset_x, "Shadow X offset")?;
    let (shadow_offset_y_px, shadow_offset_y_em) =
        parse_shadow_offset(&shadow_offset_y, "Shadow Y offset")?;
    let (shadow_blur_px, shadow_blur_em) = parse_shadow_blur(&shadow_blur)?;
    let shadow_color = shadow_color.trim();
    let shadow_color = (!shadow_color.is_empty()).then(|| shadow_color.to_owned());
    let line_height_multiplier = line_height_multiplier.trim();
    let line_height_multiplier = if line_height_multiplier.is_empty() {
        None
    } else {
        Some(
            line_height_multiplier
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (0.5..=5.0).contains(value))
                .ok_or_else(|| "Line height must be from 0.5 to 5 times font size".to_owned())?,
        )
    };
    let font_stretch = font_stretch.trim();
    let font_stretch_percent = if font_stretch.is_empty() {
        None
    } else {
        Some(
            font_stretch
                .parse::<u8>()
                .ok()
                .filter(|percent| (50..=200).contains(percent))
                .ok_or_else(|| "Font stretch must be from 50 to 200 percent".to_owned())?,
        )
    };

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
    let selected_caption_batch = if qicut_caption_style_apply_all() {
        None
    } else {
        qicut_caption_style_batch_ids(&state, &sequence_id, track).map(<[String]>::to_vec)
    };
    let visual = QiCutCaptionVisualStyle {
        font_family,
        font_size_px: font_size,
        font_stretch_percent,
        line_height_multiplier,
        text_color,
        background_color,
        opacity_percent,
        letter_spacing_px,
        letter_spacing_em,
        font_weight,
        italic,
        underline,
        strike,
        outline_width_px,
        outline_width_em,
        outline_color,
        shadow_offset_x_px,
        shadow_offset_x_em,
        shadow_offset_y_px,
        shadow_offset_y_em,
        shadow_blur_px,
        shadow_blur_em,
        shadow_color,
    };
    let selected_caption_id = qicut_caption_style_target_cue(
        state
            .selected_caption_id
            .as_deref()
            .filter(|caption_id| {
                track
                    .captions
                    .iter()
                    .any(|cue| cue.id.as_str() == *caption_id)
            })
            .map(str::to_owned),
    )?;
    let command = if let Some(caption_ids) = selected_caption_batch {
        let (cues, styles) =
            qicut_update_caption_visual_styles_for_cues(track, &caption_ids, &visual)?;
        QiCutEditCommand::SetCaptionCuesAndStyles {
            sequence_id,
            track_id,
            cues,
            styles,
        }
    } else if let Some(caption_id) = selected_caption_id {
        let (cue, styles) =
            qicut_update_caption_visual_styles_for_cue(track, &caption_id, &visual)?;
        QiCutEditCommand::SetCaptionCueAndStyles {
            sequence_id,
            track_id,
            cue,
            styles,
        }
    } else {
        let styles = qicut_update_caption_visual_styles_for_track(track, &visual)?;
        QiCutEditCommand::SetCaptionStyles {
            sequence_id,
            track_id,
            styles,
        }
    };
    drop(state);
    qicut_apply_command(command, "Updated visual caption style".to_owned())
}

fn qicut_caption_styles_from_css(css: &str) -> Result<Vec<String>, String> {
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
    Ok(styles)
}

pub(super) fn qicut_save_selected_caption_styles(css: String) -> Result<(), String> {
    let styles = qicut_caption_styles_from_css(&css)?;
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
        state.selected_caption_batch = None;
        state.selected_caption_id = Some(caption_id);
    }
    Ok(())
}

pub(super) fn qicut_save_selected_caption(
    text: String,
    settings: String,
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
    let settings = settings
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    qicut_project::qicut_validate_webvtt_cue_settings(&settings)?;
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let caption_id = state
        .selected_caption_id
        .clone()
        .ok_or_else(|| "Select a caption cue before saving".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let (sequence_id, track_id, webvtt_id) = project
        .sequences
        .iter()
        .find_map(|sequence| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .captions
                    .iter()
                    .find(|cue| cue.id == caption_id)
                    .map(|cue| (sequence.id.clone(), track.id.clone(), cue.webvtt_id.clone()))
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
                webvtt_id,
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
    let (track_id, enabled, muted, locked, collapsed) = {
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
        (
            track.id.clone(),
            track.enabled,
            track.muted,
            track.locked,
            track.collapsed,
        )
    };
    let command = match property {
        QiCutDesktopTrackState::Enabled => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: Some(!enabled),
            muted: None,
            locked: None,
            collapsed: None,
        },
        QiCutDesktopTrackState::Muted => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: None,
            muted: Some(!muted),
            locked: None,
            collapsed: None,
        },
        QiCutDesktopTrackState::Locked => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: None,
            muted: None,
            locked: Some(!locked),
            collapsed: None,
        },
        QiCutDesktopTrackState::Collapsed => QiCutEditCommand::SetTrackState {
            track_id: track_id.clone(),
            enabled: None,
            muted: None,
            locked: None,
            collapsed: Some(!collapsed),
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
        QiCutDesktopTrackState::Collapsed => (
            if collapsed {
                "Expanded track"
            } else {
                "Collapsed track"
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

pub(super) fn qicut_visible_track_audio_role_state(
    visible_row: usize,
) -> Result<(QiCutTrackKind, Option<QiCutAudioRole>), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before editing track audio role".to_owned())?;
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let track = sequence
        .tracks
        .get(track_index)
        .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
    Ok((track.kind, track.audio_role_override))
}

pub(super) fn qicut_visible_track_has_gaps(visible_row: usize) -> Result<bool, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before closing track gaps".to_owned())?;
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let track = sequence
        .tracks
        .get(track_index)
        .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
    if track.locked {
        return Ok(false);
    }

    let mut clips = track.clips.iter().collect::<Vec<_>>();
    clips.sort_by_key(|clip| clip.start_us);
    let mut previous_end_us = 0_u64;
    for clip in clips {
        if clip.start_us > previous_end_us.saturating_add(1_000) {
            return Ok(true);
        }
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| format!("Clip has an invalid source range: {}", clip.id))?;
        let end_us = clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| format!("Clip timeline range overflows: {}", clip.id))?;
        previous_end_us = previous_end_us.max(end_us);
    }
    Ok(false)
}

pub(super) fn qicut_visible_track_gap_at(
    visible_row: usize,
    at_us: u64,
) -> Result<Option<(String, u64, u64)>, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before closing a track gap".to_owned())?;
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let track = sequence
        .tracks
        .get(track_index)
        .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
    if track.locked {
        return Ok(None);
    }

    let mut clips = track.clips.iter().collect::<Vec<_>>();
    clips.sort_by_key(|clip| clip.start_us);
    let mut previous_end_us = 0_u64;
    for clip in clips {
        if clip.start_us > previous_end_us.saturating_add(1_000)
            && at_us >= previous_end_us
            && at_us < clip.start_us
        {
            return Ok(Some((track.id.clone(), previous_end_us, clip.start_us)));
        }
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| format!("Clip has an invalid source range: {}", clip.id))?;
        let end_us = clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| format!("Clip timeline range overflows: {}", clip.id))?;
        previous_end_us = previous_end_us.max(end_us);
    }
    Ok(None)
}

pub(super) fn qicut_visible_track_paste_available(visible_row: usize) -> Result<bool, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Ok(false);
    }
    let Some(clipboard) = state.timeline_clipboard.as_ref() else {
        return Ok(false);
    };
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before pasting clips".to_owned())?;
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let track = sequence
        .tracks
        .get(track_index)
        .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
    if track.locked {
        return Ok(false);
    }
    let has_clips = !clipboard.items.is_empty();
    let has_captions = !clipboard.captions.is_empty();
    Ok(if has_clips && !has_captions {
        track.kind != QiCutTrackKind::Captions
            && clipboard
                .items
                .iter()
                .all(|item| item.track_kind.is_none_or(|kind| kind == track.kind))
    } else if has_captions && !has_clips {
        track.kind == QiCutTrackKind::Captions
    } else {
        false
    })
}

pub(super) fn qicut_visible_track_can_delete(visible_row: usize) -> Result<bool, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
        .ok_or_else(|| "Select a sequence before removing a track".to_owned())?;
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let track = sequence
        .tracks
        .get(track_index)
        .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
    Ok(sequence.tracks.len() > 1 && !track.locked)
}

pub(super) fn qicut_add_track_above_visible_row(
    visible_row: usize,
    kind: QiCutTrackKind,
) -> Result<(), String> {
    let kind_name = match kind {
        QiCutTrackKind::Video => "Video",
        QiCutTrackKind::Audio => "Audio",
        QiCutTrackKind::Overlay => "Overlay",
        QiCutTrackKind::Captions => "Captions",
    };
    let (sequence_id, index, track_id, name) = {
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
            .ok_or_else(|| "Select a sequence before adding a track".to_owned())?;
        let index = state.timeline_track_scroll.saturating_add(visible_row);
        if sequence.tracks.get(index).is_none() {
            return Err("The visible track row no longer exists".to_owned());
        }
        let mut ordinal = sequence
            .tracks
            .iter()
            .filter(|track| track.kind == kind)
            .count()
            + 1;
        let name = loop {
            let candidate = format!("{kind_name} {ordinal}");
            if !sequence.tracks.iter().any(|track| track.name == candidate) {
                break candidate;
            }
            ordinal += 1;
        };
        let track_id = format!(
            "qicut_track_{:x}_{}_{}",
            qicut_timestamp(),
            sequence.tracks.len(),
            index
        );
        (sequence.id.clone(), index, track_id, name)
    };
    qicut_apply_command(
        QiCutEditCommand::CreateTrack {
            sequence_id,
            track_id: track_id.clone(),
            name: name.clone(),
            kind,
            index: Some(index),
        },
        format!("Add {kind_name} track: {name}"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id);
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_delete_visible_track(visible_row: usize) -> Result<(), String> {
    let (sequence_id, track_id, track_name, index) = {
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
            .ok_or_else(|| "Select a sequence before removing a track".to_owned())?;
        let index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        if sequence.tracks.len() <= 1 {
            return Err("A sequence must retain at least one track".to_owned());
        }
        if track.locked {
            return Err("A locked track cannot be removed".to_owned());
        }
        let clip_count = track.clips.len();
        let caption_count = track.captions.len();
        (
            sequence.id.clone(),
            track.id.clone(),
            format!("{} ({clip_count} clips, {caption_count} cues)", track.name),
            index,
        )
    };
    qicut_apply_command(
        QiCutEditCommand::DeleteTrack {
            sequence_id: sequence_id.clone(),
            track_id: track_id.clone(),
        },
        format!("Remove track: {track_name}"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .get(index.min(sequence.tracks.len().saturating_sub(1)))
                })
                .map(|track| track.id.clone())
        });
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_set_visible_track_audio_role(
    visible_row: usize,
    role: Option<QiCutAudioRole>,
) -> Result<(), String> {
    let (track_id, current_role) = {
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
            .ok_or_else(|| "Select a sequence before editing track audio role".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        if track.kind == QiCutTrackKind::Captions && role.is_some() {
            return Err("Caption tracks cannot have an audio stem role".to_owned());
        }
        (track.id.clone(), track.audio_role_override)
    };
    if current_role == role {
        return Ok(());
    }
    let role_name = match role {
        Some(QiCutAudioRole::Voice) => "Voice",
        Some(QiCutAudioRole::Music) => "Music",
        Some(QiCutAudioRole::Sfx) => "Sound effects",
        Some(QiCutAudioRole::Footage) => "Footage",
        None => "Automatic",
    };
    qicut_apply_command(
        QiCutEditCommand::SetTrackAudioRole { track_id, role },
        format!("Set audio stem role: {role_name}"),
    )
}

pub(super) fn qicut_set_visible_track_height(
    visible_row: usize,
    height_px: Option<u16>,
) -> Result<(), String> {
    let (sequence_id, track_id, effective_height_px) = {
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
            .ok_or_else(|| "Select a sequence before resizing a track".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        (
            sequence.id.clone(),
            track.id.clone(),
            height_px.unwrap_or_else(|| track.timeline_height_px(track_index)),
        )
    };
    qicut_apply_command(
        QiCutEditCommand::SetTrackHeight {
            sequence_id,
            track_id,
            height_px,
        },
        height_px.map_or_else(
            || format!("Reset track height to {effective_height_px}px"),
            |height| format!("Set track height to {height}px"),
        ),
    )
}

pub(super) fn qicut_begin_timeline_track_resize(visible_row: usize, cursor_y: i32) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.timeline_track_resize.is_some()
        || state.timeline_drag.is_some()
        || state.timeline_marquee.is_some()
        || state.timeline_scrub.is_some()
        || state.timeline_range_drag.is_some()
    {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return false;
    };
    let track_index = state.timeline_track_scroll.saturating_add(visible_row);
    let Some(track) = sequence.tracks.get(track_index) else {
        return false;
    };
    let minimum_height_px = if track.kind == QiCutTrackKind::Video && track_index == 0 {
        qicut_project::QICUT_MAIN_VIDEO_TRACK_HEIGHT_MIN_PX
    } else {
        qicut_project::QICUT_TRACK_HEIGHT_MIN_PX
    };
    state.timeline_track_resize = Some(QiCutTimelineTrackResize {
        sequence_id: sequence.id.clone(),
        track_id: track.id.clone(),
        start_y: cursor_y,
        original_height_px: track.timeline_height_px(track_index),
        current_height_px: track.timeline_height_px(track_index),
        minimum_height_px,
    });
    true
}

pub(super) fn qicut_begin_timeline_panel_resize(cursor_y: i32) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.canvas_panel_open
        || state.timeline_panel_resize.is_some()
        || state.timeline_track_resize.is_some()
        || state.timeline_drag.is_some()
        || state.timeline_marquee.is_some()
        || state.timeline_scrub.is_some()
        || state.timeline_range_drag.is_some()
    {
        return false;
    }
    let height_px = super::qicut_timeline::qicut_timeline_panel_height_px();
    state.timeline_panel_resize = Some(QiCutTimelinePanelResize {
        start_y: cursor_y,
        original_height_px: height_px,
        current_height_px: height_px,
    });
    true
}

pub(super) fn qicut_update_timeline_panel_resize(cursor_y: i32, client_height: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(resize) = state.timeline_panel_resize.as_mut() else {
        return;
    };
    let maximum_height_px = (client_height - 156).max(150);
    let delta = resize.start_y.saturating_sub(cursor_y);
    resize.current_height_px = resize
        .original_height_px
        .saturating_add(delta)
        .clamp(150, maximum_height_px);
    super::qicut_timeline::qicut_set_timeline_panel_height_px(resize.current_height_px);
}

pub(super) fn qicut_finish_timeline_panel_resize(cursor_y: i32, client_height: i32) {
    qicut_update_timeline_panel_resize(cursor_y, client_height);
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_panel_resize = None;
    }
}

pub(super) fn qicut_cancel_timeline_panel_resize() {
    if let Some(mut state) = qicut_lock_state()
        && let Some(resize) = state.timeline_panel_resize.take()
    {
        super::qicut_timeline::qicut_set_timeline_panel_height_px(resize.original_height_px);
    }
}

pub(super) fn qicut_timeline_panel_resize_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_panel_resize.is_some())
}

pub(super) fn qicut_update_timeline_track_resize(cursor_y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.timeline_track_resize.as_mut() else {
        return;
    };
    let delta = cursor_y.saturating_sub(drag.start_y);
    drag.current_height_px = (i32::from(drag.original_height_px) + delta).clamp(
        i32::from(drag.minimum_height_px),
        i32::from(qicut_project::QICUT_TRACK_HEIGHT_MAX_PX),
    ) as u16;
}

pub(super) fn qicut_finish_timeline_track_resize(cursor_y: i32) -> Result<(), String> {
    qicut_update_timeline_track_resize(cursor_y);
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(drag) = state.timeline_track_resize.take() else {
        return Ok(());
    };
    if drag.current_height_px == drag.original_height_px {
        return Ok(());
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SetTrackHeight {
            sequence_id: drag.sequence_id,
            track_id: drag.track_id,
            height_px: Some(drag.current_height_px),
        },
        format!("Resized track to {}px", drag.current_height_px),
    )
}

pub(super) fn qicut_cancel_timeline_track_resize() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_track_resize = None;
    }
}

pub(super) fn qicut_timeline_track_resize_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_track_resize.is_some())
}

pub(super) fn qicut_begin_timeline_track_reorder(
    visible_row: usize,
    cursor_x: i32,
    cursor_y: i32,
) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.timeline_track_reorder.is_some()
        || state.timeline_track_resize.is_some()
        || state.timeline_panel_resize.is_some()
        || state.timeline_drag.is_some()
        || state.timeline_marquee.is_some()
        || state.timeline_scrub.is_some()
        || state.timeline_range_drag.is_some()
        || state.timeline_keyframe_drag.is_some()
        || state.canvas_panel_open
        || state.review_panel_open
    {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return false;
    };
    let source_index = state.timeline_track_scroll.saturating_add(visible_row);
    let Some(track) = sequence.tracks.get(source_index) else {
        return false;
    };
    state.timeline_track_reorder = Some(QiCutTimelineTrackReorder {
        sequence_id: sequence.id.clone(),
        track_id: track.id.clone(),
        insertion_index: None,
        start_x: cursor_x,
        start_y: cursor_y,
        dragged: false,
    });
    true
}

pub(super) fn qicut_update_timeline_track_reorder(
    cursor_x: i32,
    cursor_y: i32,
    track_area_top: i32,
    client_right: i32,
) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(reorder) = state.timeline_track_reorder.as_ref() else {
        return;
    };
    let moved_x = cursor_x.saturating_sub(reorder.start_x).unsigned_abs();
    let moved_y = cursor_y.saturating_sub(reorder.start_y).unsigned_abs();
    let dragged = reorder.dragged || moved_x.max(moved_y) >= 6;
    let sequence_id = reorder.sequence_id.clone();
    let project_insertion_index = if dragged
        && (8..client_right).contains(&cursor_x)
        && (track_area_top
            ..track_area_top + super::qicut_timeline::qicut_timeline_track_viewport_height_px())
            .contains(&cursor_y)
    {
        state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
            })
            .and_then(|sequence| {
                let offset_y = cursor_y - track_area_top;
                super::qicut_timeline::qicut_visible_track_rows_for_state(
                    sequence,
                    state.timeline_track_scroll,
                    &state,
                    None,
                )
                .into_iter()
                .find(|row| {
                    (row.y_offset..row.y_offset + row.visible_height_px).contains(&offset_y)
                })
                .map(|row| {
                    let midpoint = row.y_offset + row.visible_height_px / 2;
                    if offset_y < midpoint {
                        row.track_index
                    } else {
                        row.track_index.saturating_add(1)
                    }
                })
            })
    } else {
        None
    };
    if dragged {
        state.selected_track_id = state
            .timeline_track_reorder
            .as_ref()
            .map(|reorder| reorder.track_id.clone());
    }
    if let Some(reorder) = state.timeline_track_reorder.as_mut() {
        reorder.dragged = dragged;
        reorder.insertion_index = project_insertion_index;
    }
}

pub(super) fn qicut_finish_timeline_track_reorder() -> Result<bool, String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(reorder) = state.timeline_track_reorder.take() else {
        return Ok(false);
    };
    if !reorder.dragged {
        return Ok(false);
    }
    let Some(insertion_index) = reorder.insertion_index else {
        return Ok(false);
    };
    let source_index = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == reorder.sequence_id)
        })
        .and_then(|sequence| {
            sequence
                .tracks
                .iter()
                .position(|track| track.id == reorder.track_id)
        })
        .ok_or_else(|| "The dragged track no longer exists".to_owned())?;
    let destination_index =
        insertion_index.saturating_sub(usize::from(source_index < insertion_index));
    if destination_index == source_index {
        return Ok(false);
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::MoveTrack {
            sequence_id: reorder.sequence_id,
            track_id: reorder.track_id,
            destination_index,
        },
        "Reordered track".to_owned(),
    )?;
    Ok(true)
}

pub(super) fn qicut_cancel_timeline_track_reorder() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_track_reorder = None;
    }
}

pub(super) fn qicut_timeline_track_reorder_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_track_reorder.is_some())
}

pub(super) fn qicut_set_visible_track_height_preset(
    visible_row: usize,
    preset: qicut_project::QiCutTrackHeightPreset,
) -> Result<(), String> {
    let height_px = {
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
            .ok_or_else(|| "Select a sequence before resizing a track".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        track.height_for_preset(track_index, preset)
    };
    qicut_set_visible_track_height(visible_row, Some(height_px))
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
    let magnet = qicut_timeline_magnet_applies_to_track(&sequence_id, &track_id);
    let linkage = qicut_lock_state().is_some_and(|state| state.timeline_linkage_enabled);
    qicut_add_asset_clip_to_track(
        &asset_id,
        &sequence_id,
        &track_id,
        start_us,
        magnet,
        linkage,
    )
}

fn qicut_add_asset_clip_to_track(
    asset_id: &str,
    sequence_id: &str,
    track_id: &str,
    start_us: u64,
    magnet: bool,
    linkage: bool,
) -> Result<(), String> {
    let (_, project, active_sequence_id) = qicut_operation_context()?;
    if active_sequence_id != sequence_id {
        return Err("The selected sequence changed before media placement".to_owned());
    }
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
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id)
        .ok_or_else(|| "The destination track no longer exists".to_owned())?;
    let expected_track_kind = if asset.kind == QiCutAssetKind::Audio {
        QiCutTrackKind::Audio
    } else {
        QiCutTrackKind::Video
    };
    let compatible_track = track.enabled
        && !track.locked
        && (track.kind == expected_track_kind
            || (expected_track_kind == QiCutTrackKind::Video
                && track.kind == QiCutTrackKind::Overlay));
    if !compatible_track {
        return Err(
            "The destination track is disabled, locked, or incompatible with this media".to_owned(),
        );
    }
    let is_main_track = sequence
        .tracks
        .iter()
        .find(|candidate| candidate.kind == QiCutTrackKind::Video)
        .is_some_and(|main_track| main_track.id == track_id);
    let insertion_us = if magnet && is_main_track {
        qicut_resolve_timeline_magnet_insert_us(&track.clips, start_us)
            .map_err(|error| error.to_string())?
    } else {
        start_us
    };
    let duration_us = asset.duration_us.unwrap_or(5_000_000).max(1);
    insertion_us
        .checked_add(duration_us)
        .ok_or_else(|| "Media clip end time overflows the sequence time range".to_owned())?;
    let clip_id = format!("clip_{:x}", qicut_timestamp());
    qicut_apply_command(
        QiCutEditCommand::AddClip {
            sequence_id: sequence_id.to_owned(),
            track_id: track_id.to_owned(),
            clip: QiCutClip {
                id: clip_id.clone(),
                link_group_id: None,
                source: QiCutClipSource::Asset {
                    asset_id: asset_id.to_owned(),
                },
                start_us: insertion_us,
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
                motion_presets: Vec::new(),
                animation_offset_us: 0,
            },
            magnet,
            linkage,
        },
        format!("Placed media at {:.3}s", insertion_us as f64 / 1_000_000.0),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = Some(track_id.to_owned());
        state.selected_clip_id = Some(clip_id.clone());
        state.selected_clip_ids = vec![clip_id];
        state.selected_caption_id = None;
    }
    Ok(())
}

pub(super) fn qicut_begin_timeline_asset_drop(
    asset_id: String,
    cursor_x: i32,
    cursor_y: i32,
) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.busy
        || state.canvas_panel_open
        || state.review_panel_open
        || state.timeline_asset_drop.is_some()
        || state.timeline_drag.is_some()
        || state.timeline_marquee.is_some()
        || state.timeline_scrub.is_some()
        || state.timeline_range_drag.is_some()
        || state.timeline_keyframe_drag.is_some()
        || state.timeline_track_resize.is_some()
        || state.timeline_track_reorder.is_some()
        || state.timeline_panel_resize.is_some()
    {
        return false;
    }
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    if !project.assets.iter().any(|asset| asset.id == asset_id) {
        return false;
    }
    let Some(sequence_id) = state.selected_sequence_id.as_ref().filter(|sequence_id| {
        project
            .sequences
            .iter()
            .any(|sequence| &sequence.id == *sequence_id)
    }) else {
        return false;
    };
    state.timeline_asset_drop = Some(QiCutTimelineAssetDrop {
        asset_id,
        sequence_id: sequence_id.clone(),
        preview: None,
        start_x: cursor_x,
        start_y: cursor_y,
        dragged: false,
    });
    true
}

pub(super) fn qicut_update_timeline_asset_drop(
    cursor_x: i32,
    cursor_y: i32,
    client_right: i32,
    client_bottom: i32,
) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.timeline_asset_drop.as_ref() else {
        return;
    };
    let moved_x = cursor_x.saturating_sub(drag.start_x).unsigned_abs();
    let moved_y = cursor_y.saturating_sub(drag.start_y).unsigned_abs();
    let dragged = drag.dragged || moved_x.max(moved_y) >= 6;
    let asset_id = drag.asset_id.clone();
    let sequence_id = drag.sequence_id.clone();
    let timeline_top = super::qicut_timeline::qicut_timeline_top(client_bottom);
    let track_area_top = timeline_top + 54;
    let timeline_left = 390;
    let timeline_width =
        (client_right - qicut_inspector_panel_width(client_right) - timeline_left - 12).max(1)
            as f64;
    let preview_and_snap = if dragged
        && (timeline_left..=timeline_left + timeline_width as i32).contains(&cursor_x)
        && (track_area_top
            ..track_area_top + super::qicut_timeline::qicut_timeline_track_viewport_height_px())
            .contains(&cursor_y)
    {
        state.project.as_ref().and_then(|project| {
            let asset = project.assets.iter().find(|asset| asset.id == asset_id)?;
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)?;
            let (track_index, _) = super::qicut_timeline::qicut_track_index_at_y_for_state(
                sequence,
                state.timeline_track_scroll,
                &state,
                cursor_y - track_area_top,
            )?;
            let track = sequence.tracks.get(track_index)?;
            let expected_kind = if asset.kind == QiCutAssetKind::Audio {
                QiCutTrackKind::Audio
            } else {
                QiCutTrackKind::Video
            };
            let compatible_track = track.enabled
                && !track.locked
                && (track.kind == expected_kind
                    || (expected_kind == QiCutTrackKind::Video
                        && track.kind == QiCutTrackKind::Overlay));
            if !compatible_track {
                return None;
            }
            let duration_us = asset.duration_us.unwrap_or(5_000_000).max(1);
            let sequence_duration_us =
                super::qicut_timeline::qicut_timeline_display_duration_us(sequence);
            let (view_start_us, view_duration_us) =
                super::qicut_timeline::qicut_timeline_view_range(
                    sequence_duration_us,
                    state.timeline_zoom,
                    state.timeline_scroll_us,
                );
            let elapsed_px = (cursor_x - timeline_left).clamp(0, timeline_width as i32);
            let elapsed_fraction = elapsed_px as f64 / timeline_width;
            let proposed_start_us = view_start_us
                .saturating_add((elapsed_fraction * view_duration_us as f64).round() as u64)
                .min(sequence_duration_us);
            let tolerance_us = ((u128::from(view_duration_us) * 8) / timeline_width as u128)
                .min(u128::from(u64::MAX)) as u64;
            let snapped_start_us = state.timeline_snap_enabled.then(|| {
                qicut_snap_clip_start_for_duration(
                    sequence,
                    duration_us,
                    proposed_start_us,
                    tolerance_us,
                )
            });
            let start_us = snapped_start_us.flatten().unwrap_or(proposed_start_us);
            let magnet = state.timeline_magnet_enabled
                && sequence
                    .tracks
                    .iter()
                    .find(|candidate| candidate.kind == QiCutTrackKind::Video)
                    .is_some_and(|main_track| main_track.id == track.id);
            let linkage = state.timeline_linkage_enabled;
            let start_us = if magnet {
                qicut_resolve_timeline_magnet_insert_us(&track.clips, start_us).ok()?
            } else {
                start_us
            };
            let snap_guide_us = if magnet {
                Some(start_us)
            } else {
                snapped_start_us
                    .flatten()
                    .filter(|_| state.timeline_snap_enabled)
            };
            Some((
                QiCutTimelineAssetDropPreview {
                    track_id: track.id.clone(),
                    start_us,
                    duration_us,
                    magnet,
                    linkage,
                },
                snap_guide_us,
            ))
        })
    } else {
        None
    };
    if dragged
        && !state
            .timeline_asset_drop
            .as_ref()
            .is_some_and(|drag| drag.dragged)
    {
        qicut_stop_playback_locked(&mut state);
    }
    state.timeline_snap_guide_us = preview_and_snap
        .as_ref()
        .and_then(|(_, snap_guide_us)| *snap_guide_us);
    if let Some(drag) = state.timeline_asset_drop.as_mut() {
        drag.dragged = dragged;
        drag.preview = preview_and_snap.map(|(preview, _)| preview);
    }
}

pub(super) fn qicut_finish_timeline_asset_drop(
    cursor_x: i32,
    cursor_y: i32,
    client_right: i32,
    client_bottom: i32,
) -> Result<bool, String> {
    qicut_update_timeline_asset_drop(cursor_x, cursor_y, client_right, client_bottom);
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let Some(drag) = state.timeline_asset_drop.take() else {
        return Ok(false);
    };
    state.timeline_snap_guide_us = None;
    if !drag.dragged {
        return Ok(false);
    }
    let Some(preview) = drag.preview else {
        state.status = "Drop media onto a compatible unlocked timeline track".to_owned();
        return Ok(false);
    };
    drop(state);
    qicut_add_asset_clip_to_track(
        &drag.asset_id,
        &drag.sequence_id,
        &preview.track_id,
        preview.start_us,
        preview.magnet,
        preview.linkage,
    )?;
    Ok(true)
}

pub(super) fn qicut_cancel_timeline_asset_drop() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_asset_drop = None;
        state.timeline_snap_guide_us = None;
    }
}

pub(super) fn qicut_timeline_asset_drop_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_asset_drop.is_some())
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
        state.timeline_caption_drag = None;
        state.timeline_marquee = None;
    }
}

pub(super) fn qicut_delete_selected_track() -> Result<(), String> {
    let (sequence_id, track_id, track_name, index) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before deleting a track".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        if sequence.tracks.len() <= 1 {
            return Err("A sequence must retain at least one track".to_owned());
        }
        let track_id = state
            .selected_track_id
            .as_ref()
            .ok_or_else(|| "Select a track before deleting it".to_owned())?;
        let index = sequence
            .tracks
            .iter()
            .position(|track| &track.id == track_id)
            .ok_or_else(|| "The selected track no longer exists".to_owned())?;
        let track = &sequence.tracks[index];
        if track.locked {
            return Err("A locked track cannot be removed".to_owned());
        }
        let clip_count = track.clips.len();
        let cue_count = track.captions.len();
        (
            sequence_id,
            track.id.clone(),
            format!("{} ({clip_count} clips, {cue_count} cues)", track.name),
            index,
        )
    };
    qicut_apply_command(
        QiCutEditCommand::DeleteTrack {
            sequence_id: sequence_id.clone(),
            track_id,
        },
        format!("Deleted track: {track_name}"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_track_id = state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .get(index.min(sequence.tracks.len().saturating_sub(1)))
                })
                .map(|track| track.id.clone())
        });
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
        if state
            .timeline_speed_mode_clip_id
            .as_deref()
            .is_some_and(|mode_clip_id| mode_clip_id != drag_start.clip_id)
        {
            state.timeline_speed_mode_clip_id = None;
        }
        if matches!(
            drag_start.kind,
            QiCutTimelineDragKind::Move | QiCutTimelineDragKind::Slip
        ) {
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
                    state.timeline_caption_drag = None;
                    state.timeline_snap_guide_us = None;
                    return true;
                }
                state.selected_clip_ids.push(drag_start.clip_id.clone());
            } else {
                state.selected_clip_ids = vec![drag_start.clip_id.clone()];
            }
        } else if matches!(
            drag_start.kind,
            QiCutTimelineDragKind::TrimStart
                | QiCutTimelineDragKind::TrimEnd
                | QiCutTimelineDragKind::SpeedStart
                | QiCutTimelineDragKind::SpeedEnd
        ) {
            if !state
                .selected_clip_ids
                .iter()
                .any(|clip_id| clip_id == &drag_start.clip_id)
            {
                if drag_start.additive_selection {
                    state.selected_clip_ids.push(drag_start.clip_id.clone());
                } else {
                    state.selected_clip_ids = vec![drag_start.clip_id.clone()];
                }
            }
        } else {
            state.selected_clip_ids = vec![drag_start.clip_id.clone()];
        }
        state.selected_clip_id = Some(drag_start.clip_id.clone());
        let source_track_id = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            })
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == drag_start.clip_id))
                    .map(|track| track.id.clone())
            });
        let Some(source_track_id) = source_track_id else {
            state.status = "The selected clip is no longer on the active sequence".to_owned();
            return true;
        };
        let trim_targets = if matches!(
            drag_start.kind,
            QiCutTimelineDragKind::TrimStart | QiCutTimelineDragKind::TrimEnd
        ) {
            let result = (|| {
                let project = state
                    .project
                    .as_ref()
                    .ok_or_else(|| "The active project is unavailable".to_owned())?;
                let sequence = project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
                    .ok_or_else(|| "The selected sequence is unavailable".to_owned())?;
                let mut targets = Vec::with_capacity(state.selected_clip_ids.len());
                for clip_id in &state.selected_clip_ids {
                    let Some((track, clip)) = sequence.tracks.iter().find_map(|track| {
                        track
                            .clips
                            .iter()
                            .find(|clip| &clip.id == clip_id)
                            .map(|clip| (track, clip))
                    }) else {
                        return Err("Selection changed; select the clips again".to_owned());
                    };
                    if track.locked {
                        return Err(format!(
                            "Cannot trim selection: track is locked ({})",
                            track.name
                        ));
                    }
                    let source_limit_us = match &clip.source {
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
                    };
                    targets.push(QiCutTimelineTrimTarget {
                        clip_id: clip.id.clone(),
                        start_us: clip.start_us,
                        source_in_us: clip.source_in_us,
                        source_out_us: clip.source_out_us,
                        source_limit_us,
                        playback_rate: clip.playback_rate,
                    });
                }
                Ok(targets)
            })();
            match result {
                Ok(targets) => targets,
                Err(error) => {
                    state.status = error;
                    return true;
                }
            }
        } else {
            Vec::new()
        };
        let move_targets = if matches!(
            drag_start.kind,
            QiCutTimelineDragKind::Move | QiCutTimelineDragKind::Slip
        ) {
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
            state.status = if matches!(drag_start.kind, QiCutTimelineDragKind::Slip) {
                format!(
                    "Selected {} clips · Alt-drag to slip · Ctrl-click to remove",
                    move_targets.len()
                )
            } else {
                format!(
                    "Selected {} clips · drag to move · Ctrl-click to remove",
                    move_targets.len()
                )
            };
        }
        state.selected_caption_id = None;
        state.timeline_scrub = None;
        state.playhead_us = drag_start.start_us;
        let snap_enabled = state.timeline_snap_enabled;
        state.timeline_snap_guide_us = None;
        state.timeline_drag = Some(QiCutTimelineDrag {
            clip_id: drag_start.clip_id,
            source_track_id,
            preview_track_id: None,
            move_targets,
            preview_move_starts: HashMap::new(),
            preview_move_tracks: HashMap::new(),
            trim_targets,
            moving_clip_ids,
            preview_start_us: None,
            preview_trim_delta_us: None,
            preview_playback_rate: None,
            source_duration_us: drag_start.source_duration_us,
            kind: drag_start.kind,
            start_x: drag_start.start_x,
            original_start_us: drag_start.start_us,
            pointer_us_at_start: drag_start.pointer_us_at_start,
            playback_rate: drag_start.playback_rate,
            timeline_duration_us: drag_start.timeline_duration_us,
            timeline_width_px: drag_start.timeline_width_px,
            snap_enabled,
            magnet_enabled: state.timeline_magnet_enabled,
            linkage_enabled: state.timeline_linkage_enabled,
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

fn qicut_clip_drag_preview_track_id(
    state: &QiCutDesktopState,
    drag: &QiCutTimelineDrag,
) -> Option<String> {
    if !matches!(drag.kind, QiCutTimelineDragKind::Move) || drag.move_targets.is_empty() {
        return None;
    }
    let project = state.project.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let hover_y_offset = state.timeline_hover_track_y_offset?;
    let (track_index, _) = super::qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        state,
        hover_y_offset,
    )?;
    let track = sequence.tracks.get(track_index)?;
    if track.id == drag.source_track_id || track.locked || !track.enabled {
        return None;
    }
    for target in &drag.move_targets {
        let source_track = sequence.tracks.iter().find(|source_track| {
            source_track
                .clips
                .iter()
                .any(|clip| clip.id == target.clip_id)
        })?;
        if source_track.id != drag.source_track_id {
            return None;
        }
        let clip = source_track
            .clips
            .iter()
            .find(|clip| clip.id == target.clip_id)?;
        let compatible = match &clip.source {
            QiCutClipSource::Asset { asset_id } => {
                let kind = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == *asset_id)?
                    .kind;
                match kind {
                    QiCutAssetKind::Audio => track.kind == QiCutTrackKind::Audio,
                    QiCutAssetKind::Video | QiCutAssetKind::Image => {
                        matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    }
                }
            }
            QiCutClipSource::Composition { .. } => {
                matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
            }
        };
        if !compatible {
            return None;
        }
    }
    Some(track.id.clone())
}

pub(super) fn qicut_update_clip_drag(cursor_x: i32) {
    if let Some(mut state) = qicut_lock_state() {
        let mut preview_playback_rate = None;
        let mut update =
            state.timeline_drag.as_ref().map(|drag| {
                let preview_trim_delta_us = matches!(
                    drag.kind,
                    QiCutTimelineDragKind::TrimStart | QiCutTimelineDragKind::TrimEnd
                )
                .then(|| qicut_drag_delta(drag, cursor_x));
                let (label, delta_us) = match drag.kind {
                    QiCutTimelineDragKind::Move => (
                        if drag.move_targets.len() > 1 {
                            "Move selection"
                        } else {
                            "Move"
                        },
                        qicut_drag_delta(drag, cursor_x),
                    ),
                    QiCutTimelineDragKind::Slip => (
                        if drag.move_targets.len() > 1 {
                            "Slip selection"
                        } else {
                            "Slip source"
                        },
                        qicut_drag_delta(drag, cursor_x).saturating_neg(),
                    ),
                    QiCutTimelineDragKind::TrimStart => (
                        if drag.trim_targets.len() > 1 {
                            "Trim selection start"
                        } else {
                            "Trim start"
                        },
                        qicut_drag_source_delta(drag, cursor_x),
                    ),
                    QiCutTimelineDragKind::TrimEnd => (
                        if drag.trim_targets.len() > 1 {
                            "Trim selection end"
                        } else {
                            "Trim end"
                        },
                        qicut_drag_source_delta(drag, cursor_x),
                    ),
                    QiCutTimelineDragKind::SpeedStart | QiCutTimelineDragKind::SpeedEnd => {
                        let Some((
                            playback_rate,
                            preview_start_us,
                            preview_duration_us,
                            snap_guide_us,
                        )) = qicut_timeline_speed::qicut_speed_drag_preview(&state, drag, cursor_x)
                        else {
                            return ("Speed edge reached its limit".to_owned(), None, None, None);
                        };
                        preview_playback_rate = Some(playback_rate);
                        let speed = f64::from(playback_rate.numerator)
                            / f64::from(playback_rate.denominator);
                        return (
                            format!(
                                "Speed {speed:.3}× · {:.3}s",
                                preview_duration_us as f64 / 1_000_000.0
                            ),
                            snap_guide_us,
                            Some(preview_start_us),
                            None,
                        );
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
                            None,
                        );
                    }
                }
                (
                    format!("{label} by {:.3} seconds", delta_us as f64 / 1_000_000.0),
                    None,
                    matches!(drag.kind, QiCutTimelineDragKind::Move)
                        .then(|| qicut_drag_start_us(drag, cursor_x)),
                    preview_trim_delta_us,
                )
            });
        let preview_track_id = state
            .timeline_drag
            .as_ref()
            .and_then(|drag| qicut_clip_drag_preview_track_id(&state, drag));
        let mut preview_move_starts = HashMap::new();
        let mut preview_move_tracks = HashMap::new();
        if let Some(drag) = state.timeline_drag.as_ref()
            && matches!(
                drag.kind,
                QiCutTimelineDragKind::SpeedStart | QiCutTimelineDragKind::SpeedEnd
            )
            && let Some(playback_rate) = preview_playback_rate
        {
            let preview_duration_us = state.project.as_ref().and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
                    .and_then(|sequence| {
                        sequence
                            .tracks
                            .iter()
                            .flat_map(|track| &track.clips)
                            .find(|clip| clip.id == drag.clip_id)
                    })
                    .and_then(|clip| {
                        let mut preview_clip = clip.clone();
                        preview_clip.playback_rate = playback_rate;
                        preview_clip.timeline_duration_us()
                    })
            });
            if let Some(duration_us) = preview_duration_us {
                preview_move_starts = qicut_timeline_speed::qicut_speed_ripple_preview_starts(
                    &state,
                    drag,
                    duration_us,
                );
            }
        }
        if let Some(drag) = state.timeline_drag.as_ref()
            && matches!(drag.kind, QiCutTimelineDragKind::Move)
            && drag.magnet_enabled
            && let Some(start_us) = update.as_ref().and_then(|(_, _, start_us, _)| *start_us)
            && let (Some(project), Some(sequence_id)) = (
                state.project.as_ref(),
                state.selected_sequence_id.as_deref(),
            )
            && project
                .sequences
                .iter()
                .any(|sequence| sequence.id == sequence_id)
        {
            let targets = qicut_drag_move_targets(drag, start_us);
            let pointer_us = qicut_drag_pointer_time(drag, cursor_x);
            match qicut_plan_timeline_magnet_move(
                project,
                sequence_id,
                &targets,
                preview_track_id.as_deref(),
                pointer_us,
                drag.linkage_enabled,
            ) {
                Ok(plan) => {
                    match qicut_plan_timeline_rider_track_preview(
                        project,
                        sequence_id,
                        &targets,
                        &plan,
                        preview_track_id.as_deref(),
                        drag.linkage_enabled,
                    ) {
                        Ok(previews) => {
                            preview_move_tracks = previews
                                .into_iter()
                                .map(|preview| (preview.clip_id.clone(), preview))
                                .collect();
                        }
                        Err(error) => {
                            if let Some((status, guide_us, preview_start_us, _)) = update.as_mut() {
                                *status = format!("{status} · rider preview: {error}");
                                *guide_us = None;
                                *preview_start_us = None;
                            }
                        }
                    }
                    preview_move_starts = plan
                        .into_iter()
                        .map(|target| (target.clip_id, target.start_us))
                        .collect();
                }
                Err(error) => {
                    if let Some((status, guide_us, preview_start_us, _)) = update.as_mut() {
                        *status = format!("{status} · magnet: {error}");
                        *guide_us = None;
                        *preview_start_us = None;
                    }
                }
            }
        } else if let Some(drag) = state.timeline_drag.as_ref()
            && matches!(drag.kind, QiCutTimelineDragKind::Move)
            && drag.linkage_enabled
            && let Some(start_us) = update.as_ref().and_then(|(_, _, start_us, _)| *start_us)
            && let (Some(project), Some(sequence_id)) = (
                state.project.as_ref(),
                state.selected_sequence_id.as_deref(),
            )
        {
            let targets = qicut_drag_move_targets(drag, start_us);
            match qicut_plan_timeline_linkage_move(project, sequence_id, &targets, true) {
                Ok(plan) => {
                    match qicut_plan_timeline_rider_track_preview(
                        project,
                        sequence_id,
                        &targets,
                        &plan,
                        None,
                        true,
                    ) {
                        Ok(previews) => {
                            preview_move_tracks = previews
                                .into_iter()
                                .map(|preview| (preview.clip_id.clone(), preview))
                                .collect();
                        }
                        Err(error) => {
                            if let Some((status, guide_us, preview_start_us, _)) = update.as_mut() {
                                *status = format!("{status} · rider preview: {error}");
                                *guide_us = None;
                                *preview_start_us = None;
                            }
                        }
                    }
                    preview_move_starts = plan
                        .into_iter()
                        .map(|target| (target.clip_id, target.start_us))
                        .collect();
                }
                Err(error) => {
                    if let Some((status, guide_us, preview_start_us, _)) = update.as_mut() {
                        *status = format!("{status} · linkage: {error}");
                        *guide_us = None;
                        *preview_start_us = None;
                    }
                }
            }
        }
        if let Some((status, guide_us, preview_start_us, preview_trim_delta_us)) = update {
            state.status = status;
            state.timeline_snap_guide_us = guide_us;
            if let Some(drag) = state.timeline_drag.as_mut() {
                drag.preview_start_us = preview_start_us;
                drag.preview_track_id = preview_track_id;
                drag.preview_move_starts = preview_move_starts;
                drag.preview_move_tracks = preview_move_tracks;
                drag.preview_trim_delta_us = preview_trim_delta_us;
                drag.preview_playback_rate = preview_playback_rate;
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
    if let Some(start_us) = drag.preview_move_starts.get(clip_id) {
        return Some(*start_us);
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

pub(super) fn qicut_timeline_preview_clip_range(
    state: &QiCutDesktopState,
    clip: &QiCutClip,
) -> Option<(u64, u64)> {
    let drag = state.timeline_drag.as_ref()?;
    match drag.kind {
        QiCutTimelineDragKind::Move => Some((
            qicut_timeline_preview_start(state, &clip.id)?,
            clip.timeline_duration_us()?,
        )),
        QiCutTimelineDragKind::TrimStart | QiCutTimelineDragKind::TrimEnd => {
            let target = drag
                .trim_targets
                .iter()
                .find(|target| target.clip_id == clip.id)?;
            let timeline_delta_us = drag.preview_trim_delta_us?;
            let edge = if matches!(drag.kind, QiCutTimelineDragKind::TrimStart) {
                QiCutClipTrimEdge::Start
            } else {
                QiCutClipTrimEdge::End
            };
            let source_edge_us = qicut_timeline_trim_source_edge(target, edge, timeline_delta_us);
            let mut preview_clip = clip.clone();
            match edge {
                QiCutClipTrimEdge::Start => preview_clip.source_in_us = source_edge_us,
                QiCutClipTrimEdge::End => preview_clip.source_out_us = source_edge_us,
            }
            let old_duration_us = clip.timeline_duration_us()?;
            let new_duration_us = preview_clip.timeline_duration_us()?;
            let start_us = if edge == QiCutClipTrimEdge::Start {
                u64::try_from(
                    i128::from(target.start_us) + i128::from(old_duration_us)
                        - i128::from(new_duration_us),
                )
                .ok()?
            } else {
                target.start_us
            };
            Some((start_us, new_duration_us))
        }
        QiCutTimelineDragKind::SpeedStart | QiCutTimelineDragKind::SpeedEnd => {
            if let Some(start_us) = drag.preview_move_starts.get(&clip.id) {
                return Some((*start_us, clip.timeline_duration_us()?));
            }
            let playback_rate = drag.preview_playback_rate?;
            let project = state.project.as_ref()?;
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
            let primary_clip = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|candidate| candidate.id == drag.clip_id)?;
            let is_linked_preview = clip.id == primary_clip.id
                || (drag.linkage_enabled
                    && primary_clip.link_group_id.is_some()
                    && clip.link_group_id == primary_clip.link_group_id);
            if !is_linked_preview {
                return None;
            }
            let mut preview_clip = clip.clone();
            preview_clip.playback_rate = playback_rate;
            let duration_us = preview_clip.timeline_duration_us()?;
            let edge_start = matches!(drag.kind, QiCutTimelineDragKind::SpeedStart);
            let start_us = if edge_start
                && !qicut_timeline_speed::qicut_speed_drag_magnet_applies(state, drag)
            {
                clip.start_us
                    .checked_add(clip.timeline_duration_us()?)?
                    .checked_sub(duration_us)?
            } else if clip.id == drag.clip_id {
                drag.preview_start_us.unwrap_or(clip.start_us)
            } else {
                clip.start_us
            };
            Some((start_us, duration_us))
        }
        QiCutTimelineDragKind::Slip => None,
    }
}

pub(super) fn qicut_timeline_preview_clip_source_range(
    state: &QiCutDesktopState,
    clip: &QiCutClip,
) -> (u64, u64) {
    let Some(drag) = state.timeline_drag.as_ref() else {
        return (clip.source_in_us, clip.source_out_us);
    };
    let edge = match drag.kind {
        QiCutTimelineDragKind::TrimStart => QiCutClipTrimEdge::Start,
        QiCutTimelineDragKind::TrimEnd => QiCutClipTrimEdge::End,
        QiCutTimelineDragKind::Move
        | QiCutTimelineDragKind::Slip
        | QiCutTimelineDragKind::SpeedStart
        | QiCutTimelineDragKind::SpeedEnd => {
            return (clip.source_in_us, clip.source_out_us);
        }
    };
    let Some(timeline_delta_us) = drag.preview_trim_delta_us else {
        return (clip.source_in_us, clip.source_out_us);
    };
    let Some(target) = drag
        .trim_targets
        .iter()
        .find(|target| target.clip_id == clip.id)
    else {
        return (clip.source_in_us, clip.source_out_us);
    };
    let source_edge_us = qicut_timeline_trim_source_edge(target, edge, timeline_delta_us);
    match edge {
        QiCutClipTrimEdge::Start => (source_edge_us, clip.source_out_us),
        QiCutClipTrimEdge::End => (clip.source_in_us, source_edge_us),
    }
}

fn qicut_timeline_trim_source_edge(
    target: &QiCutTimelineTrimTarget,
    edge: QiCutClipTrimEdge,
    timeline_delta_us: i64,
) -> u64 {
    let source_delta_us =
        qicut_source_delta_for_playback_rate(timeline_delta_us, target.playback_rate);
    match edge {
        QiCutClipTrimEdge::Start => {
            let source_in_us = if source_delta_us < 0 {
                target
                    .source_in_us
                    .saturating_sub(source_delta_us.unsigned_abs())
            } else {
                target.source_in_us.saturating_add(source_delta_us as u64)
            };
            source_in_us.min(target.source_out_us.saturating_sub(1))
        }
        QiCutClipTrimEdge::End => {
            let source_out_us = if source_delta_us < 0 {
                target
                    .source_out_us
                    .saturating_sub(source_delta_us.unsigned_abs())
            } else {
                target.source_out_us.saturating_add(source_delta_us as u64)
            }
            .max(target.source_in_us.saturating_add(1));
            target
                .source_limit_us
                .map_or(source_out_us, |limit| source_out_us.min(limit))
        }
    }
}

fn qicut_clip_trim_targets(
    drag: &QiCutTimelineDrag,
    edge: QiCutClipTrimEdge,
    cursor_x: i32,
) -> Vec<QiCutClipTrimTarget> {
    let timeline_delta_us = qicut_drag_delta(drag, cursor_x);
    drag.trim_targets
        .iter()
        .map(|target| QiCutClipTrimTarget {
            clip_id: target.clip_id.clone(),
            source_edge_us: qicut_timeline_trim_source_edge(target, edge, timeline_delta_us),
        })
        .collect()
}

pub(super) fn qicut_cancel_clip_drag() {
    if let Some(mut state) = qicut_lock_state()
        && state.timeline_drag.take().is_some()
    {
        state.timeline_snap_guide_us = None;
        state.status = "Clip drag cancelled".to_owned();
    }
}

pub(super) fn qicut_clip_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_drag.is_some())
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
            let pointer_us = qicut_drag_pointer_time(&drag, cursor_x);
            let destination_track_id = drag
                .preview_track_id
                .as_ref()
                .filter(|track_id| *track_id != &drag.source_track_id)
                .cloned();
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
            if predicted_start == drag.original_start_us && destination_track_id.is_none() {
                if !drag.magnet_enabled || pointer_us == drag.pointer_us_at_start {
                    return Ok(());
                }
                let (_, project, sequence_id) = qicut_operation_context()?;
                let targets = qicut_drag_move_targets(&drag, predicted_start);
                let planned = qicut_plan_timeline_magnet_move(
                    &project,
                    &sequence_id,
                    &targets,
                    None,
                    pointer_us,
                    drag.linkage_enabled,
                )
                .map_err(|error| error.to_string())?;
                let current_starts = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)
                    .into_iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .flat_map(|track| &track.clips)
                    .map(|clip| (clip.id.as_str(), clip.start_us))
                    .collect::<HashMap<_, _>>();
                if planned.iter().all(|target| {
                    current_starts
                        .get(target.clip_id.as_str())
                        .is_some_and(|start_us| *start_us == target.start_us)
                }) {
                    return Ok(());
                }
            }
            if drag.magnet_enabled {
                let (_, _, sequence_id) = qicut_operation_context()?;
                let targets = qicut_drag_move_targets(&drag, predicted_start);
                return qicut_apply_command(
                    QiCutEditCommand::MagnetMoveClips {
                        sequence_id,
                        destination_track_id,
                        targets,
                        pointer_us,
                        linkage: drag.linkage_enabled,
                    },
                    if predicted_start != requested_start_us {
                        format!(
                            "Moved {} clip{} with main-track magnet to {:.3} seconds",
                            drag.move_targets.len(),
                            if drag.move_targets.len() == 1 {
                                ""
                            } else {
                                "s"
                            },
                            predicted_start as f64 / 1_000_000.0
                        )
                    } else {
                        format!(
                            "Moved {} clip{} with main-track magnet",
                            drag.move_targets.len(),
                            if drag.move_targets.len() == 1 {
                                ""
                            } else {
                                "s"
                            }
                        )
                    },
                );
            }
            if let Some(destination_track_id) = destination_track_id {
                if drag.move_targets.len() == 1 {
                    return qicut_apply_command(
                        QiCutEditCommand::MoveClipToTrack {
                            clip_id: drag.clip_id,
                            destination_track_id,
                            start_us: requested_start_us,
                            snap_tolerance_us: drag.snap_enabled.then_some(drag.snap_tolerance_us),
                            linkage: drag.linkage_enabled,
                        },
                        if predicted_start != requested_start_us {
                            format!(
                                "Moved clip to another track at {:.3} seconds",
                                predicted_start as f64 / 1_000_000.0
                            )
                        } else {
                            format!(
                                "Moved clip to another track at {:.3} seconds",
                                requested_start_us as f64 / 1_000_000.0
                            )
                        },
                    );
                }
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
                    QiCutEditCommand::MoveClipsToTrack {
                        sequence_id,
                        destination_track_id,
                        targets,
                        linkage: drag.linkage_enabled,
                    },
                    if predicted_start != requested_start_us {
                        format!(
                            "Moved {} selected clips to another track at {:.3} seconds",
                            drag.move_targets.len(),
                            predicted_start as f64 / 1_000_000.0
                        )
                    } else {
                        format!(
                            "Moved {} selected clips to another track at {:.3} seconds",
                            drag.move_targets.len(),
                            requested_start_us as f64 / 1_000_000.0
                        )
                    },
                );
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
                        linkage: drag.linkage_enabled,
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
                    linkage: drag.linkage_enabled,
                }
            } else {
                QiCutEditCommand::MoveClip {
                    clip_id: drag.clip_id,
                    start_us: requested_start_us,
                    linkage: drag.linkage_enabled,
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
            let targets = qicut_clip_trim_targets(&drag, QiCutClipTrimEdge::Start, cursor_x);
            if targets.iter().all(|target| {
                drag.trim_targets
                    .iter()
                    .find(|original| original.clip_id == target.clip_id)
                    .is_some_and(|original| target.source_edge_us == original.source_in_us)
            }) {
                return Ok(());
            }
            let (_, _, sequence_id) = qicut_operation_context()?;
            qicut_apply_command(
                QiCutEditCommand::TrimClips {
                    sequence_id,
                    edge: QiCutClipTrimEdge::Start,
                    targets,
                    linkage: drag.linkage_enabled,
                },
                format!(
                    "Trimmed {} clip start{}",
                    drag.trim_targets.len(),
                    if drag.trim_targets.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            )
        }
        QiCutTimelineDragKind::TrimEnd => {
            let targets = qicut_clip_trim_targets(&drag, QiCutClipTrimEdge::End, cursor_x);
            if targets.iter().all(|target| {
                drag.trim_targets
                    .iter()
                    .find(|original| original.clip_id == target.clip_id)
                    .is_some_and(|original| target.source_edge_us == original.source_out_us)
            }) {
                return Ok(());
            }
            let (_, _, sequence_id) = qicut_operation_context()?;
            qicut_apply_command(
                QiCutEditCommand::TrimClips {
                    sequence_id,
                    edge: QiCutClipTrimEdge::End,
                    targets,
                    linkage: drag.linkage_enabled,
                },
                format!(
                    "Trimmed {} clip end{}",
                    drag.trim_targets.len(),
                    if drag.trim_targets.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            )
        }
        QiCutTimelineDragKind::SpeedStart | QiCutTimelineDragKind::SpeedEnd => {
            let Some(playback_rate) = drag.preview_playback_rate else {
                return Ok(());
            };
            if playback_rate == drag.playback_rate {
                return Ok(());
            }
            let edge = if matches!(drag.kind, QiCutTimelineDragKind::SpeedStart) {
                QiCutClipTrimEdge::Start
            } else {
                QiCutClipTrimEdge::End
            };
            let speed = f64::from(playback_rate.numerator) / f64::from(playback_rate.denominator);
            qicut_apply_command(
                QiCutEditCommand::SetClipPlaybackRateAtEdge {
                    clip_id: drag.clip_id,
                    playback_rate,
                    edge,
                    magnet: drag.magnet_enabled,
                    linkage: drag.linkage_enabled,
                },
                format!("Changed clip speed to {speed:.3}×"),
            )
        }
        QiCutTimelineDragKind::Slip => {
            let timeline_delta_us = qicut_drag_delta(&drag, cursor_x).saturating_neg();
            if timeline_delta_us == 0 {
                return Ok(());
            }
            let (_, _, sequence_id) = qicut_operation_context()?;
            let clip_ids = drag.moving_clip_ids.into_iter().collect::<Vec<_>>();
            qicut_apply_command(
                QiCutEditCommand::SlipClips {
                    sequence_id,
                    clip_ids: clip_ids.clone(),
                    timeline_delta_us,
                    linkage: drag.linkage_enabled,
                },
                format!(
                    "Slipped {} selected clip{} source {}",
                    clip_ids.len(),
                    if clip_ids.len() == 1 { "" } else { "s" },
                    if timeline_delta_us > 0 {
                        "earlier"
                    } else {
                        "later"
                    }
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

fn qicut_drag_pointer_time(drag: &QiCutTimelineDrag, cursor_x: i32) -> u64 {
    if drag.timeline_width_px <= 0.0 {
        return drag.pointer_us_at_start;
    }
    u64::try_from(
        i128::from(drag.pointer_us_at_start) + i128::from(qicut_drag_delta(drag, cursor_x)),
    )
    .unwrap_or(0)
}

fn qicut_drag_move_targets(
    drag: &QiCutTimelineDrag,
    preview_anchor_us: u64,
) -> Vec<QiCutClipMoveTarget> {
    let moving_forward = preview_anchor_us >= drag.original_start_us;
    let delta_us = preview_anchor_us.abs_diff(drag.original_start_us);
    drag.move_targets
        .iter()
        .map(|target| QiCutClipMoveTarget {
            clip_id: target.clip_id.clone(),
            start_us: if moving_forward {
                target.start_us.saturating_add(delta_us)
            } else {
                target.start_us.saturating_sub(delta_us)
            },
        })
        .collect()
}

fn qicut_drag_source_delta(drag: &QiCutTimelineDrag, cursor_x: i32) -> i64 {
    qicut_source_delta_for_playback_rate(qicut_drag_delta(drag, cursor_x), drag.playback_rate)
}

fn qicut_source_delta_for_playback_rate(
    timeline_delta_us: i64,
    playback_rate: QiCutRational,
) -> i64 {
    let source_delta_us = timeline_delta_us as f64 * f64::from(playback_rate.numerator)
        / f64::from(playback_rate.denominator);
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
        state.timeline_caption_drag = None;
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

pub(super) fn qicut_add_timeline_marker() -> Result<(), String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    let (playhead_us, mut selected_clip_ids) = qicut_lock_state()
        .map(|state| (state.playhead_us, state.selected_clip_ids.clone()))
        .unwrap_or_default();
    if let Some(selected_clip_id) =
        qicut_lock_state().and_then(|state| state.selected_clip_id.clone())
        && !selected_clip_ids.contains(&selected_clip_id)
    {
        selected_clip_ids.push(selected_clip_id);
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let time_us = qicut_snap_timeline_time_us(
        playhead_us,
        sequence.frame_rate,
        super::qicut_timeline::qicut_timeline_display_duration_us(sequence),
    );
    let source_clip = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| {
            selected_clip_ids.contains(&clip.id)
                && clip.timeline_duration_us().is_some_and(|duration_us| {
                    playhead_us >= clip.start_us
                        && playhead_us < clip.start_us.saturating_add(duration_us)
                })
        });
    let anchor = source_clip.map_or(QiCutTimelineMarkerAnchor::Sequence { time_us }, |clip| {
        QiCutTimelineMarkerAnchor::Clip {
            clip_id: clip.id.clone(),
            source_time_us: qicut_timeline_marker_source_time_at(clip, time_us),
        }
    });
    if let Some(existing) = sequence
        .markers
        .iter()
        .find(|marker| match (&marker.anchor, &anchor) {
            (
                QiCutTimelineMarkerAnchor::Sequence {
                    time_us: existing_time_us,
                },
                QiCutTimelineMarkerAnchor::Sequence {
                    time_us: new_time_us,
                },
            ) => existing_time_us.abs_diff(*new_time_us) < 500,
            (
                QiCutTimelineMarkerAnchor::Clip {
                    clip_id: existing_clip_id,
                    source_time_us: existing_time_us,
                },
                QiCutTimelineMarkerAnchor::Clip {
                    clip_id: new_clip_id,
                    source_time_us: new_time_us,
                },
            ) => existing_clip_id == new_clip_id && existing_time_us.abs_diff(*new_time_us) < 500,
            _ => false,
        })
    {
        let marker_id = existing.id.clone();
        if let Some(mut state) = qicut_lock_state() {
            state.selected_timeline_marker_id = Some(marker_id);
            state.status = "A marker already exists at the playhead".to_owned();
        }
        return Ok(());
    }
    let marker = QiCutTimelineMarker {
        id: format!("timeline_marker_{:x}", qicut_timestamp()),
        anchor,
        name: None,
        color: QiCutTimelineMarkerColor::Blue,
    };
    let marker_id = marker.id.clone();
    qicut_apply_command(
        QiCutEditCommand::SetTimelineMarker {
            sequence_id,
            marker,
        },
        format!(
            "Added marker at {:.3} seconds",
            time_us as f64 / 1_000_000.0
        ),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_timeline_marker_id = Some(marker_id);
    }
    Ok(())
}

pub(super) fn qicut_delete_selected_timeline_marker() -> Result<bool, String> {
    let Some((sequence_id, marker_id)) = qicut_lock_state().and_then(|state| {
        let marker_id = state.selected_timeline_marker_id.clone()?;
        let sequence_id = state.selected_sequence_id.clone()?;
        Some((sequence_id, marker_id))
    }) else {
        return Ok(false);
    };
    qicut_apply_command(
        QiCutEditCommand::RemoveTimelineMarker {
            sequence_id,
            marker_id: marker_id.clone(),
        },
        "Removed timeline marker".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state()
        && state.selected_timeline_marker_id.as_deref() == Some(marker_id.as_str())
    {
        state.selected_timeline_marker_id = None;
    }
    Ok(true)
}

pub(super) fn qicut_navigate_timeline_marker(direction: i8) -> Result<bool, String> {
    if !matches!(direction, -1 | 1) {
        return Err("Marker navigation direction must be -1 or 1".to_owned());
    }
    let (sequence, playhead_us) = qicut_lock_state()
        .and_then(|state| {
            let project = state.project.as_ref()?;
            let sequence_id = state.selected_sequence_id.as_deref()?;
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)?
                .clone();
            Some((sequence, state.playhead_us))
        })
        .ok_or_else(|| "Open a sequence before navigating markers".to_owned())?;
    let mut placed = sequence
        .markers
        .iter()
        .filter_map(|marker| {
            Some((
                qicut_timeline_marker_position_us(&sequence, marker)?,
                marker.id.clone(),
            ))
        })
        .collect::<Vec<_>>();
    placed.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    let target = if direction > 0 {
        let threshold_us = playhead_us.saturating_add(1_000);
        placed
            .into_iter()
            .find(|(time_us, _)| *time_us > threshold_us)
    } else {
        let threshold_us = playhead_us.saturating_sub(1_000);
        placed
            .into_iter()
            .rev()
            .find(|(time_us, _)| *time_us < threshold_us)
    };
    let Some((time_us, marker_id)) = target else {
        if let Some(mut state) = qicut_lock_state() {
            state.status = if direction > 0 {
                "No later timeline marker".to_owned()
            } else {
                "No earlier timeline marker".to_owned()
            };
        }
        return Ok(false);
    };
    if let Some(mut state) = qicut_lock_state() {
        qicut_stop_playback_locked(&mut state);
        state.playhead_us = time_us;
        state.selected_timeline_marker_id = Some(marker_id);
        state.status = format!("Marker: {:.3} seconds", time_us as f64 / 1_000_000.0);
    }
    Ok(true)
}

pub(super) fn qicut_selected_timeline_marker_snapshot()
-> Result<(String, QiCutTimelineMarker), String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    let marker_id = qicut_lock_state()
        .and_then(|state| state.selected_timeline_marker_id.clone())
        .ok_or_else(|| "Select a timeline marker first".to_owned())?;
    let marker = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .markers
                .iter()
                .find(|marker| marker.id == marker_id)
        })
        .cloned()
        .ok_or_else(|| "The selected timeline marker no longer exists".to_owned())?;
    Ok((sequence_id, marker))
}

pub(super) fn qicut_update_timeline_marker_metadata(
    sequence_id: &str,
    marker_id: &str,
    name: String,
    color: QiCutTimelineMarkerColor,
) -> Result<(), String> {
    let (_, project, active_sequence_id) = qicut_operation_context()?;
    if active_sequence_id != sequence_id {
        return Err("The selected sequence changed while editing the marker".to_owned());
    }
    let mut marker = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .markers
                .iter()
                .find(|marker| marker.id == marker_id)
        })
        .cloned()
        .ok_or_else(|| "The selected timeline marker no longer exists".to_owned())?;
    let name = name
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(qicut_project::QICUT_TIMELINE_MARKER_NAME_LIMIT)
        .collect::<String>();
    marker.name = (!name.is_empty()).then_some(name);
    marker.color = color;
    qicut_apply_command(
        QiCutEditCommand::SetTimelineMarker {
            sequence_id: sequence_id.to_owned(),
            marker,
        },
        "Updated timeline marker".to_owned(),
    )
}

pub(super) fn qicut_timeline_marker_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_marker_drag.is_some())
}

pub(super) fn qicut_begin_timeline_marker_drag(start: QiCutTimelineMarkerDragStart) -> bool {
    if start.timeline_width_px <= 0.0 || start.view_duration_us == 0 {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some((marker_id, original_anchor, original_time_us)) = state
        .project
        .as_ref()
        .and_then(|project| project.sequences.iter().find(|s| s.id == start.sequence_id))
        .and_then(|sequence| {
            let marker = sequence
                .markers
                .iter()
                .find(|marker| marker.id == start.marker_id)?;
            Some((
                marker.id.clone(),
                marker.anchor.clone(),
                qicut_timeline_marker_position_us(sequence, marker)?,
            ))
        })
    else {
        return false;
    };
    qicut_stop_playback_locked(&mut state);
    state.timeline_scrub = None;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_marquee = None;
    state.selected_timeline_marker_id = Some(marker_id.clone());
    state.timeline_marker_drag = Some(QiCutTimelineMarkerDrag {
        sequence_id: start.sequence_id,
        marker_id,
        original_anchor,
        original_time_us,
        current_time_us: original_time_us,
        start_x: start.cursor_x,
        dragged: false,
        timeline_left: start.timeline_left,
        timeline_width_px: start.timeline_width_px,
        view_start_us: start.view_start_us,
        view_duration_us: start.view_duration_us,
        sequence_duration_us: start.sequence_duration_us,
        frame_rate: start.frame_rate,
    });
    true
}

pub(super) fn qicut_update_timeline_marker_drag(cursor_x: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.timeline_marker_drag.as_mut() else {
        return;
    };
    drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
    drag.current_time_us = qicut_timeline_marker_time_at_x(drag, cursor_x);
}

fn qicut_timeline_marker_time_at_x(drag: &QiCutTimelineMarkerDrag, cursor_x: i32) -> u64 {
    let width = drag.timeline_width_px.max(1.0);
    let elapsed = (cursor_x - drag.timeline_left).clamp(0, width as i32) as f64 / width;
    let time_us = drag
        .view_start_us
        .saturating_add((elapsed * drag.view_duration_us as f64).round() as u64)
        .min(drag.sequence_duration_us);
    qicut_snap_timeline_time_us(time_us, drag.frame_rate, drag.sequence_duration_us)
}

pub(super) fn qicut_finish_timeline_marker_drag(cursor_x: i32) -> Result<bool, String> {
    let Some((drag, marker)) = qicut_lock_state().and_then(|mut state| {
        let mut drag = state.timeline_marker_drag.take()?;
        drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
        drag.current_time_us = qicut_timeline_marker_time_at_x(&drag, cursor_x);
        let mut marker = state
            .project
            .as_ref()?
            .sequences
            .iter()
            .find(|sequence| sequence.id == drag.sequence_id)?
            .markers
            .iter()
            .find(|marker| marker.id == drag.marker_id)?
            .clone();
        state.selected_timeline_marker_id = Some(drag.marker_id.clone());
        let sequence = state
            .project
            .as_ref()?
            .sequences
            .iter()
            .find(|sequence| sequence.id == drag.sequence_id)?;
        let updated_anchor = if drag.dragged {
            qicut_timeline_marker_anchor_at(sequence, &drag.original_anchor, drag.current_time_us)?
        } else {
            drag.original_anchor.clone()
        };
        state.playhead_us = if drag.dragged {
            drag.current_time_us
        } else {
            drag.original_time_us
        };
        state.status = if drag.dragged {
            format!(
                "Move marker to {:.3} seconds",
                drag.current_time_us as f64 / 1_000_000.0
            )
        } else {
            format!(
                "Playhead: {:.3} seconds",
                drag.original_time_us as f64 / 1_000_000.0
            )
        };
        marker.anchor = updated_anchor;
        Some((drag, marker))
    }) else {
        return Ok(false);
    };
    if !drag.dragged || marker.anchor == drag.original_anchor {
        return Ok(drag.dragged);
    }
    qicut_apply_command(
        QiCutEditCommand::SetTimelineMarker {
            sequence_id: drag.sequence_id,
            marker,
        },
        format!(
            "Moved marker to {:.3} seconds",
            drag.current_time_us as f64 / 1_000_000.0
        ),
    )?;
    Ok(true)
}

fn qicut_timeline_marker_source_time_at(clip: &QiCutClip, timeline_time_us: u64) -> u64 {
    let elapsed_us = timeline_time_us.saturating_sub(clip.start_us);
    let source_delta = u128::from(elapsed_us)
        .saturating_mul(u128::from(clip.playback_rate.numerator))
        .checked_div(u128::from(clip.playback_rate.denominator.max(1)))
        .unwrap_or_default();
    clip.source_in_us
        .saturating_add(u64::try_from(source_delta).unwrap_or(u64::MAX))
        .min(clip.source_out_us)
}

fn qicut_timeline_marker_anchor_at(
    sequence: &QiCutSequence,
    original_anchor: &QiCutTimelineMarkerAnchor,
    timeline_time_us: u64,
) -> Option<QiCutTimelineMarkerAnchor> {
    match original_anchor {
        QiCutTimelineMarkerAnchor::Sequence { .. } => Some(QiCutTimelineMarkerAnchor::Sequence {
            time_us: timeline_time_us,
        }),
        QiCutTimelineMarkerAnchor::Clip { clip_id, .. } => {
            let clip = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| &clip.id == clip_id)?;
            Some(QiCutTimelineMarkerAnchor::Clip {
                clip_id: clip_id.clone(),
                source_time_us: qicut_timeline_marker_source_time_at(clip, timeline_time_us),
            })
        }
    }
}

pub(super) fn qicut_cancel_timeline_marker_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_marker_drag = None;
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
        state.timeline_caption_drag = None;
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

pub(super) fn qicut_link_selected_clips() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before linking clips".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project before linking clips".to_owned())?;
    let mut clip_ids = state.selected_clip_ids.clone();
    if let Some(clip_id) = state.selected_clip_id.as_ref()
        && !clip_ids.contains(clip_id)
    {
        clip_ids.push(clip_id.clone());
    }
    clip_ids.sort();
    clip_ids.dedup();
    if clip_ids.len() < 2 {
        return Err("Select at least two clips to link them".to_owned());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let selected_clips = clip_ids
        .iter()
        .map(|clip_id| {
            sequence
                .tracks
                .iter()
                .find_map(|track| track.clips.iter().find(|clip| &clip.id == clip_id))
                .ok_or_else(|| format!("Selected clip {clip_id} no longer exists"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let existing_groups = selected_clips
        .iter()
        .filter_map(|clip| clip.link_group_id.as_deref())
        .collect::<HashSet<_>>();
    if selected_clips
        .iter()
        .all(|clip| clip.link_group_id.is_some())
        && existing_groups.len() == 1
    {
        return Err("The selected clips already belong to the same link group".to_owned());
    }
    let reserved_group_ids = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .filter_map(|clip| clip.link_group_id.as_deref())
        .collect::<HashSet<_>>();
    let id_base = format!("qicut_desktop_link_{:x}", qicut_timestamp());
    let mut link_group_id = id_base.clone();
    let mut suffix = 1_u32;
    while reserved_group_ids.contains(link_group_id.as_str()) {
        link_group_id = format!("{id_base}_{suffix}");
        suffix = suffix
            .checked_add(1)
            .ok_or_else(|| "The project has exhausted desktop link group IDs".to_owned())?;
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::LinkClips {
            sequence_id,
            clip_ids: clip_ids.clone(),
            link_group_id,
        },
        format!("Linked {} clips", clip_ids.len()),
    )
}

pub(super) fn qicut_unlink_selected_clips() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before unlinking clips".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project before unlinking clips".to_owned())?;
    let mut clip_ids = state.selected_clip_ids.clone();
    if let Some(clip_id) = state.selected_clip_id.as_ref()
        && !clip_ids.contains(clip_id)
    {
        clip_ids.push(clip_id.clone());
    }
    clip_ids.sort();
    clip_ids.dedup();
    if clip_ids.is_empty() {
        return Err("Select at least one linked clip to unlink it".to_owned());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let selected_linked_count = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip_ids.contains(&clip.id) && clip.link_group_id.is_some())
        .count();
    if selected_linked_count == 0 {
        return Err("None of the selected clips belongs to a link group".to_owned());
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::UnlinkClips {
            sequence_id,
            clip_ids: clip_ids.clone(),
        },
        format!("Unlinked {} selected clip(s)", clip_ids.len()),
    )
}

pub(super) fn qicut_compound_selected_clips() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before creating a compound clip".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project before compounding clips".to_owned())?;
    let mut clip_ids = state.selected_clip_ids.clone();
    if let Some(clip_id) = state.selected_clip_id.as_ref()
        && !clip_ids.contains(clip_id)
    {
        clip_ids.push(clip_id.clone());
    }
    clip_ids.sort();
    clip_ids.dedup();
    if clip_ids.is_empty() {
        return Err("Select at least one timeline clip to compound".to_owned());
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    if clip_ids.iter().any(|clip_id| {
        !sequence
            .tracks
            .iter()
            .any(|track| track.clips.iter().any(|clip| &clip.id == clip_id))
    }) {
        return Err("One or more selected clips no longer exist".to_owned());
    }
    let token = format!("{:x}", qicut_timestamp());
    let composition_id = format!("QiCutCompound-{token}");
    let nested_sequence_id = format!("QiCutCompoundSequence-{token}");
    let compound_clip_id = format!("QiCutCompoundClip-{token}");
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CompoundTimelineClips {
            sequence_id,
            clip_ids: clip_ids.clone(),
            composition_id,
            nested_sequence_id,
            compound_clip_id: compound_clip_id.clone(),
            name: format!("Compound {}", clip_ids.len()),
        },
        format!("Created editable compound from {} clips", clip_ids.len()),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        let selected_sequence_id = state.selected_sequence_id.clone();
        state.selected_track_id = state.project.as_ref().and_then(|project| {
            let sequence_id = selected_sequence_id.as_deref()?;
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)?
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == compound_clip_id))
                .map(|track| track.id.clone())
        });
        state.selected_clip_id = Some(compound_clip_id.clone());
        state.selected_clip_ids = vec![compound_clip_id];
    }
    Ok(())
}

pub(super) fn qicut_dissolve_selected_compound_clip() -> Result<(), String> {
    let (sequence_id, clip_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before dissolving a compound clip".to_owned())?;
        let clip_id = state
            .selected_clip_id
            .clone()
            .or_else(|| state.selected_clip_ids.first().cloned())
            .ok_or_else(|| "Select a compound clip to dissolve".to_owned())?;
        let is_compound = state
            .project
            .as_ref()
            .and_then(|project| {
                let composition_id = project
                    .sequences
                    .iter()
                    .find(|sequence| sequence.id == sequence_id)?
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == clip_id)
                    .and_then(|clip| match &clip.source {
                        qicut_project::QiCutClipSource::Composition { composition_id } => {
                            Some(composition_id)
                        }
                        qicut_project::QiCutClipSource::Asset { .. } => None,
                    })?;
                project
                    .compositions
                    .iter()
                    .find(|composition| &composition.id == composition_id)
                    .and_then(|composition| composition.timeline_sequence_id.as_ref())
            })
            .is_some();
        if !is_compound {
            return Err("Select a compound composition clip to dissolve".to_owned());
        }
        (sequence_id, clip_id)
    };
    qicut_apply_command(
        QiCutEditCommand::DissolveCompoundClip {
            sequence_id,
            clip_id,
        },
        "Restored clips from compound timeline".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
    }
    Ok(())
}

pub(super) fn qicut_apply_selected_clip_motion_preset(preset_id: &str) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let expected_revision = state
        .project
        .as_ref()
        .map(|project| project.revision)
        .ok_or_else(|| "Create or open a project before applying clip motion".to_owned())?;
    let selected_clip_ids = &state.selected_clip_ids;
    let clip_id = match selected_clip_ids.as_slice() {
        [clip_id] => clip_id.clone(),
        [] => state
            .selected_clip_id
            .clone()
            .ok_or_else(|| "Select one video or overlay clip before applying motion".to_owned())?,
        _ => {
            return Err(
                "Select exactly one video or overlay clip before applying motion".to_owned(),
            );
        }
    };
    let preset = qicut_clip_motion_preset_catalog()
        .into_iter()
        .find(|preset| preset.id == preset_id)
        .ok_or_else(|| format!("Unknown QiCut clip motion preset: {preset_id}"))?;
    let label = format!("Applied {} clip motion", preset.name);
    drop(state);
    qicut_apply_command_at_revision(
        QiCutEditCommand::ApplyClipMotionPreset {
            clip_id,
            preset_id: preset.id.to_owned(),
            duration_us: None,
        },
        label,
        expected_revision,
    )
}

pub(super) fn qicut_clear_selected_clip_motion_preset(
    slot: QiCutClipMotionSlot,
) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let expected_revision = state
        .project
        .as_ref()
        .map(|project| project.revision)
        .ok_or_else(|| "Create or open a project before clearing clip motion".to_owned())?;
    let selected_clip_ids = &state.selected_clip_ids;
    let clip_id = match selected_clip_ids.as_slice() {
        [clip_id] => clip_id.clone(),
        [] => state
            .selected_clip_id
            .clone()
            .ok_or_else(|| "Select one video or overlay clip before clearing motion".to_owned())?,
        _ => {
            return Err(
                "Select exactly one video or overlay clip before clearing motion".to_owned(),
            );
        }
    };
    drop(state);
    qicut_apply_command_at_revision(
        QiCutEditCommand::ClearClipMotionPreset { clip_id, slot },
        format!("Cleared {slot:?} clip motion"),
        expected_revision,
    )
}

pub(super) fn qicut_apply_selected_transition(
    kind: QiCutTimelineTransitionKind,
    move_preset: Option<QiCutTimelineMovePreset>,
) -> Result<(), String> {
    qicut_apply_selected_transition_with_edge(kind, move_preset, None)
}

pub(super) fn qicut_apply_selected_dip_edge(
    kind: QiCutTimelineTransitionKind,
    edge: QiCutTimelineTransitionEdge,
) -> Result<(), String> {
    qicut_apply_selected_transition_with_edge(kind, None, Some(edge))
}

fn qicut_apply_selected_transition_with_edge(
    kind: QiCutTimelineTransitionKind,
    move_preset: Option<QiCutTimelineMovePreset>,
    edge: Option<QiCutTimelineTransitionEdge>,
) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project before adding a transition".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before adding a transition".to_owned())?;
    let mut clip_ids = if state.selected_clip_ids.len() > 1 {
        state.selected_clip_ids.clone()
    } else {
        state.selected_clip_id.iter().cloned().collect()
    };
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let selected_clip_count = clip_ids.len();
    clip_ids.sort_by_key(|clip_id| {
        sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == *clip_id)
            .map(|clip| (clip.start_us, clip.id.clone()))
            .unwrap_or((u64::MAX, clip_id.clone()))
    });
    let is_dip = matches!(
        kind,
        QiCutTimelineTransitionKind::DipBlack | QiCutTimelineTransitionKind::DipWhite
    );
    if edge.is_some() && !is_dip {
        return Err("A single-clip edge is available only for Dip to Black or White".to_owned());
    }
    let requires_pair = matches!(
        kind,
        QiCutTimelineTransitionKind::Dissolve
            | QiCutTimelineTransitionKind::Crossfade
            | QiCutTimelineTransitionKind::Move
    ) || (is_dip && edge.is_none());
    if requires_pair && selected_clip_count != 2 {
        return Err(
            "Select exactly two clips for a paired Dip, Dissolve, Crossfade, or Move".to_owned(),
        );
    }
    if !requires_pair && selected_clip_count != 1 {
        return Err("Select exactly one clip for Fade In/Out or a one-sided Dip".to_owned());
    }
    let first_clip_id = clip_ids
        .first()
        .cloned()
        .ok_or_else(|| "Select a clip before adding a transition".to_owned())?;
    let second_clip_id = requires_pair.then(|| clip_ids[1].clone());
    let transition_id_base = format!("qicut_desktop_transition_{:x}", qicut_timestamp());
    let mut transition_id = transition_id_base.clone();
    let mut suffix = 1_u32;
    while project
        .transitions
        .iter()
        .any(|transition| transition.id == transition_id)
    {
        transition_id = format!("{transition_id_base}_{suffix}");
        suffix = suffix
            .checked_add(1)
            .ok_or_else(|| "The project has exhausted desktop transition IDs".to_owned())?;
    }
    drop(state);
    let label = format!("Applied {kind:?} transition");
    qicut_apply_command(
        QiCutEditCommand::ApplyTimelineTransition {
            transition_id,
            sequence_id,
            kind,
            move_preset,
            edge,
            first_clip_id,
            second_clip_id,
            duration_us: move_preset
                .map(QiCutTimelineMovePreset::default_duration_us)
                .unwrap_or(500_000),
            ripple: false,
        },
        label,
    )
}

fn qicut_selected_transition_id() -> Result<String, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .as_deref()
        .ok_or_else(|| "Select a sequence first".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    if let Some(transition_id) = state.selected_timeline_transition_id.as_ref()
        && project.transitions.iter().any(|transition| {
            transition.id == *transition_id && transition.sequence_id == sequence_id
        })
    {
        return Ok(transition_id.clone());
    }
    let mut clip_ids = state
        .selected_clip_ids
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    if let Some(clip_id) = state.selected_clip_id.as_ref() {
        clip_ids.insert(clip_id.clone());
    }
    project
        .transitions
        .iter()
        .find(|transition| {
            transition.sequence_id == sequence_id
                && (clip_ids.contains(&transition.first_clip_id)
                    || transition
                        .second_clip_id
                        .as_ref()
                        .is_some_and(|clip_id| clip_ids.contains(clip_id))
                    || transition
                        .fade_targets
                        .iter()
                        .any(|target| clip_ids.contains(&target.clip_id))
                    || transition.split.as_ref().is_some_and(|split| {
                        clip_ids.contains(&split.expected_rest_clip.id)
                            || clip_ids.contains(&split.original_clip.id)
                            || split.linked_splits.iter().any(|linked| {
                                clip_ids.contains(&linked.expected_head_clip.id)
                                    || clip_ids.contains(&linked.expected_rest_clip.id)
                                    || clip_ids.contains(&linked.original_clip.id)
                            })
                            || split
                                .linked_outgoing_moves
                                .iter()
                                .any(|move_state| clip_ids.contains(&move_state.expected_clip.id))
                    }))
        })
        .map(|transition| transition.id.clone())
        .ok_or_else(|| "The selected clip is not owned by a saved transition".to_owned())
}

pub(super) fn qicut_resize_selected_transition(duration_us: u64) -> Result<(), String> {
    let transition_id = qicut_selected_transition_id()?;
    qicut_resize_timeline_transition(&transition_id, duration_us)
}

pub(super) fn qicut_remove_selected_transition() -> Result<(), String> {
    let transition_id = qicut_selected_transition_id()?;
    qicut_remove_timeline_transition(&transition_id)
}

pub(super) fn qicut_select_timeline_transition(transition_id: &str) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(sequence_id) = state.selected_sequence_id.as_deref() else {
        return false;
    };
    if !state.project.as_ref().is_some_and(|project| {
        project.transitions.iter().any(|transition| {
            transition.id == transition_id && transition.sequence_id == sequence_id
        })
    }) {
        return false;
    }
    state.selected_timeline_transition_id = Some(transition_id.to_owned());
    true
}

pub(super) fn qicut_begin_timeline_transition_drag(
    start: QiCutTimelineTransitionDragStart,
) -> bool {
    let QiCutTimelineTransitionDragStart {
        transition_id,
        anchor_us,
        resize_mode,
        handle,
        cursor_x,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
    } = start;
    if !timeline_width_px.is_finite() || timeline_width_px <= 0.0 || view_duration_us == 0 {
        return false;
    }
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.busy {
        return false;
    }
    let Some(sequence_id) = state.selected_sequence_id.clone() else {
        return false;
    };
    let Some(snapshot) = state.store.as_ref().and_then(|store| store.snapshot().ok()) else {
        return false;
    };
    let Some(transition) = snapshot
        .transitions
        .iter()
        .find(|transition| transition.id == transition_id && transition.sequence_id == sequence_id)
    else {
        return false;
    };
    let Some(sequence) = snapshot
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        return false;
    };
    let Some(range) =
        super::qicut_timeline::qicut_timeline_transition_range(&state, sequence, transition)
    else {
        return false;
    };
    if range.anchor_us != anchor_us
        || range.resize_mode != resize_mode
        || match handle {
            QiCutTimelineTransitionResizeHandle::Start => !range.resize_start,
            QiCutTimelineTransitionResizeHandle::End => !range.resize_end,
        }
        || sequence
            .tracks
            .get(range.track_index)
            .is_none_or(|track| track.locked)
    {
        return false;
    }
    state.selected_timeline_transition_id = Some(transition_id.clone());
    state.timeline_transition_drag = Some(QiCutTimelineTransitionDrag {
        transition_id,
        sequence_id,
        anchor_us,
        resize_mode,
        handle,
        original_duration_us: transition.duration_us,
        preview_duration_us: transition.duration_us,
        timeline_left,
        timeline_width_px,
        view_start_us,
        view_duration_us,
        sequence_duration_us,
        frame_rate,
        start_x: cursor_x,
        dragged: false,
        expected_revision: snapshot.revision,
    });
    true
}

pub(super) fn qicut_timeline_transition_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.timeline_transition_drag.is_some())
}

pub(super) fn qicut_timeline_transition_preview(
    state: &QiCutDesktopState,
    transition_id: &str,
) -> Option<u64> {
    state
        .timeline_transition_drag
        .as_ref()
        .filter(|drag| drag.transition_id == transition_id)
        .map(|drag| drag.preview_duration_us)
}

pub(super) fn qicut_update_timeline_transition_drag(cursor_x: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let update = state.timeline_transition_drag.as_mut().map(|drag| {
        drag.dragged |= cursor_x.abs_diff(drag.start_x) >= 4;
        if drag.dragged {
            let cursor_us = qicut_timeline_range_time_at_x(
                cursor_x,
                drag.timeline_left,
                drag.timeline_width_px,
                drag.view_start_us,
                drag.view_duration_us,
                drag.sequence_duration_us,
                drag.frame_rate,
            );
            let duration_us = match (drag.resize_mode, drag.handle) {
                (super::qicut_timeline::QiCutTimelineTransitionResizeMode::FromStart, _) => {
                    cursor_us.saturating_sub(drag.anchor_us)
                }
                (super::qicut_timeline::QiCutTimelineTransitionResizeMode::ToEnd, _) => {
                    drag.anchor_us.saturating_sub(cursor_us)
                }
                (
                    super::qicut_timeline::QiCutTimelineTransitionResizeMode::AroundCenter,
                    QiCutTimelineTransitionResizeHandle::Start,
                ) => drag.anchor_us.saturating_sub(cursor_us).saturating_mul(2),
                (
                    super::qicut_timeline::QiCutTimelineTransitionResizeMode::AroundCenter,
                    QiCutTimelineTransitionResizeHandle::End,
                ) => cursor_us.saturating_sub(drag.anchor_us).saturating_mul(2),
            };
            let frame_duration_us = ((1_000_000_u128
                * u128::from(drag.frame_rate.denominator.max(1)))
                / u128::from(drag.frame_rate.numerator.max(1)))
            .max(1) as u64;
            drag.preview_duration_us = duration_us.max(frame_duration_us);
        }
        (drag.preview_duration_us, drag.dragged)
    });
    if let Some((duration_us, dragged)) = update {
        state.status = if dragged {
            format!(
                "Adjust transition duration · {:.3}s",
                duration_us as f64 / 1_000_000.0
            )
        } else {
            "Drag a transition edge to change its duration".to_owned()
        };
    }
}

pub(super) fn qicut_finish_timeline_transition_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.timeline_transition_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged || drag.preview_duration_us == drag.original_duration_us {
        return Ok(());
    }
    qicut_apply_command_at_revision(
        QiCutEditCommand::ResizeTimelineTransition {
            transition_id: drag.transition_id.clone(),
            duration_us: drag.preview_duration_us,
            ripple: false,
        },
        "Resized timeline transition".to_owned(),
        drag.expected_revision,
    )?;
    if let Some(mut state) = qicut_lock_state()
        && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
    {
        state.selected_timeline_transition_id = Some(drag.transition_id);
    }
    Ok(())
}

pub(super) fn qicut_cancel_timeline_transition_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_transition_drag = None;
    }
}

pub(super) fn qicut_remove_timeline_transition(transition_id: &str) -> Result<(), String> {
    let (expected_revision, sequence_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence first".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if !project.transitions.iter().any(|transition| {
            transition.id == transition_id && transition.sequence_id == sequence_id
        }) {
            return Err("The selected timeline transition no longer exists".to_owned());
        }
        let revision = state
            .store
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?
            .snapshot()
            .map_err(|error| error.to_string())?
            .revision;
        (revision, sequence_id)
    };
    qicut_apply_command_at_revision(
        QiCutEditCommand::RemoveTimelineTransition {
            transition_id: transition_id.to_owned(),
            ripple: false,
        },
        "Removed timeline transition".to_owned(),
        expected_revision,
    )?;
    if let Some(mut state) = qicut_lock_state()
        && state.selected_sequence_id.as_deref() == Some(sequence_id.as_str())
        && state.selected_timeline_transition_id.as_deref() == Some(transition_id)
    {
        state.selected_timeline_transition_id = None;
    }
    Ok(())
}

fn qicut_resize_timeline_transition(transition_id: &str, duration_us: u64) -> Result<(), String> {
    qicut_apply_command(
        QiCutEditCommand::ResizeTimelineTransition {
            transition_id: transition_id.to_owned(),
            duration_us,
            ripple: false,
        },
        format!(
            "Resized transition to {:.3} seconds",
            duration_us as f64 / 1_000_000.0
        ),
    )
}

pub(super) fn qicut_delete_selected_clip() -> Result<(), String> {
    qicut_delete_selected_clip_with_ripple(false)
}

pub(super) fn qicut_copy_selected_timeline_clips() -> Result<usize, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before copying clips".to_owned())?;
    let caption_ids = state
        .selected_caption_id
        .clone()
        .into_iter()
        .collect::<Vec<_>>();
    let clip_ids = if !caption_ids.is_empty() {
        Vec::new()
    } else if state.selected_clip_ids.is_empty() {
        vec![
            state
                .selected_clip_id
                .clone()
                .ok_or_else(|| "Select one or more timeline clips before copying".to_owned())?,
        ]
    } else {
        state.selected_clip_ids.clone()
    };
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let clipboard =
        qicut_timeline_clipboard_with_captions(project, &sequence_id, &clip_ids, &caption_ids)
            .map_err(|error| error.to_string())?;
    let count = clipboard.items.len() + clipboard.captions.len();
    drop(state);
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.timeline_clipboard = Some(clipboard);
    state.status = format!("Copied {count} timeline item(s)");
    Ok(count)
}

pub(super) fn qicut_cut_selected_timeline_clips() -> Result<(), String> {
    qicut_copy_selected_timeline_clips()?;
    qicut_delete_selected_clip()
}

pub(super) fn qicut_paste_timeline_clipboard_at_track(
    track_id: String,
    at_us: u64,
) -> Result<(), String> {
    let (sequence_id, clipboard) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before pasting clips".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track = sequence
            .tracks
            .iter()
            .find(|track| track.id == track_id)
            .ok_or_else(|| "The target track no longer exists".to_owned())?;
        if track.locked {
            return Err("The target track is locked".to_owned());
        }
        let clipboard = state
            .timeline_clipboard
            .clone()
            .ok_or_else(|| "Copy one or more timeline items before pasting".to_owned())?;
        (sequence_id, clipboard)
    };
    qicut_paste_timeline_clipboard(
        clipboard,
        sequence_id,
        at_us,
        Some(track_id),
        QiCutTimelinePasteMode::Place,
        "Pasted timeline clips",
    )
}

pub(super) fn qicut_paste_timeline_clips() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clipboard = state
        .timeline_clipboard
        .clone()
        .ok_or_else(|| "Copy one or more timeline items before pasting".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before pasting clips".to_owned())?;
    let at_us = state.playhead_us;
    let source_track_ids = clipboard
        .items
        .iter()
        .map(|item| item.track_id.as_str())
        .collect::<HashSet<_>>();
    let source_caption_track_ids = clipboard
        .captions
        .iter()
        .map(|item| item.track_id.as_str())
        .collect::<HashSet<_>>();
    let only_clips = !clipboard.items.is_empty() && clipboard.captions.is_empty();
    let only_captions = clipboard.items.is_empty() && !clipboard.captions.is_empty();
    let is_single_lane = (only_clips && source_track_ids.len() == 1)
        || (only_captions && source_caption_track_ids.len() == 1);
    let expected_track_kind = if only_clips {
        clipboard.items.first().and_then(|item| item.track_kind)
    } else if only_captions {
        Some(qicut_project::QiCutTrackKind::Captions)
    } else {
        None
    };
    let compatible_track = |track_id: &str| {
        state
            .project
            .as_ref()
            .and_then(|project| {
                project.sequences.iter().find(|sequence| {
                    sequence.id == state.selected_sequence_id.as_deref().unwrap_or_default()
                })
            })
            .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == track_id))
            .is_some_and(|track| {
                expected_track_kind.map_or_else(
                    || {
                        (only_captions && track.kind == qicut_project::QiCutTrackKind::Captions)
                            || (only_clips && track.kind != qicut_project::QiCutTrackKind::Captions)
                    },
                    |kind| track.kind == kind,
                )
            })
    };
    let hovered_track_id = state.timeline_hover_track_y_offset.and_then(|y_offset| {
        let sequence = state.project.as_ref()?.sequences.iter().find(|sequence| {
            sequence.id == state.selected_sequence_id.as_deref().unwrap_or_default()
        })?;
        let (track_index, _) = super::qicut_timeline::qicut_track_index_at_y_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            y_offset,
        )?;
        sequence
            .tracks
            .get(track_index)
            .map(|track| track.id.clone())
    });
    let target_track_id = is_single_lane
        .then(|| {
            hovered_track_id
                .filter(|track_id| compatible_track(track_id))
                .or_else(|| {
                    state
                        .selected_track_id
                        .clone()
                        .filter(|track_id| compatible_track(track_id))
                })
        })
        .flatten();
    drop(state);
    qicut_paste_timeline_clipboard(
        clipboard,
        sequence_id,
        at_us,
        target_track_id,
        QiCutTimelinePasteMode::Place,
        "Pasted timeline clips",
    )
}

pub(super) fn qicut_update_timeline_hover_track_pointer(
    cursor_x: i32,
    cursor_y: i32,
    client_width: i32,
    client_height: i32,
) -> bool {
    let timeline_top = super::qicut_timeline::qicut_timeline_top(client_height);
    let track_area_top = timeline_top + 54;
    let hover_y_offset = ((390..client_width - 292).contains(&cursor_x)
        && cursor_y >= track_area_top)
        .then_some(cursor_y - track_area_top);
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let hovered_audio_clip_id = hover_y_offset.and_then(|y_offset| {
        let project = state.project.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
        let (track_index, visible_row) = super::qicut_timeline::qicut_track_index_at_y_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            y_offset,
        )?;
        let rows = super::qicut_timeline::qicut_visible_track_rows_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            None,
        );
        let row = rows.get(visible_row)?;
        if row.track_index != track_index
            || y_offset >= row.y_offset + row.base_height_px.min(row.visible_height_px)
        {
            return None;
        }
        let track = sequence.tracks.get(track_index)?;
        if track.locked {
            return None;
        }
        let timeline_left = 390;
        let timeline_right = client_width - qicut_inspector_panel_width(client_width);
        let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
        let sequence_duration_us =
            super::qicut_timeline::qicut_timeline_display_duration_us(sequence);
        let (view_start_us, view_duration_us) = super::qicut_timeline::qicut_timeline_view_range(
            sequence_duration_us,
            state.timeline_zoom,
            state.timeline_scroll_us,
        );
        let time_us = qicut_timeline_range_time_at_x(
            cursor_x,
            timeline_left,
            timeline_width,
            view_start_us,
            view_duration_us,
            sequence_duration_us,
            sequence.frame_rate,
        );
        track
            .clips
            .iter()
            .find(|clip| {
                clip.timeline_duration_us().is_some_and(|duration_us| {
                    time_us >= clip.start_us && time_us < clip.start_us.saturating_add(duration_us)
                }) && super::qicut_timeline_audio_gain::qicut_clip_has_timeline_audio(
                    project, track, clip,
                )
            })
            .map(|clip| clip.id.clone())
    });
    let changed = state.timeline_hover_audio_clip_id != hovered_audio_clip_id;
    state.timeline_hover_track_y_offset = hover_y_offset;
    state.timeline_hover_audio_clip_id = hovered_audio_clip_id;
    changed
}

pub(super) fn qicut_clear_timeline_hover_pointer() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let changed = state.timeline_hover_track_y_offset.is_some()
        || state.timeline_hover_audio_clip_id.is_some();
    state.timeline_hover_track_y_offset = None;
    state.timeline_hover_audio_clip_id = None;
    changed
}

fn qicut_paste_timeline_clipboard(
    clipboard: QiCutTimelineClipboard,
    sequence_id: String,
    at_us: u64,
    target_track_id: Option<String>,
    mode: QiCutTimelinePasteMode,
    verb: &str,
) -> Result<(), String> {
    let clip_count = clipboard.items.len();
    let caption_count = clipboard.captions.len();
    let count = clip_count + caption_count;
    let selected_object_count = if clip_count > 0 {
        clip_count
    } else {
        caption_count
    };
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let expected_revision = state
        .store
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?
        .snapshot()
        .map_err(|error| error.to_string())?
        .revision;
    drop(state);
    let mutation = qicut_apply_command_at_revision_with_result(
        QiCutEditCommand::PasteTimelineClips {
            sequence_id,
            clipboard,
            at_us,
            target_track_id,
            mode,
        },
        format!(
            "{verb} {count} timeline items at {:.3} seconds",
            at_us as f64 / 1_000_000.0
        ),
        expected_revision,
    )?;
    let mut pasted_ids = mutation
        .changed_ids
        .iter()
        .rev()
        .take(selected_object_count)
        .cloned()
        .collect::<Vec<_>>();
    if pasted_ids.len() != selected_object_count {
        return Err("QiCut did not return every pasted timeline item ID".to_owned());
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if clip_count == 0 {
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = pasted_ids.first().cloned();
        state.playhead_us = at_us;
        if let Some(project) = state.project.as_ref()
            && let Some(caption_id) = state.selected_caption_id.as_deref()
            && let Some(track) = project
                .sequences
                .iter()
                .find(|sequence| {
                    sequence.id == state.selected_sequence_id.as_deref().unwrap_or_default()
                })
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .find(|track| track.captions.iter().any(|cue| cue.id == caption_id))
                })
        {
            state.selected_track_id = Some(track.id.clone());
        }
        state.status = format!("{verb} {count} timeline item(s)");
        return Ok(());
    }
    pasted_ids.truncate(clip_count);
    state.selected_clip_id = pasted_ids.last().cloned();
    state.selected_clip_ids = pasted_ids;
    state.selected_caption_id = None;
    state.playhead_us = at_us;
    if let Some(project) = state.project.as_ref()
        && let Some(clip_id) = state.selected_clip_id.as_deref()
        && let Some(track) = project
            .sequences
            .iter()
            .find(|sequence| {
                sequence.id == state.selected_sequence_id.as_deref().unwrap_or_default()
            })
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
    {
        state.selected_track_id = Some(track.id.clone());
    }
    Ok(())
}

pub(super) fn qicut_ripple_delete_selected_clip() -> Result<(), String> {
    qicut_delete_selected_clip_with_ripple(true)
}

pub(super) fn qicut_close_gap_at_playhead() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before closing a gap".to_owned())?;
    let playhead_us = state.playhead_us;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let selected_track_id = state
        .selected_clip_id
        .as_ref()
        .and_then(|clip_id| {
            sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .map(|track| track.id.clone())
        })
        .or_else(|| state.selected_track_id.clone())
        .ok_or_else(|| "Select a track before closing a gap".to_owned())?;
    let track = sequence
        .tracks
        .iter()
        .find(|track| track.id == selected_track_id)
        .ok_or_else(|| "The selected track no longer exists".to_owned())?;
    let mut gap_start_us = 0_u64;
    let mut gap_end_us = None;
    for clip in &track.clips {
        let duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| format!("Clip has an invalid source range: {}", clip.id))?;
        let end_us = clip
            .start_us
            .checked_add(duration_us)
            .ok_or_else(|| format!("Clip timeline range overflows: {}", clip.id))?;
        if playhead_us >= clip.start_us && playhead_us < end_us {
            return Err("Move the playhead into a track gap before closing it".to_owned());
        }
        if end_us <= playhead_us {
            gap_start_us = gap_start_us.max(end_us);
        }
        if clip.start_us > playhead_us {
            gap_end_us =
                Some(gap_end_us.map_or(clip.start_us, |next: u64| next.min(clip.start_us)));
        }
    }
    let gap_end_us =
        gap_end_us.ok_or_else(|| "There is no later clip on the selected track".to_owned())?;
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CloseGap {
            sequence_id,
            track_id: selected_track_id,
            gap_start_us,
            gap_end_us,
            linkage,
        },
        "Closed the track gap at the playhead".to_owned(),
    )
}

pub(super) fn qicut_close_visible_track_gaps(visible_row: usize) -> Result<(), String> {
    let (sequence_id, track_id, linkage) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .ok_or_else(|| "Select a sequence before closing track gaps".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track_index = state.timeline_track_scroll.saturating_add(visible_row);
        let track = sequence
            .tracks
            .get(track_index)
            .ok_or_else(|| "The visible track row no longer exists".to_owned())?;
        (
            sequence_id,
            track.id.clone(),
            state.timeline_linkage_enabled,
        )
    };
    qicut_apply_command(
        QiCutEditCommand::CloseTrackGaps {
            sequence_id,
            track_id,
            linkage,
        },
        "Closed all gaps on this track".to_owned(),
    )
}

pub(super) fn qicut_close_gap_in_track(
    track_id: String,
    gap_start_us: u64,
    gap_end_us: u64,
) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before closing a track gap".to_owned())?;
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CloseGap {
            sequence_id,
            track_id,
            gap_start_us,
            gap_end_us,
            linkage,
        },
        "Closed the track gap".to_owned(),
    )
}

pub(super) fn qicut_close_selected_track_gaps() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before closing track gaps".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let track_id = state
        .selected_clip_id
        .as_ref()
        .and_then(|clip_id| {
            sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == *clip_id))
                .map(|track| track.id.clone())
        })
        .or_else(|| state.selected_track_id.clone())
        .ok_or_else(|| "Select a track before closing its gaps".to_owned())?;
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CloseTrackGaps {
            sequence_id,
            track_id,
            linkage,
        },
        "Closed all gaps on the selected track".to_owned(),
    )
}

pub(super) fn qicut_close_main_track_gaps() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before closing main-track gaps".to_owned())?;
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CloseMainTrackGaps {
            sequence_id,
            linkage,
        },
        "Closed all gaps on the primary video track".to_owned(),
    )
}

pub(super) fn qicut_fill_selected_clip_gaps() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before filling gaps".to_owned())?;
    let clip_ids = if state.selected_clip_ids.is_empty() {
        vec![
            state
                .selected_clip_id
                .clone()
                .ok_or_else(|| "Select one or more clips before filling gaps".to_owned())?,
        ]
    } else {
        state.selected_clip_ids.clone()
    };
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::FillClipGaps {
            sequence_id,
            clip_ids: clip_ids.clone(),
        },
        format!(
            "Filled available gaps after {} selected clips",
            clip_ids.len()
        ),
    )
}

pub(super) fn qicut_detach_selected_audio() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before detaching audio".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let mut requested_ids = state.selected_clip_ids.clone();
    if let Some(clip_id) = state.selected_clip_id.as_ref()
        && !requested_ids.contains(clip_id)
    {
        requested_ids.push(clip_id.clone());
    }
    let clip_ids = requested_ids
        .into_iter()
        .filter(|clip_id| {
            sequence.tracks.iter().any(|track| {
                matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    && track.clips.iter().any(|clip| clip.id == *clip_id)
            })
        })
        .collect::<Vec<_>>();
    if clip_ids.is_empty() {
        return Err("Select one or more video clips before detaching audio".to_owned());
    }
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::DetachAudio {
            sequence_id,
            clip_ids: clip_ids.clone(),
        },
        format!("Detached audio from {} selected clip(s)", clip_ids.len()),
    )
}

pub(super) fn qicut_cut_marked_timeline_range() -> Result<(), String> {
    let range = qicut_marked_timeline_range()
        .ok_or_else(|| "Mark a timeline range before ripple-cutting it".to_owned())?;
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before ripple-cutting a range".to_owned())?;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::CutTimelineRange {
            sequence_id: sequence_id.clone(),
            start_us: range.start_us,
            end_us: range.end_us,
        },
        format!(
            "Ripple-cut timeline range {:.3}–{:.3} seconds",
            range.start_us as f64 / 1_000_000.0,
            range.end_us as f64 / 1_000_000.0
        ),
    )?;
    qicut_clear_marked_timeline_range(&sequence_id);
    Ok(())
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
    let magnet_enabled = state.timeline_magnet_enabled;
    let linkage_enabled = state.timeline_linkage_enabled;
    drop(state);
    let status = if ripple {
        qicut_apply_command(
            QiCutEditCommand::RippleDeleteClips {
                sequence_id,
                clip_ids: selected_clip_ids.clone(),
                linkage: linkage_enabled,
            },
            format!("Ripple-deleted {} selected clips", selected_clip_ids.len()),
        )
    } else if magnet_enabled {
        qicut_apply_command(
            QiCutEditCommand::MagnetDeleteClips {
                sequence_id,
                clip_ids: selected_clip_ids.clone(),
                linkage: linkage_enabled,
            },
            format!(
                "Deleted {} selected clips with main-track magnet",
                selected_clip_ids.len()
            ),
        )
    } else if selected_clip_ids.len() > 1 {
        qicut_apply_command(
            QiCutEditCommand::DeleteClips {
                sequence_id,
                clip_ids: selected_clip_ids.clone(),
                linkage: linkage_enabled,
            },
            format!("Deleted {} selected clips", selected_clip_ids.len()),
        )
    } else {
        qicut_apply_command(
            QiCutEditCommand::DeleteClip {
                clip_id,
                linkage: linkage_enabled,
            },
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
    qicut_copy_selected_timeline_clips()?;
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clipboard = state
        .timeline_clipboard
        .clone()
        .ok_or_else(|| "Copy one or more timeline items before duplicating".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before duplicating clips".to_owned())?;
    let group_end_us = clipboard
        .items
        .iter()
        .try_fold(0_u64, |group_end_us, item| {
            let duration_us = item
                .snapshot
                .timeline_duration_us()
                .ok_or_else(|| "A selected clip has an invalid timeline duration".to_owned())?;
            let clip_end_us = item.start_us.checked_add(duration_us).ok_or_else(|| {
                "Duplicated clip position exceeds the supported time range".to_owned()
            })?;
            Ok::<u64, String>(group_end_us.max(clip_end_us))
        })?;
    let group_end_us = clipboard
        .captions
        .iter()
        .fold(group_end_us, |group_end_us, item| {
            group_end_us.max(item.snapshot.end_us)
        });
    let source_track_ids = clipboard
        .items
        .iter()
        .map(|item| item.track_id.as_str())
        .collect::<HashSet<_>>();
    let source_caption_track_ids = clipboard
        .captions
        .iter()
        .map(|item| item.track_id.as_str())
        .collect::<HashSet<_>>();
    let target_track_id = (source_track_ids.len() == 1 && clipboard.captions.is_empty())
        .then(|| state.selected_track_id.clone())
        .flatten()
        .or_else(|| {
            (clipboard.items.is_empty() && source_caption_track_ids.len() == 1)
                .then(|| state.selected_track_id.clone())
                .flatten()
        });
    drop(state);
    qicut_paste_timeline_clipboard(
        clipboard,
        sequence_id,
        group_end_us,
        target_track_id,
        QiCutTimelinePasteMode::Insert,
        "Duplicated",
    )
}
pub(super) fn qicut_slip_selected_clips_one_frame(direction: i8) -> Result<(), String> {
    if !matches!(direction, -1 | 1) {
        return Err("slip direction must be -1 or 1".to_owned());
    }
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before slipping clips".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let numerator = u128::from(sequence.frame_rate.numerator);
    if numerator == 0 {
        return Err("The selected sequence has an invalid frame rate".to_owned());
    }
    let frame_delta_us = u64::try_from(
        (u128::from(sequence.frame_rate.denominator) * 1_000_000 + numerator / 2) / numerator,
    )
    .map_err(|_| "one frame exceeds the supported timeline range".to_owned())?;
    let timeline_delta_us = i64::try_from(frame_delta_us)
        .map_err(|_| "one frame exceeds the supported slip range".to_owned())?
        .saturating_mul(-i64::from(direction));
    let linkage = state.timeline_linkage_enabled;
    let clip_ids = if state.selected_clip_ids.is_empty() {
        vec![
            state
                .selected_clip_id
                .clone()
                .ok_or_else(|| "Select one or more clips before slipping".to_owned())?,
        ]
    } else {
        state.selected_clip_ids.clone()
    };
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::SlipClips {
            sequence_id,
            clip_ids,
            timeline_delta_us,
            linkage,
        },
        if direction > 0 {
            "Slipped source content one frame later".to_owned()
        } else {
            "Slipped source content one frame earlier".to_owned()
        },
    )
}

pub(super) fn qicut_ripple_trim_selected_clip_end_one_frame(direction: i8) -> Result<(), String> {
    if !matches!(direction, -1 | 1) {
        return Err("ripple trim direction must be -1 or 1".to_owned());
    }
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before ripple trimming".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before ripple trimming".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let numerator = u128::from(sequence.frame_rate.numerator);
    if numerator == 0 {
        return Err("The selected sequence has an invalid frame rate".to_owned());
    }
    let frame_delta_us = u64::try_from(
        (u128::from(sequence.frame_rate.denominator) * 1_000_000 + numerator / 2) / numerator,
    )
    .map_err(|_| "one frame exceeds the supported timeline range".to_owned())?;
    let timeline_delta_us = i64::try_from(frame_delta_us)
        .map_err(|_| "one frame exceeds the supported ripple trim range".to_owned())?
        .saturating_mul(i64::from(direction));
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::RippleTrimClipEnd {
            clip_id,
            timeline_delta_us,
            linkage,
        },
        if direction > 0 {
            "Ripple-trimmed clip end one frame later".to_owned()
        } else {
            "Ripple-trimmed clip end one frame earlier".to_owned()
        },
    )
}

pub(super) fn qicut_ripple_trim_selected_clip_to_playhead(
    edge: QiCutRippleTrimEdge,
) -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before trimming to the playhead".to_owned())?;
    let playhead_us = state.playhead_us;
    let linkage = state.timeline_linkage_enabled;
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::RippleTrimToPlayhead {
            clip_id,
            edge,
            playhead_us,
            linkage,
        },
        match edge {
            QiCutRippleTrimEdge::Start => "Ripple-trimmed clip source head to the playhead",
            QiCutRippleTrimEdge::End => "Ripple-trimmed clip source tail to the playhead",
        }
        .to_owned(),
    )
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
        let magnet = qicut_timeline_magnet_applies_to_clip(&clip.id);
        let linkage = qicut_lock_state().is_some_and(|state| state.timeline_linkage_enabled);
        return qicut_apply_command(
            QiCutEditCommand::SetClipPlaybackRate {
                clip_id: clip.id,
                playback_rate,
                magnet,
                linkage,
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
    if qicut_selected_composition_layer_animation_target()
        && let Ok((_, layer, width, height, at_us)) =
            qicut_selected_composition_layer_animation_context()
    {
        let value = layer
            .animations
            .iter()
            .find(|track| track.property == property)
            .and_then(|track| track.sample(at_us))
            .or_else(|| {
                qicut_composition_layer_animation_baseline(&layer, property, width, height)
            })?;
        return qicut_format_animation_value(value);
    }
    let (clip, sequence_width, sequence_height, _) = qicut_selected_clip_context().ok()?;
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
            QiCutAnimatedProperty::DepthPx => Some(QiCutValue::Scalar {
                value: clip.visual.transform_3d.translate_z_px,
            }),
            QiCutAnimatedProperty::RotationXDeg => Some(QiCutValue::Scalar {
                value: clip.visual.transform_3d.rotate_x_deg,
            }),
            QiCutAnimatedProperty::RotationYDeg => Some(QiCutValue::Scalar {
                value: clip.visual.transform_3d.rotate_y_deg,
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
            QiCutAnimatedProperty::MaskCornerRadiiPercent => Some(QiCutValue::CornerRadii {
                value: qicut_mask_corner_radii(
                    clip.visual.mask.unwrap_or_default(),
                    sequence_width,
                    sequence_height,
                ),
            }),
            QiCutAnimatedProperty::BorderRadiusPercent => Some(QiCutValue::CornerRadii {
                value: clip.visual.border_radius_percent.unwrap_or_default(),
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
            QiCutAnimatedProperty::FilterSepia => Some(QiCutValue::Scalar {
                value: qicut_clip_filter_effect_value(
                    &clip.visual.effects,
                    QiCutAnimatedProperty::FilterSepia,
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
            QiCutAnimatedProperty::FilterDropShadow
            | QiCutAnimatedProperty::FilterDropShadowAt { .. } => {
                Some(qicut_clip_drop_shadow_value_at(
                    &clip.visual.effects,
                    property.drop_shadow_index().unwrap_or_default(),
                ))
            }
            QiCutAnimatedProperty::CustomMaskCss => Some(QiCutValue::CustomMaskCss {
                value: clip.visual.custom_mask_css.clone(),
            }),
            QiCutAnimatedProperty::Text => None,
        })?;
    qicut_format_animation_value(value)
}

fn qicut_format_animation_value(value: QiCutValue) -> Option<String> {
    match value {
        QiCutValue::Vector2 { x, y } => Some(format!("{x:.3}, {y:.3}")),
        QiCutValue::Scalar { value } => Some(format!("{value:.3}")),
        QiCutValue::CornerRadii { value } => Some(qicut_format_corner_radii(value)),
        QiCutValue::CustomMaskCss { value } => serde_json::to_string(&value).ok(),
        QiCutValue::DropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            red,
            green,
            blue,
            alpha,
        } => Some(format!(
            "{offset_x_px:.3}, {offset_y_px:.3}, {sigma_px:.3}, {red:.3}, {green:.3}, {blue:.3}, {alpha:.3}"
        )),
        QiCutValue::Text { .. } => None,
    }
}

pub(super) fn qicut_selected_clip_static_transform_value(
    property: QiCutAnimatedProperty,
) -> Option<String> {
    if qicut_selected_composition_layer_animation_target()
        && let Ok((_, layer, width, height, _)) =
            qicut_selected_composition_layer_animation_context()
    {
        return qicut_composition_layer_static_transform_value(&layer, width, height, property);
    }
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
        QiCutAnimatedProperty::DepthPx => {
            Some(format!("{:.3}", clip.visual.transform_3d.translate_z_px))
        }
        QiCutAnimatedProperty::RotationXDeg => {
            Some(format!("{:.3}", clip.visual.transform_3d.rotate_x_deg))
        }
        QiCutAnimatedProperty::RotationYDeg => {
            Some(format!("{:.3}", clip.visual.transform_3d.rotate_y_deg))
        }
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
        QiCutAnimatedProperty::MaskCornerRadiiPercent => Some(qicut_format_corner_radii(
            qicut_mask_corner_radii(clip.visual.mask?, sequence_width, sequence_height),
        )),
        QiCutAnimatedProperty::BorderRadiusPercent => Some(qicut_format_corner_radii(
            clip.visual.border_radius_percent.unwrap_or_default(),
        )),
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => {
            let QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                red,
                green,
                blue,
                alpha,
            } = qicut_clip_drop_shadow_value_at(
                &clip.visual.effects,
                property.drop_shadow_index().unwrap_or_default(),
            )
            else {
                return None;
            };
            Some(format!(
                "{offset_x_px:.3}, {offset_y_px:.3}, {sigma_px:.3}, {red:.3}, {green:.3}, {blue:.3}, {alpha:.3}"
            ))
        }
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterGlowPx
        | QiCutAnimatedProperty::FilterBlurPx => Some(format!(
            "{:.3}",
            qicut_clip_filter_effect_value(&clip.visual.effects, property)
        )),
        QiCutAnimatedProperty::CustomMaskCss => {
            serde_json::to_string(&clip.visual.custom_mask_css).ok()
        }
        QiCutAnimatedProperty::Text => None,
    }
}

pub(super) fn qicut_set_selected_clip_static_transform(
    property: QiCutAnimatedProperty,
    value_text: &str,
) -> Result<(), String> {
    if qicut_selected_composition_layer_animation_target() {
        return qicut_set_selected_composition_layer_static_transform(property, value_text);
    }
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
            (QiCutAnimatedProperty::DepthPx, QiCutValue::Scalar { value }) => {
                visual.transform_3d.translate_z_px = value;
                format!("Set clip depth to {value:.3}px")
            }
            (QiCutAnimatedProperty::RotationXDeg, QiCutValue::Scalar { value }) => {
                visual.transform_3d.rotate_x_deg = value;
                format!("Set clip X rotation to {value:.3}°")
            }
            (QiCutAnimatedProperty::RotationYDeg, QiCutValue::Scalar { value }) => {
                visual.transform_3d.rotate_y_deg = value;
                format!("Set clip Y rotation to {value:.3}°")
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
                mask.corner_radii_percent = None;
                format!("Set mask radius to {value:.3}%")
            }
            (QiCutAnimatedProperty::MaskCornerRadiiPercent, QiCutValue::CornerRadii { value }) => {
                let mask = visual.mask.as_mut().ok_or_else(|| {
                    "Add a geometric mask before editing mask corner radii".to_owned()
                })?;
                mask.shape = QiCutMaskShape::Rect;
                mask.radius_percent = 0.0;
                mask.corner_radii_percent = qicut_corner_radii_has_radius(value).then_some(value);
                format!(
                    "Set mask corner radii to {}",
                    qicut_format_corner_radii(value)
                )
            }
            (QiCutAnimatedProperty::BorderRadiusPercent, QiCutValue::CornerRadii { value }) => {
                visual.border_radius_percent =
                    qicut_corner_radii_has_radius(value).then_some(value);
                format!(
                    "Set CSS border radius to {}",
                    qicut_format_corner_radii(value)
                )
            }
            (QiCutAnimatedProperty::CustomMaskCss, QiCutValue::CustomMaskCss { value }) => {
                visual.custom_mask_css = value;
                "Set custom CSS mask".to_owned()
            }
            (
                property,
                value @ QiCutValue::DropShadow {
                    offset_x_px,
                    offset_y_px,
                    ..
                },
            ) if property.is_drop_shadow() => {
                qicut_set_clip_drop_shadow_effect_at(
                    &mut visual.effects,
                    property.drop_shadow_index().unwrap_or_default(),
                    value,
                )?;
                format!("Set clip drop shadow at ({offset_x_px:.3}, {offset_y_px:.3}) px")
            }
            (property, QiCutValue::Scalar { value })
                if matches!(
                    property,
                    QiCutAnimatedProperty::FilterBrightness
                        | QiCutAnimatedProperty::FilterContrast
                        | QiCutAnimatedProperty::FilterSaturation
                        | QiCutAnimatedProperty::FilterHueDeg
                        | QiCutAnimatedProperty::FilterGrayscale
                        | QiCutAnimatedProperty::FilterSepia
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
    if qicut_selected_composition_layer_animation_target() {
        return qicut_set_selected_composition_layer_keyframe(property, value_text, easing);
    }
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

pub(super) fn qicut_selected_clip_keyframe_at_us() -> Option<u64> {
    let (clip, _, _, _) = qicut_selected_clip_context().ok()?;
    qicut_selected_clip_keyframe_time(&clip).ok()
}

pub(super) fn qicut_clear_timeline_keyframe_selection() {
    if let Some(mut state) = qicut_lock_state() {
        state.timeline_selected_keyframes.clear();
    }
}

pub(super) fn qicut_selected_clip_keyframe_easing(
    property: QiCutAnimatedProperty,
) -> Option<QiCutEasing> {
    if qicut_selected_composition_layer_animation_target()
        && let Ok((_, layer, _, _, at_us)) = qicut_selected_composition_layer_animation_context()
    {
        return layer
            .animations
            .iter()
            .find(|track| track.property == property)?
            .keyframes
            .iter()
            .find(|keyframe| keyframe.at_us == at_us)
            .map(|keyframe| keyframe.easing);
    }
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
    if qicut_selected_composition_layer_animation_target()
        && let Ok((_, layer, _, _, at_us)) = qicut_selected_composition_layer_animation_context()
    {
        let keyframe = layer
            .animations
            .iter()
            .find(|track| track.property == property)?
            .keyframes
            .iter()
            .find(|keyframe| keyframe.at_us == at_us)?;
        return (keyframe.easing == QiCutEasing::Bezier)
            .then(|| keyframe.bezier.unwrap_or_default());
    }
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

pub(super) fn qicut_set_inspector_keyframe_property(property: QiCutAnimatedProperty) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_keyframe_property = Some(property);
    }
}

pub(super) fn qicut_set_inspector_keyframe_curve_editing(editing: bool) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_keyframe_curve_editing = editing;
    }
}

pub(super) fn qicut_keyframe_curve_for_inspector_state(
    state: &QiCutDesktopState,
    property: QiCutAnimatedProperty,
) -> Option<qicut_project::QiCutBezierCurve> {
    if let Some(drag) = state
        .inspector_keyframe_curve_drag
        .as_ref()
        .filter(|drag| drag.property == property)
    {
        return Some(drag.preview_curve);
    }
    let project = state.project.as_ref()?;
    let sequence_id = state.selected_sequence_id.as_deref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)?;
    let clip = sequence
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)?;
    let at_us = qicut_animation_time_at_playhead(
        clip,
        state.playhead_us,
        state.composition_layer_animation_target,
    )?;
    let animations = if state.composition_layer_animation_target {
        let QiCutClipSource::Composition { composition_id } = &clip.source else {
            return None;
        };
        let composition = project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)?;
        let layer = composition
            .layers
            .iter()
            .find(|layer| Some(layer.id.as_str()) == state.selected_composition_layer_id.as_deref())
            .or_else(|| composition.layers.first())?;
        &layer.animations
    } else {
        &clip.animations
    };
    let keyframe = animations
        .iter()
        .find(|animation| animation.property == property)?
        .keyframes
        .iter()
        .find(|keyframe| keyframe.at_us == at_us)?;
    (keyframe.easing == QiCutEasing::Bezier).then(|| keyframe.bezier.unwrap_or_default())
}

pub(super) fn qicut_keyframe_bezier_graph_plot_rect(
    left: i32,
    right: i32,
    timeline_top: i32,
) -> Option<RECT> {
    let bottom = timeline_top.saturating_sub(16).min(760);
    let plot = RECT {
        left: left + 26,
        top: QICUT_KEYFRAME_BEZIER_GRAPH_PANEL_TOP + 24,
        right: right - 20,
        bottom,
    };
    (plot.right - plot.left >= 100 && plot.bottom - plot.top >= 32).then_some(plot)
}

pub(super) fn qicut_keyframe_bezier_graph_handles(
    curve: qicut_project::QiCutBezierCurve,
    plot: RECT,
) -> [(i32, i32); 2] {
    let point = |x: f64, y: f64| {
        (
            plot.left + (x.clamp(0.0, 1.0) * f64::from(plot.right - plot.left)).round() as i32,
            plot.bottom - (y.clamp(0.0, 1.0) * f64::from(plot.bottom - plot.top)).round() as i32,
        )
    };
    [point(curve.x1, curve.y1), point(curve.x2, curve.y2)]
}

pub(super) fn qicut_begin_keyframe_bezier_graph_drag(
    property: QiCutAnimatedProperty,
    x: i32,
    y: i32,
    plot: RECT,
) -> Result<bool, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state.inspector_keyframe_curve_drag.is_some() {
        return Ok(true);
    }
    if x < plot.left || x >= plot.right || y < plot.top || y >= plot.bottom {
        return Ok(false);
    }
    let selected_sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before editing an animation curve".to_owned())?;
    let selected_clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before editing an animation curve".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "The open project has no manifest path".to_owned())?;
    let store = state
        .store
        .clone()
        .ok_or_else(|| "Project editing is unavailable".to_owned())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    if state
        .project
        .as_ref()
        .is_none_or(|current| current.revision != project.revision)
    {
        return Err(
            "The project changed; refresh the animation inspector and try again".to_owned(),
        );
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == selected_sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (track, clip) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == selected_clip_id)
                .map(|clip| (track, clip))
        })
        .ok_or_else(|| "The selected clip no longer exists".to_owned())?;
    if track.locked {
        return Err("The selected clip's track is locked".to_owned());
    }
    if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
        return Err("Animation curves require a video or overlay clip".to_owned());
    }
    let composition_target = state.composition_layer_animation_target;
    let at_us = qicut_animation_time_at_playhead(clip, state.playhead_us, composition_target)
        .ok_or_else(|| "Move the playhead inside the selected animation target first".to_owned())?;
    let (target, keyframes) = if composition_target {
        let QiCutClipSource::Composition { composition_id } = &clip.source else {
            return Err("Select a composition clip before editing layer animation".to_owned());
        };
        let composition = project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)
            .ok_or_else(|| "The selected composition no longer exists".to_owned())?;
        let layer = composition
            .layers
            .iter()
            .find(|layer| Some(layer.id.as_str()) == state.selected_composition_layer_id.as_deref())
            .or_else(|| composition.layers.first())
            .ok_or_else(|| "Select a composition layer first".to_owned())?;
        let keyframes = layer
            .animations
            .iter()
            .find(|animation| animation.property == property)
            .map(|animation| animation.keyframes.clone())
            .ok_or_else(|| "Set a Bezier keyframe on this property first".to_owned())?;
        (
            QiCutKeyframeCurveTarget::Layer {
                composition_id: composition_id.clone(),
                layer_id: layer.id.clone(),
                keyframes: keyframes.clone(),
            },
            keyframes,
        )
    } else {
        let keyframes = clip
            .animations
            .iter()
            .find(|animation| animation.property == property)
            .map(|animation| animation.keyframes.clone())
            .ok_or_else(|| "Set a Bezier keyframe on this property first".to_owned())?;
        (
            QiCutKeyframeCurveTarget::Clip {
                clip_id: clip.id.clone(),
                keyframes: keyframes.clone(),
            },
            keyframes,
        )
    };
    let keyframe = keyframes
        .iter()
        .find(|keyframe| keyframe.at_us == at_us)
        .ok_or_else(|| "Set a keyframe at the playhead before editing its curve".to_owned())?;
    if keyframe.easing != QiCutEasing::Bezier {
        return Err("Choose Bezier easing for this keyframe before editing its curve".to_owned());
    }
    let curve = keyframe.bezier.unwrap_or_default();
    let handles = qicut_keyframe_bezier_graph_handles(curve, plot);
    let Some((handle_index, _)) = handles
        .iter()
        .enumerate()
        .map(|(index, (handle_x, handle_y))| (index, (handle_x - x).pow(2) + (handle_y - y).pow(2)))
        .filter(|(_, distance)| *distance <= 144)
        .min_by_key(|(_, distance)| *distance)
    else {
        return Ok(false);
    };
    state.inspector_keyframe_property = Some(property);
    state.inspector_keyframe_curve_drag = Some(QiCutKeyframeCurveDrag {
        property,
        at_us,
        target,
        expected_revision: project.revision,
        manifest_path,
        preview_curve: curve,
        first_handle: handle_index == 0,
        dragged: false,
        plot,
    });
    state.status = "Drag a Bezier handle · release to commit one undoable edit".to_owned();
    Ok(true)
}

pub(super) fn qicut_keyframe_bezier_graph_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.inspector_keyframe_curve_drag.is_some())
}

pub(super) fn qicut_update_keyframe_bezier_graph_drag(x: i32, y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.inspector_keyframe_curve_drag.as_mut() else {
        return;
    };
    let width = f64::from((drag.plot.right - drag.plot.left).max(1));
    let height = f64::from((drag.plot.bottom - drag.plot.top).max(1));
    let x_value = (f64::from(x - drag.plot.left) / width).clamp(0.0, 1.0);
    let y_value = (1.0 - f64::from(y - drag.plot.top) / height).clamp(0.0, 1.0);
    let round = |value: f64| (value * 1000.0).round() / 1000.0;
    let curve = &mut drag.preview_curve;
    if drag.first_handle {
        curve.x1 = round(x_value);
        curve.y1 = round(y_value);
    } else {
        curve.x2 = round(x_value);
        curve.y2 = round(y_value);
    }
    drag.dragged = drag.preview_curve
        != match &drag.target {
            QiCutKeyframeCurveTarget::Clip { keyframes, .. }
            | QiCutKeyframeCurveTarget::Layer { keyframes, .. } => keyframes
                .iter()
                .find(|keyframe| keyframe.at_us == drag.at_us)
                .and_then(|keyframe| keyframe.bezier)
                .unwrap_or_default(),
        };
    state.status = format!(
        "Bezier {:.3}, {:.3}, {:.3}, {:.3}",
        drag.preview_curve.x1, drag.preview_curve.y1, drag.preview_curve.x2, drag.preview_curve.y2
    );
}

pub(super) fn qicut_cancel_keyframe_bezier_graph_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_keyframe_curve_drag = None;
    }
}

pub(super) fn qicut_finish_keyframe_bezier_graph_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.inspector_keyframe_curve_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged {
        return Ok(());
    }
    let command = match drag.target {
        QiCutKeyframeCurveTarget::Clip {
            clip_id,
            mut keyframes,
        } => {
            let keyframe = keyframes
                .iter_mut()
                .find(|keyframe| keyframe.at_us == drag.at_us)
                .ok_or_else(|| "The selected keyframe no longer exists".to_owned())?;
            keyframe.bezier = Some(drag.preview_curve);
            QiCutEditCommand::SetClipKeyframes {
                clip_id,
                property: drag.property,
                keyframes,
            }
        }
        QiCutKeyframeCurveTarget::Layer {
            composition_id,
            layer_id,
            mut keyframes,
        } => {
            let keyframe = keyframes
                .iter_mut()
                .find(|keyframe| keyframe.at_us == drag.at_us)
                .ok_or_else(|| "The selected layer keyframe no longer exists".to_owned())?;
            keyframe.bezier = Some(drag.preview_curve);
            QiCutEditCommand::SetKeyframes {
                composition_id,
                layer_id,
                property: drag.property,
                keyframes,
            }
        }
    };
    qicut_apply_command_for_project_at_revision(
        &drag.manifest_path,
        command,
        format!(
            "Adjusted {property:?} Bezier easing at {at:.3}s",
            property = drag.property,
            at = drag.at_us as f64 / 1_000_000.0
        ),
        drag.expected_revision,
        "desktop_bezier_curve",
    )
}

fn qicut_animation_time_at_playhead(
    clip: &QiCutClip,
    playhead_us: u64,
    composition_target: bool,
) -> Option<u64> {
    let duration_us = clip.timeline_duration_us()?;
    let elapsed_us = playhead_us.checked_sub(clip.start_us)?;
    if elapsed_us > duration_us {
        return None;
    }
    if composition_target {
        if clip.playback_rate.denominator == 0 {
            return None;
        }
        let source_elapsed_us = u128::from(elapsed_us)
            .checked_mul(u128::from(clip.playback_rate.numerator))?
            / u128::from(clip.playback_rate.denominator);
        clip.source_in_us
            .checked_add(source_elapsed_us.min(u128::from(u64::MAX)) as u64)
    } else {
        clip.animation_offset_us.checked_add(elapsed_us)
    }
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
    if qicut_selected_composition_layer_animation_target() {
        let (composition_id, layer, _, _, at_us) =
            qicut_selected_composition_layer_animation_context()?;
        let mut keyframes = layer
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
            return Err(
                "Choose Bezier easing for this keyframe before editing its curve".to_owned(),
            );
        }
        keyframe.bezier = Some(curve);
        return qicut_apply_command(
            QiCutEditCommand::SetKeyframes {
                composition_id,
                layer_id: layer.id,
                property,
                keyframes,
            },
            format!(
                "Updated composition layer {property:?} Bezier curve at {:.3}s",
                at_us as f64 / 1_000_000.0
            ),
        );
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
    if qicut_selected_composition_layer_animation_target() {
        let (composition_id, layer, _, _, at_us) =
            qicut_selected_composition_layer_animation_context()?;
        let mut keyframes = layer
            .animations
            .iter()
            .find(|track| track.property == property)
            .map_or_else(Vec::new, |track| track.keyframes.clone());
        let previous_count = keyframes.len();
        keyframes.retain(|keyframe| keyframe.at_us != at_us);
        if keyframes.len() == previous_count {
            return Err("There is no keyframe for this property at the playhead".to_owned());
        }
        return qicut_apply_command(
            QiCutEditCommand::SetKeyframes {
                composition_id,
                layer_id: layer.id,
                property,
                keyframes,
            },
            format!(
                "Removed composition layer {property:?} keyframe at {:.3}s",
                at_us as f64 / 1_000_000.0
            ),
        );
    }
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

pub(super) fn qicut_mask_corner_radii(
    mask: QiCutMask,
    width: u32,
    height: u32,
) -> QiCutCornerRadii {
    if let Some(radii) = mask.corner_radii_percent {
        return radii;
    }
    let width = f64::from(width.max(1)) * mask.width_percent / 100.0;
    let height = f64::from(height.max(1)) * mask.height_percent / 100.0;
    let radius = (width.min(height) * mask.radius_percent / 100.0)
        .min(width / 2.0)
        .min(height / 2.0);
    let corner = QiCutCornerRadius {
        x_percent: if width > 0.0 {
            radius / width * 100.0
        } else {
            0.0
        },
        y_percent: if height > 0.0 {
            radius / height * 100.0
        } else {
            0.0
        },
    };
    QiCutCornerRadii {
        top_left: corner,
        top_right: corner,
        bottom_right: corner,
        bottom_left: corner,
    }
}

fn qicut_format_corner_radii(radii: QiCutCornerRadii) -> String {
    format!(
        "{:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}",
        radii.top_left.x_percent,
        radii.top_left.y_percent,
        radii.top_right.x_percent,
        radii.top_right.y_percent,
        radii.bottom_right.x_percent,
        radii.bottom_right.y_percent,
        radii.bottom_left.x_percent,
        radii.bottom_left.y_percent,
    )
}

fn qicut_corner_radii_has_radius(radii: QiCutCornerRadii) -> bool {
    [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ]
    .into_iter()
    .any(|radius| radius.x_percent > 0.0 && radius.y_percent > 0.0)
}

fn qicut_corner_radii_are_valid(radii: QiCutCornerRadii) -> bool {
    let corners = [
        radii.top_left,
        radii.top_right,
        radii.bottom_right,
        radii.bottom_left,
    ];
    corners
        .iter()
        .flat_map(|radius| [radius.x_percent, radius.y_percent])
        .all(|percent| percent.is_finite() && (0.0..=100.0).contains(&percent))
        && radii.top_left.x_percent + radii.top_right.x_percent <= 100.0 + 1e-9
        && radii.bottom_left.x_percent + radii.bottom_right.x_percent <= 100.0 + 1e-9
        && radii.top_left.y_percent + radii.bottom_left.y_percent <= 100.0 + 1e-9
        && radii.top_right.y_percent + radii.bottom_right.y_percent <= 100.0 + 1e-9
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
        QiCutAnimatedProperty::DepthPx => {
            let value = parse_number(value_text)?;
            if value.abs() > 65_536.0 {
                return Err("3D depth keyframes must be within ±65536 pixels".to_owned());
            }
            Ok(QiCutValue::Scalar { value })
        }
        QiCutAnimatedProperty::RotationXDeg | QiCutAnimatedProperty::RotationYDeg => {
            let value = parse_number(value_text)?;
            if value.abs() > 36_000.0 {
                return Err("3D rotation keyframes must be within ±36000 degrees".to_owned());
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
        QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::BorderRadiusPercent => {
            let values = value_text
                .split(',')
                .map(parse_number)
                .collect::<Result<Vec<_>, _>>()?;
            let [
                top_left_x,
                top_left_y,
                top_right_x,
                top_right_y,
                bottom_right_x,
                bottom_right_y,
                bottom_left_x,
                bottom_left_y,
            ] = values.as_slice()
            else {
                return Err("Enter eight corner radius percentages in TLx, TLy, TRx, TRy, BRx, BRy, BLx, BLy order".to_owned());
            };
            let value = QiCutCornerRadii {
                top_left: QiCutCornerRadius {
                    x_percent: *top_left_x,
                    y_percent: *top_left_y,
                },
                top_right: QiCutCornerRadius {
                    x_percent: *top_right_x,
                    y_percent: *top_right_y,
                },
                bottom_right: QiCutCornerRadius {
                    x_percent: *bottom_right_x,
                    y_percent: *bottom_right_y,
                },
                bottom_left: QiCutCornerRadius {
                    x_percent: *bottom_left_x,
                    y_percent: *bottom_left_y,
                },
            };
            if !qicut_corner_radii_are_valid(value) {
                return Err("Corner radii must be within 0..=100 percent and adjacent sums must not exceed 100 percent".to_owned());
            }
            Ok(QiCutValue::CornerRadii { value })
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
        QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert => {
            let value = parse_number(value_text)?;
            if !(0.0..=1.0).contains(&value) {
                return Err(
                    "Grayscale, sepia, and invert filter values must be between 0 and 1".to_owned(),
                );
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
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => {
            let values = value_text
                .split(',')
                .map(parse_number)
                .collect::<Result<Vec<_>, _>>()?;
            let [offset_x_px, offset_y_px, sigma_px, red, green, blue, alpha] = values.as_slice()
            else {
                return Err("Enter shadow x, y, blur, red, green, blue, alpha values".to_owned());
            };
            if !(-4096.0..=4096.0).contains(offset_x_px)
                || !(-4096.0..=4096.0).contains(offset_y_px)
                || !(0.0..=64.0).contains(sigma_px)
                || [red, green, blue]
                    .into_iter()
                    .any(|channel| !(0.0..=255.0).contains(channel))
                || !(0.0..=1.0).contains(alpha)
            {
                return Err(
                    "Drop shadow offsets must be within ±4096 px, blur 0..64 px, RGB 0..255, and alpha 0..1"
                        .to_owned(),
                );
            }
            Ok(QiCutValue::DropShadow {
                offset_x_px: *offset_x_px,
                offset_y_px: *offset_y_px,
                sigma_px: *sigma_px,
                red: *red,
                green: *green,
                blue: *blue,
                alpha: *alpha,
            })
        }
        QiCutAnimatedProperty::CustomMaskCss => {
            let value = serde_json::from_str::<Option<qicut_project::QiCutCustomMaskCss>>(
                value_text.trim(),
            )
            .map_err(|error| format!("Enter a custom mask CSS JSON object or null: {error}"))?;
            Ok(QiCutValue::CustomMaskCss { value })
        }
        QiCutAnimatedProperty::Text => {
            Err("Text animation is only available on native composition layers".to_owned())
        }
    }
}

pub(super) fn qicut_add_selected_clip_effect(effect: QiCutEffect) -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    if matches!(
        &effect,
        QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
    ) && let Some(mut layer) = qicut_active_shared_color_grade_layer()
    {
        if layer.grade.color_effects.len() >= 64 {
            return Err("A shared color grade can contain at most 64 color effects".to_owned());
        }
        let curve_index = layer.grade.color_effects.len();
        let effect_name = qicut_effect_name(&effect);
        layer.grade.color_effects.push(effect);
        qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!("Added {effect_name} to the shared color grade"),
        )?;
        if let Some(mut state) = qicut_lock_state() {
            state.inspector_mode = QiCutDesktopInspectorMode::ColorCurves;
            QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE.store(false, Ordering::Relaxed);
            state.inspector_curve_effect_index = Some(curve_index);
            state.inspector_effect_scroll = curve_index;
        }
        return Ok(());
    }
    let supports_batch_add = matches!(
        &effect,
        QiCutEffect::OpenFilmFilter { .. }
            | QiCutEffect::RgbCurves { .. }
            | QiCutEffect::HueCurves { .. }
    );
    let batch_clip_ids = if supports_batch_add {
        qicut_lock_state()
            .map(|state| {
                if state.selected_clip_ids.len() > 1 {
                    let mut clip_ids = state.selected_clip_ids.clone();
                    if !clip_ids.contains(&clip.id) {
                        clip_ids.push(clip.id.clone());
                    }
                    clip_ids
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let effect_name = qicut_effect_name(&effect);
    if !batch_clip_ids.is_empty() {
        let target_count = batch_clip_ids.len();
        let curve_index =
            qicut_color_curve_kind_for_effect(&effect).map(|_| clip.visual.effects.len());
        let command = match &effect {
            QiCutEffect::OpenFilmFilter { .. } => QiCutEditCommand::ApplyOpenFilmFilterBatch {
                clip_ids: batch_clip_ids,
                filter_effect: effect.clone(),
            },
            QiCutEffect::RgbCurves { .. } => QiCutEditCommand::AddClipsColorCurve {
                clip_ids: batch_clip_ids,
                curve_kind: QiCutColorCurveKind::Rgb,
            },
            QiCutEffect::HueCurves { .. } => QiCutEditCommand::AddClipsColorCurve {
                clip_ids: batch_clip_ids,
                curve_kind: QiCutColorCurveKind::Hue,
            },
            _ => return Err("This effect does not support batch insertion".to_owned()),
        };
        qicut_apply_command(
            command,
            format!("Added {effect_name} effect to {target_count} selected clips"),
        )?;
        if let Some(mut state) = qicut_lock_state() {
            state.inspector_curve_effect_index = curve_index;
            if let Some(index) = curve_index {
                state.inspector_effect_scroll = index;
            }
        }
        return Ok(());
    }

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

pub(super) fn qicut_set_selected_clip_input_color_transform(
    lut_id: Option<String>,
) -> Result<(), String> {
    let clip = qicut_selected_clip_context()?.0;
    qicut_apply_command(
        QiCutEditCommand::SetClipInputColorTransform {
            clip_id: clip.id,
            lut_id,
        },
        "Updated clip input color transform".to_owned(),
    )
}

pub(super) fn qicut_set_selected_clip_output_color_transform(
    lut_id: Option<String>,
) -> Result<(), String> {
    let clip = qicut_selected_clip_context()?.0;
    qicut_apply_command(
        QiCutEditCommand::SetClipOutputColorTransform {
            clip_id: clip.id,
            lut_id,
        },
        "Updated clip output color transform".to_owned(),
    )
}

pub(super) fn qicut_set_project_output_color_transform(
    lut_id: Option<String>,
) -> Result<(), String> {
    qicut_apply_command(
        QiCutEditCommand::SetProjectOutputColorTransform { lut_id },
        "Updated project output color transform".to_owned(),
    )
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

pub(super) fn qicut_spawn_builtin_input_transform(
    hwnd: HWND,
    profile_id: String,
) -> Result<(), String> {
    let profile = qicut_builtin_input_transform(&profile_id)
        .ok_or_else(|| format!("Unknown OpenFilm input profile: {profile_id}"))?;
    let (store, _, _) = qicut_operation_context()?;
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    qicut_mark_busy(&format!("Applying {} input transform…", profile.title))?;
    let clip_id = clip.id;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_import_and_assign_builtin_input_transform(&store, &clip_id, &profile_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_builtin_output_transform(
    hwnd: HWND,
    profile_id: String,
) -> Result<(), String> {
    let profile = qicut_builtin_output_transform(&profile_id)
        .ok_or_else(|| format!("Unknown OpenFilm output profile: {profile_id}"))?;
    let (store, _, _) = qicut_operation_context()?;
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    qicut_mark_busy(&format!("Applying {} clip output…", profile.title))?;
    let clip_id = clip.id;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result =
            qicut_import_and_assign_builtin_output_transform(&store, &clip_id, &profile_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

#[derive(Clone, Copy)]
enum QiCutBuiltinTransformAssignment<'a> {
    ClipInput { clip_id: &'a str },
    ClipOutput { clip_id: &'a str },
}

fn qicut_import_and_assign_builtin_output_transform(
    store: &QiCutProjectStore,
    clip_id: &str,
    profile_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let profile = qicut_builtin_output_transform(profile_id)
        .ok_or_else(|| format!("Unknown OpenFilm output profile: {profile_id}"))?;
    qicut_import_and_assign_builtin_ctf_transform(
        store,
        profile.id,
        profile.title,
        profile.ctf,
        QiCutBuiltinTransformAssignment::ClipOutput { clip_id },
    )
}

fn qicut_import_and_assign_builtin_input_transform(
    store: &QiCutProjectStore,
    clip_id: &str,
    profile_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let profile = qicut_builtin_input_transform(profile_id)
        .ok_or_else(|| format!("Unknown OpenFilm input profile: {profile_id}"))?;
    qicut_import_and_assign_builtin_ctf_transform(
        store,
        profile.id,
        profile.title,
        profile.ctf,
        QiCutBuiltinTransformAssignment::ClipInput { clip_id },
    )
}

fn qicut_import_and_assign_builtin_ctf_transform(
    store: &QiCutProjectStore,
    profile_id: &str,
    title: &str,
    ctf: &str,
    assignment: QiCutBuiltinTransformAssignment<'_>,
) -> Result<QiCutUiOperationResult, String> {
    let (role, id_prefix) = match assignment {
        QiCutBuiltinTransformAssignment::ClipInput { .. } => ("Input", "qicut_openfilm_input"),
        QiCutBuiltinTransformAssignment::ClipOutput { .. } => ("Output", "qicut_openfilm_output"),
    };
    let cube = qicut_convert_ctf_lut_to_cube(ctf, "ctf")?;
    let cube = format!("TITLE \"OpenFilm {role}: {title}\"\n{cube}");
    let lut_id = format!("{id_prefix}_{}", profile_id.replace('-', "_"));
    let stamp = qicut_timestamp();
    let current = store.snapshot().map_err(|error| error.to_string())?;
    let (lut, imported) = if let Some(existing) = current.luts.iter().find(|lut| lut.id == lut_id) {
        let path = store
            .resolve_asset_path(&existing.relative_path)
            .map_err(|error| error.to_string())?;
        let existing_cube = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        if existing.source_format != Some(QiCutLutSourceFormat::Ctf) || existing_cube != cube {
            return Err(format!(
                "The managed LUT ID '{}' contains data that differs from the bundled OpenFilm {role} profile",
                lut_id
            ));
        }
        (existing.clone(), false)
    } else {
        let (lut, _) = store
            .import_lut_cube_text(
                &lut_id,
                &cube,
                QiCutLutSourceFormat::Ctf,
                current.revision,
                &format!(
                    "desktop_{role_lower}_profile_import_{stamp:x}",
                    role_lower = role.to_ascii_lowercase()
                ),
            )
            .map_err(|error| error.to_string())?;
        (lut, true)
    };
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let command = match assignment {
        QiCutBuiltinTransformAssignment::ClipInput { clip_id } => {
            QiCutEditCommand::SetClipInputColorTransform {
                clip_id: clip_id.to_owned(),
                lut_id: Some(lut.id.clone()),
            }
        }
        QiCutBuiltinTransformAssignment::ClipOutput { clip_id } => {
            QiCutEditCommand::SetClipOutputColorTransform {
                clip_id: clip_id.to_owned(),
                lut_id: Some(lut.id.clone()),
            }
        }
    };
    if let Err(error) = store.apply(
        &format!(
            "desktop_{role_lower}_profile_assign_{stamp:x}",
            role_lower = role.to_ascii_lowercase()
        ),
        project.revision,
        command,
    ) {
        let message = format!(
            "Could not set the selected clip's {role_lower} transform: {error}",
            role_lower = role.to_ascii_lowercase()
        );
        return if imported {
            Err(qicut_cleanup_lut_registration(
                store, &lut.id, stamp, &message,
            ))
        } else {
            Err(message)
        };
    }
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let selected_clip_id = match assignment {
        QiCutBuiltinTransformAssignment::ClipInput { clip_id } => Some(clip_id.to_owned()),
        QiCutBuiltinTransformAssignment::ClipOutput { clip_id } => Some(clip_id.to_owned()),
    };
    Ok(QiCutUiOperationResult {
        status: format!(
            "Applied OpenFilm {role_lower} transform: {title}",
            role_lower = role.to_ascii_lowercase()
        ),
        project: Some(project),
        selected_track_id: None,
        selected_clip_id,
        playhead_us: None,
        preview: None,
    })
}
pub(super) fn qicut_spawn_lut_export(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let (store, project, _) = qicut_operation_context()?;
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    qicut_mark_busy("Baking static color grade to 3D LUT…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_clip_color_lut(&store, &project, &clip.id, &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_export_clip_color_lut(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    clip_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    if path
        .extension()
        .is_none_or(|extension| !extension.eq_ignore_ascii_case("cube"))
    {
        return Err("Choose a .cube filename for the exported color LUT".to_owned());
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let cube_text = runtime
        .block_on(
            QiCutRenderEngine::from_environment().export_clip_color_lut_text(
                store,
                initial_project,
                clip_id,
            ),
        )
        .map_err(|error| error.to_string())?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".QiCut-color-lut-")
        .tempfile_in(parent)
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(cube_text.as_bytes())
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    temporary
        .persist(path)
        .map_err(|error| error.error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!("Exported 65³ static color LUT to {}", path.display()),
        project: None,
        selected_track_id: None,
        selected_clip_id: Some(clip_id.to_owned()),
        playhead_us: None,
        preview: None,
    })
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
        QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE.store(
            mode == QiCutDesktopInspectorMode::ColorStyles,
            Ordering::Relaxed,
        );
        if mode != QiCutDesktopInspectorMode::ColorStyles {
            qicut_clear_color_style_hover_preview_locked(&mut state);
        }
        if !qicut_color_desk_mode(mode) {
            state.color_shot_pick = None;
        }
        state.inspector_effect_scroll = 0;
        state.inspector_effect_wheel_remainder = 0;
        state.inspector_blend_scroll = 0;
        if mode == QiCutDesktopInspectorMode::ColorShots {
            state.inspector_color_shot_scroll = 0;
            state.inspector_color_shot_strip_scroll = 0;
        }
        if mode == QiCutDesktopInspectorMode::ColorActivity {
            state.color_activity_scroll = 0;
        }
        if mode == QiCutDesktopInspectorMode::ColorStyles {
            state.color_style_scroll = 0;
        }
    }
}

pub(super) fn qicut_toggle_color_shot_pick(
    mode: QiCutDesktopColorShotPickMode,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state
        .color_shot_pick
        .as_ref()
        .is_some_and(|(active, _)| *active == mode)
    {
        state.color_shot_pick = None;
        state.status = "Color shot picking cancelled".to_owned();
        return Ok(());
    }
    let existing_source_clip_id = state
        .color_shot_pick
        .as_ref()
        .map(|(_, source_clip_id)| source_clip_id.clone());
    if existing_source_clip_id.is_none() && state.selected_clip_ids.len() > 1 {
        return Err("Choose one source shot before Match To or Copy To".to_owned());
    }
    let source_clip_id = existing_source_clip_id
        .or_else(|| state.selected_clip_id.clone())
        .ok_or_else(|| "Select one source shot before Match To or Copy To".to_owned())?;
    let source = qicut_color_shots(&state)
        .into_iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The selected clip is not a visual shot in this sequence".to_owned())?;
    qicut_stop_playback_locked(&mut state);
    state.color_shot_pick = Some((mode, source_clip_id));
    state.status = format!(
        "{} · {} · choose a different shot in the filmstrip · Esc cancels",
        match mode {
            QiCutDesktopColorShotPickMode::Match => "MATCH TO",
            QiCutDesktopColorShotPickMode::Copy => "COPY TO",
        },
        source.name
    );
    Ok(())
}

pub(super) fn qicut_cancel_color_shot_pick() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.color_shot_pick.take().is_none() {
        return false;
    }
    state.status = "Color shot picking cancelled".to_owned();
    true
}

pub(super) fn qicut_complete_color_shot_pick(
    target_clip_id: &str,
) -> Result<QiCutDesktopColorShotPickOutcome, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let Some((mode, source_clip_id)) = state.color_shot_pick.clone() else {
        return Ok(QiCutDesktopColorShotPickOutcome::NotPicking);
    };
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let shots = qicut_color_shots(&state);
    let source = shots
        .iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The source shot is no longer available".to_owned())?;
    let target = shots
        .iter()
        .find(|shot| shot.clip_id == target_clip_id)
        .ok_or_else(|| "The target is not a visual shot in the selected sequence".to_owned())?;
    if source_clip_id == target_clip_id {
        state.status = "Choose a different shot as the target".to_owned();
        return Ok(QiCutDesktopColorShotPickOutcome::SameShot);
    }
    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(source.track_id.clone());
    state.selected_clip_id = Some(source_clip_id.clone());
    state.selected_clip_ids = vec![source_clip_id, target.clip_id.clone()];
    state.selected_caption_id = None;
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    if mode == QiCutDesktopColorShotPickMode::Match {
        state.color_shot_pick = None;
    }
    state.status = match mode {
        QiCutDesktopColorShotPickMode::Match => "Matching selected shots".to_owned(),
        QiCutDesktopColorShotPickMode::Copy => "Copying color grade to selected shot".to_owned(),
    };
    Ok(match mode {
        QiCutDesktopColorShotPickMode::Match => QiCutDesktopColorShotPickOutcome::Match,
        QiCutDesktopColorShotPickMode::Copy => QiCutDesktopColorShotPickOutcome::Copy,
    })
}

pub(super) fn qicut_prepare_color_shot_copy_all() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let Some((QiCutDesktopColorShotPickMode::Copy, source_clip_id)) = state.color_shot_pick.clone()
    else {
        return Err("Start Copy To before copying the grade to all shots".to_owned());
    };
    let shots = qicut_color_shots(&state);
    let source = shots
        .iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The source shot is no longer available".to_owned())?;
    let target_clip_ids = shots
        .iter()
        .filter(|shot| shot.clip_id != source_clip_id)
        .map(|shot| shot.clip_id.clone())
        .collect::<Vec<_>>();
    if target_clip_ids.is_empty() {
        return Err("There are no other visual shots in this sequence".to_owned());
    }
    if target_clip_ids.len() > 1_024 {
        return Err("Copy To supports at most 1,024 target shots at once".to_owned());
    }

    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(source.track_id.clone());
    state.selected_clip_id = Some(source_clip_id.clone());
    state.selected_clip_ids = std::iter::once(source_clip_id)
        .chain(target_clip_ids.iter().cloned())
        .collect();
    state.selected_caption_id = None;
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.status = format!("Copying color grade to {} shots", target_clip_ids.len());
    Ok(())
}

pub(super) fn qicut_finish_color_shot_copy_all() {
    if let Some(mut state) = qicut_lock_state()
        && state
            .color_shot_pick
            .as_ref()
            .is_some_and(|(mode, _)| *mode == QiCutDesktopColorShotPickMode::Copy)
    {
        state.color_shot_pick = None;
    }
}

fn qicut_selected_color_clip_ids(active_clip_id: &str) -> Vec<String> {
    let mut clip_ids = qicut_lock_state()
        .map(|state| state.selected_clip_ids.clone())
        .unwrap_or_default();
    if !clip_ids.iter().any(|clip_id| clip_id == active_clip_id) {
        clip_ids.push(active_clip_id.to_owned());
    }
    clip_ids
}

pub(super) fn qicut_select_color_shot(clip_id: String, additive: bool) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let shots = qicut_color_shots(&state);
    let shot_index = shots
        .iter()
        .position(|shot| shot.clip_id == clip_id)
        .ok_or_else(|| "The selected sequence no longer contains this visual shot".to_owned())?;
    let shot = shots[shot_index].clone();
    let strip_visible_count = qicut_color_shot_strip_visible_count(390, 670).max(1);
    let maximum_strip_start = shots.len().saturating_sub(strip_visible_count);
    let current_strip_start = state
        .inspector_color_shot_strip_scroll
        .min(maximum_strip_start);
    state.inspector_color_shot_strip_scroll = if shot_index < current_strip_start {
        shot_index
    } else if shot_index >= current_strip_start.saturating_add(strip_visible_count) {
        shot_index
            .saturating_add(1)
            .saturating_sub(strip_visible_count)
    } else {
        current_strip_start
    }
    .min(maximum_strip_start);
    if additive
        && !state.selected_clip_ids.iter().any(|id| id == &clip_id)
        && state.selected_clip_ids.len() >= QICUT_DESKTOP_ASSET_SELECTION_LIMIT
    {
        return Err(format!(
            "Select at most {} shots for one color operation",
            QICUT_DESKTOP_ASSET_SELECTION_LIMIT
        ));
    }
    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(shot.track_id);
    state.selected_clip_id = Some(clip_id.clone());
    if additive {
        if !state.selected_clip_ids.iter().any(|id| id == &clip_id) {
            state.selected_clip_ids.push(clip_id);
        }
    } else {
        state.selected_clip_ids = vec![clip_id];
    }
    state.selected_caption_id = None;
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.playhead_us = shot.start_us.saturating_add(shot.duration_us / 2);
    state.status = format!("Selected color shot · {} · {}", shot.name, shot.track_name);
    Ok(())
}

pub(super) fn qicut_navigate_color_shot(direction: i32) -> Result<bool, String> {
    let target_clip_id = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.inspector_mode != QiCutDesktopInspectorMode::ColorShots {
            return Ok(false);
        }
        let shots = qicut_color_shots(&state);
        if shots.is_empty() {
            return Ok(false);
        }
        let selected_index = state
            .selected_clip_id
            .as_ref()
            .and_then(|selected| shots.iter().position(|shot| &shot.clip_id == selected));
        let target_index = match selected_index {
            Some(index) if direction < 0 => index.saturating_sub(1),
            Some(index) => index.saturating_add(1).min(shots.len() - 1),
            None if direction < 0 => shots.len() - 1,
            None => 0,
        };
        let target = shots[target_index].clip_id.clone();
        if state.selected_clip_id.as_deref() == Some(target.as_str()) {
            return Ok(true);
        }
        target
    };
    qicut_select_color_shot(target_clip_id, false)?;
    Ok(true)
}

pub(super) fn qicut_set_color_reference_from_selected() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project_id = state
        .project
        .as_ref()
        .map(|project| project.project_id.clone())
        .ok_or_else(|| "Open a project before choosing a reference shot".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before choosing a reference shot".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a source shot before setting the reference".to_owned())?;
    let shot = qicut_color_shots(&state)
        .into_iter()
        .find(|shot| shot.clip_id == clip_id)
        .ok_or_else(|| "The selected clip is not a visual shot in this sequence".to_owned())?;
    state.inspector_color_reference = Some((project_id, sequence_id, clip_id));
    state.status = format!("Color reference set · {}", shot.name);
    Ok(())
}

pub(super) fn qicut_clear_color_reference() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_reference = None;
        state.status = "Color reference cleared".to_owned();
    }
}

pub(super) fn qicut_inspector_shared_color_grade_layer(
    state: &QiCutDesktopState,
) -> Option<&QiCutColorGradeLayer> {
    let layer_id = state.inspector_color_grade_layer_id.as_deref()?;
    state
        .project
        .as_ref()?
        .color_grade_layers
        .iter()
        .find(|layer| layer.id == layer_id)
}

pub(super) fn qicut_inspector_color_effects(state: &QiCutDesktopState) -> Vec<QiCutEffect> {
    if let Some(layer) = qicut_inspector_shared_color_grade_layer(state) {
        return layer.grade.color_effects.clone();
    }
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let Some(clip_id) = state.selected_clip_id.as_deref() else {
        return Vec::new();
    };
    project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .map_or_else(Vec::new, |clip| clip.visual.effects.clone())
}

fn qicut_active_shared_color_grade_layer() -> Option<QiCutColorGradeLayer> {
    let state = qicut_lock_state()?;
    qicut_inspector_shared_color_grade_layer(&state).cloned()
}

pub(super) fn qicut_color_style_catalog() -> &'static [QiCutOpenFilmFilterSearchResult] {
    QICUT_COLOR_STYLE_CATALOG
        .get_or_init(qicut_openfilm_filter_catalog)
        .as_slice()
}

pub(super) fn qicut_color_style_hover_preview_playback_allowed(state: &QiCutDesktopState) -> bool {
    state.playback.is_none()
}
pub(super) fn qicut_inspector_panel_width(client_width: i32) -> i32 {
    let preferred_width = if QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE.load(Ordering::Relaxed) {
        (client_width / 3).clamp(400, 540)
    } else {
        280
    };
    preferred_width.min(client_width.saturating_sub(390).max(0))
}

pub(super) fn qicut_color_style_grid_columns(panel_width: i32) -> usize {
    let content_width = (panel_width - QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING * 2).max(0);
    ((content_width + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP)
        / (QICUT_INSPECTOR_COLOR_STYLE_TILE_MIN_WIDTH + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP))
        .max(1) as usize
}

pub(super) fn qicut_color_style_grid_tile_width(panel_width: i32) -> i32 {
    let columns = qicut_color_style_grid_columns(panel_width) as i32;
    let content_width = (panel_width - QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING * 2).max(0);
    (content_width - QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP * (columns - 1)) / columns
}

pub(super) fn qicut_color_style_tile_height(panel_width: i32) -> i32 {
    (qicut_color_style_grid_tile_width(panel_width) * 9 / 16 + 28).max(1)
}

pub(super) fn qicut_color_style_visible_rows(bottom: i32, panel_width: i32) -> usize {
    ((bottom - 10 - QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP).max(0)
        / qicut_color_style_tile_height(panel_width)) as usize
}

pub(super) fn qicut_color_style_visible_count(bottom: i32, panel_width: i32) -> usize {
    qicut_color_style_visible_rows(bottom, panel_width)
        * qicut_color_style_grid_columns(panel_width)
}

pub(super) fn qicut_color_style_scroll_offset(
    scroll: usize,
    total_count: usize,
    visible_rows: usize,
    columns: usize,
) -> usize {
    let columns = columns.max(1);
    qicut_color_style_scroll_limit(total_count, visible_rows, columns)
        .min(scroll / columns * columns)
}

pub(super) fn qicut_color_style_scroll_limit(
    total_count: usize,
    visible_rows: usize,
    columns: usize,
) -> usize {
    let columns = columns.max(1);
    total_count
        .div_ceil(columns)
        .saturating_sub(visible_rows)
        .saturating_mul(columns)
}

pub(super) fn qicut_color_style_current(state: &QiCutDesktopState) -> Option<(String, f64)> {
    qicut_inspector_color_effects(state)
        .into_iter()
        .rev()
        .find_map(|effect| match effect {
            QiCutEffect::OpenFilmFilter {
                filter_id, amount, ..
            } => Some((filter_id, amount)),
            _ => None,
        })
}

fn qicut_replace_openfilm_filter_effect(
    effects: &mut Vec<QiCutEffect>,
    selected_effect: Option<QiCutEffect>,
) -> bool {
    let insertion_index = effects
        .iter()
        .position(|effect| matches!(effect, QiCutEffect::OpenFilmFilter { .. }))
        .unwrap_or(effects.len());
    effects.retain(|effect| !matches!(effect, QiCutEffect::OpenFilmFilter { .. }));
    if let Some(effect) = selected_effect {
        if effects.len() >= 64 {
            return false;
        }
        effects.insert(insertion_index.min(effects.len()), effect);
    }
    true
}
fn qicut_clear_color_style_hover_preview_locked(state: &mut QiCutDesktopState) -> bool {
    if state.color_style_hover_target.is_none()
        && state.color_style_hover_preview.is_none()
        && state.color_style_hover_error.is_none()
    {
        return false;
    }
    state.color_style_hover_target = None;
    state.color_style_hover_preview = None;
    state.color_style_hover_error = None;
    state.color_style_hover_generation = state.color_style_hover_generation.wrapping_add(1);
    true
}

pub(super) fn qicut_clear_color_style_hover_preview() -> bool {
    qicut_lock_state()
        .is_some_and(|mut state| qicut_clear_color_style_hover_preview_locked(&mut state))
}

pub(super) fn qicut_update_color_style_hover_preview(
    hwnd: HWND,
    target: Option<(Option<String>, u8)>,
) -> bool {
    let target = {
        let Some(mut state) = qicut_lock_state() else {
            return false;
        };
        let target = target.filter(|_| {
            state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
                && state.project.is_some()
                && state.selected_sequence_id.is_some()
                && state.selected_clip_id.is_some()
                && (qicut_inspector_shared_color_grade_layer(&state).is_some()
                    || state.selected_clip_ids.len() <= 1)
        });
        if state.color_style_hover_target == target {
            return false;
        }
        state.color_style_hover_target = target.clone();
        state.color_style_hover_preview = None;
        state.color_style_hover_error = None;
        state.color_style_hover_generation = state.color_style_hover_generation.wrapping_add(1);
        target
    };
    if target.is_some() {
        qicut_start_color_style_preview_worker(hwnd);
    }
    true
}
fn qicut_apply_color_style_to_project(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_id: &str,
    layer_id: Option<&str>,
    filter_id: Option<&str>,
    amount: f64,
) -> Result<(), String> {
    let selected_effect = filter_id
        .map(|filter_id| qicut_openfilm_filter_effect(filter_id, amount))
        .transpose()
        .map_err(|error| error.to_string())?;
    if let Some(layer_id) = layer_id {
        let layer = project
            .color_grade_layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| "The selected shared color grade no longer exists".to_owned())?;
        if !qicut_replace_openfilm_filter_effect(&mut layer.grade.color_effects, selected_effect) {
            return Err("The shared color grade effect stack is full".to_owned());
        }
        return Ok(());
    }
    let clip = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .tracks
                .iter_mut()
                .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
        .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
    if !qicut_replace_openfilm_filter_effect(&mut clip.visual.effects, selected_effect) {
        return Err("The selected shot effect stack is full".to_owned());
    }
    Ok(())
}

fn qicut_start_color_style_preview_worker(hwnd: HWND) {
    if QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(70));
        let job = qicut_lock_state().and_then(|state| {
            if state.inspector_mode != QiCutDesktopInspectorMode::ColorStyles
                || state.busy
                || state.playback.is_some()
                || state.selected_clip_ids.len() > 1
                    && qicut_inspector_shared_color_grade_layer(&state).is_none()
            {
                return None;
            }
            let target = state.color_style_hover_target.clone()?;
            let store = state.store.clone()?;
            let project = state.project.clone()?;
            let sequence_id = state.selected_sequence_id.clone()?;
            let clip_id = state.selected_clip_id.clone()?;
            if !project.sequences.iter().any(|sequence| {
                sequence.id == sequence_id
                    && sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            }) {
                return None;
            }
            let layer_id = state
                .inspector_color_grade_layer_id
                .as_deref()
                .filter(|layer_id| {
                    project
                        .color_grade_layers
                        .iter()
                        .any(|layer| layer.id == **layer_id)
                })
                .map(str::to_owned);
            Some((
                state.color_style_hover_generation,
                target,
                store,
                project,
                sequence_id,
                clip_id,
                layer_id,
                state.playhead_us,
            ))
        });
        let Some((generation, target, store, project, sequence_id, clip_id, layer_id, time_us)) =
            job
        else {
            QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
            let restart = qicut_lock_state().is_some_and(|state| {
                state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                    && state.color_style_hover_target.is_some()
                    && !state.busy
                    && state.playback.is_none()
                    && (state.selected_clip_ids.len() <= 1
                        || qicut_inspector_shared_color_grade_layer(&state).is_some())
            });
            if restart {
                qicut_start_color_style_preview_worker(hwnd_token as HWND);
            }
            return;
        };
        let mut preview_project = project.clone();
        let result = qicut_apply_color_style_to_project(
            &mut preview_project,
            &sequence_id,
            &clip_id,
            layer_id.as_deref(),
            target.0.as_deref(),
            f64::from(target.1) / 100.0,
        )
        .and_then(|()| {
            let output_path = format!(
                "exports/qicut-color-style-preview-{:x}-{:x}.png",
                qicut_timestamp(),
                generation
            );
            qicut_render_color_style_preview_frame(
                &store,
                &preview_project,
                &sequence_id,
                time_us,
                &output_path,
            )
        });
        let restart = {
            let Some(mut state) = qicut_lock_state() else {
                QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
                return;
            };
            let is_current = state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
                && state.color_style_hover_target.as_ref() == Some(&target)
                && state.color_style_hover_generation == generation
                && state.selected_sequence_id.as_deref() == Some(sequence_id.as_str())
                && state.selected_clip_id.as_deref() == Some(clip_id.as_str())
                && state.playhead_us == time_us
                && state.project.as_ref().is_some_and(|current| {
                    current.project_id == project.project_id && current.revision == project.revision
                });
            if is_current {
                match result {
                    Ok(preview) => state.color_style_hover_preview = Some(preview),
                    Err(error) => state.color_style_hover_error = Some(error),
                }
            }
            !is_current
                && state.color_style_hover_target.is_some()
                && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
        };
        QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        if restart {
            qicut_start_color_style_preview_worker(hwnd_token as HWND);
        }
    });
}
pub(super) fn qicut_begin_color_style_strength_drag(
    hwnd: HWND,
    cursor_x: i32,
    left: i32,
    right: i32,
) -> Result<bool, String> {
    if right <= left {
        return Err("Color style strength track has no usable width".to_owned());
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy || state.playback.is_some() {
        return Err(
            "Pause playback and wait for other operations before adjusting a style".to_owned(),
        );
    }
    if state.inspector_mode != QiCutDesktopInspectorMode::ColorStyles {
        return Ok(false);
    }
    if state.color_style_strength_drag.is_some() {
        return Err("A color style strength drag is already active".to_owned());
    }
    let layer_id = qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.clone());
    if layer_id.is_none() && state.selected_clip_ids.len() > 1 {
        return Err("Choose one shot before adjusting a local color style".to_owned());
    }
    let (filter_id, original_amount) = qicut_color_style_current(&state)
        .ok_or_else(|| "Choose a color style before adjusting its strength".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before adjusting a color style".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select one shot before adjusting a color style".to_owned())?;
    if layer_id.is_none() {
        let track = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
        if track.locked {
            return Err("Unlock the selected shot's track before adjusting its style".to_owned());
        }
        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err("Color style strength requires a video or overlay shot".to_owned());
        }
    }
    state.color_style_strength_drag = Some(QiCutColorStyleStrengthDrag {
        filter_id,
        original_amount,
        preview_amount: original_amount,
        expected_revision: project.revision,
        sequence_id,
        clip_id,
        layer_id,
        left,
        right,
    });
    drop(state);
    qicut_update_color_style_strength_drag(hwnd, cursor_x)?;
    Ok(true)
}

pub(super) fn qicut_update_color_style_strength_drag(
    hwnd: HWND,
    cursor_x: i32,
) -> Result<bool, String> {
    let (changed, target) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let mut drag = state
            .color_style_strength_drag
            .take()
            .ok_or_else(|| "No color style strength drag is active".to_owned())?;
        let current_layer_id =
            qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
        let valid = !state.busy
            && state.playback.is_none()
            && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
            && state.selected_clip_id.as_deref() == Some(drag.clip_id.as_str())
            && current_layer_id == drag.layer_id.as_deref()
            && (drag.layer_id.is_some() || state.selected_clip_ids.len() <= 1)
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision == drag.expected_revision);
        if !valid {
            qicut_clear_color_style_hover_preview_locked(&mut state);
            return Err("Selection or project changed while adjusting the color style".to_owned());
        }
        let fraction = (f64::from(cursor_x - drag.left)
            / f64::from((drag.right - drag.left).max(1)))
        .clamp(0.0, 1.0);
        let amount = (fraction * 100.0).round() / 100.0;
        let changed = (amount - drag.preview_amount).abs() >= f64::EPSILON;
        drag.preview_amount = amount;
        let target = if (amount - drag.original_amount).abs() < f64::EPSILON {
            None
        } else {
            Some((Some(drag.filter_id.clone()), (amount * 100.0).round() as u8))
        };
        state.status = format!(
            "Style strength · {:>3}% · release to apply",
            (amount * 100.0).round() as u8
        );
        state.color_style_strength_drag = Some(drag);
        (changed, target)
    };
    if changed {
        qicut_update_color_style_hover_preview(hwnd, target);
    }
    Ok(changed)
}

pub(super) fn qicut_color_style_strength_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.color_style_strength_drag.is_some())
}

pub(super) fn qicut_cancel_color_style_strength_drag() -> bool {
    qicut_lock_state().is_some_and(|mut state| {
        if state.color_style_strength_drag.take().is_none() {
            return false;
        }
        qicut_clear_color_style_hover_preview_locked(&mut state);
        state.status = "Cancelled color style adjustment".to_owned();
        true
    })
}

pub(super) fn qicut_finish_color_style_strength_drag() -> Result<bool, String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let drag = state
            .color_style_strength_drag
            .take()
            .ok_or_else(|| "No color style strength drag is active".to_owned())?;
        let current_layer_id =
            qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
        let valid = !state.busy
            && state.playback.is_none()
            && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
            && state.selected_clip_id.as_deref() == Some(drag.clip_id.as_str())
            && current_layer_id == drag.layer_id.as_deref()
            && (drag.layer_id.is_some() || state.selected_clip_ids.len() <= 1)
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision == drag.expected_revision);
        if !valid {
            qicut_clear_color_style_hover_preview_locked(&mut state);
            return Err("Selection or project changed while adjusting the color style".to_owned());
        }
        drag
    };
    qicut_clear_color_style_hover_preview();
    if (drag.preview_amount - drag.original_amount).abs() < f64::EPSILON {
        return Ok(false);
    }
    qicut_set_color_style_strength_at_revision(
        &drag.filter_id,
        drag.preview_amount,
        drag.expected_revision,
        &drag.sequence_id,
        &drag.clip_id,
        drag.layer_id.as_deref(),
    )?;
    Ok(true)
}
pub(super) fn qicut_set_selected_color_style(
    filter_id: Option<&str>,
    amount: f64,
) -> Result<(), String> {
    qicut_set_selected_color_style_at_revision(filter_id, amount, None, None)
}

fn qicut_set_selected_color_style_at_revision(
    filter_id: Option<&str>,
    amount: f64,
    expected_revision: Option<u64>,
    expected_target: Option<(&str, &str, Option<&str>)>,
) -> Result<(), String> {
    qicut_clear_color_style_hover_preview();
    let selected_effect = filter_id
        .map(|filter_id| qicut_openfilm_filter_effect(filter_id, amount))
        .transpose()
        .map_err(|error| error.to_string())?;
    let (command, status) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if expected_revision.is_some_and(|expected| project.revision != expected) {
            return Err("Project changed while adjusting the color style".to_owned());
        }
        if let Some((expected_sequence, expected_clip, expected_layer)) = expected_target {
            let current_layer =
                qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
            if state.selected_sequence_id.as_deref() != Some(expected_sequence)
                || state.selected_clip_id.as_deref() != Some(expected_clip)
                || current_layer != expected_layer
                || (expected_layer.is_none() && state.selected_clip_ids.len() > 1)
            {
                return Err("Selection changed while adjusting the color style".to_owned());
            }
        }
        if let Some(layer_id) = state.inspector_color_grade_layer_id.as_deref()
            && let Some(mut layer) = project
                .color_grade_layers
                .iter()
                .find(|layer| layer.id == layer_id)
                .cloned()
        {
            let current = layer.grade.color_effects.clone();
            if !qicut_replace_openfilm_filter_effect(
                &mut layer.grade.color_effects,
                selected_effect.clone(),
            ) {
                return Err("A shared color grade can contain at most 64 color effects".to_owned());
            }
            if layer.grade.color_effects == current {
                return Ok(());
            }
            let label = filter_id.unwrap_or("No Filter");
            (
                QiCutEditCommand::SetColorGradeLayer { layer },
                format!("Set shared color style · {label}"),
            )
        } else {
            if state.selected_clip_ids.len() > 1 {
                return Err("Choose one shot before setting a color style".to_owned());
            }
            let sequence_id = state
                .selected_sequence_id
                .as_deref()
                .ok_or_else(|| "Select a sequence before setting a color style".to_owned())?;
            let clip_id = state
                .selected_clip_id
                .as_deref()
                .ok_or_else(|| "Select one shot before setting a color style".to_owned())?;
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
            if track.locked {
                return Err("Unlock the selected shot's track before applying a style".to_owned());
            }
            if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err("Color styles require a video or overlay shot".to_owned());
            }
            let clip = track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
            let mut effects = clip.visual.effects.clone();
            if !qicut_replace_openfilm_filter_effect(&mut effects, selected_effect) {
                return Err("The selected shot already has 64 effects".to_owned());
            }
            if effects == clip.visual.effects {
                return Ok(());
            }
            let label = filter_id.unwrap_or("No Filter");
            (
                QiCutEditCommand::SetClipEffects {
                    clip_id: clip_id.to_owned(),
                    effects,
                },
                format!("Set color style · {label}"),
            )
        }
    };
    if let Some(expected_revision) = expected_revision {
        qicut_apply_command_at_revision(command, status, expected_revision)
    } else {
        qicut_apply_command(command, status)
    }
}

pub(super) fn qicut_set_color_style_strength_at_revision(
    filter_id: &str,
    amount: f64,
    expected_revision: u64,
    sequence_id: &str,
    clip_id: &str,
    layer_id: Option<&str>,
) -> Result<(), String> {
    if !amount.is_finite() {
        return Err("Style strength must be a finite value".to_owned());
    }
    let amount = (amount.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    qicut_set_selected_color_style_at_revision(
        Some(filter_id),
        amount,
        Some(expected_revision),
        Some((sequence_id, clip_id, layer_id)),
    )
}
pub(super) fn qicut_select_inspector_color_grade_layer(
    layer_id: Option<String>,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if let Some(layer_id) = layer_id.as_deref()
        && !state.project.as_ref().is_some_and(|project| {
            project
                .color_grade_layers
                .iter()
                .any(|layer| layer.id == layer_id)
        })
    {
        return Err("The selected shared color grade no longer exists".to_owned());
    }
    state.inspector_color_grade_layer_id = layer_id;
    state.inspector_curve_effect_index = None;
    state.inspector_curve_graph_drag = None;
    Ok(())
}

pub(super) fn qicut_add_shared_color_grade_layer() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let (layer_count, project_revision) = qicut_lock_state()
        .and_then(|state| {
            state
                .project
                .as_ref()
                .map(|project| (project.color_grade_layers.len(), project.revision))
        })
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let stamp = qicut_timestamp();
    let layer = QiCutColorGradeLayer {
        id: format!("qicut-grade-{project_revision:x}-{stamp:x}"),
        name: format!("Shared Grade {}", layer_count + 1),
        grade: QiCutClipColorGrade::default(),
    };
    qicut_apply_command(
        QiCutEditCommand::CreateColorGradeLayerAndAttach {
            layer: layer.clone(),
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
        },
        format!("Created and attached {}", layer.name),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_grade_layer_id = Some(layer.id);
    }
    Ok(())
}

pub(super) fn qicut_toggle_selected_color_grade_layer_attachment() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let layer_id = qicut_lock_state()
        .and_then(|state| state.inspector_color_grade_layer_id.clone())
        .ok_or_else(|| "Select a shared grade layer first".to_owned())?;
    let clip_ids = qicut_selected_color_clip_ids(&clip.id);
    let all_attached = qicut_lock_state().is_some_and(|state| {
        let Some(project) = state.project.as_ref() else {
            return false;
        };
        clip_ids.iter().all(|clip_id| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|candidate| candidate.id == *clip_id)
                .is_some_and(|candidate| {
                    candidate
                        .visual
                        .color_grade_layer_ids
                        .iter()
                        .any(|id| id == &layer_id)
                })
        })
    });
    if all_attached {
        qicut_apply_command(
            QiCutEditCommand::DetachColorGradeLayerPreserving {
                clip_ids: clip_ids.clone(),
                layer_id,
            },
            format!("Detached shared grade from {} clip(s)", clip_ids.len()),
        )
    } else {
        qicut_apply_command(
            QiCutEditCommand::SetClipsColorGradeLayer {
                clip_ids: clip_ids.clone(),
                layer_id,
                attached: true,
            },
            format!("Attached shared grade to {} clip(s)", clip_ids.len()),
        )
    }
}

pub(super) fn qicut_remove_inspector_color_grade_layer() -> Result<(), String> {
    let layer_id = qicut_lock_state()
        .and_then(|state| state.inspector_color_grade_layer_id.clone())
        .ok_or_else(|| "Select a shared grade layer first".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::RemoveColorGradeLayer {
            layer_id: layer_id.clone(),
        },
        "Removed unused shared color grade".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_grade_layer_id = None;
    }
    Ok(())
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
    let shared_layer = qicut_active_shared_color_grade_layer();
    let mut color_wheels = shared_layer.as_ref().map_or_else(
        || *clip.visual.color_wheels,
        |layer| layer.grade.color_wheels,
    );
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights,
    };
    let (minimum, maximum) = match zone {
        QiCutDesktopColorWheelZone::Midtones => (0.1, 1.9),
        QiCutDesktopColorWheelZone::Shadows | QiCutDesktopColorWheelZone::Highlights => (0.2, 1.8),
    };
    let next = (wheel.master + f64::from(direction.signum()) * 0.02).clamp(minimum, maximum);
    if (next - wheel.master).abs() < f64::EPSILON {
        return Ok(());
    }
    let mut updated_wheel = wheel;
    updated_wheel.master = next;
    match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows = updated_wheel,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones = updated_wheel,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights = updated_wheel,
    }
    if let Some(mut layer) = shared_layer {
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!(
                "Set shared {} master wheel to {next:.2}",
                zone.qicut_label()
            ),
        );
    }
    let changes = QiCutColorWheelPatch {
        red: Some(wheel.red),
        green: Some(wheel.green),
        blue: Some(wheel.blue),
        master: Some(next),
    };
    let mut patch = QiCutColorWheelsPatch::default();
    match zone {
        QiCutDesktopColorWheelZone::Shadows => patch.shadows = Some(changes),
        QiCutDesktopColorWheelZone::Midtones => patch.midtones = Some(changes),
        QiCutDesktopColorWheelZone::Highlights => patch.highlights = Some(changes),
    }
    qicut_apply_command(
        QiCutEditCommand::PatchClipsColorWheels {
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
            patch,
        },
        format!("Set {} master wheel to {next:.2}", zone.qicut_label()),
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
    let shared_layer = qicut_active_shared_color_grade_layer();
    let mut color_wheels = shared_layer.as_ref().map_or_else(
        || *clip.visual.color_wheels,
        |layer| layer.grade.color_wheels,
    );
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights,
    };
    let mean = (wheel.red + wheel.green + wheel.blue) / 3.0;
    let angle = hue.rem_euclid(1.0) * std::f64::consts::TAU;
    let distance = far.clamp(0.0, 1.0) * 0.3 * (2.0 / 3.0);
    let (minimum, maximum) = if matches!(zone, QiCutDesktopColorWheelZone::Midtones) {
        (0.1, 1.9)
    } else {
        (0.2, 1.8)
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
    let mut updated_wheel = wheel;
    updated_wheel.red = red;
    updated_wheel.green = green;
    updated_wheel.blue = blue;
    match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows = updated_wheel,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones = updated_wheel,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights = updated_wheel,
    }
    if let Some(mut layer) = shared_layer {
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!("Set shared {} color wheel position", zone.qicut_label()),
        );
    }
    let changes = QiCutColorWheelPatch {
        red: Some(red),
        green: Some(green),
        blue: Some(blue),
        master: Some(wheel.master),
    };
    let mut patch = QiCutColorWheelsPatch::default();
    match zone {
        QiCutDesktopColorWheelZone::Shadows => patch.shadows = Some(changes),
        QiCutDesktopColorWheelZone::Midtones => patch.midtones = Some(changes),
        QiCutDesktopColorWheelZone::Highlights => patch.highlights = Some(changes),
    }
    qicut_apply_command(
        QiCutEditCommand::PatchClipsColorWheels {
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
            patch,
        },
        format!("Set {} color wheel position", zone.qicut_label()),
    )
}
pub(super) fn qicut_reset_selected_clip_color_wheels() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if let Some(mut layer) = qicut_active_shared_color_grade_layer() {
        let color_wheels = QiCutColorWheels::default();
        if layer.grade.color_wheels == color_wheels {
            return Ok(());
        }
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            "Reset shared color wheels".to_owned(),
        );
    }
    let clip_ids = qicut_selected_color_clip_ids(&clip.id);
    let color_wheels = QiCutColorWheels::default();
    if clip_ids.len() == 1 && *clip.visual.color_wheels == color_wheels {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipsColorWheels {
            clip_ids,
            color_wheels,
        },
        "Reset selected color wheels".to_owned(),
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
        QiCutMaskShape::Diamond,
        QiCutMaskShape::Star,
        QiCutMaskShape::Heart,
        QiCutMaskShape::Polygon,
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
            | QiCutMaskShape::Diamond
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
            | QiCutMaskShape::Polygon
    );
    let next_is_sized = matches!(
        shape,
        QiCutMaskShape::Ellipse
            | QiCutMaskShape::Rect
            | QiCutMaskShape::Diamond
            | QiCutMaskShape::Star
            | QiCutMaskShape::Heart
            | QiCutMaskShape::Polygon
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
    if shape == QiCutMaskShape::Polygon {
        if previous != QiCutMaskShape::Polygon {
            mask.polygon_vertex_count = 3;
            mask.polygon_vertices = [QiCutMaskPoint::default(); QICUT_MASK_POLYGON_VERTEX_LIMIT];
            mask.polygon_vertices[0] = QiCutMaskPoint {
                x_percent: 50.0,
                y_percent: 0.0,
            };
            mask.polygon_vertices[1] = QiCutMaskPoint {
                x_percent: 100.0,
                y_percent: 100.0,
            };
            mask.polygon_vertices[2] = QiCutMaskPoint {
                x_percent: 0.0,
                y_percent: 100.0,
            };
        }
    } else {
        mask.polygon_vertex_count = 0;
        mask.polygon_vertices = [QiCutMaskPoint::default(); QICUT_MASK_POLYGON_VERTEX_LIMIT];
    }
    if shape != QiCutMaskShape::Rect {
        mask.radius_percent = 0.0;
        mask.corner_radii_percent = None;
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
                | QiCutMaskShape::Diamond
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
                | QiCutMaskShape::Polygon
        ),
        QiCutDesktopMaskField::Height => matches!(
            mask.shape,
            QiCutMaskShape::Mirror
                | QiCutMaskShape::Ellipse
                | QiCutMaskShape::Rect
                | QiCutMaskShape::Diamond
                | QiCutMaskShape::Star
                | QiCutMaskShape::Heart
                | QiCutMaskShape::Polygon
        ),
        QiCutDesktopMaskField::Rotation => mask.shape != QiCutMaskShape::Ellipse,
        QiCutDesktopMaskField::Feather => {
            !matches!(mask.shape, QiCutMaskShape::Star | QiCutMaskShape::Heart)
        }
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
    };
    let range = match field {
        QiCutDesktopMaskField::PositionX | QiCutDesktopMaskField::PositionY => -500.0..=600.0,
        QiCutDesktopMaskField::Width | QiCutDesktopMaskField::Height => 0.5..=1000.0,
        QiCutDesktopMaskField::Rotation => -180.0..=180.0,
        QiCutDesktopMaskField::Feather => 0.0..=100.0,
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

pub(super) fn qicut_cycle_selected_clip_mask_radius_target(direction: i32) {
    if direction == 0 {
        return;
    }
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    state.inspector_mask_radius_target = state.inspector_mask_radius_target.qicut_cycle(direction);
}

pub(super) fn qicut_adjust_selected_clip_mask_corner_radius(
    axis: QiCutDesktopMaskRadiusAxis,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let target = qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?
        .inspector_mask_radius_target;
    let (clip, width, height, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let Some(mut mask) = clip.visual.mask else {
        return Ok(());
    };
    if mask.shape != QiCutMaskShape::Rect {
        return Ok(());
    }

    let mut radii = qicut_mask_corner_radii(mask, width, height);
    if target == QiCutDesktopMaskRadiusTarget::All && direction > 0 {
        let mut next = radii;
        for radius in [
            &mut next.top_left,
            &mut next.top_right,
            &mut next.bottom_right,
            &mut next.bottom_left,
        ] {
            match axis {
                QiCutDesktopMaskRadiusAxis::X => radius.x_percent += 1.0,
                QiCutDesktopMaskRadiusAxis::Y => radius.y_percent += 1.0,
            }
        }
        if !qicut_corner_radii_are_valid(next) {
            return Ok(());
        }
    }
    let limit = match target {
        QiCutDesktopMaskRadiusTarget::All => 100.0,
        corner => qicut_mask_corner_radius_limit(radii, corner, axis),
    };
    let corners: &[QiCutDesktopMaskRadiusTarget] = match target {
        QiCutDesktopMaskRadiusTarget::All => &[
            QiCutDesktopMaskRadiusTarget::TopLeft,
            QiCutDesktopMaskRadiusTarget::TopRight,
            QiCutDesktopMaskRadiusTarget::BottomRight,
            QiCutDesktopMaskRadiusTarget::BottomLeft,
        ],
        QiCutDesktopMaskRadiusTarget::TopLeft => &[QiCutDesktopMaskRadiusTarget::TopLeft],
        QiCutDesktopMaskRadiusTarget::TopRight => &[QiCutDesktopMaskRadiusTarget::TopRight],
        QiCutDesktopMaskRadiusTarget::BottomRight => &[QiCutDesktopMaskRadiusTarget::BottomRight],
        QiCutDesktopMaskRadiusTarget::BottomLeft => &[QiCutDesktopMaskRadiusTarget::BottomLeft],
    };
    for &corner in corners {
        let radius = match corner {
            QiCutDesktopMaskRadiusTarget::All => unreachable!(),
            QiCutDesktopMaskRadiusTarget::TopLeft => &mut radii.top_left,
            QiCutDesktopMaskRadiusTarget::TopRight => &mut radii.top_right,
            QiCutDesktopMaskRadiusTarget::BottomRight => &mut radii.bottom_right,
            QiCutDesktopMaskRadiusTarget::BottomLeft => &mut radii.bottom_left,
        };
        let value = match axis {
            QiCutDesktopMaskRadiusAxis::X => &mut radius.x_percent,
            QiCutDesktopMaskRadiusAxis::Y => &mut radius.y_percent,
        };
        let next = *value + f64::from(direction.signum());
        *value = next.clamp(0.0, limit);
    }
    if !qicut_corner_radii_are_valid(radii) {
        return Err("Corner radius would exceed the adjacent edge limit".to_owned());
    }
    if qicut_corner_radii_has_radius(radii) {
        mask.corner_radii_percent = Some(radii);
    } else {
        mask.corner_radii_percent = None;
        mask.radius_percent = 0.0;
    }
    if clip.visual.mask == Some(mask) {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipMask {
            clip_id: clip.id,
            mask: Some(mask),
        },
        format!(
            "Adjust {} mask corner radius {}",
            target.qicut_short_label(),
            match axis {
                QiCutDesktopMaskRadiusAxis::X => "X",
                QiCutDesktopMaskRadiusAxis::Y => "Y",
            }
        ),
    )
}

fn qicut_mask_corner_radius_limit(
    radii: QiCutCornerRadii,
    target: QiCutDesktopMaskRadiusTarget,
    axis: QiCutDesktopMaskRadiusAxis,
) -> f64 {
    let (corner, adjacent) = match (target, axis) {
        (QiCutDesktopMaskRadiusTarget::TopLeft, QiCutDesktopMaskRadiusAxis::X) => {
            (radii.top_left, radii.top_right.x_percent)
        }
        (QiCutDesktopMaskRadiusTarget::TopLeft, QiCutDesktopMaskRadiusAxis::Y) => {
            (radii.top_left, radii.bottom_left.y_percent)
        }
        (QiCutDesktopMaskRadiusTarget::TopRight, QiCutDesktopMaskRadiusAxis::X) => {
            (radii.top_right, radii.top_left.x_percent)
        }
        (QiCutDesktopMaskRadiusTarget::TopRight, QiCutDesktopMaskRadiusAxis::Y) => {
            (radii.top_right, radii.bottom_right.y_percent)
        }
        (QiCutDesktopMaskRadiusTarget::BottomRight, QiCutDesktopMaskRadiusAxis::X) => {
            (radii.bottom_right, radii.bottom_left.x_percent)
        }
        (QiCutDesktopMaskRadiusTarget::BottomRight, QiCutDesktopMaskRadiusAxis::Y) => {
            (radii.bottom_right, radii.top_right.y_percent)
        }
        (QiCutDesktopMaskRadiusTarget::BottomLeft, QiCutDesktopMaskRadiusAxis::X) => {
            (radii.bottom_left, radii.bottom_right.x_percent)
        }
        (QiCutDesktopMaskRadiusTarget::BottomLeft, QiCutDesktopMaskRadiusAxis::Y) => {
            (radii.bottom_left, radii.top_left.y_percent)
        }
        (QiCutDesktopMaskRadiusTarget::All, _) => unreachable!(),
    };
    let value = match axis {
        QiCutDesktopMaskRadiusAxis::X => corner.x_percent,
        QiCutDesktopMaskRadiusAxis::Y => corner.y_percent,
    };
    (100.0 - adjacent.max(0.0)).clamp(value, 100.0)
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
    let mut visual = clip.visual;
    let crop = qicut_project::QiCutCrop::default();
    let object_position = qicut_project::QiCutObjectPosition::default();
    if visual.crop == crop && visual.object_position == object_position {
        return Ok(());
    }
    visual.crop = crop;
    visual.object_position = object_position;
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual {
            clip_id: clip.id,
            visual,
        },
        "Reset clip crop and framing".to_owned(),
    )
}

pub(super) fn qicut_adjust_selected_clip_object_position(
    axis: QiCutDesktopObjectPositionAxis,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let mut visual = clip.visual;
    let value = match axis {
        QiCutDesktopObjectPositionAxis::X => &mut visual.object_position.x_percent,
        QiCutDesktopObjectPositionAxis::Y => &mut visual.object_position.y_percent,
    };
    let next = (*value + f64::from(direction.signum())).clamp(0.0, 100.0);
    if (next - *value).abs() < f64::EPSILON {
        return Ok(());
    }
    *value = next;
    qicut_apply_command(
        QiCutEditCommand::SetClipVisual {
            clip_id: clip.id,
            visual,
        },
        format!("Set clip object-position {axis:?} to {next:.1}%"),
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
    let shared_layer = qicut_active_shared_color_grade_layer();
    let mut color_adjust = shared_layer.as_ref().map_or_else(
        || clip.visual.color_adjust.clone(),
        |layer| layer.grade.color_adjust.clone(),
    );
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
    if let Some(mut layer) = shared_layer {
        layer.grade.color_adjust = color_adjust;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!("Set shared {label} to {value}"),
        );
    }
    let field = match property {
        QiCutDesktopColorProperty::Temperature => QiCutColorAdjustField::Temperature,
        QiCutDesktopColorProperty::Tint => QiCutColorAdjustField::Tint,
        QiCutDesktopColorProperty::Exposure => QiCutColorAdjustField::Exposure,
        QiCutDesktopColorProperty::Contrast => QiCutColorAdjustField::Contrast,
        QiCutDesktopColorProperty::Highlights => QiCutColorAdjustField::Highlights,
        QiCutDesktopColorProperty::Shadows => QiCutColorAdjustField::Shadows,
        QiCutDesktopColorProperty::Saturation => QiCutColorAdjustField::Saturation,
    };
    let clip_ids = qicut_selected_color_clip_ids(&clip.id);
    let command = if clip_ids.len() > 1 {
        QiCutEditCommand::PatchClipsColorAdjustField {
            clip_ids,
            field,
            value: next,
        }
    } else {
        QiCutEditCommand::SetClipColorAdjust {
            clip_id: clip.id,
            color_adjust,
        }
    };
    qicut_apply_command(command, format!("Set clip {label} to {value}"))
}
pub(super) fn qicut_reset_selected_clip_color() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let neutral = QiCutColorAdjust::default();
    if let Some(mut layer) = qicut_active_shared_color_grade_layer() {
        if layer.grade.color_adjust == neutral {
            return Ok(());
        }
        layer.grade.color_adjust = neutral;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            "Reset shared color adjustments".to_owned(),
        );
    }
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

pub(super) fn qicut_selected_clip_color_grade_copy_available() -> bool {
    qicut_lock_state().is_some_and(|state| {
        if state.busy {
            return false;
        }
        let (Some(project), Some(sequence_id), Some(source_clip_id)) = (
            state.project.as_ref(),
            state.selected_sequence_id.as_deref(),
            state.selected_clip_id.as_deref(),
        ) else {
            return false;
        };
        let Some(sequence) = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
        else {
            return false;
        };
        let source_is_visual = sequence.tracks.iter().any(|track| {
            matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                && track.clips.iter().any(|clip| clip.id == source_clip_id)
        });
        let targets = state
            .selected_clip_ids
            .iter()
            .filter(|clip_id| clip_id.as_str() != source_clip_id)
            .cloned()
            .collect::<HashSet<_>>();
        source_is_visual
            && !targets.is_empty()
            && targets.iter().all(|target_id| {
                sequence.tracks.iter().any(|track| {
                    !track.locked
                        && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                        && track.clips.iter().any(|clip| clip.id == *target_id)
                })
            })
    })
}

pub(super) fn qicut_selected_clip_color_grade_reset_available() -> bool {
    qicut_lock_state()
        .is_some_and(|state| qicut_selected_clip_color_grade_reset_available_for(&state))
}

pub(super) fn qicut_selected_clip_color_grade_reset_available_for(
    state: &QiCutDesktopState,
) -> bool {
    if state.busy {
        return false;
    }
    let (Some(project), Some(sequence_id)) = (
        state.project.as_ref(),
        state.selected_sequence_id.as_deref(),
    ) else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
    else {
        return false;
    };
    let mut clip_ids = state.selected_clip_ids.clone();
    if clip_ids.is_empty()
        && let Some(clip_id) = state.selected_clip_id.as_ref()
    {
        clip_ids.push(clip_id.clone());
    }
    !clip_ids.is_empty()
        && clip_ids.iter().all(|clip_id| {
            sequence.tracks.iter().any(|track| {
                !track.locked
                    && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    && track.clips.iter().any(|clip| clip.id == *clip_id)
            })
        })
}

pub(super) fn qicut_selected_clip_color_lut_export_available_for(
    state: &QiCutDesktopState,
) -> bool {
    if state.busy {
        return false;
    }
    let (Some(project), Some(sequence_id), Some(clip_id)) = (
        state.project.as_ref(),
        state.selected_sequence_id.as_deref(),
        state.selected_clip_id.as_deref(),
    ) else {
        return false;
    };
    project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .is_some_and(|sequence| {
            sequence.tracks.iter().any(|track| {
                matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                    && track.clips.iter().any(|clip| clip.id == clip_id)
            })
        })
}

pub(super) fn qicut_reset_selected_color_grade() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let mut clip_ids = state.selected_clip_ids.clone();
    if clip_ids.is_empty()
        && let Some(clip_id) = state.selected_clip_id.as_ref()
    {
        clip_ids.push(clip_id.clone());
    }
    clip_ids.sort();
    clip_ids.dedup();
    if clip_ids.is_empty() {
        return Err("Select one or more clips before resetting the color grade".to_owned());
    }
    drop(state);
    if !qicut_selected_clip_color_grade_reset_available() {
        return Err("Selected clips must use unlocked video or overlay tracks".to_owned());
    }
    let count = clip_ids.len();
    qicut_apply_command(
        QiCutEditCommand::ResetClipColorGrade { clip_ids },
        format!("Reset the full color grade on {count} selected clips"),
    )
}

pub(super) fn qicut_copy_selected_color_grade() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let source_clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a source clip before copying its color grade".to_owned())?;
    let mut target_clip_ids = state
        .selected_clip_ids
        .iter()
        .filter(|clip_id| *clip_id != &source_clip_id)
        .cloned()
        .collect::<Vec<_>>();
    target_clip_ids.sort();
    target_clip_ids.dedup();
    if target_clip_ids.is_empty() {
        return Err("Select one or more target clips with the source clip".to_owned());
    }
    drop(state);
    if !qicut_selected_clip_color_grade_copy_available() {
        return Err(
            "The source and targets must be visual clips on unlocked target tracks".to_owned(),
        );
    }
    let target_count = target_clip_ids.len();
    qicut_apply_command(
        QiCutEditCommand::CopyClipColorGrade {
            source_clip_id,
            target_clip_ids,
        },
        format!("Copied full color grade to {target_count} selected clips"),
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
    let (rgb_curve_channel, color_match_offset_mode, chroma_key_parameter) = qicut_lock_state()
        .map(|state| {
            (
                state.inspector_rgb_curve_channel,
                state.inspector_color_match_offset_mode,
                state.inspector_chroma_key_parameter,
            )
        })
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
        QiCutEffect::FilterGrayscale { amount }
        | QiCutEffect::FilterSepia { amount }
        | QiCutEffect::FilterInvert { amount } => {
            let next = (*amount + direction * 0.05).clamp(0.0, 1.0);
            let changed = (next - *amount).abs() >= f64::EPSILON;
            *amount = next;
            changed
        }
        QiCutEffect::OpenFilmFilter { amount, .. } => {
            let next = (*amount + direction * 0.05).clamp(0.0, 1.0);
            let changed = (next - *amount).abs() >= f64::EPSILON;
            *amount = next;
            changed
        }
        QiCutEffect::ChromaKey {
            similarity,
            blend,
            algorithm,
            edge,
            shrink,
            despill,
            ..
        } => {
            if chroma_key_parameter == QiCutChromaKeyParameter::Algorithm {
                let next = if direction > 0.0 {
                    QiCutChromaKeyAlgorithm::OpenFilmRgb
                } else {
                    QiCutChromaKeyAlgorithm::FfmpegYuv
                };
                let changed = *algorithm != next;
                if changed {
                    *algorithm = next;
                    if next == QiCutChromaKeyAlgorithm::FfmpegYuv {
                        *edge = 0.0;
                        *shrink = 0.0;
                        *despill = 0.0;
                    }
                }
                changed
            } else {
                let (value, step, minimum, maximum) = match chroma_key_parameter {
                    QiCutChromaKeyParameter::Similarity => (similarity, 0.01, 0.00001, 1.0),
                    QiCutChromaKeyParameter::Blend => (blend, 0.01, 0.0, 1.0),
                    QiCutChromaKeyParameter::Edge
                        if *algorithm == QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                    {
                        (edge, 0.05, 0.0, 1.0)
                    }
                    QiCutChromaKeyParameter::Shrink
                        if *algorithm == QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                    {
                        (shrink, 0.05, -1.0, 1.0)
                    }
                    QiCutChromaKeyParameter::Despill
                        if *algorithm == QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                    {
                        (despill, 0.05, 0.0, 1.0)
                    }
                    _ => (similarity, 0.01, 0.00001, 1.0),
                };
                let next = (*value + direction * step).clamp(minimum, maximum);
                let changed = (next - *value).abs() >= f64::EPSILON;
                *value = next;
                changed
            }
        }
        QiCutEffect::VideoCutout {
            model,
            edge,
            shrink,
            temporal_stability,
        } => {
            if chroma_key_parameter == QiCutChromaKeyParameter::Model {
                let models = [
                    qicut_project::QiCutVideoCutoutModel::PersonFast,
                    qicut_project::QiCutVideoCutoutModel::Portrait,
                    qicut_project::QiCutVideoCutoutModel::Subject,
                    qicut_project::QiCutVideoCutoutModel::VitMatte,
                ];
                let current = models.iter().position(|value| value == model).unwrap_or(0);
                let next = if direction > 0.0 {
                    (current + 1) % models.len()
                } else {
                    (current + models.len() - 1) % models.len()
                };
                let changed = *model != models[next];
                *model = models[next];
                changed
            } else {
                let (value, step, minimum, maximum) = match chroma_key_parameter {
                    QiCutChromaKeyParameter::Edge => (edge, 0.05, 0.0, 1.0),
                    QiCutChromaKeyParameter::Shrink => (shrink, 0.05, -1.0, 1.0),
                    QiCutChromaKeyParameter::TemporalStability => {
                        (temporal_stability, 0.05, 0.0, 1.0)
                    }
                    _ => (edge, 0.05, 0.0, 1.0),
                };
                let next = (*value + direction * step).clamp(minimum, maximum);
                let changed = (next - *value).abs() >= f64::EPSILON;
                *value = next;
                changed
            }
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
        QiCutEffect::ColorMatch { slope, offset, .. } => {
            let channels: &[usize] = match rgb_curve_channel {
                QiCutRgbCurveChannel::Master => &[0, 1, 2],
                QiCutRgbCurveChannel::Red => &[0],
                QiCutRgbCurveChannel::Green => &[1],
                QiCutRgbCurveChannel::Blue => &[2],
            };
            let (minimum, maximum) = if color_match_offset_mode {
                (-1.7, 1.0)
            } else {
                (0.6, 1.7)
            };
            let mut changed = false;
            for channel in channels {
                let current = if color_match_offset_mode {
                    offset[*channel]
                } else {
                    slope[*channel]
                };
                let next = (current + direction * 0.01).clamp(minimum, maximum);
                changed |= (next - current).abs() >= f64::EPSILON;
                if color_match_offset_mode {
                    offset[*channel] = next;
                } else {
                    slope[*channel] = next;
                }
            }
            changed
        }
        QiCutEffect::Lut3d { .. }
        | QiCutEffect::ColorInputTransform { .. }
        | QiCutEffect::ColorOutputTransform { .. } => false,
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

pub(super) fn qicut_toggle_color_match_parameter(index: usize) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a clip before editing its color match".to_owned())?;
    let has_color_match = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .and_then(|clip| clip.visual.effects.get(index))
        .is_some_and(|effect| matches!(effect, QiCutEffect::ColorMatch { .. }));
    if !has_color_match {
        return Err("Selected color match effect no longer exists".to_owned());
    }
    state.inspector_color_match_offset_mode = !state.inspector_color_match_offset_mode;
    state.inspector_curve_effect_index = None;
    state.inspector_curve_graph_drag = None;
    Ok(())
}

pub(super) fn qicut_cycle_selected_chroma_key_parameter(index: usize) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a clip before editing its effect".to_owned())?;
    let effect = state
        .project
        .as_ref()
        .and_then(|project| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .and_then(|clip| clip.visual.effects.get(index))
        .cloned()
        .ok_or_else(|| "Selected clip effect no longer exists".to_owned())?;
    let parameters = match effect {
        QiCutEffect::ChromaKey { algorithm, .. } => match algorithm {
            QiCutChromaKeyAlgorithm::FfmpegYuv => vec![
                QiCutChromaKeyParameter::Similarity,
                QiCutChromaKeyParameter::Blend,
                QiCutChromaKeyParameter::Algorithm,
            ],
            QiCutChromaKeyAlgorithm::OpenFilmRgb => vec![
                QiCutChromaKeyParameter::Similarity,
                QiCutChromaKeyParameter::Blend,
                QiCutChromaKeyParameter::Edge,
                QiCutChromaKeyParameter::Shrink,
                QiCutChromaKeyParameter::Despill,
                QiCutChromaKeyParameter::Algorithm,
            ],
        },
        QiCutEffect::VideoCutout { .. } => vec![
            QiCutChromaKeyParameter::Model,
            QiCutChromaKeyParameter::Edge,
            QiCutChromaKeyParameter::Shrink,
            QiCutChromaKeyParameter::TemporalStability,
        ],
        _ => return Err("Selected effect has no cycleable inspector parameters".to_owned()),
    };
    let current = parameters
        .iter()
        .position(|parameter| *parameter == state.inspector_chroma_key_parameter)
        .unwrap_or(parameters.len() - 1);
    state.inspector_chroma_key_parameter = parameters[(current + 1) % parameters.len()];
    state.inspector_curve_effect_index = None;
    state.inspector_curve_graph_drag = None;
    Ok(())
}

pub(super) fn qicut_color_match_value(
    effect: &QiCutEffect,
    channel: QiCutRgbCurveChannel,
    offset_mode: bool,
) -> Option<f64> {
    let QiCutEffect::ColorMatch { slope, offset, .. } = effect else {
        return None;
    };
    let values = if offset_mode { offset } else { slope };
    Some(match channel {
        QiCutRgbCurveChannel::Master => values.iter().sum::<f64>() / values.len() as f64,
        QiCutRgbCurveChannel::Red => values[0],
        QiCutRgbCurveChannel::Green => values[1],
        QiCutRgbCurveChannel::Blue => values[2],
    })
}

pub(super) fn qicut_begin_color_match_value_entry(index: usize) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before editing its color match".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let revision = project.revision;
    let effect = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .and_then(|clip| clip.visual.effects.get(index))
        .ok_or_else(|| "Selected color match effect no longer exists".to_owned())?;
    let channel = state.inspector_rgb_curve_channel;
    let offset_mode = state.inspector_color_match_offset_mode;
    let value = qicut_color_match_value(effect, channel, offset_mode)
        .ok_or_else(|| "Select a color match effect before editing its value".to_owned())?;
    state.inspector_color_match_value_entry = Some(QiCutColorMatchValueEntry {
        clip_id,
        effect_index: index,
        channel,
        offset_mode,
        expected_revision: revision,
        replace_on_input: true,
        buffer: value.to_string(),
    });
    state.status = format!(
        "Editing color match {} · type a value, Enter applies, Esc cancels",
        if offset_mode { "offset" } else { "slope" }
    );
    Ok(())
}

pub(super) fn qicut_color_match_value_entry_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.inspector_color_match_value_entry.is_some())
}

pub(super) fn qicut_update_color_match_value_entry(character: char) -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(entry) = state.inspector_color_match_value_entry.as_mut() else {
        return false;
    };
    if !matches!(character, '\u{8}' | '0'..='9' | '.' | '-')
        || (character == '-' && !entry.offset_mode)
    {
        return true;
    }
    if entry.replace_on_input {
        entry.buffer.clear();
        entry.replace_on_input = false;
    }
    match character {
        '\u{8}' => {
            entry.buffer.pop();
        }
        '0'..='9' if entry.buffer.len() < 32 => entry.buffer.push(character),
        '.' if entry.buffer.len() < 32 && !entry.buffer.contains('.') => entry.buffer.push('.'),
        '-' if entry.offset_mode && entry.buffer.is_empty() => entry.buffer.push('-'),
        _ => return true,
    }
    let mode = if entry.offset_mode { "offset" } else { "slope" };
    let buffer = if entry.buffer.is_empty() {
        "0".to_owned()
    } else {
        entry.buffer.clone()
    };
    state.status = format!("Editing color match {mode}: {buffer} · Enter applies, Esc cancels");
    true
}

pub(super) fn qicut_cancel_color_match_value_entry() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_match_value_entry = None;
        state.status = "Cancelled color match value edit".to_owned();
    }
}

pub(super) fn qicut_commit_color_match_value_entry() -> Result<(), String> {
    let (entry, clip_id, mut effects) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let entry = state
            .inspector_color_match_value_entry
            .clone()
            .ok_or_else(|| "No color match value is being edited".to_owned())?;
        if state.selected_clip_id.as_deref() != Some(entry.clip_id.as_str()) {
            return Err(
                "Selection changed while editing; select the clip and edit again".to_owned(),
            );
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if project.revision != entry.expected_revision {
            return Err("Project changed while editing; reopen the value editor".to_owned());
        }
        let clip = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == entry.clip_id)
            .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
        (entry, clip.id.clone(), clip.visual.effects.clone())
    };
    let value = entry
        .buffer
        .parse::<f64>()
        .map_err(|_| "Enter a valid finite number for the color match value".to_owned())?;
    if !value.is_finite() {
        return Err("Enter a valid finite number for the color match value".to_owned());
    }
    let (minimum, maximum) = if entry.offset_mode {
        (-1.7, 1.0)
    } else {
        (0.6, 1.7)
    };
    if !(minimum..=maximum).contains(&value) {
        return Err(format!(
            "Color match {} must be within {minimum:.1}..={maximum:.1}",
            if entry.offset_mode { "offset" } else { "slope" }
        ));
    }
    let effect = effects
        .get_mut(entry.effect_index)
        .ok_or_else(|| "Selected color match effect no longer exists".to_owned())?;
    let QiCutEffect::ColorMatch { slope, offset, .. } = effect else {
        return Err("Selected effect is no longer a color match".to_owned());
    };
    let values = if entry.offset_mode { offset } else { slope };
    let channel_indices: &[usize] = match entry.channel {
        QiCutRgbCurveChannel::Master => &[0, 1, 2],
        QiCutRgbCurveChannel::Red => &[0],
        QiCutRgbCurveChannel::Green => &[1],
        QiCutRgbCurveChannel::Blue => &[2],
    };
    let changed = channel_indices
        .iter()
        .any(|index| (values[*index] - value).abs() >= f64::EPSILON);
    if !changed {
        if let Some(mut state) = qicut_lock_state() {
            state.inspector_color_match_value_entry = None;
        }
        return Ok(());
    }
    for index in channel_indices {
        values[*index] = value;
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipEffects { clip_id, effects },
        format!(
            "Set color match {} to {value:.4}",
            if entry.offset_mode { "offset" } else { "slope" }
        ),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_match_value_entry = None;
    }
    Ok(())
}

pub(super) fn qicut_begin_color_match_value_drag(
    index: usize,
    cursor_x: i32,
    left: i32,
    right: i32,
) -> Result<(), String> {
    if right <= left {
        return Err("Color match slider has no usable width".to_owned());
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a clip before editing its color match".to_owned())?;
    let channel = state.inspector_rgb_curve_channel;
    let offset_mode = state.inspector_color_match_offset_mode;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let expected_revision = project.revision;
    let clip = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
    let original_effects = clip.visual.effects.clone();
    let effect = original_effects
        .get(index)
        .ok_or_else(|| "Selected color match effect no longer exists".to_owned())?;
    let original_value = qicut_color_match_value(effect, channel, offset_mode)
        .ok_or_else(|| "Select a color match effect before editing its value".to_owned())?;
    state.inspector_color_match_value_entry = None;
    state.inspector_color_match_value_drag = Some(QiCutColorMatchValueDrag {
        clip_id,
        effect_index: index,
        channel,
        offset_mode,
        expected_revision,
        left,
        right,
        original_value,
        preview_value: original_value,
        preview_effects: original_effects.clone(),
        original_effects,
    });
    drop(state);
    qicut_update_color_match_value_drag(cursor_x)
}

fn qicut_assign_color_match_value(
    effects: &mut [QiCutEffect],
    index: usize,
    channel: QiCutRgbCurveChannel,
    offset_mode: bool,
    value: f64,
) -> Result<(), String> {
    let effect = effects
        .get_mut(index)
        .ok_or_else(|| "Selected color match effect no longer exists".to_owned())?;
    let QiCutEffect::ColorMatch { slope, offset, .. } = effect else {
        return Err("Selected effect is no longer a color match".to_owned());
    };
    let values = if offset_mode { offset } else { slope };
    match channel {
        QiCutRgbCurveChannel::Master => values.fill(value),
        QiCutRgbCurveChannel::Red => values[0] = value,
        QiCutRgbCurveChannel::Green => values[1] = value,
        QiCutRgbCurveChannel::Blue => values[2] = value,
    }
    Ok(())
}

pub(super) fn qicut_update_color_match_value_drag(cursor_x: i32) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let drag = state
        .inspector_color_match_value_drag
        .as_mut()
        .ok_or_else(|| "No color match slider is being dragged".to_owned())?;
    let (minimum, maximum) = if drag.offset_mode {
        (-1.7, 1.0)
    } else {
        (0.6, 1.7)
    };
    let fraction =
        (f64::from(cursor_x - drag.left) / f64::from(drag.right - drag.left)).clamp(0.0, 1.0);
    let value = minimum + (maximum - minimum) * fraction;
    let mut preview_effects = drag.original_effects.clone();
    qicut_assign_color_match_value(
        &mut preview_effects,
        drag.effect_index,
        drag.channel,
        drag.offset_mode,
        value,
    )?;
    drag.preview_value = value;
    drag.preview_effects = preview_effects;
    state.status = format!(
        "Color match {}: {value:.4} · release to apply, right-click to enter a value",
        if drag.offset_mode { "offset" } else { "slope" }
    );
    Ok(())
}

pub(super) fn qicut_color_match_value_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.inspector_color_match_value_drag.is_some())
}

pub(super) fn qicut_cancel_color_match_value_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_match_value_drag = None;
        state.status = "Cancelled color match adjustment".to_owned();
    }
}

pub(super) fn qicut_finish_color_match_value_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let drag = state
            .inspector_color_match_value_drag
            .take()
            .ok_or_else(|| "No color match slider is being dragged".to_owned())?;
        if state.selected_clip_id.as_deref() != Some(drag.clip_id.as_str()) {
            return Err("Selection changed while adjusting the color match".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if project.revision != drag.expected_revision {
            return Err("Project changed while adjusting the color match".to_owned());
        }
        drag
    };
    if (drag.preview_value - drag.original_value).abs() < f64::EPSILON {
        return Ok(());
    }
    let value = drag.preview_value;
    qicut_apply_command(
        QiCutEditCommand::SetClipEffects {
            clip_id: drag.clip_id,
            effects: drag.preview_effects,
        },
        format!(
            "Set color match {} to {value:.4}",
            if drag.offset_mode { "offset" } else { "slope" }
        ),
    )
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
    qicut_curve_graph_plot_rect_at(
        left,
        right,
        QICUT_INSPECTOR_CURVE_GRAPH_TOP,
        QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT,
    )
}

pub(super) fn qicut_curve_graph_plot_rect_at(
    left: i32,
    right: i32,
    graph_top: i32,
    graph_height: i32,
) -> RECT {
    RECT {
        left: left + 18,
        top: graph_top + 20,
        right: right - 18,
        bottom: graph_top + graph_height - 12,
    }
}

pub(super) fn qicut_color_curve_graph_geometry(
    timeline_top: i32,
    effect: &QiCutEffect,
) -> Option<(i32, i32)> {
    let graph_top = match effect {
        QiCutEffect::RgbCurves { .. } => QICUT_INSPECTOR_COLOR_CURVE_RGB_GRAPH_TOP,
        QiCutEffect::HueCurves { .. } => QICUT_INSPECTOR_COLOR_CURVE_HUE_GRAPH_TOP,
        _ => return None,
    };
    let available_height = timeline_top - graph_top - 8;
    (available_height >= 64).then_some((graph_top, available_height.min(360)))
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

pub(super) fn qicut_curve_samples_for_inspector(
    effect: &QiCutEffect,
    rgb_channel: QiCutRgbCurveChannel,
    hue_channel: QiCutHueCurveChannel,
    sample_count: usize,
) -> Option<Vec<(f64, f64)>> {
    if sample_count == 0 {
        return None;
    }
    let selection = match effect {
        QiCutEffect::RgbCurves { .. } => QiCutCurveChannelSelection::Rgb(rgb_channel),
        QiCutEffect::HueCurves { .. } => QiCutCurveChannelSelection::Hue(hue_channel),
        _ => return None,
    };
    let points = qicut_curve_points(effect, selection)?;
    let curve = qicut_color::QiCutRgbCurve {
        slopes: vec![0.0; points.len()],
        points: points.clone(),
    };
    let inputs = (0..=sample_count)
        .map(|index| index as f64 / sample_count as f64)
        .collect::<Vec<_>>();
    let outputs = match selection {
        QiCutCurveChannelSelection::Rgb(_) => {
            qicut_color::qicut_sample_grading_rgb_curve_samples(&curve, &inputs).ok()?
        }
        QiCutCurveChannelSelection::Hue(channel) => {
            let index = match channel {
                QiCutHueCurveChannel::HueHue => 0,
                QiCutHueCurveChannel::HueSat => 1,
                QiCutHueCurveChannel::HueLum => 2,
                QiCutHueCurveChannel::LumSat => 3,
                QiCutHueCurveChannel::SatSat => 4,
                QiCutHueCurveChannel::LumLum => 5,
                QiCutHueCurveChannel::SatLum => 6,
                QiCutHueCurveChannel::HueFx => 7,
            };
            qicut_color::qicut_sample_grading_hue_curve_samples(index, &curve, &inputs).ok()?
        }
    };
    Some(inputs.into_iter().zip(outputs).collect())
}

pub(super) fn qicut_begin_curve_graph_drag(
    x: i32,
    y: i32,
    plot: RECT,
    draw_freehand: bool,
) -> Result<bool, String> {
    let (
        clip,
        clip_ids,
        shared_color_grade_layer_id,
        effect_index,
        curve_ordinal_from_end,
        revision,
        channel,
        effect,
        original_effects,
    ) = {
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
        let shared_color_grade_layer_id = state.inspector_color_grade_layer_id.clone();
        let original_effects = if let Some(layer_id) = shared_color_grade_layer_id.as_deref() {
            project
                .color_grade_layers
                .iter()
                .find(|layer| layer.id == layer_id)
                .map(|layer| layer.grade.color_effects.clone())
                .ok_or_else(|| "Selected shared color grade no longer exists".to_owned())?
        } else {
            clip.0.visual.effects.clone()
        };
        let effect = original_effects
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
        let curve_kind = qicut_color_curve_kind_for_effect(&effect)
            .ok_or_else(|| "Select an RGB or hue curve effect first".to_owned())?;
        let curve_ordinal_from_end = original_effects
            .iter()
            .skip(effect_index + 1)
            .filter(|candidate| qicut_color_curve_kind_for_effect(candidate) == Some(curve_kind))
            .count() as u32;
        let mut clip_ids = if shared_color_grade_layer_id.is_some() {
            Vec::new()
        } else {
            state.selected_clip_ids.clone()
        };
        if shared_color_grade_layer_id.is_none()
            && !clip_ids.iter().any(|selected_id| selected_id == clip_id)
        {
            clip_ids.push(clip_id.to_owned());
        }
        (
            clip.0.clone(),
            clip_ids,
            shared_color_grade_layer_id,
            effect_index,
            curve_ordinal_from_end,
            project.revision,
            channel,
            effect,
            original_effects,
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
    let mut effects = original_effects.clone();
    let freehand_rgb = draw_freehand && matches!(effect, QiCutEffect::RgbCurves { .. });
    let mut stroke_points = Vec::new();
    let stroke_direction: i8 = 0;
    let point_index = if freehand_rgb {
        stroke_points.push([
            qicut_curve_x_from_screen(x, plot).clamp(
                QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
                1.0 - QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
            ),
            qicut_curve_y_from_screen(y, y_min, y_max, plot).clamp(0.0, 1.0),
        ]);
        0
    } else {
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
        if let Some(point_index) = point_index {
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
            if position_x - left_x < QICUT_CURVE_CONTROL_POINT_MIN_X_GAP
                || right_x - position_x < QICUT_CURVE_CONTROL_POINT_MIN_X_GAP
            {
                return Ok(true);
            }
            let position_y = qicut_curve_y_from_screen(y, y_min, y_max, plot);
            let position_y =
                qicut_bound_curve_point_y(preview_points, insertion, channel, position_y);
            preview_points.insert(insertion, [position_x, position_y]);
            insertion
        }
    };
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state
        .project
        .as_ref()
        .is_none_or(|project| project.revision != revision)
        || state.selected_clip_id.as_deref() != Some(clip.id.as_str())
        || state.inspector_color_grade_layer_id != shared_color_grade_layer_id
    {
        return Err(
            "The project changed while opening the curve editor; refresh and try again".to_owned(),
        );
    }
    state.inspector_curve_graph_drag = Some(QiCutCurveGraphDrag {
        clip_id: clip.id,
        clip_ids,
        shared_color_grade_layer_id,
        effect_index,
        curve_ordinal_from_end,
        point_index,
        expected_revision: revision,
        channel,
        y_min,
        y_max,
        freehand_rgb,
        stroke_direction,
        stroke_points,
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
    if drag.freehand_rgb {
        let Some(last_point) = drag.stroke_points.last().copied() else {
            return;
        };
        let next_point = [
            qicut_curve_x_from_screen(x, plot).clamp(
                QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
                1.0 - QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
            ),
            qicut_curve_y_from_screen(y, drag.y_min, drag.y_max, plot).clamp(0.0, 1.0),
        ];
        let delta_x = next_point[0] - last_point[0];
        let minimum_step =
            QICUT_RGB_CURVE_FREEHAND_MIN_PIXEL_DELTA / f64::from((plot.right - plot.left).max(1));
        if drag.stroke_direction == 0 && delta_x.abs() >= minimum_step {
            drag.stroke_direction = if delta_x < 0.0 { -1 } else { 1 };
        }
        if drag.stroke_direction != 0 && delta_x * f64::from(drag.stroke_direction) >= minimum_step
        {
            if drag.stroke_points.len() >= QICUT_RGB_CURVE_FREEHAND_SAMPLE_LIMIT {
                drag.stroke_points = drag.stroke_points.iter().step_by(2).copied().collect();
            }
            drag.stroke_points.push(next_point);
            let Some(original_curve) = drag
                .original_effects
                .get(drag.effect_index)
                .and_then(|effect| qicut_curve_points(effect, drag.channel))
            else {
                return;
            };
            let Some((first_endpoint, last_endpoint)) = original_curve
                .first()
                .copied()
                .zip(original_curve.last().copied())
            else {
                return;
            };
            let endpoints = [first_endpoint, last_endpoint];
            let mut points = vec![endpoints[0]];
            points.extend(qicut_resample_rgb_curve_stroke(
                &drag.stroke_points,
                drag.stroke_direction,
            ));
            points.push(endpoints[1]);
            let Some(effect) = drag.preview_effects.get_mut(drag.effect_index) else {
                return;
            };
            let Some(preview_points) = qicut_curve_points_mut(effect, drag.channel) else {
                return;
            };
            *preview_points = points;
        }
        return;
    }
    let Some(effect) = drag.preview_effects.get_mut(drag.effect_index) else {
        return;
    };
    let Some(points) = qicut_curve_points_mut(effect, drag.channel) else {
        return;
    };
    if drag.point_index == 0 || drag.point_index + 1 >= points.len() {
        return;
    }
    let minimum_x = points[drag.point_index - 1][0] + QICUT_CURVE_CONTROL_POINT_MIN_X_GAP;
    let maximum_x = points[drag.point_index + 1][0] - QICUT_CURVE_CONTROL_POINT_MIN_X_GAP;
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
    let status = if drag.freehand_rgb {
        "Drew RGB curve".to_owned()
    } else {
        "Edited curve control point".to_owned()
    };
    if let Some(layer_id) = drag.shared_color_grade_layer_id.as_deref() {
        let mut layer = {
            let state =
                qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
            let project = state
                .project
                .as_ref()
                .ok_or_else(|| "Create or open a project first".to_owned())?;
            if project.revision != drag.expected_revision
                || state.selected_clip_id.as_deref() != Some(drag.clip_id.as_str())
                || state.inspector_color_grade_layer_id.as_deref() != Some(layer_id)
            {
                return Err(
                    "Project, clip, or shared layer changed while editing the curve".to_owned(),
                );
            }
            project
                .color_grade_layers
                .iter()
                .find(|layer| layer.id == layer_id)
                .cloned()
                .ok_or_else(|| "The shared color grade no longer exists".to_owned())?
        };
        layer.grade.color_effects = drag.preview_effects;
        return qicut_apply_command_at_revision(
            QiCutEditCommand::SetColorGradeLayer { layer },
            status,
            drag.expected_revision,
        );
    }
    let points = drag
        .preview_effects
        .get(drag.effect_index)
        .and_then(|effect| qicut_curve_points(effect, drag.channel))
        .cloned()
        .ok_or_else(|| "The edited curve channel is no longer available".to_owned())?;
    qicut_apply_command_at_revision(
        QiCutEditCommand::PatchClipsColorCurve {
            clip_ids: drag.clip_ids,
            curve_ordinal_from_end: drag.curve_ordinal_from_end,
            channel: qicut_color_curve_channel(drag.channel),
            points,
        },
        status,
        drag.expected_revision,
    )
}

fn qicut_resample_rgb_curve_stroke(stroke_points: &[[f64; 2]], direction: i8) -> Vec<[f64; 2]> {
    if direction == 0 || stroke_points.len() < 2 {
        return Vec::new();
    }
    let mut ordered = stroke_points.to_vec();
    if direction < 0 {
        ordered.reverse();
    }
    let Some(first) = ordered.first().copied() else {
        return Vec::new();
    };
    let Some(last) = ordered.last().copied() else {
        return Vec::new();
    };
    let start_x = first[0].clamp(
        QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
        1.0 - QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
    );
    let end_x = last[0].clamp(
        QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
        1.0 - QICUT_CURVE_CONTROL_POINT_MIN_X_GAP,
    );
    let span = end_x - start_x;
    if span < QICUT_CURVE_CONTROL_POINT_MIN_X_GAP {
        return Vec::new();
    }
    let count = (((span / QICUT_CURVE_CONTROL_POINT_MIN_X_GAP).floor() as usize + 1)
        .min(QICUT_RGB_CURVE_FREEHAND_CONTROL_POINT_LIMIT))
    .min(ordered.len());
    if count < 2 {
        return Vec::new();
    }
    let mut samples = Vec::with_capacity(count);
    for index in 0..count {
        let fraction = index as f64 / (count - 1) as f64;
        let target_x = start_x + span * fraction;
        let insertion = ordered.partition_point(|point| point[0] < target_x);
        let value_y = match (
            ordered.get(insertion.saturating_sub(1)),
            ordered.get(insertion),
        ) {
            (Some(left), Some(right)) if right[0] > left[0] => {
                let fraction = (target_x - left[0]) / (right[0] - left[0]);
                left[1] + (right[1] - left[1]) * fraction
            }
            (Some(point), _) => point[1],
            (_, Some(point)) => point[1],
            _ => continue,
        };
        if samples.last().is_none_or(|point: &[f64; 2]| {
            target_x - point[0] >= QICUT_CURVE_CONTROL_POINT_MIN_X_GAP - f64::EPSILON
        }) {
            samples.push([target_x, value_y.clamp(0.0, 1.0)]);
        }
    }
    samples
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
    let mut clip_ids = state.selected_clip_ids.clone();
    if !clip_ids.iter().any(|selected_id| selected_id == &clip_id) {
        clip_ids.push(clip_id);
    }
    let mut effects = clip.visual.effects.clone();
    let curve_kind = effects
        .get(effect_index)
        .and_then(qicut_color_curve_kind_for_effect)
        .ok_or_else(|| "Selected curve effect no longer exists".to_owned())?;
    let curve_ordinal_from_end = effects
        .iter()
        .skip(effect_index + 1)
        .filter(|candidate| qicut_color_curve_kind_for_effect(candidate) == Some(curve_kind))
        .count() as u32;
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
    let points = qicut_curve_points(&effects[effect_index], channel)
        .cloned()
        .ok_or_else(|| "The edited curve channel is no longer available".to_owned())?;
    drop(state);
    qicut_apply_command_at_revision(
        QiCutEditCommand::PatchClipsColorCurve {
            clip_ids,
            curve_ordinal_from_end,
            channel: qicut_color_curve_channel(channel),
            points,
        },
        "Removed curve control point".to_owned(),
        revision,
    )?;
    Ok(true)
}

pub(super) fn qicut_cycle_selected_curve_effect(step: isize) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(clip_id) = state.selected_clip_id.as_deref() else {
        return;
    };
    if !state.project.as_ref().is_some_and(|project| {
        project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .any(|clip| clip.id == clip_id)
    }) {
        return;
    }
    let effects = qicut_inspector_color_effects(&state);
    let curve_effects = effects
        .iter()
        .enumerate()
        .filter_map(|(index, effect)| {
            matches!(
                effect,
                QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
            )
            .then_some(index)
        })
        .collect::<Vec<_>>();
    if curve_effects.is_empty() {
        state.inspector_curve_effect_index = None;
        return;
    }
    let current_position = state.inspector_curve_effect_index.and_then(|index| {
        curve_effects
            .iter()
            .position(|candidate| *candidate == index)
    });
    let next_position = match current_position {
        Some(position) => {
            (position as isize + step.signum()).rem_euclid(curve_effects.len() as isize) as usize
        }
        None if step < 0 => curve_effects.len() - 1,
        None => 0,
    };
    state.inspector_curve_effect_index = Some(curve_effects[next_position]);
    state.inspector_curve_graph_drag = None;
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
        } else if state.inspector_mode == QiCutDesktopInspectorMode::ColorGradeLayers {
            state
                .project
                .as_ref()
                .map_or(1, |project| project.color_grade_layers.len() + 1)
        } else if state.inspector_mode == QiCutDesktopInspectorMode::LayerEffects {
            state
                .project
                .as_ref()
                .and_then(|project| {
                    let clip_id = state.selected_clip_id.as_deref()?;
                    let composition = qicut_selected_composition_in_project(project, clip_id)?;
                    let selected_id = state.selected_composition_layer_id.as_deref();
                    composition
                        .layers
                        .iter()
                        .find(|layer| Some(layer.id.as_str()) == selected_id)
                        .or_else(|| composition.layers.first())
                        .map(|layer| layer.visual.effects.len())
                })
                .unwrap_or_default()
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

pub(super) fn qicut_selected_composition_layers() -> Vec<(String, String)> {
    let Some(state) = qicut_lock_state() else {
        return Vec::new();
    };
    qicut_selected_composition_layers_in_state(&state)
}

pub(super) fn qicut_selected_composition_layers_in_state(
    state: &QiCutDesktopState,
) -> Vec<(String, String)> {
    let (Some(project), Some(clip_id)) =
        (state.project.as_ref(), state.selected_clip_id.as_deref())
    else {
        return Vec::new();
    };
    qicut_selected_composition_in_project(project, clip_id)
        .into_iter()
        .flat_map(|composition| &composition.layers)
        .map(|layer| (layer.id.clone(), layer.name.clone()))
        .collect()
}

pub(super) fn qicut_select_composition_layer(index: usize) -> Result<(), String> {
    let layers = qicut_selected_composition_layers();
    let (layer_id, _) = layers
        .get(index)
        .ok_or_else(|| "Select a layer from the selected composition".to_owned())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.selected_composition_layer_id = Some(layer_id.clone());
    state.inspector_effect_scroll = 0;
    Ok(())
}

pub(super) fn qicut_can_create_composition_clip() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    let (Some(project), Some(sequence_id)) = (
        state.project.as_ref(),
        state.selected_sequence_id.as_deref(),
    ) else {
        return false;
    };
    project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .is_some_and(|sequence| {
            sequence.tracks.iter().any(|track| {
                !track.locked
                    && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
            })
        })
}

pub(super) fn qicut_create_composition_clip_at_playhead() -> Result<(), String> {
    let token = qicut_desktop_ipc_token()?;
    let (store, sequence_id, track_id, start_us, width, height, frame_rate) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let sequence_id = state
            .selected_sequence_id
            .as_deref()
            .ok_or_else(|| "Select a sequence before creating a composition".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "Selected sequence no longer exists".to_owned())?;
        let track = state
            .selected_track_id
            .as_deref()
            .and_then(|track_id| {
                sequence.tracks.iter().find(|track| {
                    track.id == track_id
                        && !track.locked
                        && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                })
            })
            .or_else(|| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| !track.locked && track.kind == QiCutTrackKind::Video)
            })
            .or_else(|| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| !track.locked && track.kind == QiCutTrackKind::Overlay)
            })
            .ok_or_else(|| {
                "Add an unlocked video or overlay track before creating a composition".to_owned()
            })?;
        (
            state
                .store
                .clone()
                .ok_or_else(|| "Project editing is unavailable".to_owned())?,
            sequence.id.clone(),
            track.id.clone(),
            state.playhead_us,
            sequence.width,
            sequence.height,
            sequence.frame_rate,
        )
    };
    let composition_id = format!("QiCut-Composition-{token}");
    let clip_id = format!("QiCut-Composition-Clip-{token}");
    let frame_denominator = 1_000_000_u128 * u128::from(frame_rate.denominator);
    let frame_count = ((5_000_000_u128 * u128::from(frame_rate.numerator) + frame_denominator / 2)
        / frame_denominator)
        .max(1);
    let duration_us = u64::try_from(
        (frame_count * frame_denominator + u128::from(frame_rate.numerator) / 2)
            / u128::from(frame_rate.numerator),
    )
    .map_err(|_| "Could not align the default composition duration to the sequence frame rate")?;
    store
        .apply(
            &format!("desktop_create_composition_{token}"),
            store
                .snapshot()
                .map_err(|error| error.to_string())?
                .revision,
            QiCutEditCommand::CreateCompositionClip {
                sequence_id: sequence_id.clone(),
                track_id: track_id.clone(),
                composition_id,
                clip_id: clip_id.clone(),
                name: "QiCut Composition".to_owned(),
                start_us,
                duration_us,
            },
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.project = Some(project);
    state.selected_sequence_id = Some(sequence_id);
    state.selected_track_id = Some(track_id);
    state.selected_clip_id = Some(clip_id.clone());
    state.selected_clip_ids = vec![clip_id];
    state.selected_composition_layer_id = None;
    state.composition_layer_animation_target = false;
    state.preview = None;
    state.status = format!("Created a {width}×{height} QiCut composition at the playhead");
    Ok(())
}

pub(super) fn qicut_selected_clip_is_composition() -> bool {
    let Some(state) = qicut_lock_state() else {
        return false;
    };
    let (Some(project), Some(clip_id)) =
        (state.project.as_ref(), state.selected_clip_id.as_deref())
    else {
        return false;
    };
    qicut_selected_composition_in_project(project, clip_id).is_some()
}

pub(super) fn qicut_selected_composition_layer_animation_target() -> bool {
    qicut_lock_state().is_some_and(|state| {
        state.composition_layer_animation_target
            && state.project.as_ref().is_some_and(|project| {
                state.selected_clip_id.as_deref().is_some_and(|clip_id| {
                    qicut_selected_composition_in_project(project, clip_id).is_some()
                })
            })
    })
}

pub(super) fn qicut_set_composition_layer_animation_target(enabled: bool) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if enabled {
        let is_composition = state
            .project
            .as_ref()
            .zip(state.selected_clip_id.as_deref())
            .is_some_and(|(project, clip_id)| {
                qicut_selected_composition_in_project(project, clip_id).is_some()
            });
        if !is_composition {
            return Err("Select a composition clip to animate one of its layers".to_owned());
        }
    }
    state.composition_layer_animation_target = enabled;
    Ok(())
}

pub(super) fn qicut_selected_composition_layer_text() -> Option<String> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let composition = qicut_selected_composition_in_project(project, clip_id)?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| composition.layers.first())
        .and_then(|layer| match &layer.content {
            qicut_project::QiCutLayerContent::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
}

pub(super) fn qicut_selected_composition_text_edit_target() -> Option<(String, u64, String)> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let composition = qicut_selected_composition_in_project(project, clip_id)?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    let layer = composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)?;
    matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }).then(|| {
        (
            project.project_id.clone(),
            project.revision,
            layer.id.clone(),
        )
    })
}

pub(super) struct QiCutDesktopCompositionTextStyle {
    pub(super) font_family: String,
    pub(super) font_size_px: f64,
    pub(super) line_height_px: Option<f64>,
    pub(super) letter_spacing_px: Option<f64>,
    pub(super) paragraph_spacing_px: Option<f64>,
    pub(super) text_outline_width_px: Option<f64>,
    pub(super) text_outline_color: Option<String>,
    pub(super) text_shadows: Vec<qicut_project::QiCutTextShadow>,
    pub(super) font_weight: f64,
    pub(super) font_style: QiCutFontStyle,
    pub(super) color: String,
    pub(super) text_fill_color: Option<String>,
    pub(super) text_gradient_fill: Option<qicut_project::QiCutTextGradientFill>,
    pub(super) text_align: QiCutTextAlign,
    pub(super) text_transform: QiCutTextTransform,
}

pub(super) struct QiCutDesktopSelectedCompositionTextStyle {
    pub(super) project_id: String,
    pub(super) expected_revision: u64,
    pub(super) layer_id: String,
    pub(super) source_document_path: Option<String>,
    pub(super) style: QiCutDesktopCompositionTextStyle,
}

pub(super) fn qicut_selected_composition_source_document_path() -> Option<String> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    qicut_selected_composition_in_project(project, clip_id)?
        .source_document_path
        .clone()
}

pub(super) fn qicut_selected_composition_text_style()
-> Option<QiCutDesktopSelectedCompositionTextStyle> {
    let state = qicut_lock_state()?;
    let project = state.project.as_ref()?;
    let clip_id = state.selected_clip_id.as_deref()?;
    let composition = qicut_selected_composition_in_project(project, clip_id)?;
    let layer_id = state.selected_composition_layer_id.as_deref()?;
    let layer = composition
        .layers
        .iter()
        .find(|layer| layer.id == layer_id)?;
    let qicut_project::QiCutLayerContent::Text {
        font_family,
        font_size_px,
        line_height_px,
        letter_spacing_px,
        paragraph_spacing_px,
        text_outline_width_px,
        text_outline_color,
        text_shadows,
        font_weight,
        font_style,
        color,
        text_fill_color,
        text_gradient_fill,
        text_align,
        text_transform,
        ..
    } = &layer.content
    else {
        return None;
    };
    Some(QiCutDesktopSelectedCompositionTextStyle {
        project_id: project.project_id.clone(),
        expected_revision: project.revision,
        layer_id: layer.id.clone(),
        source_document_path: composition.source_document_path.clone(),
        style: QiCutDesktopCompositionTextStyle {
            font_family: font_family.clone(),
            font_size_px: *font_size_px,
            line_height_px: *line_height_px,
            letter_spacing_px: *letter_spacing_px,
            paragraph_spacing_px: *paragraph_spacing_px,
            text_outline_width_px: *text_outline_width_px,
            text_outline_color: text_outline_color.clone(),
            text_shadows: text_shadows.clone(),
            font_weight: *font_weight,
            font_style: *font_style,
            color: color.clone(),
            text_fill_color: text_fill_color.clone(),
            text_gradient_fill: text_gradient_fill.as_deref().cloned(),
            text_align: *text_align,
            text_transform: *text_transform,
        },
    })
}

pub(super) fn qicut_active_project_id() -> Option<String> {
    qicut_lock_state()?
        .project
        .as_ref()
        .map(|project| project.project_id.clone())
}

pub(super) fn qicut_add_selected_composition_layer(
    kind: QiCutDesktopCompositionLayerKind,
) -> Result<(), String> {
    let token = qicut_desktop_ipc_token()?;
    let (composition_id, width, height, content, name) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let clip_id = state
            .selected_clip_id
            .as_deref()
            .ok_or_else(|| "Select a composition clip before adding a layer".to_owned())?;
        let composition = qicut_selected_composition_in_project(project, clip_id)
            .ok_or_else(|| "Selected clip is not a composition".to_owned())?;
        let content = match kind {
            QiCutDesktopCompositionLayerKind::Text => qicut_project::QiCutLayerContent::Text {
                text: "QiCut title".to_owned(),
                font_family: "Arial".to_owned(),
                font_size_px: 48.0,
                line_height_px: None,
                letter_spacing_px: None,
                paragraph_spacing_px: None,
                text_outline_width_px: None,
                text_outline_color: None,
                text_shadows: Vec::new(),
                font_weight: 400.0,
                font_style: QiCutFontStyle::Normal,
                color: "#FFFFFF".to_owned(),
                text_fill_color: None,
                text_gradient_fill: None,
                text_align: qicut_project::QiCutTextAlign::Left,
                text_transform: qicut_project::QiCutTextTransform::None,
            },
            QiCutDesktopCompositionLayerKind::Rectangle => {
                qicut_project::QiCutLayerContent::Shape {
                    shape: qicut_project::QiCutShape::Rectangle,
                    fill: "#FF6B35".to_owned(),
                }
            }
            QiCutDesktopCompositionLayerKind::Ellipse => qicut_project::QiCutLayerContent::Shape {
                shape: qicut_project::QiCutShape::Ellipse,
                fill: "#FF6B35".to_owned(),
            },
            QiCutDesktopCompositionLayerKind::SelectedAsset => {
                let asset_id = state
                    .selected_asset_id
                    .as_deref()
                    .ok_or_else(|| "Select an image or video asset first".to_owned())?;
                let asset = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == asset_id)
                    .ok_or_else(|| "Selected media asset no longer exists".to_owned())?;
                if !matches!(asset.kind, QiCutAssetKind::Image | QiCutAssetKind::Video) {
                    return Err("Composition layers support image and video assets".to_owned());
                }
                qicut_project::QiCutLayerContent::Asset {
                    asset_id: asset.id.clone(),
                }
            }
        };
        let name = match kind {
            QiCutDesktopCompositionLayerKind::Text => "QiCut Text",
            QiCutDesktopCompositionLayerKind::Rectangle => "QiCut Rectangle",
            QiCutDesktopCompositionLayerKind::Ellipse => "QiCut Ellipse",
            QiCutDesktopCompositionLayerKind::SelectedAsset => "QiCut Media",
        };
        (
            composition.id.clone(),
            composition.width,
            composition.height,
            content,
            name.to_owned(),
        )
    };
    let mut visual = qicut_project::QiCutLayerVisual::default();
    if matches!(
        kind,
        QiCutDesktopCompositionLayerKind::Rectangle | QiCutDesktopCompositionLayerKind::Ellipse
    ) {
        let layer_width = (width / 2).max(1);
        let layer_height = (height / 2).max(1);
        visual.width_px = Some(layer_width);
        visual.height_px = Some(layer_height);
        visual.x_px = f64::from(width.saturating_sub(layer_width)) / 2.0;
        visual.y_px = f64::from(height.saturating_sub(layer_height)) / 2.0;
    }
    let layer_id = format!("QiCut-Layer-{token}");
    qicut_apply_command(
        QiCutEditCommand::AddLayer {
            composition_id,
            layer: qicut_project::QiCutLayer {
                id: layer_id.clone(),
                name,
                content,
                visual,
                animations: Vec::new(),
                text_animation: None,
            },
        },
        format!("Added QiCut composition layer {layer_id}"),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_composition_layer_id = Some(layer_id);
    }
    Ok(())
}

pub(super) fn qicut_set_composition_layer_text(
    project_id: &str,
    expected_revision: u64,
    layer_id: &str,
    text: String,
) -> Result<(), String> {
    let (layer_id, mut content) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state
            .project
            .as_ref()
            .is_none_or(|project| project.project_id != project_id)
        {
            return Err("The active QiCut project changed while text was being edited".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let layer = project
            .compositions
            .iter()
            .flat_map(|composition| &composition.layers)
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| format!("Composition layer no longer exists: {layer_id}"))?;
        if !matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }) {
            return Err("Composition layer is no longer a text layer".to_owned());
        }
        (layer.id.clone(), layer.content.clone())
    };
    if let qicut_project::QiCutLayerContent::Text {
        text: content_text, ..
    } = &mut content
    {
        *content_text = text;
    }
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetLayerContent { layer_id, content },
        "Updated QiCut composition text".to_owned(),
        expected_revision,
    )
}

pub(super) fn qicut_set_composition_layer_text_style(
    project_id: &str,
    expected_revision: u64,
    layer_id: &str,
    style: QiCutDesktopCompositionTextStyle,
) -> Result<(), String> {
    let mut content = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .filter(|project| project.project_id == project_id)
            .ok_or_else(|| {
                "The active QiCut project changed while text style was being edited".to_owned()
            })?;
        let layer = project
            .compositions
            .iter()
            .flat_map(|composition| &composition.layers)
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| format!("Composition layer no longer exists: {layer_id}"))?;
        if !matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }) {
            return Err("Composition layer is no longer a text layer".to_owned());
        }
        layer.content.clone()
    };
    if let qicut_project::QiCutLayerContent::Text {
        font_family: current_family,
        font_size_px: current_size,
        line_height_px: current_line_height,
        letter_spacing_px: current_letter_spacing,
        paragraph_spacing_px: current_paragraph_spacing,
        text_outline_width_px: current_outline_width,
        text_outline_color: current_outline_color,
        text_shadows: current_text_shadows,
        font_weight: current_weight,
        font_style: current_style,
        color: current_color,
        text_fill_color: current_text_fill_color,
        text_gradient_fill: current_text_gradient_fill,
        text_align: current_text_align,
        text_transform: current_text_transform,
        ..
    } = &mut content
    {
        *current_family = style.font_family.trim().to_owned();
        *current_size = style.font_size_px;
        *current_line_height = style.line_height_px;
        *current_letter_spacing = style.letter_spacing_px;
        *current_paragraph_spacing = style.paragraph_spacing_px;
        *current_outline_width = style.text_outline_width_px;
        *current_outline_color = style.text_outline_color.clone();
        *current_text_shadows = style.text_shadows;
        *current_weight = style.font_weight;
        *current_style = style.font_style;
        *current_color = style.color.trim().to_owned();
        *current_text_gradient_fill = style.text_gradient_fill.map(Box::new);
        *current_text_fill_color = if current_text_gradient_fill.is_some() {
            None
        } else {
            style.text_fill_color
        };
        *current_text_align = style.text_align;
        *current_text_transform = style.text_transform;
    }
    qicut_apply_command_at_revision(
        QiCutEditCommand::SetLayerContent {
            layer_id: layer_id.to_owned(),
            content,
        },
        "Updated QiCut composition text style".to_owned(),
        expected_revision,
    )
}

pub(super) fn qicut_import_composition_font(
    project_id: &str,
    expected_revision: u64,
    layer_id: &str,
    source_path: &Path,
) -> Result<(String, u64), String> {
    let store = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .filter(|project| project.project_id == project_id)
            .ok_or_else(|| {
                "The active QiCut project changed while the font was being imported".to_owned()
            })?;
        if project.revision != expected_revision {
            return Err(format!(
                "Project revision changed from {expected_revision} to {}; reopen the text style editor before importing a font",
                project.revision
            ));
        }
        let layer = project
            .compositions
            .iter()
            .flat_map(|composition| &composition.layers)
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| format!("Composition layer no longer exists: {layer_id}"))?;
        if !matches!(layer.content, qicut_project::QiCutLayerContent::Text { .. }) {
            return Err("Composition layer is no longer a text layer".to_owned());
        }
        qicut_stop_playback_locked(&mut state);
        state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?
    };

    let project = store.snapshot().map_err(|error| error.to_string())?;
    if project.project_id != project_id || project.revision != expected_revision {
        return Err("Project changed while the font was being imported; reopen the text style editor and retry".to_owned());
    }
    let project_root = store
        .manifest_path()
        .parent()
        .ok_or_else(|| "QiCut project manifest has no parent directory".to_owned())?;
    let font_timestamp = qicut_timestamp();
    let mut suffix = 0_u32;
    let font_id = loop {
        let candidate = format!("desktop_font_{font_timestamp:x}_{suffix:x}");
        let registered = project.fonts.iter().any(|font| font.id == candidate);
        let ttf_exists = project_root
            .join("media")
            .join("fonts")
            .join(format!("{candidate}.ttf"))
            .exists();
        let otf_exists = project_root
            .join("media")
            .join("fonts")
            .join(format!("{candidate}.otf"))
            .exists();
        if !registered && !ttf_exists && !otf_exists {
            break candidate;
        }
        suffix = suffix
            .checked_add(1)
            .ok_or_else(|| "Could not allocate a unique QiCut font identifier".to_owned())?;
    };
    let operation_id = format!("desktop_font_import_{font_id}");
    let (font, mutation) = store
        .import_project_font_file(source_path, &font_id, expected_revision, &operation_id)
        .map_err(|error| error.to_string())?;
    let refreshed_project = store.snapshot().map_err(|error| error.to_string())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state
        .store
        .as_ref()
        .is_some_and(|active_store| active_store.manifest_path() == store.manifest_path())
    {
        state.project = Some(refreshed_project);
        state.preview = None;
        state.status = format!("Imported QiCut project font: {}", font.family);
    }
    Ok((font.family, mutation.revision_after))
}

pub(super) fn qicut_delete_selected_composition_layer() -> Result<(), String> {
    let (composition_id, layer_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let clip_id = state
            .selected_clip_id
            .as_deref()
            .ok_or_else(|| "Select a composition clip before deleting a layer".to_owned())?;
        let composition = qicut_selected_composition_in_project(project, clip_id)
            .ok_or_else(|| "Selected clip is not a composition".to_owned())?;
        let layer_id = state
            .selected_composition_layer_id
            .as_deref()
            .or_else(|| composition.layers.first().map(|layer| layer.id.as_str()))
            .ok_or_else(|| "Selected composition has no layers".to_owned())?;
        (composition.id.clone(), layer_id.to_owned())
    };
    qicut_apply_command(
        QiCutEditCommand::DeleteLayer {
            composition_id,
            layer_id,
        },
        "Deleted selected QiCut composition layer".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_composition_layer_id = None;
    }
    Ok(())
}

pub(super) fn qicut_move_selected_composition_layer(direction: i32) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a composition clip before editing its layers".to_owned())?;
    let composition = qicut_selected_composition_in_project(project, clip_id)
        .ok_or_else(|| "Selected clip is not a composition".to_owned())?;
    let selected_layer_id = state
        .selected_composition_layer_id
        .as_deref()
        .or_else(|| composition.layers.first().map(|layer| layer.id.as_str()))
        .ok_or_else(|| "Selected composition has no layers".to_owned())?;
    let source_index = composition
        .layers
        .iter()
        .position(|layer| layer.id == selected_layer_id)
        .ok_or_else(|| "Selected composition layer no longer exists".to_owned())?;
    let destination_index = if direction < 0 {
        source_index.saturating_sub(1)
    } else {
        (source_index + 1).min(composition.layers.len().saturating_sub(1))
    };
    if source_index == destination_index {
        return Ok(());
    }
    let composition_id = composition.id.clone();
    let layer_id = selected_layer_id.to_owned();
    state.selected_composition_layer_id = Some(layer_id.clone());
    drop(state);
    qicut_apply_command(
        QiCutEditCommand::MoveLayer {
            composition_id,
            layer_id,
            destination_index,
        },
        if direction < 0 {
            "Moved composition layer backward".to_owned()
        } else {
            "Moved composition layer forward".to_owned()
        },
    )
}

pub(super) fn qicut_selected_composition_layer_effects_in_state(
    state: &QiCutDesktopState,
) -> Vec<QiCutEffect> {
    let (Some(project), Some(clip_id)) =
        (state.project.as_ref(), state.selected_clip_id.as_deref())
    else {
        return Vec::new();
    };
    let Some(composition) = qicut_selected_composition_in_project(project, clip_id) else {
        return Vec::new();
    };
    let selected_id = state.selected_composition_layer_id.as_deref();
    composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| composition.layers.first())
        .map_or_else(Vec::new, |layer| layer.visual.effects.clone())
}

fn qicut_selected_composition_layer_visual()
-> Result<(String, qicut_project::QiCutLayerVisual), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a composition clip before editing its layers".to_owned())?;
    let composition = qicut_selected_composition_in_project(project, clip_id)
        .ok_or_else(|| "Selected clip is not a composition".to_owned())?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    let layer = composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| composition.layers.first())
        .ok_or_else(|| "Selected composition has no layers".to_owned())?;
    let layer_id = layer.id.clone();
    let visual = layer.visual.clone();
    state.selected_composition_layer_id = Some(layer_id.clone());
    Ok((layer_id, visual))
}

fn qicut_selected_composition_layer_animation_context()
-> Result<(String, qicut_project::QiCutLayer, u32, u32, u64), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .as_deref()
        .ok_or_else(|| "Select a composition clip before editing layer animation".to_owned())?;
    let playhead_us = state.playhead_us;
    let clip = project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .ok_or_else(|| "Selected clip no longer exists".to_owned())?;
    let composition_id = match &clip.source {
        QiCutClipSource::Composition { composition_id } => composition_id.clone(),
        QiCutClipSource::Asset { .. } => {
            return Err("Selected clip is not a composition".to_owned());
        }
    };
    let composition = project
        .compositions
        .iter()
        .find(|composition| composition.id == composition_id)
        .ok_or_else(|| "Selected composition no longer exists".to_owned())?;
    let selected_id = state.selected_composition_layer_id.as_deref();
    let layer = composition
        .layers
        .iter()
        .find(|layer| Some(layer.id.as_str()) == selected_id)
        .or_else(|| composition.layers.first())
        .ok_or_else(|| "Selected composition has no layers".to_owned())?
        .clone();
    let clip_duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "Selected composition clip has an invalid timeline range".to_owned())?;
    let elapsed_us = playhead_us
        .checked_sub(clip.start_us)
        .filter(|elapsed_us| *elapsed_us <= clip_duration_us)
        .ok_or_else(|| "Move the playhead inside the selected composition clip first".to_owned())?;
    let denominator = u128::from(clip.playback_rate.denominator);
    if denominator == 0 {
        return Err("Selected composition clip has an invalid playback rate".to_owned());
    }
    let source_elapsed_us = (u128::from(elapsed_us)
        .saturating_mul(u128::from(clip.playback_rate.numerator))
        / denominator)
        .min(u128::from(u64::MAX)) as u64;
    let at_us = clip
        .source_in_us
        .checked_add(source_elapsed_us)
        .ok_or_else(|| "Composition animation time overflows".to_owned())?;
    if at_us > composition.duration_us {
        return Err("The playhead is beyond the selected composition's duration".to_owned());
    }
    Ok((
        composition_id,
        layer,
        composition.width,
        composition.height,
        at_us,
    ))
}

fn qicut_composition_layer_animation_baseline(
    layer: &qicut_project::QiCutLayer,
    property: QiCutAnimatedProperty,
    width: u32,
    height: u32,
) -> Option<QiCutValue> {
    let visual = &layer.visual;
    match property {
        QiCutAnimatedProperty::Position => Some(QiCutValue::Vector2 {
            x: visual.x_px,
            y: visual.y_px,
        }),
        QiCutAnimatedProperty::Scale => Some(QiCutValue::Vector2 { x: 1.0, y: 1.0 }),
        QiCutAnimatedProperty::Anchor => Some(QiCutValue::Vector2 {
            x: visual.anchor.x_offset_px,
            y: visual.anchor.y_offset_px,
        }),
        QiCutAnimatedProperty::RotationDeg => Some(QiCutValue::Scalar {
            value: visual.rotation_deg,
        }),
        QiCutAnimatedProperty::DepthPx => Some(QiCutValue::Scalar {
            value: visual.transform_3d.translate_z_px,
        }),
        QiCutAnimatedProperty::RotationXDeg => Some(QiCutValue::Scalar {
            value: visual.transform_3d.rotate_x_deg,
        }),
        QiCutAnimatedProperty::RotationYDeg => Some(QiCutValue::Scalar {
            value: visual.transform_3d.rotate_y_deg,
        }),
        QiCutAnimatedProperty::Opacity => Some(QiCutValue::Scalar {
            value: visual.opacity,
        }),
        QiCutAnimatedProperty::MaskPosition => {
            let mask = visual.mask.unwrap_or_default();
            Some(QiCutValue::Vector2 {
                x: mask.x_percent,
                y: mask.y_percent,
            })
        }
        QiCutAnimatedProperty::MaskSize => {
            let mask = visual.mask.unwrap_or_default();
            Some(QiCutValue::Vector2 {
                x: mask.width_percent,
                y: mask.height_percent,
            })
        }
        QiCutAnimatedProperty::MaskRotationDeg => Some(QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().rotation_deg,
        }),
        QiCutAnimatedProperty::MaskFeatherPercent => Some(QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().feather_percent,
        }),
        QiCutAnimatedProperty::MaskRadiusPercent => Some(QiCutValue::Scalar {
            value: visual.mask.unwrap_or_default().radius_percent,
        }),
        QiCutAnimatedProperty::MaskCornerRadiiPercent => Some(QiCutValue::CornerRadii {
            value: qicut_mask_corner_radii(visual.mask.unwrap_or_default(), width, height),
        }),
        QiCutAnimatedProperty::BorderRadiusPercent => Some(QiCutValue::CornerRadii {
            value: visual.border_radius_percent.unwrap_or_default(),
        }),
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterGlowPx
        | QiCutAnimatedProperty::FilterBlurPx => Some(QiCutValue::Scalar {
            value: qicut_clip_filter_effect_value(&visual.effects, property),
        }),
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => {
            Some(qicut_clip_drop_shadow_value_at(
                &visual.effects,
                property.drop_shadow_index().unwrap_or_default(),
            ))
        }
        QiCutAnimatedProperty::CustomMaskCss => Some(QiCutValue::CustomMaskCss {
            value: visual.custom_mask_css.clone(),
        }),
        QiCutAnimatedProperty::Text => None,
    }
}

fn qicut_composition_layer_static_transform_value(
    layer: &qicut_project::QiCutLayer,
    width: u32,
    height: u32,
    property: QiCutAnimatedProperty,
) -> Option<String> {
    let visual = &layer.visual;
    match property {
        QiCutAnimatedProperty::Position => Some(format!("{:.3}, {:.3}", visual.x_px, visual.y_px)),
        QiCutAnimatedProperty::Scale => Some(format!(
            "{:.3}, {:.3}",
            f64::from(visual.width_px.unwrap_or(width)) / f64::from(width),
            f64::from(visual.height_px.unwrap_or(height)) / f64::from(height)
        )),
        QiCutAnimatedProperty::Anchor => Some(format!(
            "{:.3}, {:.3}",
            visual.anchor.x_offset_px, visual.anchor.y_offset_px
        )),
        QiCutAnimatedProperty::RotationDeg => Some(format!("{:.3}", visual.rotation_deg)),
        QiCutAnimatedProperty::DepthPx => {
            Some(format!("{:.3}", visual.transform_3d.translate_z_px))
        }
        QiCutAnimatedProperty::RotationXDeg => {
            Some(format!("{:.3}", visual.transform_3d.rotate_x_deg))
        }
        QiCutAnimatedProperty::RotationYDeg => {
            Some(format!("{:.3}", visual.transform_3d.rotate_y_deg))
        }
        QiCutAnimatedProperty::Opacity => Some(format!("{:.3}", visual.opacity)),
        QiCutAnimatedProperty::MaskPosition => {
            let mask = visual.mask?;
            Some(format!("{:.3}, {:.3}", mask.x_percent, mask.y_percent))
        }
        QiCutAnimatedProperty::MaskSize => {
            let mask = visual.mask?;
            Some(format!(
                "{:.3}, {:.3}",
                mask.width_percent, mask.height_percent
            ))
        }
        QiCutAnimatedProperty::MaskRotationDeg => Some(format!("{:.3}", visual.mask?.rotation_deg)),
        QiCutAnimatedProperty::MaskFeatherPercent => {
            Some(format!("{:.3}", visual.mask?.feather_percent))
        }
        QiCutAnimatedProperty::MaskRadiusPercent => {
            Some(format!("{:.3}", visual.mask?.radius_percent))
        }
        QiCutAnimatedProperty::MaskCornerRadiiPercent => Some(qicut_format_corner_radii(
            qicut_mask_corner_radii(visual.mask?, width, height),
        )),
        QiCutAnimatedProperty::BorderRadiusPercent => Some(qicut_format_corner_radii(
            visual.border_radius_percent.unwrap_or_default(),
        )),
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => {
            let QiCutValue::DropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                red,
                green,
                blue,
                alpha,
            } = qicut_clip_drop_shadow_value_at(
                &visual.effects,
                property.drop_shadow_index().unwrap_or_default(),
            )
            else {
                return None;
            };
            Some(format!(
                "{offset_x_px:.3}, {offset_y_px:.3}, {sigma_px:.3}, {red:.3}, {green:.3}, {blue:.3}, {alpha:.3}"
            ))
        }
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterGlowPx
        | QiCutAnimatedProperty::FilterBlurPx => Some(format!(
            "{:.3}",
            qicut_clip_filter_effect_value(&visual.effects, property)
        )),
        QiCutAnimatedProperty::CustomMaskCss => serde_json::to_string(&visual.custom_mask_css).ok(),
        QiCutAnimatedProperty::Text => None,
    }
}

fn qicut_set_selected_composition_layer_keyframe(
    property: QiCutAnimatedProperty,
    value_text: &str,
    easing: QiCutEasing,
) -> Result<(), String> {
    let (composition_id, layer, _, _, at_us) =
        qicut_selected_composition_layer_animation_context()?;
    let value = qicut_parse_clip_keyframe_value(property, value_text)?;
    let mut keyframes = layer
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
        existing.bezier =
            (easing == QiCutEasing::Bezier).then(|| existing.bezier.unwrap_or_default());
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
        QiCutEditCommand::SetKeyframes {
            composition_id,
            layer_id: layer.id,
            property,
            keyframes,
        },
        format!(
            "Set composition layer {property:?} {easing:?} keyframe at {:.3}s",
            at_us as f64 / 1_000_000.0
        ),
    )
}

fn qicut_set_selected_composition_layer_static_transform(
    property: QiCutAnimatedProperty,
    value_text: &str,
) -> Result<(), String> {
    let (_, layer, width, height, _) = qicut_selected_composition_layer_animation_context()?;
    let layer_id = layer.id.clone();
    let mut visual = layer.visual.clone();
    if layer
        .animations
        .iter()
        .any(|track| track.property == property && !track.keyframes.is_empty())
    {
        return Err(format!(
            "The {property:?} property has keyframes. Use Set to edit the animation or remove its keyframes first"
        ));
    }
    let value = qicut_parse_clip_keyframe_value(property, value_text)?;
    let status = match (property, value) {
        (QiCutAnimatedProperty::Position, QiCutValue::Vector2 { x, y }) => {
            visual.x_px = x;
            visual.y_px = y;
            format!("Set composition layer position to {x:.3}, {y:.3}px")
        }
        (QiCutAnimatedProperty::Scale, QiCutValue::Vector2 { x, y }) => {
            let width_px = (f64::from(width) * x).round();
            let height_px = (f64::from(height) * y).round();
            if !(1.0..=16_384.0).contains(&width_px) || !(1.0..=16_384.0).contains(&height_px) {
                return Err("Static layer dimensions must be between 1 and 16384 pixels".to_owned());
            }
            visual.width_px = Some(width_px as u32);
            visual.height_px = Some(height_px as u32);
            format!(
                "Set composition layer size to {} × {}px",
                width_px as u32, height_px as u32
            )
        }
        (QiCutAnimatedProperty::Anchor, QiCutValue::Vector2 { x, y }) => {
            visual.anchor.x_offset_px = x;
            visual.anchor.y_offset_px = y;
            format!("Set composition layer anchor to {x:.3}, {y:.3}px")
        }
        (QiCutAnimatedProperty::RotationDeg, QiCutValue::Scalar { value }) => {
            visual.rotation_deg = value;
            format!("Set composition layer rotation to {value:.3}°")
        }
        (QiCutAnimatedProperty::DepthPx, QiCutValue::Scalar { value }) => {
            visual.transform_3d.translate_z_px = value;
            format!("Set composition layer depth to {value:.3}px")
        }
        (QiCutAnimatedProperty::RotationXDeg, QiCutValue::Scalar { value }) => {
            visual.transform_3d.rotate_x_deg = value;
            format!("Set composition layer X rotation to {value:.3}°")
        }
        (QiCutAnimatedProperty::RotationYDeg, QiCutValue::Scalar { value }) => {
            visual.transform_3d.rotate_y_deg = value;
            format!("Set composition layer Y rotation to {value:.3}°")
        }
        (QiCutAnimatedProperty::Opacity, QiCutValue::Scalar { value }) => {
            visual.opacity = value;
            format!("Set composition layer opacity to {:.1}%", value * 100.0)
        }
        (QiCutAnimatedProperty::MaskPosition, QiCutValue::Vector2 { x, y }) => {
            let mask = visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its position".to_owned())?;
            mask.x_percent = x;
            mask.y_percent = y;
            format!("Set layer mask position to {x:.3}, {y:.3}%")
        }
        (QiCutAnimatedProperty::MaskSize, QiCutValue::Vector2 { x, y }) => {
            let mask = visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its size".to_owned())?;
            mask.width_percent = x;
            mask.height_percent = y;
            format!("Set layer mask size to {x:.3}, {y:.3}%")
        }
        (QiCutAnimatedProperty::MaskRotationDeg, QiCutValue::Scalar { value }) => {
            visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its rotation".to_owned())?
                .rotation_deg = value;
            format!("Set layer mask rotation to {value:.3}°")
        }
        (QiCutAnimatedProperty::MaskFeatherPercent, QiCutValue::Scalar { value }) => {
            visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its feather".to_owned())?
                .feather_percent = value;
            format!("Set layer mask feather to {value:.3}%")
        }
        (QiCutAnimatedProperty::MaskRadiusPercent, QiCutValue::Scalar { value }) => {
            visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its radius".to_owned())?
                .radius_percent = value;
            format!("Set layer mask radius to {value:.3}%")
        }
        (QiCutAnimatedProperty::MaskCornerRadiiPercent, QiCutValue::CornerRadii { value }) => {
            visual
                .mask
                .as_mut()
                .ok_or_else(|| "Add a geometric mask before editing its corner radii".to_owned())?
                .corner_radii_percent = Some(value);
            format!(
                "Set layer mask corner radii to {}",
                qicut_format_corner_radii(value)
            )
        }
        (QiCutAnimatedProperty::BorderRadiusPercent, QiCutValue::CornerRadii { value }) => {
            visual.border_radius_percent = Some(value);
            format!(
                "Set layer border radius to {}",
                qicut_format_corner_radii(value)
            )
        }
        (QiCutAnimatedProperty::CustomMaskCss, QiCutValue::CustomMaskCss { value }) => {
            visual.custom_mask_css = value;
            "Set composition layer custom CSS mask".to_owned()
        }
        (property, value @ QiCutValue::DropShadow { .. }) if property.is_drop_shadow() => {
            qicut_set_clip_drop_shadow_effect_at(
                &mut visual.effects,
                property.drop_shadow_index().unwrap_or_default(),
                value,
            )?;
            "Set composition layer drop shadow".to_owned()
        }
        (property, QiCutValue::Scalar { value })
            if matches!(
                property,
                QiCutAnimatedProperty::FilterBrightness
                    | QiCutAnimatedProperty::FilterContrast
                    | QiCutAnimatedProperty::FilterSaturation
                    | QiCutAnimatedProperty::FilterHueDeg
                    | QiCutAnimatedProperty::FilterGrayscale
                    | QiCutAnimatedProperty::FilterSepia
                    | QiCutAnimatedProperty::FilterInvert
                    | QiCutAnimatedProperty::FilterBlurPx
                    | QiCutAnimatedProperty::FilterGlowPx
            ) =>
        {
            qicut_set_clip_filter_effect(&mut visual.effects, property, value)?;
            format!("Set composition layer {property:?} filter to {value:.3}")
        }
        _ => return Err("The selected layer transform value has an incompatible type".to_owned()),
    };
    if visual == layer.visual {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetLayerVisual { layer_id, visual },
        status,
    )
}

fn qicut_layer_effect_is_supported(effect: &QiCutEffect) -> bool {
    matches!(
        effect,
        QiCutEffect::Brightness { .. }
            | QiCutEffect::Contrast { .. }
            | QiCutEffect::Saturation { .. }
            | QiCutEffect::Gamma { .. }
            | QiCutEffect::Hue { .. }
            | QiCutEffect::BoxBlur { .. }
            | QiCutEffect::GaussianBlur { .. }
            | QiCutEffect::CssGlow { .. }
            | QiCutEffect::CssDropShadow { .. }
            | QiCutEffect::FilterBrightness { .. }
            | QiCutEffect::FilterContrast { .. }
            | QiCutEffect::FilterSaturation { .. }
            | QiCutEffect::FilterGrayscale { .. }
            | QiCutEffect::FilterSepia { .. }
            | QiCutEffect::FilterInvert { .. }
    )
}

pub(super) fn qicut_add_selected_composition_layer_effect(
    effect: QiCutEffect,
) -> Result<(), String> {
    if !qicut_layer_effect_is_supported(&effect) {
        return Err("Effect is not supported on composition layers".to_owned());
    }
    let (layer_id, mut visual) = qicut_selected_composition_layer_visual()?;
    if visual.effects.len() >= 64 {
        return Err("A composition layer can contain at most 64 effects".to_owned());
    }
    let effect_name = qicut_effect_name(&effect);
    visual.effects.push(effect);
    qicut_apply_command(
        QiCutEditCommand::SetLayerVisual { layer_id, visual },
        format!("Added {effect_name} composition layer filter"),
    )
}

pub(super) fn qicut_adjust_selected_composition_layer_effect(
    index: usize,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (layer_id, mut visual) = qicut_selected_composition_layer_visual()?;
    let effect = visual
        .effects
        .get_mut(index)
        .ok_or_else(|| "Selected composition layer effect no longer exists".to_owned())?;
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
        QiCutEffect::GaussianBlur { sigma_px }
        | QiCutEffect::CssGlow { sigma_px }
        | QiCutEffect::CssDropShadow { sigma_px, .. } => {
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
        QiCutEffect::FilterGrayscale { amount }
        | QiCutEffect::FilterSepia { amount }
        | QiCutEffect::FilterInvert { amount } => {
            let next = (*amount + direction * 0.05).clamp(0.0, 1.0);
            let changed = (next - *amount).abs() >= f64::EPSILON;
            *amount = next;
            changed
        }
        _ => return Err("Effect is not supported on composition layers".to_owned()),
    };
    if changed {
        qicut_apply_command(
            QiCutEditCommand::SetLayerVisual { layer_id, visual },
            "Adjusted composition layer filter".to_owned(),
        )
    } else {
        Ok(())
    }
}

pub(super) fn qicut_remove_selected_composition_layer_effect(index: usize) -> Result<(), String> {
    let (layer_id, mut visual) = qicut_selected_composition_layer_visual()?;
    if index >= visual.effects.len() {
        return Err("Selected composition layer effect no longer exists".to_owned());
    }
    visual.effects.remove(index);
    qicut_apply_command(
        QiCutEditCommand::SetLayerVisual { layer_id, visual },
        "Removed composition layer filter".to_owned(),
    )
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
        QiCutEffect::FilterSepia { .. } => "CSS sepia",
        QiCutEffect::FilterInvert { .. } => "CSS invert",
        QiCutEffect::OpenFilmFilter { .. } => "OpenFilm filter",
        QiCutEffect::ChromaKey { .. } => "Chroma key",
        QiCutEffect::VideoCutout { .. } => "AI video cutout",
        QiCutEffect::RgbCurves { .. } => "RGB curves",
        QiCutEffect::HueCurves { .. } => "Hue curves",
        QiCutEffect::ColorMatch { .. } => "Color match",
        QiCutEffect::ColorInputTransform { .. } => "Input color transform",
        QiCutEffect::ColorOutputTransform { .. } => "Output color transform",
        QiCutEffect::Lut3d { .. } => "3D LUT",
    }
}

fn qicut_clip_drop_shadow_value_at(effects: &[QiCutEffect], shadow_index: usize) -> QiCutValue {
    let parse_channel = |color: &str, byte_offset: usize| {
        color
            .get(byte_offset..byte_offset.saturating_add(2))
            .and_then(|channel| u8::from_str_radix(channel, 16).ok())
            .map(f64::from)
    };
    let shadow = effects
        .iter()
        .filter_map(|effect| match effect {
            QiCutEffect::CssDropShadow {
                offset_x_px,
                offset_y_px,
                sigma_px,
                color,
                alpha,
            } => Some(QiCutValue::DropShadow {
                offset_x_px: *offset_x_px,
                offset_y_px: *offset_y_px,
                sigma_px: *sigma_px,
                red: parse_channel(color, 0)?,
                green: parse_channel(color, 2)?,
                blue: parse_channel(color, 4)?,
                alpha: *alpha,
            }),
            _ => None,
        })
        .nth(shadow_index)
        .or_else(|| {
            if shadow_index == 0 {
                effects.iter().find_map(|effect| match effect {
                    QiCutEffect::CssGlow { sigma_px } => Some(QiCutValue::DropShadow {
                        offset_x_px: 0.0,
                        offset_y_px: 0.0,
                        sigma_px: *sigma_px,
                        red: 255.0,
                        green: 255.0,
                        blue: 255.0,
                        alpha: 0.85,
                    }),
                    _ => None,
                })
            } else {
                None
            }
        });
    shadow.unwrap_or(QiCutValue::DropShadow {
        offset_x_px: 0.0,
        offset_y_px: 0.0,
        sigma_px: 0.0,
        red: 0.0,
        green: 0.0,
        blue: 0.0,
        alpha: 0.0,
    })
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
            | (
                QiCutAnimatedProperty::FilterSepia,
                QiCutEffect::FilterSepia { amount },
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
        QiCutAnimatedProperty::FilterSepia => QiCutEffect::FilterSepia { amount: value },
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
                    QiCutAnimatedProperty::FilterSepia,
                    QiCutEffect::FilterSepia { .. }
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

fn qicut_set_clip_drop_shadow_effect_at(
    effects: &mut Vec<QiCutEffect>,
    shadow_index: usize,
    value: QiCutValue,
) -> Result<(), String> {
    let QiCutValue::DropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        red,
        green,
        blue,
        alpha,
    } = value
    else {
        return Err("Expected a typed drop shadow value".to_owned());
    };
    if !offset_x_px.is_finite()
        || !(-4096.0..=4096.0).contains(&offset_x_px)
        || !offset_y_px.is_finite()
        || !(-4096.0..=4096.0).contains(&offset_y_px)
        || !sigma_px.is_finite()
        || !(0.0..=64.0).contains(&sigma_px)
        || [red, green, blue]
            .into_iter()
            .any(|channel| !channel.is_finite() || !(0.0..=255.0).contains(&channel))
        || !alpha.is_finite()
        || !(0.0..=1.0).contains(&alpha)
    {
        return Err("Drop shadow values are outside their supported ranges".to_owned());
    }
    let color = format!(
        "{:02X}{:02X}{:02X}",
        red.round() as u8,
        green.round() as u8,
        blue.round() as u8
    );
    let replacement = QiCutEffect::CssDropShadow {
        offset_x_px,
        offset_y_px,
        sigma_px,
        color,
        alpha,
    };
    let drop_shadow_indices = effects
        .iter()
        .enumerate()
        .filter_map(|(index, effect)| {
            matches!(effect, QiCutEffect::CssDropShadow { .. }).then_some(index)
        })
        .collect::<Vec<_>>();
    if let Some(effect_index) = drop_shadow_indices.get(shadow_index).copied() {
        effects[effect_index] = replacement;
    } else if shadow_index == 0
        && let Some(effect) = effects
            .iter_mut()
            .find(|effect| matches!(effect, QiCutEffect::CssGlow { .. }))
    {
        *effect = replacement;
    } else if shadow_index == drop_shadow_indices.len() && shadow_index <= 15 && effects.len() < 64
    {
        effects.push(replacement);
    } else if effects.len() < 64 {
        return Err("Drop shadow keyframes must target an existing ordered shadow slot".to_owned());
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
    qicut_apply_command_with_result(command, status).map(|_| ())
}

fn qicut_apply_command_with_result(
    command: QiCutEditCommand,
    status: String,
) -> Result<QiCutMutationResult, String> {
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
    qicut_apply_command_at_revision_with_result(command, status, expected_revision)
}

fn qicut_apply_command_at_revision(
    command: QiCutEditCommand,
    status: String,
    expected_revision: u64,
) -> Result<(), String> {
    qicut_apply_command_at_revision_with_result(command, status, expected_revision).map(|_| ())
}

fn qicut_apply_command_at_revision_with_result(
    command: QiCutEditCommand,
    status: String,
    expected_revision: u64,
) -> Result<QiCutMutationResult, String> {
    qicut_clear_timeline_skim_preview();
    let store = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        qicut_font_preview::qicut_discard_locked(&mut state, true);
        qicut_stop_playback_locked(&mut state);
        state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?
    };
    let mutation = store
        .apply(
            &format!("desktop_edit_{:x}", qicut_timestamp()),
            expected_revision,
            command,
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if let Some(previous) = state.project.clone() {
        qicut_record_project_color_activity(
            &mut state,
            &previous,
            &project,
            QiCutColorActivityActor::You,
            &status,
        );
    }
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
    Ok(mutation)
}

pub(super) fn qicut_apply_command_for_project_at_revision(
    manifest_path: &Path,
    command: QiCutEditCommand,
    status: String,
    expected_revision: u64,
    operation_prefix: &str,
) -> Result<(), String> {
    let store = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.manifest_path.as_deref() != Some(manifest_path) {
            return Err("The active project changed while an analysis was running".to_owned());
        }
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        qicut_stop_playback_locked(&mut state);
        state
            .store
            .clone()
            .ok_or_else(|| "Project editing is unavailable".to_owned())?
    };
    store
        .apply(
            &format!("{operation_prefix}_{:x}", qicut_timestamp()),
            expected_revision,
            command,
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.manifest_path.as_deref() == Some(manifest_path) {
        if let Some(previous) = state.project.clone() {
            qicut_record_project_color_activity(
                &mut state,
                &previous,
                &project,
                QiCutColorActivityActor::You,
                &status,
            );
        }
        state.project = Some(project);
        state.preview = None;
        state.color_scope_result = None;
        state.color_scope_result_key = None;
        state.color_scope_pending_key = None;
        state.color_scope_attempted_key = None;
        state.color_scope_error = None;
        state.status = status;
    }
    Ok(())
}

pub(super) fn qicut_shell_drop_timeline_target(
    cursor_x: i32,
    cursor_y: i32,
    client_right: i32,
    client_bottom: i32,
) -> Option<(String, u64, Option<u64>)> {
    let state = qicut_lock_state()?;
    if state.busy || state.canvas_panel_open || state.review_panel_open {
        return None;
    }
    let project = state.project.as_ref()?;
    let sequence_id = state.selected_sequence_id.as_ref()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| &sequence.id == sequence_id)?;
    let track_area_top = super::qicut_timeline::qicut_timeline_top(client_bottom) + 54;
    let timeline_left = 390;
    let timeline_width =
        (client_right - qicut_inspector_panel_width(client_right) - timeline_left - 12).max(1);
    let track_area_bottom =
        track_area_top + super::qicut_timeline::qicut_timeline_track_viewport_height_px();
    if !(timeline_left..=timeline_left + timeline_width).contains(&cursor_x)
        || !(track_area_top..track_area_bottom).contains(&cursor_y)
    {
        return None;
    }

    let (track_index, _) = super::qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        cursor_y - track_area_top,
    )?;
    let track = sequence.tracks.get(track_index)?;
    if !track.enabled
        || track.locked
        || !matches!(
            track.kind,
            QiCutTrackKind::Video | QiCutTrackKind::Audio | QiCutTrackKind::Overlay
        )
    {
        return None;
    }

    let sequence_duration_us = super::qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = super::qicut_timeline::qicut_timeline_view_range(
        sequence_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let elapsed_px = (cursor_x - timeline_left).clamp(0, timeline_width);
    let elapsed_fraction = elapsed_px as f64 / timeline_width as f64;
    let start_us = view_start_us
        .saturating_add((elapsed_fraction * view_duration_us as f64).round() as u64)
        .min(sequence_duration_us);
    let snap_tolerance_us = state.timeline_snap_enabled.then(|| {
        ((u128::from(view_duration_us) * 8) / timeline_width as u128).min(u128::from(u64::MAX))
            as u64
    });
    Some((track.id.clone(), start_us, snap_tolerance_us))
}

pub(super) fn qicut_spawn_import(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let is_subtitle = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt")
        });
    if !is_subtitle {
        return qicut_spawn_import_files(hwnd, vec![path]);
    }
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy("Importing media…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_import_into_timeline(&store, &project, &sequence_id, &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_import_files(hwnd: HWND, paths: Vec<PathBuf>) -> Result<(), String> {
    qicut_spawn_import_files_with_placement(
        hwnd,
        paths,
        QiCutMediaImportPlacementOptions::default(),
    )
}

pub(super) fn qicut_spawn_import_files_at_timeline(
    hwnd: HWND,
    paths: Vec<PathBuf>,
    track_id: String,
    start_us: u64,
    snap_tolerance_us: Option<u64>,
) -> Result<(), String> {
    qicut_spawn_import_files_with_placement(
        hwnd,
        paths,
        QiCutMediaImportPlacementOptions {
            track_id: Some(track_id),
            start_us: Some(start_us),
            require_track: false,
            snap_tolerance_us,
        },
    )
}

fn qicut_spawn_import_files_with_placement(
    hwnd: HWND,
    paths: Vec<PathBuf>,
    placement: QiCutMediaImportPlacementOptions,
) -> Result<(), String> {
    if paths.is_empty() || paths.len() > 32 {
        return Err("Select between 1 and 32 media files".to_owned());
    }
    if paths.len() == 1
        && paths[0]
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt")
            })
    {
        return qicut_spawn_import(hwnd, paths[0].clone());
    }
    if paths.iter().any(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt")
            })
    }) {
        return Err(
            "Import one SRT or WebVTT subtitle file at a time; multi-file import accepts media only".to_owned(),
        );
    }
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy(&format!("Importing {} media files…", paths.len()))?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_import_media_files_into_timeline(
            &store,
            &project,
            &sequence_id,
            &paths,
            &placement,
        );
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_import_media_files_into_timeline(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    sequence_id: &str,
    paths: &[PathBuf],
    placement: &QiCutMediaImportPlacementOptions,
) -> Result<QiCutUiOperationResult, String> {
    if paths.is_empty() || paths.len() > 32 {
        return Err("Select between 1 and 32 media files".to_owned());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let probe = QiCutMediaProbe::from_environment();
    let stamp = qicut_timestamp();
    let mut entries = Vec::with_capacity(paths.len());
    let mut display_names = Vec::with_capacity(paths.len());

    for (index, path) in paths.iter().enumerate() {
        let analysis = runtime
            .block_on(qicut_analyze_media_import(&probe, path))
            .map_err(|error| format!("Could not inspect {}: {error}", path.display()))?;
        let asset_id = format!("asset_{stamp:x}_{index:x}");
        display_names.push(path.file_name().map_or_else(
            || "media".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        ));
        entries.push(QiCutMediaImportBatchEntry {
            asset_id,
            source_path: path.to_string_lossy().into_owned(),
            kind: analysis.kind,
            duration_us: analysis.duration_us,
            media_dimensions: analysis
                .media_info
                .video_streams
                .first()
                .and_then(|stream| {
                    stream.width.zip(stream.height).map(|(width, height)| {
                        qicut_project::QiCutAssetDimensions { width, height }
                    })
                }),
            media_probe: Some((&analysis.media_info).into()),
        });
    }

    let plan = qicut_plan_media_import_timeline(
        initial_project,
        sequence_id,
        &entries,
        initial_project.revision,
        &format!("desktop_import_{stamp:x}"),
        placement,
    )?;
    let last_placement = plan
        .placements
        .last()
        .ok_or_else(|| "No media files were prepared for import".to_owned())?;
    let selected_track_id = last_placement.track_id.clone();
    let selected_clip_id = last_placement.clip_id.clone();
    let playhead_us = last_placement.start_us;
    let last_display_name = display_names
        .last()
        .cloned()
        .ok_or_else(|| "No media files were prepared for import".to_owned())?;
    let imported_item_label = if paths.len() == 1 {
        "media file"
    } else {
        "media files"
    };
    store
        .import_media_files_with_clips(
            entries,
            sequence_id.to_owned(),
            plan.batches,
            initial_project.revision,
            &format!("desktop_batch_import_{stamp:x}"),
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Imported {} {imported_item_label} to the timeline; {} is selected (one undo step)",
            paths.len(),
            last_display_name
        ),
        project: Some(project),
        selected_track_id: Some(selected_track_id),
        selected_clip_id: Some(selected_clip_id),
        playhead_us: Some(playhead_us),
        preview: None,
    })
}

pub(super) fn qicut_spawn_local_media_index_build(
    hwnd: HWND,
    root_path: PathBuf,
) -> Result<(), String> {
    let index_path = qicut_local_media_index_path()?;
    let browser_index_path = index_path.clone();
    qicut_mark_busy("Indexing local media…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = match qicut_build_local_media_index(root_path, index_path) {
            Ok(index) => {
                if let Ok(page) = qicut_search_local_media_index_page(
                    &browser_index_path,
                    "",
                    None,
                    0,
                    super::QICUT_LOCAL_INDEX_PAGE_SIZE,
                ) {
                    qicut_publish_local_media_results(hwnd_token as HWND, page.results);
                }
                Ok(QiCutUiOperationResult {
                    status: format!(
                        "Indexed {} media files ({} video, {} audio, {} images){}",
                        index.indexed_files,
                        index.video_files,
                        index.audio_files,
                        index.image_files,
                        if index.truncated {
                            "; scan reached its bounded entry/depth limit"
                        } else {
                            ""
                        }
                    ),
                    project: None,
                    selected_track_id: None,
                    selected_clip_id: None,
                    playhead_us: None,
                    preview: None,
                })
            }
            Err(error) => Err(error.to_string()),
        };
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_search_local_media_index(
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<Option<QiCutLocalMediaIndexSearchResponse>, String> {
    if qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current media operation to finish".to_owned());
    }
    let index_path = qicut_local_media_index_path()?;
    match std::fs::symlink_metadata(&index_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not access local media index: {error}")),
        Ok(_) => {}
    }
    qicut_search_local_media_index_page(index_path, query, None, offset, limit)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn qicut_local_media_index_path() -> Result<PathBuf, String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let manifest_path = state
        .manifest_path
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let project_directory = manifest_path
        .parent()
        .ok_or_else(|| "QiCut project manifest has no parent directory".to_owned())?;
    Ok(project_directory.join(QICUT_LOCAL_MEDIA_INDEX_FILENAME))
}

pub(super) fn qicut_spawn_asset_proxy(hwnd: HWND) -> Result<(), String> {
    let (store, project, asset_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current media operation to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let asset_id = state
            .selected_asset_id
            .clone()
            .ok_or_else(|| "Select a video asset first".to_owned())?;
        let project = store.snapshot().map_err(|error| error.to_string())?;
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .ok_or_else(|| "Selected media asset no longer exists".to_owned())?;
        if asset.kind != QiCutAssetKind::Video {
            return Err("Preview proxies are currently generated for video assets".to_owned());
        }
        (store, project, asset_id)
    };
    qicut_mark_busy("Generating preview proxy…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_generate_asset_proxy(&store, &project, &asset_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_generate_asset_proxy(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let proxy = runtime
        .block_on(
            QiCutRenderEngine::from_environment()
                .generate_asset_proxy(store, project, asset_id, None),
        )
        .map_err(|error| error.to_string())?;
    let status = match proxy.status {
        "ready" if proxy.cache_hit => format!(
            "Using cached {}×{} preview proxy",
            proxy.width.unwrap_or_default(),
            proxy.height.unwrap_or_default()
        ),
        "ready" => format!(
            "Generated {}×{} preview proxy",
            proxy.width.unwrap_or_default(),
            proxy.height.unwrap_or_default()
        ),
        "not_needed" => "Preview proxy not needed for this source size".to_owned(),
        _ => format!("Preview proxy status: {}", proxy.status),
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

pub(super) fn qicut_spawn_asset_relink(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let (store, project, asset_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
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

pub(super) fn qicut_spawn_media_link(
    hwnd: HWND,
    path: PathBuf,
    authorize_parent: bool,
    relink_asset: bool,
) -> Result<(), String> {
    let (store, project, asset_id) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let asset_id = if relink_asset {
            Some(
                state
                    .selected_asset_id
                    .clone()
                    .ok_or_else(|| "Select a media asset to relink".to_owned())?,
            )
        } else {
            None
        };
        let project = store.snapshot().map_err(|error| error.to_string())?;
        if let Some(asset_id) = &asset_id
            && !project.assets.iter().any(|asset| asset.id == *asset_id)
        {
            return Err("Selected media asset no longer exists".to_owned());
        }
        (store, project, asset_id)
    };
    let path = store
        .canonicalize_local_media_source(&path)
        .map_err(|error| error.to_string())?;
    if authorize_parent {
        let parent = path
            .parent()
            .ok_or_else(|| "The selected media file has no parent directory".to_owned())?;
        QiCutUserMediaLocationStore::for_current_user()
            .and_then(|locations| locations.add(parent))
            .map_err(|error| error.to_string())?;
    }
    store
        .authorize_linked_media_source(&path)
        .map_err(|error| error.to_string())?;
    qicut_mark_busy("Linking media without copying…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_link_media_file(&store, &project, asset_id.as_deref(), &path);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_media_relink_links(
    hwnd: HWND,
    paths: Vec<PathBuf>,
    authorize_parent: bool,
) -> Result<(), String> {
    if paths.len() < 2 || paths.len() > QICUT_DESKTOP_ASSET_SELECTION_LIMIT {
        return Err(format!(
            "Batch link relink requires 2-{} files",
            QICUT_DESKTOP_ASSET_SELECTION_LIMIT
        ));
    }
    if paths.iter().any(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt")
            })
    }) {
        return Err("Choose media files; SRT and WebVTT are not linked media assets".to_owned());
    }

    let (store, project, asset_ids) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let asset_ids = if state.selected_asset_ids.is_empty() {
            state.selected_asset_id.iter().cloned().collect::<Vec<_>>()
        } else {
            state.selected_asset_ids.clone()
        };
        if asset_ids.len() != paths.len() {
            return Err(format!(
                "Select the same number of replacement files as media assets ({} selected, {} files)",
                asset_ids.len(),
                paths.len()
            ));
        }
        let project = store.snapshot().map_err(|error| error.to_string())?;
        if asset_ids
            .iter()
            .any(|asset_id| !project.assets.iter().any(|asset| asset.id == *asset_id))
        {
            return Err("A selected media asset no longer exists".to_owned());
        }
        (store, project, asset_ids)
    };

    let mut canonical_paths = Vec::with_capacity(paths.len());
    let mut shared_parent: Option<PathBuf> = None;
    for path in paths {
        let path = store
            .canonicalize_local_media_source(&path)
            .map_err(|error| error.to_string())?;
        let parent = path
            .parent()
            .ok_or_else(|| "A selected media file has no parent directory".to_owned())?
            .to_path_buf();
        if shared_parent
            .as_ref()
            .is_some_and(|current| current != &parent)
        {
            return Err("Choose replacement files from one directory in a single batch".to_owned());
        }
        shared_parent = Some(parent);
        canonical_paths.push(path);
    }
    if authorize_parent {
        let parent = shared_parent
            .as_deref()
            .ok_or_else(|| "No replacement file directory was selected".to_owned())?;
        QiCutUserMediaLocationStore::for_current_user()
            .and_then(|locations| locations.add(parent))
            .map_err(|error| error.to_string())?;
    }
    for path in &canonical_paths {
        store
            .authorize_linked_media_source(path)
            .map_err(|error| error.to_string())?;
    }

    qicut_mark_busy(&format!("Relinking {} media links…", asset_ids.len()))?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_relink_link_media_files(&store, &project, &asset_ids, &canonical_paths);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

fn qicut_relink_link_media_files(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    asset_ids: &[String],
    paths: &[PathBuf],
) -> Result<QiCutUiOperationResult, String> {
    if asset_ids.len() != paths.len() || asset_ids.len() < 2 {
        return Err("Asset and replacement file counts do not match".to_owned());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let probe = QiCutMediaProbe::from_environment();
    let mut relinks = Vec::with_capacity(paths.len());
    for (asset_id, path) in asset_ids.iter().zip(paths) {
        let analysis = runtime
            .block_on(qicut_analyze_media_import(&probe, path))
            .map_err(|error| format!("Could not inspect {}: {error}", path.display()))?;
        relinks.push(QiCutLinkedAssetRelink {
            asset_id: asset_id.clone(),
            source_path: path.to_string_lossy().into_owned(),
            kind: analysis.kind,
            duration_us: analysis.duration_us,
            media_dimensions: analysis
                .media_info
                .video_streams
                .first()
                .and_then(|stream| {
                    stream.width.zip(stream.height).map(|(width, height)| {
                        qicut_project::QiCutAssetDimensions { width, height }
                    })
                }),
            media_probe: Some((&analysis.media_info).into()),
        });
    }
    store
        .relink_linked_media_files(
            relinks,
            project.revision,
            &format!("desktop_relink_links_{:x}", qicut_timestamp()),
        )
        .map_err(|error| error.to_string())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Relinked {} media assets without copying in one undo step",
            asset_ids.len()
        ),
        project: Some(project),
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_link_media_file(
    store: &QiCutProjectStore,
    initial_project: &QiCutProject,
    asset_id: Option<&str>,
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
    let media_dimensions = media.video_streams.first().and_then(|stream| {
        stream
            .width
            .zip(stream.height)
            .map(|(width, height)| qicut_project::QiCutAssetDimensions { width, height })
    });
    let stamp = qicut_timestamp();
    let status = if let Some(asset_id) = asset_id {
        store
            .relink_linked_media_file(
                path,
                asset_id,
                QiCutMediaAssetInfo {
                    kind,
                    duration_us,
                    dimensions: media_dimensions,
                    media_probe: Some((&media).into()),
                },
                initial_project.revision,
                &format!("desktop_relink_linked_asset_{stamp:x}"),
            )
            .map_err(|error| error.to_string())?;
        format!("Relinked asset {asset_id} without copying")
    } else {
        let asset_id = format!("linked_{stamp:x}");
        store
            .link_media_file(
                path,
                &asset_id,
                QiCutMediaAssetInfo {
                    kind,
                    duration_us,
                    dimensions: media_dimensions,
                    media_probe: Some((&media).into()),
                },
                initial_project.revision,
                &format!("desktop_link_asset_{stamp:x}"),
            )
            .map_err(|error| error.to_string())?;
        let name = path.file_name().map_or_else(
            || "media".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        format!("Linked {name} without copying")
    };
    let project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status,
        project: Some(project),
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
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
    let media_dimensions = media.video_streams.first().and_then(|stream| {
        stream
            .width
            .zip(stream.height)
            .map(|(width, height)| qicut_project::QiCutAssetDimensions { width, height })
    });
    let stamp = qicut_timestamp();
    store
        .relink_media_file(
            path,
            asset_id,
            QiCutMediaAssetInfo {
                kind,
                duration_us,
                dimensions: media_dimensions,
                media_probe: Some((&media).into()),
            },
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

pub(super) fn qicut_spawn_openfilm_library_asset(
    hwnd: HWND,
    library_asset_id: String,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let item = qicut_openfilm_library_item(&library_asset_id)
        .ok_or_else(|| "The selected OpenFilm library item no longer exists".to_owned())?;
    if !item.take_supported {
        return Err("The selected OpenFilm library item has no supported media file".to_owned());
    }
    qicut_mark_busy("Taking OpenFilm library media…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result =
            qicut_take_openfilm_library_asset(&store, &project, &sequence_id, &library_asset_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_openfilm_library_preview(
    hwnd: HWND,
    library_asset_id: String,
) -> Result<(), String> {
    let item = qicut_openfilm_library_item(&library_asset_id)
        .ok_or_else(|| "The selected OpenFilm preview item no longer exists".to_owned())?;
    let (audio_path, image_path, animated_sticker_id) = match item.category.as_str() {
        "music" | "sound" => {
            let audio_path = item
                .take_path
                .clone()
                .ok_or_else(|| "The selected OpenFilm audio item has no preview file".to_owned())?;
            (Some(audio_path), item.cover_path.clone(), None)
        }
        "sticker" if item.animated => (None, None, Some(item.id.clone())),
        "sticker" => {
            let image_path = item
                .preview_path
                .clone()
                .ok_or_else(|| "The selected sticker has no static preview image".to_owned())?;
            (None, Some(image_path), None)
        }
        _ => return Err("The selected OpenFilm item cannot be previewed".to_owned()),
    };
    let title = item
        .names
        .get("zh-CN")
        .or_else(|| item.names.get("en"))
        .cloned()
        .unwrap_or_else(|| item.id.clone());

    qicut_stop_playback();
    qicut_stop_library_preview();
    let preview = QiCutLibraryPreview::start(QiCutLibraryPreviewRequest {
        asset_id: item.id.clone(),
        title: title.clone(),
        audio_path,
        local_audio_path: None,
        image_path,
        animated_sticker_id,
        duration_us: item.duration_us,
        local_visual_path: None,
    })?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.library_preview_asset_id = Some(item.id);
    state.library_preview_title = Some(title.clone());
    state.library_preview_image = None;
    state.library_preview_position_us = 0;
    state.library_preview_duration_us = preview.duration_us();
    state.library_preview_is_audio = matches!(item.category.as_str(), "music" | "sound");
    state.library_preview_is_animated = item.animated;
    state.library_preview_is_local = false;
    state.library_preview_has_transport = preview.duration_us() > 0
        && (state.library_preview_is_audio || state.library_preview_is_animated);
    state.library_preview_paused = false;
    state.library_preview_seeking = false;
    state.library_preview = Some(preview);
    state.status = if item.animated {
        format!("Playing OpenFilm animated sticker preview: {title}")
    } else if state.library_preview_has_transport {
        format!("Loading OpenFilm audio preview: {title}")
    } else {
        format!("Loading OpenFilm sticker preview: {title}")
    };
    unsafe {
        PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
    }
    Ok(())
}

pub(super) fn qicut_spawn_local_media_preview(
    hwnd: HWND,
    source_path: PathBuf,
    title: String,
    kind: QiCutAssetKind,
) -> Result<(), String> {
    let asset_id = format!("local:{}", source_path.to_string_lossy());
    let is_audio = kind == QiCutAssetKind::Audio;
    qicut_stop_playback();
    qicut_stop_library_preview();
    let preview = QiCutLibraryPreview::start(QiCutLibraryPreviewRequest {
        asset_id: asset_id.clone(),
        title: title.clone(),
        audio_path: None,
        local_audio_path: if is_audio {
            Some(source_path.clone())
        } else {
            None
        },
        image_path: None,
        animated_sticker_id: None,
        duration_us: None,
        local_visual_path: if is_audio { None } else { Some(source_path) },
    })?;
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    state.library_preview_asset_id = Some(asset_id);
    state.library_preview_title = Some(title.clone());
    state.library_preview_image = None;
    state.library_preview_position_us = 0;
    state.library_preview_duration_us = 0;
    state.library_preview_is_audio = is_audio;
    state.library_preview_is_animated = false;
    state.library_preview_is_local = true;
    state.library_preview_has_transport = false;
    state.library_preview_paused = false;
    state.library_preview_seeking = false;
    state.library_preview = Some(preview);
    state.status = if is_audio {
        format!("Loading local audio preview: {title}")
    } else {
        format!("Loading local media preview: {title}")
    };
    unsafe {
        PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
    }
    Ok(())
}

pub(super) fn qicut_library_preview_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.library_preview.is_some())
}

pub(super) fn qicut_library_preview_has_transport() -> bool {
    qicut_lock_state()
        .is_some_and(|state| state.library_preview.is_some() && state.library_preview_has_transport)
}

pub(super) fn qicut_library_preview_is_paused() -> bool {
    qicut_lock_state()
        .and_then(|state| {
            state
                .library_preview
                .as_ref()
                .map(QiCutLibraryPreview::is_paused)
        })
        .unwrap_or(false)
}

pub(super) fn qicut_toggle_library_preview_pause() -> Result<(), String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    if !state.library_preview_has_transport {
        return Err("This library preview does not have playback controls".to_owned());
    }
    let preview = state
        .library_preview
        .as_ref()
        .ok_or_else(|| "There is no active OpenFilm media preview".to_owned())?;
    let paused = !preview.is_paused();
    preview.set_paused(paused)?;
    state.library_preview_paused = paused;
    let source = if state
        .library_preview_asset_id
        .as_deref()
        .is_some_and(|asset_id| asset_id.starts_with("local:"))
    {
        "local audio"
    } else {
        "OpenFilm media"
    };
    state.status = if paused {
        format!("Paused {source} preview")
    } else {
        format!("Resumed {source} preview")
    };
    Ok(())
}

pub(super) fn qicut_begin_library_preview_seek() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.library_preview.is_none() || !state.library_preview_has_transport {
        return false;
    }
    state.library_preview_seeking = true;
    true
}

pub(super) fn qicut_update_library_preview_seek(position_us: u64) {
    if let Some(mut state) = qicut_lock_state()
        && state.library_preview_seeking
    {
        state.library_preview_position_us = position_us.min(state.library_preview_duration_us);
    }
}

pub(super) fn qicut_finish_library_preview_seek() -> Result<(), String> {
    let Some(mut state) = qicut_lock_state() else {
        return Err("QiCut editor state is unavailable".to_owned());
    };
    let position_us = state
        .library_preview_position_us
        .min(state.library_preview_duration_us);
    let preview = state
        .library_preview
        .as_ref()
        .ok_or_else(|| "There is no active OpenFilm media preview".to_owned())?;
    preview.seek(position_us)?;
    state.library_preview_seeking = false;
    state.status = if state
        .library_preview_asset_id
        .as_deref()
        .is_some_and(|asset_id| asset_id.starts_with("local:"))
    {
        "Seeking local audio preview".to_owned()
    } else {
        "Seeking OpenFilm media preview".to_owned()
    };
    Ok(())
}

pub(super) fn qicut_stop_library_preview() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(preview) = state.library_preview.take() else {
        return false;
    };
    let title = preview.title.clone();
    let source = if preview.asset_id.starts_with("local:") {
        "local media"
    } else {
        "OpenFilm"
    };
    preview.stop();
    state.library_preview_paused = false;
    state.library_preview_seeking = false;
    state.status = format!("Stopped {source} preview: {title}");
    true
}

pub(super) fn qicut_library_preview_tick() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    let Some(preview) = state.library_preview.as_ref() else {
        return false;
    };
    let asset_id = preview.asset_id.clone();
    let is_local_preview = asset_id.starts_with("local:");
    let title = preview.title.clone();
    let position_us = preview.position_us();
    let duration_us = preview.duration_us();
    let paused = preview.is_paused();
    let updates = preview.drain_updates();
    let mut changed = false;
    if state.library_preview_asset_id.as_deref() == Some(asset_id.as_str())
        && !state.library_preview_seeking
        && state.library_preview_position_us != position_us
    {
        state.library_preview_position_us = position_us;
        changed = true;
    }
    if state.library_preview_paused != paused {
        state.library_preview_paused = paused;
        changed = true;
    }
    let mut completed = None;
    let mut cover_error = None;
    for update in updates {
        match update {
            QiCutLibraryPreviewUpdate::Cover(Ok(image)) => {
                if state.library_preview_asset_id.as_deref() == Some(asset_id.as_str()) {
                    state.library_preview_image = Some(image);
                    changed = true;
                }
            }
            QiCutLibraryPreviewUpdate::Cover(Err(error)) => {
                if state.library_preview_asset_id.as_deref() == Some(asset_id.as_str()) {
                    cover_error = Some(error);
                    changed = true;
                }
            }
            QiCutLibraryPreviewUpdate::Duration(duration_us) => {
                if state.library_preview_asset_id.as_deref() == Some(asset_id.as_str()) {
                    state.library_preview_duration_us = duration_us;
                    state.library_preview_has_transport = duration_us > 0
                        && (state.library_preview_is_audio || state.library_preview_is_animated);
                    changed = true;
                }
            }
            QiCutLibraryPreviewUpdate::Finished(result) => completed = Some(result),
        }
    }
    if let Some(result) = completed {
        let final_duration_us = state.library_preview_duration_us;
        state.library_preview.take();
        state.library_preview_paused = false;
        state.library_preview_seeking = false;
        if result.is_ok() {
            state.library_preview_position_us = final_duration_us;
        }
        state.status = match result {
            Ok(()) if is_local_preview && state.library_preview_is_audio => {
                format!("QiCut local audio preview finished: {title}")
            }
            Ok(()) if is_local_preview => cover_error.map_or_else(
                || format!("QiCut local media preview ready: {title}"),
                |error| format!("QiCut local media preview unavailable: {error}"),
            ),
            Ok(()) if duration_us > 0 => cover_error.map_or_else(
                || format!("OpenFilm media preview stopped: {title}"),
                |error| format!("OpenFilm media preview stopped; cover unavailable: {error}"),
            ),
            Ok(()) => cover_error.map_or_else(
                || format!("OpenFilm sticker preview ready: {title}"),
                |error| format!("OpenFilm sticker cover unavailable: {error}"),
            ),
            Err(error) => error,
        };
        changed = true;
    }
    changed
}

fn qicut_take_openfilm_library_asset(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    library_asset_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let item = qicut_openfilm_library_item(library_asset_id)
        .ok_or_else(|| "The selected OpenFilm library item no longer exists".to_owned())?;
    if item.animated {
        return qicut_take_openfilm_animated_sticker(store, project, sequence_id, &item);
    }
    let path = item
        .take_path
        .as_deref()
        .ok_or_else(|| "The selected OpenFilm library item has no media path".to_owned())?;
    let downloaded =
        qicut_fetch_openfilm_library_file(path, 64 << 20).map_err(|error| error.to_string())?;
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    let mut temporary = tempfile::Builder::new()
        .prefix("QiCut-OpenFilm-Library-")
        .suffix(&format!(".{extension}"))
        .tempfile()
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(&downloaded.bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let analysis = runtime
        .block_on(qicut_analyze_media_import(
            &QiCutMediaProbe::from_environment(),
            temporary.path(),
        ))
        .map_err(|error| error.to_string())?;
    let expected_kind = if item.category == "sticker" {
        QiCutAssetKind::Image
    } else {
        QiCutAssetKind::Audio
    };
    if analysis.kind != expected_kind {
        return Err(format!(
            "OpenFilm catalog expected {expected_kind:?}, downloaded media probes as {:?}",
            analysis.kind
        ));
    }
    if expected_kind == QiCutAssetKind::Image {
        let (width, height) = analysis
            .media_info
            .video_streams
            .first()
            .and_then(|stream| stream.width.zip(stream.height))
            .ok_or_else(|| "sticker PNG has no readable dimensions".to_owned())?;
        if width > 16_384 || height > 16_384 || u64::from(width) * u64::from(height) > 100_000_000 {
            return Err("sticker PNG exceeds QiCut's image dimension limits".to_owned());
        }
    }
    let stamp = qicut_timestamp();
    let asset_id = format!("openfilm_library_{stamp:x}");
    let duration_us = analysis.duration_us.unwrap_or(3_000_000).max(1);
    let display_name = item
        .names
        .get("zh-CN")
        .or_else(|| item.names.get("en"))
        .cloned()
        .unwrap_or_else(|| item.id.clone());
    store
        .import_media_file_with_provenance(
            temporary.path(),
            QiCutMediaImportRequest {
                media_dimensions: analysis
                    .media_info
                    .video_streams
                    .first()
                    .and_then(|stream| {
                        stream.width.zip(stream.height).map(|(width, height)| {
                            qicut_project::QiCutAssetDimensions { width, height }
                        })
                    }),
                media_probe: Some((&analysis.media_info).into()),
                asset_id: asset_id.clone(),
                kind: analysis.kind,
                duration_us: Some(duration_us),
                expected_revision: project.revision,
                operation_id: format!("desktop_openfilm_library_import_{stamp:x}"),
                provenance: Some(QiCutAssetProvenance {
                    source: format!("qicut://library/openfilm/{}", item.id),
                    license: Some(item.license.clone()),
                    attribution: (item.category == "sticker")
                        .then(|| "Microsoft Fluent Emoji (MIT License)".to_owned()),
                    generation: None,
                }),
            },
        )
        .map_err(|error| error.to_string())?;
    qicut_place_imported_media_on_timeline(
        store,
        sequence_id,
        &asset_id,
        analysis.kind,
        duration_us,
        stamp,
        display_name,
    )
}

fn qicut_take_openfilm_animated_sticker(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    item: &QiCutOpenFilmLibrarySearchResult,
) -> Result<QiCutUiOperationResult, String> {
    let rendered =
        qicut_render_openfilm_animated_sticker(&item.id, 30).map_err(|error| error.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let analysis = runtime
        .block_on(qicut_analyze_media_import(
            &QiCutMediaProbe::from_environment(),
            &rendered.path,
        ))
        .map_err(|error| error.to_string())?;
    if analysis.kind != QiCutAssetKind::Video {
        return Err("rendered animated sticker did not probe as video".to_owned());
    }
    let stamp = qicut_timestamp();
    let asset_id = format!("openfilm_animated_sticker_{stamp:x}");
    let duration_us = analysis.duration_us.unwrap_or(rendered.duration_us);
    let display_name = item
        .names
        .get("zh-CN")
        .or_else(|| item.names.get("en"))
        .cloned()
        .unwrap_or_else(|| item.id.clone());
    store
        .import_media_file_with_provenance(
            &rendered.path,
            QiCutMediaImportRequest {
                media_dimensions: analysis
                    .media_info
                    .video_streams
                    .first()
                    .and_then(|stream| {
                        stream.width.zip(stream.height).map(|(width, height)| {
                            qicut_project::QiCutAssetDimensions { width, height }
                        })
                    }),
                media_probe: Some((&analysis.media_info).into()),
                asset_id: asset_id.clone(),
                kind: QiCutAssetKind::Video,
                duration_us: Some(duration_us),
                expected_revision: project.revision,
                operation_id: format!("desktop_animated_sticker_{stamp:x}"),
                provenance: Some(QiCutAssetProvenance {
                    source: format!("qicut://library/openfilm/{}", item.id),
                    license: Some(item.license.clone()),
                    attribution: Some("OpenFilm animated sticker library".to_owned()),
                    generation: None,
                }),
            },
        )
        .map_err(|error| error.to_string())?;
    qicut_place_imported_media_on_timeline(
        store,
        sequence_id,
        &asset_id,
        QiCutAssetKind::Video,
        duration_us,
        stamp,
        display_name,
    )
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
                media_dimensions: None,
                media_probe: None,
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
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt")
        })
    {
        return qicut_import_subtitles(store, initial_project, sequence_id, path);
    }
    Err("Single-file media import must use the atomic batch placement path".to_owned())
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
        link_group_id: None,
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
        motion_presets: Vec::new(),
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
                magnet: false,
                linkage: true,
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

fn qicut_import_subtitles(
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
        return Err("Subtitle files are limited to 1 MiB".to_owned());
    }
    let mut document = qicut_parse_subtitle_document(&contents)?;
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
                || "subtitle file".to_owned(),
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
    qicut_clear_timeline_skim_preview();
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

pub(super) fn qicut_spawn_freeze_frame(
    hwnd: HWND,
    mode: QiCutFreezeFrameMode,
) -> Result<(), String> {
    qicut_stop_playback();
    let (store, project, sequence_id) = qicut_operation_context()?;
    let (clip_id, playhead_us) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let clip_id = state
            .selected_clip_id
            .clone()
            .ok_or_else(|| "Select one video clip before creating a freeze frame".to_owned())?;
        (clip_id, state.playhead_us)
    };
    qicut_mark_busy("Rendering freeze frame…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result =
            qicut_create_freeze_frame(&store, &project, &sequence_id, &clip_id, playhead_us, mode);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

/// Toggle asynchronous native audio and continuous video playback in the preview panel.
pub(super) fn qicut_toggle_playback() -> Result<bool, String> {
    qicut_clear_timeline_skim_preview();
    qicut_clear_color_style_hover_preview();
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

pub(super) fn qicut_sequence_duration_us(sequence: &QiCutSequence) -> u64 {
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
                    rendered_at_us: Some(next_frame.presentation_time_us),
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
    let (preview, _) = qicut_render_preview_frame(
        store,
        project,
        sequence_id,
        time_us,
        "exports/qicut-desktop-preview.png",
    )?;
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

fn qicut_render_preview_frame(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    time_us: u64,
    output_relative_path: &str,
) -> Result<(QiCutPreviewFrame, PathBuf), String> {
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
            output_relative_path,
            true,
        ))
        .map_err(|error| error.to_string())?;
    let path = store
        .resolve_export_path(&result.output_relative_path)
        .map_err(|error| error.to_string())?;
    let preview = qicut_load_preview(&path, Some(time_us))?;
    Ok((preview, path))
}

fn qicut_render_color_style_preview_frame(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    time_us: u64,
    output_relative_path: &str,
) -> Result<QiCutPreviewFrame, String> {
    let result =
        qicut_render_preview_frame(store, project, sequence_id, time_us, output_relative_path);
    let output_path = store
        .resolve_export_path(output_relative_path)
        .map_err(|error| error.to_string())?;
    let cleanup = std::fs::remove_file(output_path);
    match result {
        Ok((preview, _)) => {
            cleanup.map_err(|error| {
                format!("Could not remove temporary color style preview frame: {error}")
            })?;
            Ok(preview)
        }
        Err(error) => {
            let _ = cleanup;
            Err(error)
        }
    }
}
fn qicut_render_timeline_skim_frame(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    time_us: u64,
    output_relative_path: &str,
) -> Result<QiCutPreviewFrame, String> {
    let result =
        qicut_render_preview_frame(store, project, sequence_id, time_us, output_relative_path);
    let output_path = store
        .resolve_export_path(output_relative_path)
        .map_err(|error| error.to_string())?;
    let cleanup = std::fs::remove_file(output_path);
    match result {
        Ok((preview, _)) => {
            cleanup.map_err(|error| {
                format!("Could not remove temporary timeline skim frame: {error}")
            })?;
            Ok(preview)
        }
        Err(error) => {
            let _ = cleanup;
            Err(error)
        }
    }
}

pub(super) fn qicut_render_still_moment_strip(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    times_us: &[u64],
) -> Result<Vec<(u64, QiCutPreviewFrame)>, String> {
    if times_us.is_empty() {
        return Ok(Vec::new());
    }
    let output_name = format!("qicut-still-filmstrip-{:x}", qicut_timestamp());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(
            QiCutRenderEngine::from_environment().export_sequence_stills(
                store,
                project,
                sequence_id,
                &output_name,
                QiCutStillBatchExportOptions {
                    at_us: times_us.to_vec(),
                    short_edge: Some(96.0),
                    format: QiCutStillFormat::Png,
                    delivery: QiCutStillSetDelivery::Files,
                    ..QiCutStillBatchExportOptions::default()
                },
            ),
        )
        .map_err(|error| error.to_string())?;

    let mut frames = Vec::with_capacity(result.at_us.len());
    let mut first_error = None;
    for (time_us, relative_path) in result.at_us.into_iter().zip(result.output_relative_paths) {
        let decoded = store
            .resolve_export_path(&relative_path)
            .map_err(|error| error.to_string())
            .and_then(|path| {
                let frame = qicut_load_preview(&path, Some(time_us));
                let cleanup = std::fs::remove_file(&path);
                match (frame, cleanup) {
                    (Ok(frame), Ok(())) => Ok(frame),
                    (Err(error), _) => Err(error),
                    (Ok(_), Err(error)) => Err(format!(
                        "Could not clean up temporary filmstrip frame: {error}"
                    )),
                }
            });
        match decoded {
            Ok(frame) => frames.push((time_us, frame)),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if let Some(error) = first_error {
        Err(error)
    } else {
        Ok(frames)
    }
}

pub(super) fn qicut_render_still_moment_preview(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    time_us: u64,
) -> Result<QiCutPreviewFrame, String> {
    let output = format!(
        "exports/qicut-still-moment-preview-{:x}.png",
        qicut_timestamp()
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(QiCutRenderEngine::from_environment().export_sequence_still(
            store,
            project,
            sequence_id,
            &output,
            false,
            QiCutStillExportOptions {
                at_us: Some(time_us),
                short_edge: Some(256.0),
                ..QiCutStillExportOptions::default()
            },
        ))
        .map_err(|error| error.to_string())?;
    let path = store
        .resolve_export_path(&result.output_relative_path)
        .map_err(|error| error.to_string())?;
    let preview = qicut_load_preview(&path, Some(time_us));
    let cleanup = std::fs::remove_file(&path);
    if let Err(error) = cleanup
        && preview.is_ok()
    {
        return Err(format!(
            "Could not clean up temporary still preview: {error}"
        ));
    }
    preview
}

struct QiCutFreezeFrameRenderFile {
    path: PathBuf,
}

impl Drop for QiCutFreezeFrameRenderFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn qicut_create_freeze_frame(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    clip_id: &str,
    playhead_us: u64,
    mode: QiCutFreezeFrameMode,
) -> Result<QiCutUiOperationResult, String> {
    const FREEZE_DURATION_US: u64 = 3_000_000;
    const MAX_FREEZE_FRAME_BYTES: u64 = 64 * 1024 * 1024;

    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (track, clip) = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .map(|clip| (track, clip))
        })
        .ok_or_else(|| "The selected clip no longer exists in this sequence".to_owned())?;
    if !clip.enabled
        || !track.enabled
        || track.locked
        || !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
    {
        return Err(
            "Freeze frame requires an enabled clip on an unlocked video or overlay track"
                .to_owned(),
        );
    }
    let QiCutClipSource::Asset {
        asset_id: source_asset_id,
    } = &clip.source
    else {
        return Err("Freeze frame requires a registered video asset clip".to_owned());
    };
    let source_asset = project
        .assets
        .iter()
        .find(|asset| asset.id == *source_asset_id && asset.kind == QiCutAssetKind::Video)
        .ok_or_else(|| "Freeze frame requires a registered video asset clip".to_owned())?;
    let clip_duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "The selected clip has an invalid timeline duration".to_owned())?;
    let clip_end_us = clip
        .start_us
        .checked_add(clip_duration_us)
        .ok_or_else(|| "The selected clip timeline range overflows".to_owned())?;
    let timeline_offset_us = playhead_us
        .checked_sub(clip.start_us)
        .filter(|_| playhead_us < clip_end_us)
        .ok_or_else(|| "Move the playhead inside the selected video clip".to_owned())?;
    let source_offset = (u128::from(timeline_offset_us) * u128::from(clip.playback_rate.numerator))
        .div_ceil(u128::from(clip.playback_rate.denominator));
    let source_time_us = u64::try_from(source_offset)
        .ok()
        .and_then(|offset| clip.source_in_us.checked_add(offset))
        .filter(|time| *time < clip.source_out_us)
        .ok_or_else(|| {
            "The playhead cannot be mapped into the selected clip's source range".to_owned()
        })?;
    if source_asset
        .duration_us
        .is_some_and(|duration| source_time_us >= duration)
    {
        return Err("The mapped freeze frame is outside the registered video duration".to_owned());
    }
    let isolated_project =
        qicut_isolate_visual_clip_project(project, sequence_id, &track.id, clip_id)
            .ok_or_else(|| "The selected clip could not be isolated for rendering".to_owned())?;
    let token = qicut_desktop_ipc_token()?;
    let frame_relative_path = format!("exports/QiCut-FreezeFrame-{token}.png");
    let frame_path = store
        .resolve_export_path(&frame_relative_path)
        .map_err(|error| error.to_string())?;
    if frame_path.exists() {
        return Err("A QiCut freeze-frame render path unexpectedly already exists".to_owned());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime
        .block_on(
            QiCutRenderEngine::from_environment().render_transparent_frame(
                store,
                &isolated_project,
                sequence_id,
                timeline_offset_us,
                &frame_relative_path,
                false,
            ),
        )
        .map_err(|error| format!("Freeze-frame rendering failed: {error}"))?;
    let _render_file = QiCutFreezeFrameRenderFile {
        path: frame_path.clone(),
    };
    let metadata = std::fs::symlink_metadata(&frame_path)
        .map_err(|error| format!("QiCut did not create the freeze-frame PNG: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("QiCut freeze-frame output must be a regular local file".to_owned());
    }
    if metadata.len() == 0 || metadata.len() > MAX_FREEZE_FRAME_BYTES {
        return Err(format!(
            "Freeze-frame PNG must contain 1-{MAX_FREEZE_FRAME_BYTES} bytes"
        ));
    }
    let probe = QiCutMediaProbe::from_environment();
    let analysis = runtime
        .block_on(qicut_analyze_media_import(&probe, &frame_path))
        .map_err(|error| format!("Could not validate freeze-frame PNG: {error}"))?;
    if analysis.kind != QiCutAssetKind::Image {
        return Err("QiCut freeze-frame render was not recognized as an image".to_owned());
    }
    let (width, height) = analysis
        .media_info
        .video_streams
        .first()
        .and_then(|stream| stream.width.zip(stream.height))
        .ok_or_else(|| "Freeze-frame PNG has no readable dimensions".to_owned())?;
    if width > 16_384 || height > 16_384 || u64::from(width) * u64::from(height) > 100_000_000 {
        return Err("Freeze-frame PNG exceeds QiCut's image dimension limits".to_owned());
    }

    let token = qicut_desktop_ipc_token()?;
    let asset_id = format!("freeze_frame_asset_{token}");
    let freeze_clip_id = format!("freeze_frame_{token}");
    let mut provenance_parameters = BTreeMap::new();
    provenance_parameters.insert("source_asset_id".to_owned(), source_asset_id.clone());
    provenance_parameters.insert("source_time_us".to_owned(), source_time_us.to_string());
    provenance_parameters.insert("playhead_us".to_owned(), playhead_us.to_string());
    provenance_parameters.insert(
        "timeline_offset_us".to_owned(),
        timeline_offset_us.to_string(),
    );
    provenance_parameters.insert("duration_us".to_owned(), FREEZE_DURATION_US.to_string());
    provenance_parameters.insert(
        "mode".to_owned(),
        match mode {
            QiCutFreezeFrameMode::Insert => "insert",
            QiCutFreezeFrameMode::Overwrite => "overwrite",
        }
        .to_owned(),
    );
    provenance_parameters.insert("rendered_visual".to_owned(), "true".to_owned());
    let import_request = QiCutMediaImportRequest {
        media_dimensions: Some(qicut_project::QiCutAssetDimensions { width, height }),
        media_probe: None,
        asset_id,
        kind: QiCutAssetKind::Image,
        duration_us: None,
        expected_revision: project.revision,
        operation_id: format!("desktop_freeze_frame_{token}"),
        provenance: Some(QiCutAssetProvenance {
            source: "qicut.freeze_frame".to_owned(),
            license: None,
            attribution: None,
            generation: Some(QiCutAssetGeneration {
                provider: "QiCut shared timeline render graph".to_owned(),
                model: None,
                prompt: None,
                parameters: provenance_parameters,
            }),
        }),
    };
    let freeze_request = QiCutFreezeFrameRequest {
        sequence_id: sequence_id.to_owned(),
        track_id: track.id.clone(),
        source_clip_id: clip_id.to_owned(),
        freeze_clip_id: freeze_clip_id.clone(),
        playhead_us,
        duration_us: FREEZE_DURATION_US,
        mode,
        baked_visual: true,
    };
    store
        .import_media_file_with_freeze_frame(&frame_path, import_request, freeze_request)
        .map_err(|error| error.to_string())?;
    let updated_project = store.snapshot().map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Created {} freeze frame at {:.3} seconds ({width}×{height})",
            match mode {
                QiCutFreezeFrameMode::Insert => "inserted",
                QiCutFreezeFrameMode::Overwrite => "overwritten",
            },
            playhead_us as f64 / 1_000_000.0
        ),
        project: Some(updated_project),
        selected_track_id: Some(track.id.clone()),
        selected_clip_id: Some(freeze_clip_id),
        playhead_us: Some(playhead_us),
        preview: None,
    })
}

#[derive(Clone, Debug)]
pub(super) struct QiCutVideoExportDialogContext {
    pub short_edges: Vec<u32>,
    pub ranges: Vec<QiCutVideoExportRange>,
}

pub(super) fn qicut_video_export_dialog_context() -> Result<QiCutVideoExportDialogContext, String> {
    let (_, project, sequence_id) = qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected QiCut sequence is unavailable".to_owned())?;
    let source_short_edge = sequence.width.min(sequence.height).max(1);
    let short_edges = [480, 720, 1080, 1440, 2160]
        .into_iter()
        .filter(|target| {
            let scale = f64::from(*target) / f64::from(source_short_edge);
            (0.1..=8.0).contains(&scale)
        })
        .collect::<Vec<_>>();
    let mut ranges = vec![QiCutVideoExportRange::FullSequence];
    if let Some(clip_id) = qicut_lock_state().and_then(|state| state.selected_clip_id.clone())
        && sequence
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| {
                clip.id == clip_id
                    && clip
                        .timeline_duration_us()
                        .is_some_and(|duration| clip.start_us.checked_add(duration).is_some())
            })
    {
        ranges.push(QiCutVideoExportRange::SelectedClip);
    }
    if qicut_marked_timeline_range().is_some_and(|range| {
        range.start_us < range.end_us && range.end_us <= qicut_sequence_duration_us(sequence)
    }) {
        ranges.push(QiCutVideoExportRange::MarkedRange);
    }
    Ok(QiCutVideoExportDialogContext {
        short_edges,
        ranges,
    })
}

pub(super) fn qicut_spawn_configured_video_export(
    hwnd: HWND,
    configuration: QiCutVideoExportConfiguration,
) -> Result<(), String> {
    let context = qicut_video_export_dialog_context()?;
    if configuration
        .short_edge
        .is_some_and(|short_edge| !context.short_edges.contains(&short_edge))
    {
        return Err("The selected output resolution is unavailable for this sequence".to_owned());
    }
    if !context.ranges.contains(&configuration.range) {
        return Err("The selected video export range is no longer available".to_owned());
    }
    if configuration
        .motion_blur_samples
        .is_some_and(|samples| !matches!(samples, 4 | 8 | 16 | 32 | 64))
    {
        return Err("Choose a supported motion blur sample count".to_owned());
    }
    if configuration
        .loudness_lufs
        .is_some_and(|target| ![-14.0, -16.0, -23.0].contains(&target))
    {
        return Err("Choose a supported delivery loudness target".to_owned());
    }

    let (store, mut project, sequence_id) = qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected QiCut sequence is unavailable".to_owned())?;
    let mut render_options = QiCutRenderOptions {
        alpha: matches!(
            configuration.video_codec,
            QiCutVideoExportCodec::Vp9
                | QiCutVideoExportCodec::Prores4444
                | QiCutVideoExportCodec::Png
        ),
        motion_blur: configuration.motion_blur_samples.is_some(),
        samples: configuration.motion_blur_samples,
        shutter: configuration.motion_blur_samples.map(|_| 0.5),
        loudness_lufs: configuration.loudness_lufs,
        video_codec: match configuration.video_codec {
            QiCutVideoExportCodec::H264 => qicut_render::QiCutRenderVideoCodec::H264,
            QiCutVideoExportCodec::H265 => qicut_render::QiCutRenderVideoCodec::H265,
            QiCutVideoExportCodec::Vp9 => qicut_render::QiCutRenderVideoCodec::Vp9,
            QiCutVideoExportCodec::Png => qicut_render::QiCutRenderVideoCodec::Png,
            QiCutVideoExportCodec::Prores422Hq => qicut_render::QiCutRenderVideoCodec::Prores422Hq,
            QiCutVideoExportCodec::Prores4444 => qicut_render::QiCutRenderVideoCodec::Prores4444,
        },
        quality: configuration.quality.map(|quality| match quality {
            QiCutVideoExportQuality::Standard => QiCutRenderQuality::Standard,
            QiCutVideoExportQuality::High => QiCutRenderQuality::High,
            QiCutVideoExportQuality::Master => QiCutRenderQuality::Master,
        }),
        bitrate: configuration.bitrate_bps,
        include_audio: Some(configuration.include_audio),
        ..QiCutRenderOptions::default()
    };
    render_options.scale = configuration.short_edge.map(|short_edge| {
        f64::from(short_edge) / f64::from(sequence.width.min(sequence.height).max(1))
    });
    match configuration.range {
        QiCutVideoExportRange::FullSequence => {}
        QiCutVideoExportRange::SelectedClip => {
            let clip_id = qicut_lock_state()
                .and_then(|state| state.selected_clip_id.clone())
                .ok_or_else(|| "Select one timeline clip before exporting its range".to_owned())?;
            let clip = sequence
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
                .ok_or_else(|| "The selected clip is no longer in this sequence".to_owned())?;
            let duration = clip
                .timeline_duration_us()
                .ok_or_else(|| "The selected clip has an invalid duration".to_owned())?;
            let end = clip.start_us.checked_add(duration).ok_or_else(|| {
                "The selected clip end exceeds the supported time range".to_owned()
            })?;
            render_options.from_us = Some(clip.start_us);
            render_options.to_us = Some(end);
        }
        QiCutVideoExportRange::MarkedRange => {
            let range = qicut_marked_timeline_range()
                .ok_or_else(|| "Mark a timeline range before exporting it".to_owned())?;
            let duration = qicut_sequence_duration_us(sequence);
            if range.start_us >= range.end_us || range.end_us > duration {
                return Err("The marked range is outside the selected sequence".to_owned());
            }
            render_options.from_us = Some(range.start_us);
            render_options.to_us = Some(range.end_us);
        }
    }
    if !configuration.burn_captions {
        for track in &mut sequence.tracks {
            if track.kind == QiCutTrackKind::Captions {
                track.enabled = false;
            }
        }
    }
    qicut_spawn_export_with_context(hwnd, store, project, sequence_id, render_options)
}

pub(super) fn qicut_spawn_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_export_mode(hwnd, QiCutRenderOptions::default())
}

pub(super) fn qicut_spawn_project_package_export(
    hwnd: HWND,
    package_path: PathBuf,
) -> Result<(), String> {
    let (store, _, _) = qicut_operation_context()?;
    qicut_mark_busy("Collecting project media and writing QiCut package…")?;
    let hwnd_token = hwnd as usize;
    let worker = thread::Builder::new()
        .name("qicut-project-package-export".to_owned())
        .spawn(move || {
            let result = store
                .export_project_package(&package_path)
                .map(|report| QiCutUiOperationResult {
                    status: format!(
                        "Exported QiCut package: {} file(s), {} bytes ({})",
                        report.file_count, report.total_bytes, report.package_path
                    ),
                    project: None,
                    selected_track_id: None,
                    selected_clip_id: None,
                    playhead_us: None,
                    preview: None,
                })
                .map_err(|error| error.to_string());
            qicut_finish_operation(hwnd_token as HWND, result);
        });
    if let Err(error) = worker {
        qicut_finish_operation(
            hwnd,
            Err(format!(
                "Could not start the QiCut package exporter: {error}"
            )),
        );
        return Err(format!(
            "Could not start the QiCut package exporter: {error}"
        ));
    }
    Ok(())
}

pub(super) fn qicut_spawn_project_package_import(
    hwnd: HWND,
    package_path: PathBuf,
) -> Result<(), String> {
    let package_parent = package_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let destination = package_parent.join(format!("QiCut-Imported-{:x}", qicut_timestamp()));
    qicut_mark_busy("Verifying QiCut package and importing project…")?;
    let hwnd_token = hwnd as usize;
    let worker = thread::Builder::new()
        .name("qicut-project-package-import".to_owned())
        .spawn(move || {
            let result = QiCutProjectStore::import_project_package(&package_path, &destination)
                .map_err(|error| error.to_string())
                .and_then(|report| {
                    let mut next_state = qicut_open_project_state(report.manifest_path.clone())
                        .map_err(|error| {
                            format!(
                                "Package imported to {}, but QiCut could not open it: {error}",
                                report.destination_directory.display()
                            )
                        })?;
                    let project_name = next_state
                        .project
                        .as_ref()
                        .map_or("QiCut project", |project| project.name.as_str())
                        .to_owned();
                    next_state.status = format!(
                        "Imported and opened {project_name} ({} files, {} bytes)",
                        report.file_count, report.total_bytes
                    );
                    let mutex = QICUT_STATE
                        .get()
                        .ok_or_else(|| "QiCut editor state is not initialized".to_owned())?;
                    let mut state = mutex
                        .lock()
                        .map_err(|_| "QiCut editor state is unavailable".to_owned())?;
                    qicut_stop_playback_locked(&mut state);
                    *state = next_state;
                    Ok(())
                });
            if let Err(error) = result {
                qicut_finish_operation(hwnd_token as HWND, Err(error));
            } else {
                unsafe {
                    PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0);
                    InvalidateRect(hwnd_token as HWND, std::ptr::null(), 0);
                }
            }
        });
    if let Err(error) = worker {
        qicut_finish_operation(
            hwnd,
            Err(format!(
                "Could not start the QiCut package importer: {error}"
            )),
        );
        return Err(format!(
            "Could not start the QiCut package importer: {error}"
        ));
    }
    Ok(())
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

pub(super) fn qicut_spawn_gif_export(hwnd: HWND) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy("Exporting animated GIF (640 px, 15 fps)…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_gif(&store, &project, &sequence_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_still_export(hwnd: HWND) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy("Exporting sequence midpoint poster as PNG…")?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_still(&store, &project, &sequence_id);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_stills_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_stills_export_with_delivery(hwnd, QiCutStillSetDelivery::Zip)
}

pub(super) fn qicut_spawn_stills_pdf_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_stills_export_with_delivery(hwnd, QiCutStillSetDelivery::Pdf)
}

pub(super) fn qicut_spawn_stills_pptx_export(hwnd: HWND) -> Result<(), String> {
    qicut_spawn_stills_export_with_delivery(hwnd, QiCutStillSetDelivery::Pptx)
}

fn qicut_spawn_stills_export_with_delivery(
    hwnd: HWND,
    delivery: QiCutStillSetDelivery,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let delivery_name = match delivery {
        QiCutStillSetDelivery::Zip => "ZIP archive",
        QiCutStillSetDelivery::Files => "numbered image files",
        QiCutStillSetDelivery::Pdf => "PDF pages",
        QiCutStillSetDelivery::Pptx => "PowerPoint slides",
    };
    qicut_mark_busy(&format!("Exporting scene stills as {delivery_name}…"))?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_stills(&store, &project, &sequence_id, delivery);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_audio_export(
    hwnd: HWND,
    format: QiCutAudioExportFormat,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let format_name = match format {
        QiCutAudioExportFormat::Wav => "WAV",
        QiCutAudioExportFormat::M4a => "M4A",
        QiCutAudioExportFormat::Mp3 => "MP3",
    };
    qicut_mark_busy(&format!("Exporting sequence audio as {format_name}…"))?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_audio(&store, &project, &sequence_id, format);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_audio_stems_export(
    hwnd: HWND,
    grouping: QiCutAudioStemGrouping,
) -> Result<(), String> {
    let (store, project, sequence_id) = qicut_operation_context()?;
    let status = match grouping {
        QiCutAudioStemGrouping::Role => {
            "Exporting OpenFilm voice, music, SFX, and footage stems as WAV…"
        }
        QiCutAudioStemGrouping::Track => "Exporting one WAV stem per audible timeline track…",
    };
    qicut_mark_busy(status)?;
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        let result = qicut_export_audio_stems(&store, &project, &sequence_id, grouping);
        qicut_finish_operation(hwnd_token as HWND, result);
    });
    Ok(())
}

pub(super) fn qicut_spawn_edl_export(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    if path
        .extension()
        .is_none_or(|extension| !extension.eq_ignore_ascii_case("edl"))
    {
        return Err("Choose a .edl filename for the CMX 3600 export".to_owned());
    }
    let (_, project, sequence_id) = qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected QiCut sequence is unavailable".to_owned())?;
    let track_id = qicut_lock_state()
        .and_then(|state| state.selected_track_id.clone())
        .filter(|track_id| sequence.tracks.iter().any(|track| &track.id == track_id))
        .or_else(|| sequence.tracks.first().map(|track| track.id.clone()))
        .ok_or_else(|| "The selected QiCut sequence has no timeline tracks".to_owned())?;
    let track_name = sequence
        .tracks
        .iter()
        .find(|track| track.id == track_id)
        .map(|track| track.name.clone())
        .unwrap_or_else(|| track_id.clone());
    qicut_mark_busy(&format!("Exporting '{track_name}' as CMX 3600 EDL…"))?;

    let hwnd_token = hwnd as usize;
    let worker = thread::Builder::new()
        .name("qicut-edl-export".to_owned())
        .spawn(move || {
            let result = qicut_export_edl(&project, &sequence_id, &track_id, &path, &track_name);
            qicut_finish_operation(hwnd_token as HWND, result);
        });
    if let Err(error) = worker {
        qicut_finish_operation(
            hwnd,
            Err(format!("Could not start the QiCut EDL exporter: {error}")),
        );
    }
    Ok(())
}

fn qicut_export_edl(
    project: &QiCutProject,
    sequence_id: &str,
    track_id: &str,
    path: &Path,
    track_name: &str,
) -> Result<QiCutUiOperationResult, String> {
    let export = qicut_nle_interchange::qicut_render_cmx3600_edl(project, sequence_id, track_id)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".QiCut-edl-")
        .tempfile_in(parent)
        .map_err(|error| format!("Could not create a temporary EDL beside the target: {error}"))?;
    temporary
        .write_all(export.text.as_bytes())
        .map_err(|error| format!("Could not write the CMX 3600 EDL: {error}"))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| format!("Could not flush the CMX 3600 EDL: {error}"))?;
    temporary
        .persist(path)
        .map_err(|error| format!("Could not save the CMX 3600 EDL: {}", error.error))?;

    let mut status = format!(
        "Exported {} CMX 3600 EDL event(s) for track '{}' to {}",
        export.event_count,
        track_name,
        path.display()
    );
    if !export.diagnostics.is_empty() {
        status.push_str(&format!(
            "; {} compatibility note(s): {}",
            export.diagnostics.len(),
            export
                .diagnostics
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        ));
        if export.diagnostics.len() > 2 {
            status.push_str(&format!(" (+{} more)", export.diagnostics.len() - 2));
        }
    }
    Ok(QiCutUiOperationResult {
        status,
        project: None,
        selected_track_id: Some(track_id.to_owned()),
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

pub(super) fn qicut_spawn_edl_bundle_export(hwnd: HWND, path: PathBuf) -> Result<(), String> {
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Choose a valid filename for the QiCut multitrack EDL bundle".to_owned())?;
    if !filename.to_ascii_lowercase().ends_with(".qicut-edl.zip") {
        return Err("Choose a .qicut-edl.zip filename for the multitrack EDL bundle".to_owned());
    }
    let (_, project, sequence_id) = qicut_operation_context()?;
    qicut_mark_busy("Exporting the complete sequence as a multitrack EDL ZIP…")?;

    let hwnd_token = hwnd as usize;
    let worker = thread::Builder::new()
        .name("qicut-edl-bundle-export".to_owned())
        .spawn(move || {
            let result = qicut_export_edl_bundle(&project, &sequence_id, &path);
            qicut_finish_operation(hwnd_token as HWND, result);
        });
    if let Err(error) = worker {
        qicut_finish_operation(
            hwnd,
            Err(format!(
                "Could not start the QiCut EDL bundle exporter: {error}"
            )),
        );
    }
    Ok(())
}

fn qicut_export_edl_bundle(
    project: &QiCutProject,
    sequence_id: &str,
    path: &Path,
) -> Result<QiCutUiOperationResult, String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".QiCut-edl-bundle-")
        .tempfile_in(parent)
        .map_err(|error| {
            format!("Could not create a temporary bundle beside the target: {error}")
        })?;
    let summary = qicut_nle_interchange::qicut_write_cmx3600_edl_bundle(
        project,
        sequence_id,
        temporary.as_file_mut(),
    )?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| format!("Could not flush the QiCut EDL bundle: {error}"))?;
    temporary
        .persist(path)
        .map_err(|error| format!("Could not save the QiCut EDL bundle: {}", error.error))?;

    let mut status = format!(
        "Exported {} CMX 3600 track(s), {} caption track(s), and {} event(s) to {}",
        summary.edl_track_count,
        summary.caption_track_count,
        summary.event_count,
        path.display()
    );
    if summary.diagnostic_count > 0 {
        status.push_str(&format!(
            "; {} compatibility note(s) across the sequence",
            summary.diagnostic_count
        ));
        if summary.diagnostics_truncated {
            status.push_str(" (some per-track notes were capped)");
        }
    }
    Ok(QiCutUiOperationResult {
        status,
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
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
        "Exporting transparent video to QuickTime MOV…"
    } else if render_options.four_k {
        "Exporting 4K video with the selected codec…"
    } else if render_options.motion_blur {
        "Exporting motion-blurred video with the selected codec…"
    } else if render_options.from_us.is_some() {
        "Exporting the selected timeline range…"
    } else if render_options.loudness_lufs.is_some() {
        "Measuring and normalizing audio to the selected loudness target…"
    } else {
        "Exporting video with the selected codec…"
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
    let extension = render_options
        .video_codec
        .output_extension(render_options.alpha);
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

fn qicut_export_gif(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let output = format!("exports/qicut-animation-{:x}.gif", qicut_timestamp());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(QiCutRenderEngine::from_environment().export_sequence_gif(
            store,
            project,
            sequence_id,
            &output,
            false,
            QiCutGifExportOptions::default(),
        ))
        .map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Exported animated GIF {} ({}×{}, {} fps, infinite loop)",
            result.output_relative_path, result.width, result.height, result.fps
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_export_still(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
) -> Result<QiCutUiOperationResult, String> {
    let output = format!("exports/qicut-poster-{:x}.png", qicut_timestamp());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(QiCutRenderEngine::from_environment().export_sequence_still(
            store,
            project,
            sequence_id,
            &output,
            false,
            QiCutStillExportOptions::default(),
        ))
        .map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Exported {} poster PNG at {:.3}s ({}×{})",
            result.output_relative_path,
            result.at_us as f64 / 1_000_000.0,
            result.width,
            result.height
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_export_stills(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    delivery: QiCutStillSetDelivery,
) -> Result<QiCutUiOperationResult, String> {
    let output_name = format!("qicut-scenes-{:x}", qicut_timestamp());
    let saved_moments = QiCutStillMomentStore::for_current_user()
        .and_then(|store| store.get(&project.project_id, sequence_id))
        .map_err(|error| format!("Could not read saved QiCut still moments: {error}"))?
        .map_or_else(Vec::new, |selection| selection.at_us);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(
            QiCutRenderEngine::from_environment().export_sequence_stills(
                store,
                project,
                sequence_id,
                &output_name,
                QiCutStillBatchExportOptions {
                    at_us: saved_moments,
                    delivery,
                    ..QiCutStillBatchExportOptions::default()
                },
            ),
        )
        .map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Exported {} still frames to {} ({}×{})",
            result.at_us.len(),
            result.output_relative_paths.join(", "),
            result.width,
            result.height
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_export_audio(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    format: QiCutAudioExportFormat,
) -> Result<QiCutUiOperationResult, String> {
    let extension = match format {
        QiCutAudioExportFormat::Wav => "wav",
        QiCutAudioExportFormat::M4a => "m4a",
        QiCutAudioExportFormat::Mp3 => "mp3",
    };
    let output = format!(
        "exports/qicut-audio-mix-{:x}.{extension}",
        qicut_timestamp()
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(QiCutRenderEngine::from_environment().export_sequence_audio(
            store,
            project,
            sequence_id,
            &output,
            false,
            QiCutAudioExportOptions::default(),
        ))
        .map_err(|error| error.to_string())?;
    Ok(QiCutUiOperationResult {
        status: format!(
            "Exported {} mixed sequence audio ({}, {} Hz, {} channels)",
            result.output_relative_path,
            extension.to_ascii_uppercase(),
            result.sample_rate_hz,
            result.channels
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_export_audio_stems(
    store: &QiCutProjectStore,
    project: &QiCutProject,
    sequence_id: &str,
    grouping: QiCutAudioStemGrouping,
) -> Result<QiCutUiOperationResult, String> {
    let output_base_name = format!("qicut-audio-stems-{:x}.wav", qicut_timestamp());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let result = runtime
        .block_on(
            QiCutRenderEngine::from_environment().export_sequence_audio_stems_grouped(
                store,
                project,
                sequence_id,
                &output_base_name,
                QiCutAudioStemExportOptions {
                    from_us: None,
                    to_us: None,
                    grouping,
                },
            ),
        )
        .map_err(|error| error.to_string())?;
    let labels = result
        .files
        .iter()
        .take(6)
        .map(|file| {
            let group_name = file.role.map_or_else(
                || file.track_name.as_deref().unwrap_or("track").to_owned(),
                |role| format!("{role:?}").to_ascii_lowercase(),
            );
            format!("{group_name} ({})", file.output_relative_path)
        })
        .collect::<Vec<_>>();
    let additional_files = result.files.len().saturating_sub(labels.len());
    let grouping_label = match grouping {
        QiCutAudioStemGrouping::Role => "OpenFilm role",
        QiCutAudioStemGrouping::Track => "per-track",
    };
    let additional_label = if additional_files == 0 {
        String::new()
    } else {
        format!("; and {additional_files} more")
    };
    Ok(QiCutUiOperationResult {
        status: format!(
            "Exported {} {grouping_label} audio stem(s): {}{additional_label}",
            result.files.len(),
            labels.join(", "),
        ),
        project: None,
        selected_track_id: None,
        selected_clip_id: None,
        playhead_us: None,
        preview: None,
    })
}

fn qicut_load_preview(
    path: &Path,
    rendered_at_us: Option<u64>,
) -> Result<QiCutPreviewFrame, String> {
    let image = image::ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .decode()
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let mut bgra_pixels = image.into_raw();
    for pixel in bgra_pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
        rendered_at_us,
    })
}

fn qicut_load_thumbnail_preview(path: &Path) -> Result<QiCutPreviewFrame, String> {
    let mut reader = image::ImageReader::open(path)
        .map_err(|error| error.to_string())?
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(QICUT_MEDIA_THUMBNAIL_WIDTH);
    limits.max_image_height = Some(QICUT_MEDIA_THUMBNAIL_HEIGHT);
    limits.max_alloc =
        Some(u64::from(QICUT_MEDIA_THUMBNAIL_WIDTH) * u64::from(QICUT_MEDIA_THUMBNAIL_HEIGHT) * 4);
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
    for pixel in bgra_pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
        rendered_at_us: None,
    })
}

fn qicut_load_thumbnail_preview_bytes(bytes: &[u8]) -> Result<QiCutPreviewFrame, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(QICUT_COLOR_SHOT_THUMBNAIL_WIDTH);
    limits.max_image_height = Some(QICUT_COLOR_SHOT_THUMBNAIL_HEIGHT);
    limits.max_alloc = Some(
        u64::from(QICUT_COLOR_SHOT_THUMBNAIL_WIDTH)
            * u64::from(QICUT_COLOR_SHOT_THUMBNAIL_HEIGHT)
            * 4,
    );
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return Err("The rendered color-shot thumbnail has invalid dimensions".to_owned());
    }
    let mut bgra_pixels = image.into_raw();
    for pixel in bgra_pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(QiCutPreviewFrame {
        width,
        height,
        bgra_pixels,
        rendered_at_us: None,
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

pub(super) fn qicut_current_playhead_us() -> u64 {
    qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or_default()
}

pub(super) fn qicut_remove_selected_asset() -> Result<(), String> {
    let state = qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let mut asset_ids = state.selected_asset_ids.clone();
    if asset_ids.is_empty()
        && let Some(asset_id) = state.selected_asset_id.clone()
    {
        asset_ids.push(asset_id);
    }
    drop(state);
    if asset_ids.is_empty() {
        return Err("Select one or more media assets to remove".to_owned());
    }
    if asset_ids.len() > QICUT_DESKTOP_ASSET_SELECTION_LIMIT {
        return Err(format!(
            "Remove at most {QICUT_DESKTOP_ASSET_SELECTION_LIMIT} assets in one operation"
        ));
    }
    qicut_apply_command(
        QiCutEditCommand::RemoveAssets {
            asset_ids: asset_ids.clone(),
        },
        format!(
            "Removed {} asset(s); media is retained for undo",
            asset_ids.len()
        ),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.selected_asset_id = None;
        state.selected_asset_ids.clear();
        state.media_selection_anchor_asset_id = None;
    }
    Ok(())
}

fn qicut_mark_busy(status: &str) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Another media operation is still running".to_owned());
    }
    qicut_stop_playback_locked(&mut state);
    qicut_clear_timeline_skim_preview_locked(&mut state);
    qicut_clear_color_style_hover_preview_locked(&mut state);
    qicut_font_preview::qicut_discard_locked(&mut state, true);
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
    qicut_finish_operation_for_manifest(hwnd, None, result);
}

fn qicut_finish_operation_for_manifest(
    hwnd: HWND,
    expected_manifest_path: Option<&Path>,
    result: Result<QiCutUiOperationResult, String>,
) {
    if let Some(mut state) = qicut_lock_state() {
        state.busy = false;
        if expected_manifest_path.is_some_and(|path| state.manifest_path.as_deref() != Some(path)) {
            state.status = match result {
                Ok(_) => "The operation finished in the previously active project; reopen it to view the result.".to_owned(),
                Err(error) => format!("The operation for the previous project failed: {error}"),
            };
        } else {
            match result {
                Ok(result) => {
                    state.status = result.status;
                    if let Some(project) = result.project {
                        if let Some(previous) = state.project.clone() {
                            let summary = state.status.clone();
                            qicut_record_project_color_activity(
                                &mut state,
                                &previous,
                                &project,
                                QiCutColorActivityActor::You,
                                &summary,
                            );
                        }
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

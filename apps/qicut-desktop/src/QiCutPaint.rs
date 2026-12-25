use std::{collections::HashMap, ffi::c_void, mem::size_of, path::Path, sync::OnceLock};

use qicut_project::{
    QiCutAnimatedProperty, QiCutAssetKind, QiCutAudioRole, QiCutCanvasBoard, QiCutCanvasNode,
    QiCutCanvasNodeKind, QiCutClip, QiCutClipMotionSlot, QiCutClipSource, QiCutEffect,
    QiCutFaceRetouchParameter, QiCutProject, QiCutRational, QiCutReviewRegion, QiCutSequence,
    QiCutTimelineMarkerColor, QiCutTimelineMovePreset, QiCutTrack, QiCutTrackKind,
    QiCutTransformProjection, qicut_clip_motion_preset_catalog, qicut_timeline_marker_position_us,
};
use windows_sys::Win32::{
    Foundation::{COLORREF, POINT, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateFontIndirectW, CreatePen, CreateRoundRectRgn,
        CreateSolidBrush, DIB_RGB_COLORS, DeleteObject, Ellipse, FillRect, GM_ADVANCED,
        GRADIENT_FILL_RECT_H, GRADIENT_RECT, GetStockObject, GradientFill, HALFTONE,
        IntersectClipRect, LOGFONTW, LineTo, MoveToEx, NULL_BRUSH, PS_DOT, PS_SOLID, Polygon,
        RestoreDC, RoundRect, SRCCOPY, SaveDC, SelectClipRgn, SelectObject, SetBkMode,
        SetBrushOrgEx, SetGraphicsMode, SetStretchBltMode, SetTextColor, SetWindowOrgEx,
        SetWorldTransform, StretchDIBits, TRANSPARENT, TRIVERTEX, TextOutW, XFORM,
    },
};

use super::qicut_editor;
use super::qicut_editor::{QiCutDesktopState, QiCutPreviewFrame};

use super::qicut_workspace_layout::{
    QICUT_ACCENT, QICUT_ACCENT_PRESSED, QICUT_BORDER, QICUT_BRAND_MARK_LEFT_PX,
    QICUT_BRAND_MARK_SIZE_PX, QICUT_BRAND_MARK_TOP_PX, QICUT_BRAND_WORDMARK_LEFT_PX, QICUT_CANVAS,
    QICUT_PANEL, QICUT_PANEL_ALT, QICUT_TEXT, QICUT_TEXT_MUTED, QICUT_WORKSPACE_FONT_HEIGHT,
    QICUT_WORKSPACE_PANEL_CORNER_DIAMETER_PX,
};
const QICUT_CLIP_SELECTED: COLORREF = QICUT_ACCENT;
// DaVinci Resolve-inspired low-saturation semantic timeline palette (BGR COLORREF).
const QICUT_CAPTION: COLORREF = 0x004E_522F; // #2F524E muted cyan-slate
const QICUT_WAVEFORM: COLORREF = 0x0094_B566; // #66B594 calm sage-teal
const QICUT_VIDEO_TRACK: COLORREF = 0x006E_4B2C; // #2C4B6E muted steel blue
const QICUT_AUDIO_TRACK: COLORREF = 0x0047_592C; // #2C5947 muted forest sage
const QICUT_OVERLAY_TRACK: COLORREF = 0x0063_3B4A; // #4A3B63 muted slate violet
const QICUT_CAPTION_TRACK: COLORREF = 0x004E_522F; // #2F524E muted cyan-slate
const QICUT_CLIP_IMAGE: COLORREF = 0x0038_4B59; // #594B38 muted bronze-slate
const QICUT_CLIP_COMPOSITION: COLORREF = 0x0059_384E; // #4E3859 muted plum-slate
const QICUT_AUDIO_SFX_TRACK: COLORREF = 0x002F_4B54; // #544B2F muted warm olive
const QICUT_AUDIO_MUSIC_TRACK: COLORREF = 0x0066_3F38; // #383F66 muted indigo-slate
const QICUT_AUDIO_FOOTAGE_TRACK: COLORREF = 0x0054_4332; // #324354 muted blue-gray
const QICUT_CLIP_DISABLED: COLORREF = 0x0030_2C2A; // #2A2C30 desaturated disabled
const QICUT_AUDIO_WAVEFORM: COLORREF = 0x0094_B566; // #66B594 calm sage-teal waveform
const QICUT_TIMELINE_MEDIA_CLIP_COLORS: [COLORREF; 6] = [
    0x006E_4B2C, // steel blue
    0x0060_4631, // slate blue
    0x005E_3C47, // muted mauve-slate
    0x003E_4E5C, // warm slate
    0x0058_472E, // deep steel
    0x0046_5437, // moss-slate
];
const QICUT_SAVED_STATUS: COLORREF = 0x006B_B54F; // #4FB56B calm status green

const QICUT_PANEL_EDGE: COLORREF = QICUT_BORDER;
const QICUT_COLOR_SCOPE_SIDECAR_WIDTH: i32 = 232;
static QICUT_TIMELINE_TRACK_LABEL_FONT: OnceLock<isize> = OnceLock::new();

struct QiCutMaskInspectorView<'a> {
    mask: Option<qicut_project::QiCutMask>,
    custom_mask_css: bool,
    corner_radii: Option<qicut_project::QiCutCornerRadii>,
    radius_target: super::qicut_editor::QiCutDesktopMaskRadiusTarget,
    fade: Option<qicut_project::QiCutMaskFade>,
    stroke: Option<&'a qicut_project::QiCutMaskStroke>,
}

struct QiCutCurveGraphView<'a> {
    effect: &'a QiCutEffect,
    graph_top: i32,
    graph_height: i32,
    histogram: Option<&'a [u32]>,
}

pub(super) struct QiCutTimelineFadeDraw<'a> {
    pub(super) clip: &'a QiCutClip,
    pub(super) selected: bool,
    pub(super) audio_supported: bool,
    pub(super) visual_supported: bool,
    pub(super) preview: Option<qicut_editor::QiCutTimelineFadePreview>,
    pub(super) clip_start_us: u64,
    pub(super) clip_duration_us: u64,
    pub(super) timeline_left: i32,
    pub(super) timeline_width: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) clip_bounds: RECT,
}

struct QiCutTimelineFadeRamp {
    clip_bounds: RECT,
    start: (i32, i32),
    end: (i32, i32),
    color: COLORREF,
}

#[derive(Clone, Copy)]
struct QiCutTimelineFadeHandle {
    channel: qicut_editor::QiCutDesktopFadeChannel,
    edge: qicut_editor::QiCutDesktopFadeEdge,
    x: i32,
    y: i32,
    color: COLORREF,
}

pub(super) fn qicut_timeline_fade_capabilities(
    project: &QiCutProject,
    track: &QiCutTrack,
    clip: &QiCutClip,
) -> (bool, bool) {
    let source_kinds = match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .map(|asset| {
                (
                    asset.kind == QiCutAssetKind::Video || asset.kind == QiCutAssetKind::Audio,
                    asset.kind == QiCutAssetKind::Video || asset.kind == QiCutAssetKind::Image,
                )
            })
            .unwrap_or((false, false)),
        QiCutClipSource::Composition { .. } => (true, true),
    };
    (
        source_kinds.0 && matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Video),
        source_kinds.1 && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay),
    )
}

pub(super) fn qicut_hit_test_timeline_fade_handle(
    mut layout: QiCutTimelineFadeDraw<'_>,
    cursor_x: i32,
    cursor_y: i32,
) -> Option<(
    qicut_editor::QiCutDesktopFadeChannel,
    qicut_editor::QiCutDesktopFadeEdge,
)> {
    layout.selected = true;
    layout.preview = None;
    qicut_timeline_fade_handles(layout)
        .into_iter()
        .flatten()
        .find(|handle| cursor_x.abs_diff(handle.x) <= 6 && cursor_y.abs_diff(handle.y) <= 6)
        .map(|handle| (handle.channel, handle.edge))
}

fn qicut_timeline_clip_fade_ranges(
    fade_in_us: u64,
    fade_out_us: u64,
    origin_duration_us: u64,
    offset_us: u64,
    clip_duration_us: u64,
) -> [Option<(u64, u64, bool)>; 2] {
    let mut ranges = [None, None];
    let fade_in_end_us = fade_in_us.saturating_sub(offset_us).min(clip_duration_us);
    if fade_in_us > offset_us && fade_in_end_us > 0 {
        ranges[0] = Some((0, fade_in_end_us, true));
    }
    if fade_out_us > 0 {
        let origin_duration_us = if origin_duration_us == 0 {
            clip_duration_us.saturating_add(offset_us)
        } else {
            origin_duration_us
        };
        let fade_out_start_us = origin_duration_us
            .saturating_sub(fade_out_us)
            .saturating_sub(offset_us)
            .min(clip_duration_us);
        let fade_out_end_us = origin_duration_us
            .saturating_sub(offset_us)
            .min(clip_duration_us);
        if fade_out_start_us < fade_out_end_us {
            ranges[1] = Some((fade_out_start_us, fade_out_end_us, false));
        }
    }
    ranges
}

pub(super) unsafe fn qicut_draw_workspace(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    client: &RECT,
    state: &QiCutDesktopState,
) {
    let mut font = LOGFONTW {
        lfHeight: QICUT_WORKSPACE_FONT_HEIGHT,
        lfWeight: 400,
        ..LOGFONTW::default()
    };
    let face = "Microsoft YaHei UI".encode_utf16().collect::<Vec<_>>();
    font.lfFaceName[..face.len()].copy_from_slice(&face);
    let font = unsafe { CreateFontIndirectW(&font) };
    let previous = if font.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { SelectObject(hdc, font.cast()) }
    };
    unsafe { qicut_draw_workspace_contents(hdc, client, state) };
    if !font.is_null() {
        unsafe {
            SelectObject(hdc, previous);
            DeleteObject(font.cast());
        }
    }
}

unsafe fn qicut_draw_workspace_contents(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    client: &RECT,
    state: &QiCutDesktopState,
) {
    let width = client.right.max(0);
    let height = client.bottom.max(0);
    if state.project.is_none() && !state.canvas_panel_open && !state.preview_fullscreen {
        unsafe { qicut_draw_project_hub(hdc, width, height, state) };
        return;
    }
    if state.preview_fullscreen {
        let viewer = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: (height - 72).max(1),
        };
        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
            qicut_fill_rect(hdc, *client, QICUT_CANVAS);
            if let Some(preview) = state.preview.as_ref() {
                let image_rect =
                    super::qicut_workspace_layout::qicut_program_image_bounds_for_zoom(
                        viewer,
                        preview.width,
                        preview.height,
                        state.preview_zoom_percent,
                        state.preview_pan_x,
                        state.preview_pan_y,
                    )
                    .unwrap_or(viewer);
                let saved_dc = SaveDC(hdc);
                if saved_dc != 0 {
                    IntersectClipRect(hdc, viewer.left, viewer.top, viewer.right, viewer.bottom);
                }
                qicut_draw_frame(hdc, preview, &image_rect);
                qicut_draw_title_safe_guide(
                    hdc,
                    super::qicut_workspace_layout::qicut_title_safe_bounds(image_rect),
                );
                if saved_dc != 0 {
                    RestoreDC(hdc, saved_dc);
                }
            } else {
                qicut_draw_text(
                    hdc,
                    28,
                    32,
                    "Render a frame to preview the current edit.",
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 0,
                    top: height.saturating_sub(72),
                    right: width,
                    bottom: height,
                },
                QICUT_PANEL,
            );
            qicut_draw_text(
                hdc,
                20,
                height.saturating_sub(42),
                "Esc  Exit full screen",
                QICUT_TEXT_MUTED,
            );
            if let Some(sequence) = qicut_selected_sequence(state) {
                qicut_draw_text(
                    hdc,
                    width.saturating_sub(220),
                    24,
                    &format!("{} · {}×{}", sequence.name, sequence.width, sequence.height),
                    QICUT_TEXT_MUTED,
                );
            }
        }
        return;
    }
    if state.canvas_panel_open {
        unsafe { qicut_draw_canvas_workspace(hdc, client, state) };
        return;
    }
    let left_width = super::qicut_media_panel_width();
    let right_width = super::qicut_editor::qicut_inspector_panel_width(width);
    let toolbar_bottom = 46;
    let timeline_top = super::qicut_timeline::qicut_timeline_top(height);
    let preview_right = (width - right_width).max(left_width + 180);
    let timeline_left = super::QICUT_TIMELINE_CONTENT_LEFT;

    // GDI calls are scoped to this WM_PAINT transaction and write only inside the client rect.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            QICUT_PANEL,
        );
        let mark_rect = RECT {
            left: QICUT_BRAND_MARK_LEFT_PX,
            top: QICUT_BRAND_MARK_TOP_PX,
            right: QICUT_BRAND_MARK_LEFT_PX + QICUT_BRAND_MARK_SIZE_PX,
            bottom: QICUT_BRAND_MARK_TOP_PX + QICUT_BRAND_MARK_SIZE_PX,
        };
        if !super::qicut_d2d::qicut_d2d_draw_brand_mark(
            hdc,
            mark_rect,
            QICUT_ACCENT,
            super::qicut_workspace_layout::QICUT_ON_ACCENT,
        ) {
            qicut_fill_round_rect(hdc, mark_rect, QICUT_ACCENT, 10);
            qicut_draw_text(hdc, QICUT_BRAND_MARK_LEFT_PX + 4, 13, "▶", QICUT_TEXT);
        }
        let wordmark_rect = RECT {
            left: QICUT_BRAND_WORDMARK_LEFT_PX,
            top: 10,
            right: QICUT_BRAND_WORDMARK_LEFT_PX + 58,
            bottom: 36,
        };
        if !super::qicut_d2d::qicut_d2d_draw_text(
            hdc,
            wordmark_rect,
            "QiCut",
            QICUT_TEXT,
            super::qicut_d2d::QiCutD2DTextStyle::Brand,
            super::qicut_d2d::QiCutD2DTextAlign::Left,
        ) {
            qicut_draw_text(hdc, QICUT_BRAND_WORDMARK_LEFT_PX, 15, "QiCut", QICUT_TEXT);
        }
        if let Some(project) = state.project.as_ref()
            && width >= 1150
        {
            let title = qicut_canvas_truncate(&project.name, 42);
            let title_x = width / 2;
            qicut_draw_text(hdc, title_x, 15, &title, QICUT_TEXT);
            let title_width = title
                .chars()
                .map(|character| if character.is_ascii() { 8 } else { 15 })
                .sum::<i32>();
            let status_x = title_x + title_width + 16;
            if status_x + 96 < width - 340 {
                let status_color = if state.busy {
                    QICUT_ACCENT
                } else {
                    QICUT_SAVED_STATUS
                };
                if !super::qicut_d2d::qicut_d2d_fill_circle(
                    hdc,
                    (status_x + 4) as f32,
                    23.0,
                    3.5,
                    status_color,
                    1.0,
                ) {
                    qicut_fill_round_rect(
                        hdc,
                        RECT {
                            left: status_x,
                            top: 19,
                            right: status_x + 8,
                            bottom: 27,
                        },
                        status_color,
                        8,
                    );
                }
                qicut_draw_text(
                    hdc,
                    status_x + 14,
                    15,
                    if state.busy {
                        "Working…"
                    } else {
                        "Auto-saved"
                    },
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_draw_project_presence(hdc, width, &state.project_presence.participants);
        }
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: timeline_top,
                right: width,
                bottom: height,
            },
            QICUT_PANEL,
        );
        let workspace_panels = [
            RECT {
                left: 6,
                top: toolbar_bottom + 4,
                right: left_width + 6,
                bottom: timeline_top - 4,
            },
            RECT {
                left: left_width + 12,
                top: toolbar_bottom + 4,
                right: preview_right - 6,
                bottom: timeline_top - 4,
            },
            RECT {
                left: preview_right,
                top: toolbar_bottom + 4,
                right: width - 6,
                bottom: timeline_top - 4,
            },
        ];
        for (panel, color) in
            workspace_panels
                .into_iter()
                .zip([QICUT_PANEL_ALT, QICUT_CANVAS, QICUT_PANEL_ALT])
        {
            qicut_fill_round_rect(hdc, panel, color, QICUT_WORKSPACE_PANEL_CORNER_DIAMETER_PX);
            qicut_draw_panel_border_with_radius(
                hdc,
                panel,
                QICUT_WORKSPACE_PANEL_CORNER_DIAMETER_PX,
            );
        }
        qicut_fill_rect(
            hdc,
            RECT {
                left: left_width,
                top: toolbar_bottom,
                right: width,
                bottom: toolbar_bottom + 1,
            },
            QICUT_BORDER,
        );

        qicut_draw_media_panel(hdc, state, left_width, timeline_top);
        qicut_draw_preview_panel(
            hdc,
            state,
            left_width + 9,
            preview_right - 3,
            width,
            toolbar_bottom,
            timeline_top,
        );
        qicut_draw_inspector(hdc, state, preview_right, width, timeline_top);
        qicut_draw_timeline(hdc, state, timeline_left, width, timeline_top, height);
        qicut_draw_panel_border_with_radius(
            hdc,
            RECT {
                left: 6,
                top: timeline_top,
                right: width - 6,
                bottom: height - 6,
            },
            QICUT_WORKSPACE_PANEL_CORNER_DIAMETER_PX,
        );
        let resize_grip_left = (width / 2 - 22).max(0);
        qicut_fill_rect(
            hdc,
            RECT {
                left: resize_grip_left,
                top: (timeline_top - 4).max(0),
                right: (resize_grip_left + 44).min(width),
                bottom: (timeline_top - 1).max(0),
            },
            QICUT_TEXT_MUTED,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: resize_grip_left + 16,
                top: (timeline_top - 4).max(0),
                right: (resize_grip_left + 28).min(width),
                bottom: (timeline_top - 1).max(0),
            },
            QICUT_ACCENT,
        );
        if qicut_status_requires_attention(&state.status) {
            let toast_width = (width - 16).clamp(180, 720);
            let toast = qicut_canvas_truncate(&state.status, ((toast_width - 24) / 8) as usize);
            let toast_bounds = RECT {
                left: 8,
                top: height - 34,
                right: 8 + toast_width,
                bottom: height - 6,
            };
            qicut_fill_round_rect(hdc, toast_bounds, QICUT_PANEL_ALT, 8);
            qicut_draw_panel_border(hdc, toast_bounds);
            qicut_draw_text(hdc, 18, height - 27, &toast, QICUT_TEXT);
        }
        if state.busy {
            qicut_draw_text(hdc, width - 150, height - 19, "WORKING…", QICUT_ACCENT);
        }
    }
}

fn qicut_draw_project_presence(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    width: i32,
    participants: &[qicut_core::QiCutProjectPresenceParticipant],
) {
    if participants.is_empty() {
        return;
    }
    const AVATAR_SIZE: i32 = 28;
    const AVATAR_STEP: i32 = 22;
    const AVATAR_TOP: i32 = 9;
    const AVATAR_COLORS: [COLORREF; 6] = [
        0x0000_9FF5,
        0x0091_41E6,
        0x00E1_BE1E,
        0x00F0_738C,
        0x0078_B432,
        0x00E6_8C50,
    ];
    let overflow = participants.len().saturating_sub(3);
    let visible = participants.len().min(3);
    let count = visible + usize::from(overflow > 0);
    let start_x = width - 330;
    for index in 0..count {
        let left = start_x + index as i32 * AVATAR_STEP;
        let right = left + AVATAR_SIZE;
        let color_index = participants
            .get(index.min(visible.saturating_sub(1)))
            .map_or(0, |participant| usize::from(participant.color_index));
        let color = if overflow > 0 && index == count - 1 {
            QICUT_ACCENT
        } else {
            AVATAR_COLORS[color_index.min(AVATAR_COLORS.len() - 1)]
        };
        let brush = unsafe { CreateSolidBrush(color) };
        let pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_PANEL) };
        if brush.is_null() || pen.is_null() {
            if !brush.is_null() {
                unsafe { DeleteObject(brush.cast()) };
            }
            if !pen.is_null() {
                unsafe { DeleteObject(pen.cast()) };
            }
            continue;
        }
        let old_brush = unsafe { SelectObject(hdc, brush.cast()) };
        let old_pen = unsafe { SelectObject(hdc, pen.cast()) };
        unsafe { Ellipse(hdc, left, AVATAR_TOP, right, AVATAR_TOP + AVATAR_SIZE) };
        unsafe {
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
            DeleteObject(pen.cast());
            DeleteObject(brush.cast());
        }
        let label = if overflow > 0 && index == count - 1 {
            format!("+{overflow}")
        } else {
            participants[index]
                .display_name
                .trim()
                .chars()
                .next()
                .map(|character| character.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_owned())
        };
        let label_width = label
            .chars()
            .map(|character| if character.is_ascii() { 8 } else { 15 })
            .sum::<i32>();
        unsafe {
            qicut_draw_text(
                hdc,
                left + (AVATAR_SIZE - label_width) / 2,
                AVATAR_TOP + 6,
                &label,
                QICUT_TEXT,
            );
        }
    }
}

unsafe fn qicut_draw_project_hub(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    width: i32,
    height: i32,
    state: &QiCutDesktopState,
) {
    let content = super::qicut_project_hub::qicut_project_hub_content_bounds(width, height);
    let hero = RECT {
        left: content.left,
        top: 112,
        right: content.right,
        bottom: 352,
    };
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            QICUT_CANVAS,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: 46,
            },
            QICUT_PANEL,
        );
        let hub_mark = RECT {
            left: QICUT_BRAND_MARK_LEFT_PX,
            top: QICUT_BRAND_MARK_TOP_PX,
            right: QICUT_BRAND_MARK_LEFT_PX + QICUT_BRAND_MARK_SIZE_PX,
            bottom: QICUT_BRAND_MARK_TOP_PX + QICUT_BRAND_MARK_SIZE_PX,
        };
        if !super::qicut_d2d::qicut_d2d_draw_brand_mark(
            hdc,
            hub_mark,
            QICUT_ACCENT,
            super::qicut_workspace_layout::QICUT_ON_ACCENT,
        ) {
            qicut_fill_round_rect(hdc, hub_mark, QICUT_ACCENT, 10);
            qicut_draw_text(hdc, QICUT_BRAND_MARK_LEFT_PX + 4, 13, "▶", QICUT_TEXT);
        }
        let hub_wordmark = RECT {
            left: QICUT_BRAND_WORDMARK_LEFT_PX,
            top: 10,
            right: QICUT_BRAND_WORDMARK_LEFT_PX + 58,
            bottom: 36,
        };
        if !super::qicut_d2d::qicut_d2d_draw_text(
            hdc,
            hub_wordmark,
            "QiCut",
            QICUT_TEXT,
            super::qicut_d2d::QiCutD2DTextStyle::Brand,
            super::qicut_d2d::QiCutD2DTextAlign::Left,
        ) {
            qicut_draw_text(hdc, QICUT_BRAND_WORDMARK_LEFT_PX, 15, "QiCut", QICUT_TEXT);
        }

        qicut_fill_round_rect(hdc, hero, QICUT_PANEL, 16);
        qicut_draw_panel_border(hdc, hero);
        qicut_draw_hub_heading(
            hdc,
            hero.left + 32,
            hero.top + 30,
            "Your next edit starts here",
            30,
            700,
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            hero.left + 34,
            hero.top + 82,
            "Create a project, open an existing QiCut project, or continue where you left off.",
            QICUT_TEXT_MUTED,
        );
        qicut_draw_text(hdc, content.left + 2, 382, "Recent projects", QICUT_TEXT);
        let visible_count = super::qicut_project_hub::qicut_project_hub_recent_count(
            width,
            height,
            state.hub_recent_projects.len(),
        );
        let columns = super::qicut_project_hub::qicut_project_hub_recent_columns(width);
        let first_project_index = super::qicut_project_hub::qicut_project_hub_recent_scroll_rows(
            width,
            height,
            state.hub_recent_projects.len(),
            state.hub_recent_scroll_rows,
            0,
        ) * columns;
        if visible_count == 0 {
            let empty = RECT {
                left: content.left,
                top: 414,
                right: content.right,
                bottom: 502.min(height - 24),
            };
            qicut_fill_round_rect(hdc, empty, QICUT_PANEL, 12);
            qicut_draw_panel_border(hdc, empty);
            qicut_draw_text(
                hdc,
                empty.left + 24,
                empty.top + 23,
                "No recent projects yet",
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                empty.left + 24,
                empty.top + 49,
                "New projects you open will appear here.",
                QICUT_TEXT_MUTED,
            );
        }
        for (index, project) in state
            .hub_recent_projects
            .iter()
            .skip(first_project_index)
            .take(visible_count)
            .enumerate()
        {
            let card = super::qicut_project_hub::qicut_project_hub_recent_bounds(width, index);
            qicut_fill_round_rect(hdc, card, QICUT_PANEL_ALT, 12);
            qicut_draw_panel_border_with_radius(hdc, card, 12);
            let title = qicut_canvas_truncate(&project.name, 48);
            qicut_draw_text(hdc, card.left + 18, card.top + 14, &title, QICUT_TEXT);
            let path =
                super::qicut_project_hub::qicut_project_hub_display_path(&project.manifest_path);
            let path = qicut_canvas_truncate(&path, 66);
            let path_wide: Vec<u16> = path.encode_utf16().collect();
            let mut path_bounds = RECT {
                left: card.left + 18,
                top: card.top + 42,
                right: card.right - 16,
                bottom: card.bottom - 6,
            };
            SetTextColor(hdc, QICUT_TEXT_MUTED);
            windows_sys::Win32::Graphics::Gdi::DrawTextW(
                hdc,
                path_wide.as_ptr(),
                path_wide.len() as i32,
                &mut path_bounds,
                windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE
                    | windows_sys::Win32::Graphics::Gdi::DT_END_ELLIPSIS
                    | windows_sys::Win32::Graphics::Gdi::DT_NOPREFIX,
            );
            if !project.manifest_path.is_file() {
                qicut_draw_text(
                    hdc,
                    card.right - 116,
                    card.top + 14,
                    "File unavailable",
                    0x005B_646F,
                );
            }
        }
        if state.hub_recent_projects.len() > visible_count {
            qicut_draw_text(
                hdc,
                content.right - 142,
                height.saturating_sub(26),
                "Scroll to browse",
                QICUT_TEXT_MUTED,
            );
        }
        if state.busy {
            qicut_draw_text(
                hdc,
                content.left + 2,
                height.saturating_sub(28),
                &state.status,
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_hub_heading(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    text: &str,
    size: i32,
    weight: i32,
    color: COLORREF,
) {
    let mut description = LOGFONTW {
        lfHeight: -size,
        lfWeight: weight,
        ..LOGFONTW::default()
    };
    let face: Vec<u16> = "Microsoft YaHei UI".encode_utf16().collect();
    description.lfFaceName[..face.len()].copy_from_slice(&face);
    let font = unsafe { CreateFontIndirectW(&description) };
    if font.is_null() {
        unsafe { qicut_draw_text(hdc, x, y, text, color) };
        return;
    }
    unsafe {
        let previous = SelectObject(hdc, font.cast());
        qicut_draw_text(hdc, x, y, text, color);
        SelectObject(hdc, previous);
        DeleteObject(font.cast());
    }
}

fn qicut_status_requires_attention(status: &str) -> bool {
    let status = status.to_ascii_lowercase();
    [
        "failed",
        "failure",
        "could not",
        "couldn't",
        "unavailable",
        "error",
        "invalid",
        "not supported",
        "not allowed",
        "not found",
        "rejected",
        "cannot",
        "can't",
        "must be",
        "is required",
        "missing",
        "no longer available",
        "cancelled",
        "canceled",
    ]
    .iter()
    .any(|phrase| status.contains(phrase))
}

unsafe fn qicut_draw_canvas_workspace(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    client: &RECT,
    state: &QiCutDesktopState,
) {
    let width = client.right.max(0);
    let height = client.bottom.max(0);
    let right_width = 280;
    let left_width = super::qicut_media_panel_width();
    let canvas_right = (width - right_width).max(left_width + 180);
    let canvas_bottom = (height - 24).max(100);
    let content = RECT {
        left: left_width,
        top: 46,
        right: canvas_right,
        bottom: canvas_bottom,
    };
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            },
            QICUT_PANEL,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: 46,
                right: left_width,
                bottom: canvas_bottom,
            },
            QICUT_PANEL_ALT,
        );
        qicut_fill_rect(hdc, content, QICUT_CANVAS);
        qicut_fill_rect(
            hdc,
            RECT {
                left: canvas_right,
                top: 46,
                right: width,
                bottom: canvas_bottom,
            },
            QICUT_PANEL_ALT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: left_width,
                top: 46,
                right: width,
                bottom: 47,
            },
            QICUT_BORDER,
        );
        qicut_draw_media_panel(hdc, state, left_width, height);
        qicut_draw_canvas_board(hdc, state, &content);
        qicut_draw_inspector(hdc, state, canvas_right, width, height);
        qicut_draw_text(hdc, 10, height - 18, &state.status, QICUT_TEXT_MUTED);
        if state.busy {
            qicut_draw_text(hdc, width - 150, height - 18, "WORKING…", QICUT_ACCENT);
        }
    }
}

unsafe fn qicut_draw_canvas_board(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    content: &RECT,
) {
    use super::qicut_editor::{QICUT_CANVAS_ORIGIN_X, QICUT_CANVAS_ORIGIN_Y};

    let selected = state.project.as_ref().and_then(|project| {
        project
            .canvases
            .iter()
            .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
    });
    let Some(board) = selected else {
        unsafe {
            qicut_draw_text(
                hdc,
                content.left + 24,
                content.top + 24,
                "CANVAS",
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                content.left + 24,
                content.top + 56,
                "Create or open a QiCut project to start a board.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    };
    let zoom_percent = state.canvas_zoom_percent.unwrap_or(100);
    let zoom = f64::from(zoom_percent) / 100.0;
    let origin_x = QICUT_CANVAS_ORIGIN_X;
    let origin_y = QICUT_CANVAS_ORIGIN_Y;
    let translate_x = f64::from(origin_x + state.canvas_pan_x) - f64::from(origin_x) * zoom;
    let translate_y = f64::from(origin_y + state.canvas_pan_y) - f64::from(origin_y) * zoom;
    let saved_dc = unsafe { SaveDC(hdc) };
    if saved_dc == 0 {
        return;
    }
    unsafe {
        IntersectClipRect(
            hdc,
            content.left,
            content.top,
            content.right,
            content.bottom,
        );
        if SetGraphicsMode(hdc, GM_ADVANCED) == 0 {
            RestoreDC(hdc, saved_dc);
            return;
        }
    }
    let transform = XFORM {
        eM11: zoom as f32,
        eM12: 0.0,
        eM21: 0.0,
        eM22: zoom as f32,
        eDx: translate_x as f32,
        eDy: translate_y as f32,
    };
    if unsafe { SetWorldTransform(hdc, &transform) } == 0 {
        unsafe { RestoreDC(hdc, saved_dc) };
        return;
    }
    let mut grid_spacing = if state.canvas_snap_to_grid {
        qicut_editor::QICUT_CANVAS_SNAP_GRID_PX as i32
    } else {
        32
    };
    while f64::from(grid_spacing) * zoom < 14.0 {
        grid_spacing = grid_spacing.saturating_mul(2);
    }
    let logical_left = ((f64::from(content.left) - translate_x) / zoom).floor() as i32;
    let logical_top = ((f64::from(content.top) - translate_y) / zoom).floor() as i32;
    let logical_right = ((f64::from(content.right) - translate_x) / zoom).ceil() as i32;
    let logical_bottom = ((f64::from(content.bottom) - translate_y) / zoom).ceil() as i32;
    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    if !grid_pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, grid_pen as _);
            let mut x = logical_left + (origin_x - logical_left).rem_euclid(grid_spacing);
            while x < logical_right {
                let _ = MoveToEx(hdc, x, logical_top, std::ptr::null_mut());
                let _ = LineTo(hdc, x, logical_bottom);
                x += grid_spacing;
            }
            let mut y = logical_top + (origin_y - logical_top).rem_euclid(grid_spacing);
            while y < logical_bottom {
                let _ = MoveToEx(hdc, logical_left, y, std::ptr::null_mut());
                let _ = LineTo(hdc, logical_right, y);
                y += grid_spacing;
            }
            SelectObject(hdc, previous);
            DeleteObject(grid_pen as _);
        }
    }
    let visible_nodes = board
        .nodes
        .iter()
        .filter_map(|node| {
            let rect = qicut_canvas_node_rect(node, origin_x, origin_y);
            let screen_rect = qicut_canvas_device_rect(rect, zoom, translate_x, translate_y);
            (screen_rect.right > content.left
                && screen_rect.left < content.right
                && screen_rect.bottom > content.top
                && screen_rect.top < content.bottom)
                .then_some((node, rect))
        })
        .collect::<Vec<_>>();
    for (node, rect) in &visible_nodes {
        let QiCutCanvasNodeKind::Group { name, .. } = &node.kind else {
            continue;
        };
        let selected = state
            .selected_canvas_node_ids
            .iter()
            .any(|selected_id| selected_id == &node.id);
        let clipped = *rect;
        unsafe {
            qicut_fill_rect(hdc, clipped, 0x0026_2A2F);
        }
        let border = unsafe {
            CreatePen(
                PS_SOLID,
                if selected { 2 } else { 1 },
                if selected { QICUT_ACCENT } else { 0x0050_555D },
            )
        };
        if !border.is_null() {
            unsafe {
                let previous = SelectObject(hdc, border as _);
                let _ = MoveToEx(hdc, clipped.left, clipped.top, std::ptr::null_mut());
                let _ = LineTo(hdc, clipped.right, clipped.top);
                let _ = LineTo(hdc, clipped.right, clipped.bottom);
                let _ = LineTo(hdc, clipped.left, clipped.bottom);
                let _ = LineTo(hdc, clipped.left, clipped.top);
                SelectObject(hdc, previous);
                DeleteObject(border as _);
            }
        }
        unsafe {
            qicut_draw_text(
                hdc,
                clipped.left + 12,
                clipped.top + 8,
                "GROUP",
                QICUT_ACCENT,
            );
            qicut_draw_text(
                hdc,
                clipped.left + 72,
                clipped.top + 8,
                &qicut_canvas_truncate(name, 30),
                QICUT_TEXT,
            );
        }
    }
    if state.canvas_wires_visible.unwrap_or(true) {
        let edge_pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_TEXT_MUTED) };
        if !edge_pen.is_null() {
            unsafe {
                let previous = SelectObject(hdc, edge_pen as _);
                for edge in &board.edges {
                    let Some((_, source_rect)) =
                        visible_nodes.iter().find(|(node, _)| node.id == edge.from)
                    else {
                        continue;
                    };
                    let Some((_, target_rect)) =
                        visible_nodes.iter().find(|(node, _)| node.id == edge.to)
                    else {
                        continue;
                    };
                    let start_x = source_rect.right;
                    let start_y = source_rect.top + (source_rect.bottom - source_rect.top) / 2;
                    let end_x = target_rect.left;
                    let end_y = target_rect.top + (target_rect.bottom - target_rect.top) / 2;
                    let middle_x = start_x + (end_x - start_x) / 2;
                    let _ = MoveToEx(hdc, start_x, start_y, std::ptr::null_mut());
                    let _ = LineTo(hdc, middle_x, start_y);
                    let _ = LineTo(hdc, middle_x, end_y);
                    let _ = LineTo(hdc, end_x, end_y);
                }
                SelectObject(hdc, previous);
                DeleteObject(edge_pen as _);
            }
        }
    }

    for (node, rect) in &visible_nodes {
        if matches!(&node.kind, QiCutCanvasNodeKind::Group { .. }) {
            continue;
        }
        let selected = state
            .selected_canvas_node_ids
            .iter()
            .any(|selected_id| selected_id == &node.id);
        let kind_color = match &node.kind {
            QiCutCanvasNodeKind::Note { .. } => 0x003A_514A,
            QiCutCanvasNodeKind::Asset { .. } => 0x0030_3C53,
            QiCutCanvasNodeKind::Group { .. } => 0x003A_3C40,
            QiCutCanvasNodeKind::Generation { .. } => 0x0043_3A4F,
            QiCutCanvasNodeKind::Cut => 0x0032_4A42,
        };
        let clipped = *rect;
        unsafe {
            qicut_fill_rect(hdc, clipped, kind_color);
            qicut_fill_rect(
                hdc,
                RECT {
                    left: clipped.left,
                    top: clipped.top,
                    right: (clipped.left + 4).min(clipped.right),
                    bottom: clipped.bottom,
                },
                if selected { QICUT_ACCENT } else { QICUT_BORDER },
            );
        }
        let border = unsafe {
            CreatePen(
                PS_SOLID,
                if selected { 2 } else { 1 },
                if selected { QICUT_ACCENT } else { QICUT_BORDER },
            )
        };
        if !border.is_null() {
            unsafe {
                let previous = SelectObject(hdc, border as _);
                let _ = MoveToEx(hdc, clipped.left, clipped.top, std::ptr::null_mut());
                let _ = LineTo(hdc, clipped.right, clipped.top);
                let _ = LineTo(hdc, clipped.right, clipped.bottom);
                let _ = LineTo(hdc, clipped.left, clipped.bottom);
                let _ = LineTo(hdc, clipped.left, clipped.top);
                SelectObject(hdc, previous);
                DeleteObject(border as _);
            }
        }
        if clipped.right - clipped.left < 100 || clipped.bottom - clipped.top < 45 {
            continue;
        }
        let (type_label, title, detail) = qicut_canvas_node_labels(state, node);
        let thumbnail_key = qicut_canvas_node_thumbnail_key(state, node);
        let thumbnail = thumbnail_key
            .as_ref()
            .and_then(|key| state.media_thumbnail_cache.get(key));
        let thumbnail_failed = thumbnail_key
            .as_ref()
            .is_some_and(|key| state.media_thumbnail_failed.contains(key));
        let text_left = if thumbnail_key.is_some() {
            let thumbnail_rect = RECT {
                left: clipped.left + 10,
                top: clipped.top + 34,
                right: (clipped.left + 96).min(clipped.right - 8),
                bottom: (clipped.bottom - 10).max(clipped.top + 34),
            };
            unsafe { qicut_fill_rect(hdc, thumbnail_rect, 0x001A_1D21) };
            if let Some(thumbnail) = thumbnail {
                unsafe { qicut_draw_frame(hdc, thumbnail, &thumbnail_rect) };
            } else {
                unsafe {
                    qicut_draw_text(
                        hdc,
                        thumbnail_rect.left + 6,
                        thumbnail_rect.top + 28,
                        if thumbnail_failed {
                            "NO PREVIEW"
                        } else {
                            "LOADING"
                        },
                        QICUT_TEXT_MUTED,
                    );
                }
            }
            clipped.left + 104
        } else {
            clipped.left + 12
        };
        let title_limit = if thumbnail_key.is_some() { 14 } else { 26 };
        let detail_limit = if thumbnail_key.is_some() { 14 } else { 30 };
        unsafe {
            qicut_draw_text(hdc, text_left, clipped.top + 10, type_label, QICUT_ACCENT);
            qicut_draw_text(
                hdc,
                text_left,
                clipped.top + 34,
                &qicut_canvas_truncate(&title, title_limit),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                text_left,
                clipped.top + 58,
                &qicut_canvas_truncate(&detail, detail_limit),
                QICUT_TEXT_MUTED,
            );
        }
    }
    if state.selected_canvas_node_ids.len() == 1
        && let Some((node, rect)) = visible_nodes
            .iter()
            .find(|(node, _)| node.id == state.selected_canvas_node_ids[0])
    {
        let is_group = matches!(&node.kind, QiCutCanvasNodeKind::Group { .. });
        let handle_size = 9.0 / zoom;
        for (_, x, y) in super::qicut_canvas_viewport::qicut_canvas_resize_handle_points(
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.right - rect.left),
            f64::from(rect.bottom - rect.top),
            is_group,
        ) {
            let half = handle_size / 2.0;
            let handle = RECT {
                left: (x - half).round() as i32,
                top: (y - half).round() as i32,
                right: (x + half).round() as i32,
                bottom: (y + half).round() as i32,
            };
            unsafe { qicut_fill_rect(hdc, handle, QICUT_ACCENT) };
            let pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_TEXT) };
            if !pen.is_null() {
                unsafe {
                    let previous = SelectObject(hdc, pen as _);
                    let _ = MoveToEx(hdc, handle.left, handle.top, std::ptr::null_mut());
                    let _ = LineTo(hdc, handle.right, handle.top);
                    let _ = LineTo(hdc, handle.right, handle.bottom);
                    let _ = LineTo(hdc, handle.left, handle.bottom);
                    let _ = LineTo(hdc, handle.left, handle.top);
                    SelectObject(hdc, previous);
                    DeleteObject(pen as _);
                }
            }
        }
    }
    unsafe { RestoreDC(hdc, saved_dc) };
    if let Some(marquee) = state.canvas_marquee.as_ref() {
        let left = marquee.start_x.min(marquee.current_x);
        let top = marquee.start_y.min(marquee.current_y);
        let right = marquee.start_x.max(marquee.current_x);
        let bottom = marquee.start_y.max(marquee.current_y);
        let overlay_dc = unsafe { SaveDC(hdc) };
        if overlay_dc != 0 {
            unsafe {
                IntersectClipRect(
                    hdc,
                    content.left,
                    content.top,
                    content.right,
                    content.bottom,
                );
            }
            let pen = unsafe { CreatePen(PS_DOT, 1, QICUT_ACCENT) };
            if !pen.is_null() {
                unsafe {
                    let previous = SelectObject(hdc, pen as _);
                    let _ = MoveToEx(hdc, left, top, std::ptr::null_mut());
                    let _ = LineTo(hdc, right, top);
                    let _ = LineTo(hdc, right, bottom);
                    let _ = LineTo(hdc, left, bottom);
                    let _ = LineTo(hdc, left, top);
                    SelectObject(hdc, previous);
                    DeleteObject(pen as _);
                }
            }
            unsafe { RestoreDC(hdc, overlay_dc) };
        }
    }
    unsafe {
        let zoom_label = if content.right - content.left >= 620 {
            format!(
                "{}%  ·  Ctrl+wheel zoom  ·  Ctrl+0/Shift+1 fit  ·  Shift+0 actual",
                zoom_percent
            )
        } else if content.right - content.left >= 300 {
            format!("{}%  ·  Ctrl+wheel zoom", zoom_percent)
        } else {
            format!("{}%", zoom_percent)
        };
        qicut_draw_text(
            hdc,
            content.left + 16,
            content.bottom - 24,
            &zoom_label,
            QICUT_TEXT_MUTED,
        );
        if board.nodes.is_empty() {
            qicut_draw_text(
                hdc,
                content.left + 40,
                content.top + 48,
                "A clear board is a good start",
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                content.left + 40,
                content.top + 74,
                "Select a media item, then click here to add it. Create a note from the inspector.",
                QICUT_TEXT_MUTED,
            );
        }
    }
    unsafe {
        qicut_draw_canvas_view_controls(hdc, state, content);
        qicut_draw_canvas_outline(hdc, state, board, content);
        qicut_draw_canvas_minimap(hdc, state, board, content);
    }
}

unsafe fn qicut_draw_canvas_view_controls(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    content: &RECT,
) {
    let Some([outline_button, map_button, wires_button]) =
        super::qicut_canvas_viewport::qicut_canvas_view_control_rects(*content)
    else {
        return;
    };
    unsafe {
        qicut_draw_canvas_view_toggle(
            hdc,
            outline_button,
            if state.canvas_outline_visible {
                "List ✓"
            } else {
                "List"
            },
            state.canvas_outline_visible,
        );
        qicut_draw_canvas_view_toggle(
            hdc,
            map_button,
            if state.canvas_minimap_visible {
                "Map ✓"
            } else {
                "Map"
            },
            state.canvas_minimap_visible,
        );
        let wires_visible = state.canvas_wires_visible.unwrap_or(true);
        qicut_draw_canvas_view_toggle(
            hdc,
            wires_button,
            if wires_visible { "Wire ✓" } else { "Wire ·" },
            wires_visible,
        );
    }
}

unsafe fn qicut_draw_canvas_view_toggle(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    label: &str,
    active: bool,
) {
    unsafe {
        qicut_fill_rect(
            hdc,
            rect,
            if active { 0x003A_514A } else { QICUT_PANEL_ALT },
        )
    };
    let border = unsafe {
        CreatePen(
            PS_SOLID,
            1,
            if active { QICUT_ACCENT } else { QICUT_BORDER },
        )
    };
    if !border.is_null() {
        unsafe {
            let previous = SelectObject(hdc, border as _);
            let _ = MoveToEx(hdc, rect.left, rect.top, std::ptr::null_mut());
            let _ = LineTo(hdc, rect.right, rect.top);
            let _ = LineTo(hdc, rect.right, rect.bottom);
            let _ = LineTo(hdc, rect.left, rect.bottom);
            let _ = LineTo(hdc, rect.left, rect.top);
            SelectObject(hdc, previous);
            DeleteObject(border as _);
        }
    }
    unsafe { qicut_draw_text(hdc, rect.left + 7, rect.top + 6, label, QICUT_TEXT) };
}

unsafe fn qicut_draw_canvas_outline(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    board: &QiCutCanvasBoard,
    content: &RECT,
) {
    let Some(layout) = super::qicut_canvas_viewport::qicut_canvas_outline_layout(state, *content)
    else {
        return;
    };
    let active_filter =
        super::qicut_canvas_viewport::qicut_canvas_outline_effective_filter(state, board);
    let search_text = if state.canvas_outline_query.is_empty() {
        "Search nodes…".to_owned()
    } else {
        qicut_canvas_truncate(&state.canvas_outline_query, 28)
    };
    unsafe { qicut_fill_rect(hdc, layout.panel, QICUT_PANEL_ALT) };
    let panel_border = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    if !panel_border.is_null() {
        unsafe {
            let previous = SelectObject(hdc, panel_border as _);
            let _ = MoveToEx(
                hdc,
                layout.panel.left,
                layout.panel.top,
                std::ptr::null_mut(),
            );
            let _ = LineTo(hdc, layout.panel.right, layout.panel.top);
            let _ = LineTo(hdc, layout.panel.right, layout.panel.bottom);
            let _ = LineTo(hdc, layout.panel.left, layout.panel.bottom);
            let _ = LineTo(hdc, layout.panel.left, layout.panel.top);
            SelectObject(hdc, previous);
            DeleteObject(panel_border as _);
        }
    }
    unsafe {
        qicut_draw_text(
            hdc,
            layout.panel.left + 10,
            layout.panel.top + 9,
            "BOARD OUTLINE",
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            layout.close_button.left + 7,
            layout.close_button.top + 3,
            "×",
            QICUT_TEXT_MUTED,
        );
        qicut_fill_rect(hdc, layout.search, QICUT_CANVAS);
        qicut_draw_text(
            hdc,
            layout.search.left + 8,
            layout.search.top + 6,
            &search_text,
            if state.canvas_outline_query.is_empty() {
                QICUT_TEXT_MUTED
            } else {
                QICUT_TEXT
            },
        );
        if state.canvas_outline_search_focused {
            let caret_x = layout.search.left
                + 8
                + (state.canvas_outline_query.chars().count().min(27) as i32 * 7);
            qicut_fill_rect(
                hdc,
                RECT {
                    left: caret_x,
                    top: layout.search.top + 5,
                    right: caret_x + 1,
                    bottom: layout.search.bottom - 5,
                },
                QICUT_ACCENT,
            );
        }
    }
    let filter_labels = ["All", "Note", "Media", "Group", "Generate", "Cut"];
    for (slot, rect) in layout.filters.iter().enumerate() {
        if rect.right <= rect.left || rect.bottom <= rect.top {
            continue;
        }
        let index = layout.filter_indices[slot];
        let count = board
            .nodes
            .iter()
            .filter(|node| match index {
                0 => true,
                1 => matches!(&node.kind, QiCutCanvasNodeKind::Note { .. }),
                2 => matches!(&node.kind, QiCutCanvasNodeKind::Asset { .. }),
                3 => matches!(&node.kind, QiCutCanvasNodeKind::Group { .. }),
                4 => matches!(&node.kind, QiCutCanvasNodeKind::Generation { .. }),
                5 => matches!(&node.kind, QiCutCanvasNodeKind::Cut),
                _ => false,
            })
            .count();
        let active = match index {
            0 => active_filter.is_none(),
            1 => {
                active_filter
                    == Some(super::qicut_canvas_viewport::QiCutCanvasOutlineCategory::Note)
            }
            2 => {
                active_filter
                    == Some(super::qicut_canvas_viewport::QiCutCanvasOutlineCategory::Media)
            }
            3 => {
                active_filter
                    == Some(super::qicut_canvas_viewport::QiCutCanvasOutlineCategory::Group)
            }
            4 => {
                active_filter
                    == Some(super::qicut_canvas_viewport::QiCutCanvasOutlineCategory::Generate)
            }
            5 => {
                active_filter == Some(super::qicut_canvas_viewport::QiCutCanvasOutlineCategory::Cut)
            }
            _ => false,
        };
        unsafe {
            qicut_fill_rect(hdc, *rect, if active { 0x003A_514A } else { QICUT_CANVAS });
            qicut_draw_text(
                hdc,
                rect.left + 5,
                rect.top + 4,
                &format!("{} {count}", filter_labels[index]),
                if active { QICUT_TEXT } else { QICUT_TEXT_MUTED },
            );
        }
    }
    let rows = super::qicut_canvas_viewport::qicut_canvas_outline_rows(state, board);
    let visible_rows = ((layout.list.bottom - layout.list.top) / layout.row_height).max(1) as usize;
    let scroll = state
        .canvas_outline_scroll
        .min(rows.len().saturating_sub(visible_rows));
    for (row_index, node) in rows.iter().enumerate().skip(scroll).take(visible_rows) {
        let row_index = row_index - scroll;
        let top = layout.list.top + row_index as i32 * layout.row_height;
        let row = RECT {
            left: layout.list.left,
            top,
            right: layout.list.right,
            bottom: (top + layout.row_height - 2).min(layout.list.bottom),
        };
        let selected = state
            .selected_canvas_node_ids
            .iter()
            .any(|selected_id| selected_id == &node.id);
        let (kind, title, detail) = qicut_canvas_node_labels(state, node);
        let color = match &node.kind {
            QiCutCanvasNodeKind::Note { .. } => 0x003A_514A,
            QiCutCanvasNodeKind::Asset { .. } => 0x0030_3C53,
            QiCutCanvasNodeKind::Group { .. } => 0x003A_3C40,
            QiCutCanvasNodeKind::Generation { .. } => 0x0043_3A4F,
            QiCutCanvasNodeKind::Cut => 0x0032_4A42,
        };
        unsafe {
            qicut_fill_rect(hdc, row, if selected { 0x0036_4149 } else { QICUT_CANVAS });
            qicut_fill_rect(
                hdc,
                RECT {
                    left: row.left + 7,
                    top: row.top + 8,
                    right: row.left + 35,
                    bottom: row.top + 36,
                },
                color,
            );
            qicut_draw_text(
                hdc,
                row.left + 43,
                row.top + 6,
                &qicut_canvas_truncate(&title, 25),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                row.left + 43,
                row.top + 26,
                &qicut_canvas_truncate(&format!("{kind} · {detail}"), 31),
                QICUT_TEXT_MUTED,
            );
        }
    }
    unsafe {
        if rows.is_empty() {
            qicut_draw_text(
                hdc,
                layout.list.left + 10,
                layout.list.top + 12,
                "No matching nodes",
                QICUT_TEXT_MUTED,
            );
        }
        qicut_draw_text(
            hdc,
            layout.panel.left + 10,
            layout.panel.bottom - 19,
            &format!("{} of {} nodes", rows.len(), board.nodes.len()),
            QICUT_TEXT_MUTED,
        );
    }
}

unsafe fn qicut_draw_canvas_minimap(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    board: &QiCutCanvasBoard,
    content: &RECT,
) {
    let Some(layout) = state.canvas_minimap_drag.or_else(|| {
        super::qicut_canvas_viewport::qicut_canvas_minimap_layout(
            state,
            content.right + 280,
            content.bottom + 24,
        )
    }) else {
        return;
    };
    unsafe {
        qicut_fill_rect(hdc, layout.panel, QICUT_PANEL_ALT);
        qicut_fill_rect(hdc, layout.map, QICUT_CANVAS);
        qicut_draw_text(
            hdc,
            layout.panel.left + 8,
            layout.panel.top + 7,
            "OVERVIEW",
            QICUT_TEXT_MUTED,
        );
    }
    let panel_border = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    if !panel_border.is_null() {
        unsafe {
            let previous = SelectObject(hdc, panel_border as _);
            let _ = MoveToEx(
                hdc,
                layout.panel.left,
                layout.panel.top,
                std::ptr::null_mut(),
            );
            let _ = LineTo(hdc, layout.panel.right, layout.panel.top);
            let _ = LineTo(hdc, layout.panel.right, layout.panel.bottom);
            let _ = LineTo(hdc, layout.panel.left, layout.panel.bottom);
            let _ = LineTo(hdc, layout.panel.left, layout.panel.top);
            SelectObject(hdc, previous);
            DeleteObject(panel_border as _);
        }
    }
    for node in &board.nodes {
        let (width, height) = qicut_editor::qicut_canvas_node_dimensions(node);
        let (left, top) =
            super::qicut_canvas_viewport::qicut_canvas_minimap_point(&layout, node.x_px, node.y_px);
        let (right, bottom) = super::qicut_canvas_viewport::qicut_canvas_minimap_point(
            &layout,
            node.x_px + width,
            node.y_px + height,
        );
        let rect = RECT {
            left: left.max(layout.map.left),
            top: top.max(layout.map.top),
            right: right
                .min(layout.map.right)
                .max((left.max(layout.map.left) + 2).min(layout.map.right)),
            bottom: bottom
                .min(layout.map.bottom)
                .max((top.max(layout.map.top) + 2).min(layout.map.bottom)),
        };
        if rect.left >= layout.map.right || rect.top >= layout.map.bottom {
            continue;
        }
        let selected = state
            .selected_canvas_node_ids
            .iter()
            .any(|selected_id| selected_id == &node.id);
        let color = if selected {
            QICUT_ACCENT
        } else {
            match &node.kind {
                QiCutCanvasNodeKind::Note { .. } => 0x0050_7165,
                QiCutCanvasNodeKind::Asset { .. } => 0x0047_5874,
                QiCutCanvasNodeKind::Group { .. } => 0x0061_6469,
                QiCutCanvasNodeKind::Generation { .. } => 0x006A_5B74,
                QiCutCanvasNodeKind::Cut => 0x0048_6A5E,
            }
        };
        unsafe { qicut_fill_rect(hdc, rect, color) };
    }
    let (view_left, view_top) = super::qicut_canvas_viewport::qicut_canvas_minimap_point(
        &layout,
        layout.view_world_left,
        layout.view_world_top,
    );
    let (view_right, view_bottom) = super::qicut_canvas_viewport::qicut_canvas_minimap_point(
        &layout,
        layout.view_world_right,
        layout.view_world_bottom,
    );
    let view_rect = RECT {
        left: view_left.clamp(layout.map.left, layout.map.right - 1),
        top: view_top.clamp(layout.map.top, layout.map.bottom - 1),
        right: view_right.clamp(layout.map.left + 1, layout.map.right),
        bottom: view_bottom.clamp(layout.map.top + 1, layout.map.bottom),
    };
    let viewport_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_WAVEFORM) };
    if !viewport_pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, viewport_pen as _);
            let _ = MoveToEx(hdc, view_rect.left, view_rect.top, std::ptr::null_mut());
            let _ = LineTo(hdc, view_rect.right, view_rect.top);
            let _ = LineTo(hdc, view_rect.right, view_rect.bottom);
            let _ = LineTo(hdc, view_rect.left, view_rect.bottom);
            let _ = LineTo(hdc, view_rect.left, view_rect.top);
            SelectObject(hdc, previous);
            DeleteObject(viewport_pen as _);
        }
    }
}

fn qicut_canvas_device_rect(rect: RECT, zoom: f64, translate_x: f64, translate_y: f64) -> RECT {
    RECT {
        left: (f64::from(rect.left) * zoom + translate_x).floor() as i32,
        top: (f64::from(rect.top) * zoom + translate_y).floor() as i32,
        right: (f64::from(rect.right) * zoom + translate_x).ceil() as i32,
        bottom: (f64::from(rect.bottom) * zoom + translate_y).ceil() as i32,
    }
}

fn qicut_canvas_node_rect(node: &QiCutCanvasNode, origin_x: i32, origin_y: i32) -> RECT {
    let left = origin_x.saturating_add(node.x_px.round() as i32);
    let top = origin_y.saturating_add(node.y_px.round() as i32);
    let (width, height) = qicut_editor::qicut_canvas_node_dimensions(node);
    let width = width.round() as i32;
    let height = height.round() as i32;
    RECT {
        left,
        top,
        right: left.saturating_add(width),
        bottom: top.saturating_add(height),
    }
}

fn qicut_canvas_truncate(value: &str, max_characters: usize) -> String {
    let mut value = value.chars();
    let prefix = value.by_ref().take(max_characters).collect::<String>();
    if value.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn qicut_canvas_node_thumbnail_key(
    state: &QiCutDesktopState,
    node: &QiCutCanvasNode,
) -> Option<qicut_editor::QiCutMediaThumbnailKey> {
    let asset_id = match &node.kind {
        QiCutCanvasNodeKind::Asset { asset_id, .. } => Some(asset_id.as_str()),
        QiCutCanvasNodeKind::Generation { task } => task.active_asset_id.as_deref(),
        _ => None,
    }?;
    let asset = state
        .project
        .as_ref()?
        .assets
        .iter()
        .find(|asset| asset.id == asset_id)?;
    matches!(asset.kind, QiCutAssetKind::Image | QiCutAssetKind::Video)
        .then(|| (asset.id.clone(), asset.relative_path.clone(), 0))
}

pub(super) fn qicut_canvas_node_labels(
    state: &QiCutDesktopState,
    node: &QiCutCanvasNode,
) -> (&'static str, String, String) {
    match &node.kind {
        QiCutCanvasNodeKind::Note { title, text, .. } => (
            "NOTE",
            title.clone().unwrap_or_else(|| "Note".to_owned()),
            text.lines().next().unwrap_or_default().to_owned(),
        ),
        QiCutCanvasNodeKind::Asset { asset_id, title } => {
            let asset = state
                .project
                .as_ref()
                .and_then(|project| project.assets.iter().find(|asset| asset.id == *asset_id));
            (
                "MEDIA",
                title.clone().unwrap_or_else(|| asset_id.clone()),
                asset.map_or_else(
                    || "Missing registered asset".to_owned(),
                    |asset| format!("{:?} · {}", asset.kind, asset.relative_path),
                ),
            )
        }
        QiCutCanvasNodeKind::Group { name, .. } => {
            ("GROUP", name.clone(), "Canvas group".to_owned())
        }
        QiCutCanvasNodeKind::Generation { task } => (
            "GENERATE",
            task.title
                .clone()
                .unwrap_or_else(|| format!("{:?}", task.media_kind)),
            task.active_asset_id.as_ref().map_or_else(
                || qicut_canvas_truncate(&task.prompt, 120),
                |asset_id| format!("Ready · {asset_id}"),
            ),
        ),
        QiCutCanvasNodeKind::Cut => {
            let count = state
                .project
                .as_ref()
                .and_then(|project| {
                    project
                        .canvases
                        .iter()
                        .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
                })
                .map_or(0, |board| {
                    board.edges.iter().filter(|edge| edge.to == node.id).count()
                });
            (
                "CUT ORDER",
                "Timeline order".to_owned(),
                format!("{count} connected inputs"),
            )
        }
    }
}

unsafe fn qicut_draw_media_panel(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    panel_width: i32,
    bottom: i32,
) {
    unsafe {
        for (index, label) in super::qicut_workspace_layout::QICUT_LIBRARY_TABS
            .iter()
            .enumerate()
        {
            let rect = super::qicut_workspace_layout::qicut_library_tab_bounds(panel_width, index);
            let label = if panel_width < 400 {
                super::qicut_workspace_layout::QICUT_LIBRARY_COMPACT_TABS[index]
            } else {
                label
            };
            if state.library_tab_hover == Some(index) && state.library_tab != index {
                qicut_fill_round_rect(
                    hdc,
                    RECT {
                        left: rect.left + 4,
                        top: rect.top + 4,
                        right: rect.right - 4,
                        bottom: rect.bottom - 5,
                    },
                    super::qicut_workspace_layout::QICUT_CONTROL_HOVER,
                    8,
                );
            }
            let tab_text_rect = RECT {
                left: rect.left + 2,
                top: rect.top,
                right: rect.right - 2,
                bottom: rect.bottom - 2,
            };
            let tab_color = if index == state.library_tab || state.library_tab_hover == Some(index) {
                QICUT_TEXT
            } else {
                QICUT_TEXT_MUTED
            };
            if !super::qicut_d2d::qicut_d2d_draw_text(
                hdc,
                tab_text_rect,
                label,
                tab_color,
                if index == state.library_tab {
                    super::qicut_d2d::QiCutD2DTextStyle::UiMedium
                } else {
                    super::qicut_d2d::QiCutD2DTextStyle::Ui
                },
                super::qicut_d2d::QiCutD2DTextAlign::Center,
            ) {
                qicut_draw_text(hdc, rect.left + 8, rect.top + 8, label, tab_color);
            }
            if index == state.library_tab {
                let indicator = RECT {
                    left: rect.left + 8,
                    top: rect.bottom - 2,
                    right: rect.right - 8,
                    bottom: rect.bottom,
                };
                qicut_fill_round_rect(hdc, indicator, QICUT_ACCENT, 2);
            }
        }
        // Subtle full-width hairline separating the tab bar from the search/content area.
        qicut_fill_rect(
            hdc,
            RECT {
                left: 7,
                top: super::qicut_workspace_layout::QICUT_WORKSPACE_TAB_BOTTOM,
                right: panel_width + 5,
                bottom: super::qicut_workspace_layout::QICUT_WORKSPACE_TAB_BOTTOM + 1,
            },
            QICUT_BORDER,
        );
        // Unified search box chrome shared by all five library tabs.
        let search_top = super::qicut_workspace_layout::QICUT_LIBRARY_SEARCH_TOP;
        let search_bottom =
            search_top + super::qicut_workspace_layout::QICUT_LIBRARY_SEARCH_HEIGHT;
        let search_right = if state.library_tab == 0 {
            panel_width - 94
        } else {
            panel_width - 8
        };
        let search_rect = RECT {
            left: 16,
            top: search_top,
            right: search_right,
            bottom: search_bottom,
        };
        if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
            hdc,
            search_rect,
            QICUT_CANVAS,
            1.0,
            QICUT_BORDER,
            1.0,
            5.0,
            1.0,
        ) {
            qicut_fill_round_rect(hdc, search_rect, QICUT_CANVAS, 10);
            qicut_draw_panel_border_with_radius(hdc, search_rect, 10);
        }
        qicut_draw_search_icon(hdc, 25, search_top + 8, QICUT_TEXT_MUTED);
        if state.library_tab != 0 {
            if state.library_tab == 1 {
                qicut_draw_effect_library(hdc, state, panel_width, bottom);
                return;
            }
            if state.library_tab == 2 {
                qicut_draw_transition_library(hdc, state, panel_width, bottom);
                return;
            }
            if state.library_tab == 3 {
                qicut_draw_title_library(hdc, state, panel_width, bottom);
                return;
            }
            if state.library_tab == 4 {
                qicut_draw_audio_library(hdc, state, panel_width, bottom);
                return;
            }
            let (heading, action) = match state.library_tab {
                1 => ("Effects", "Open clip effects inspector"),
                3 => ("Titles", "Create a title at the playhead"),
                _ => ("Audio", "Browse sound library"),
            };
            qicut_draw_text(hdc, 16, 134, heading, QICUT_TEXT);
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: 16,
                    top: 158,
                    right: panel_width - 10,
                    bottom: 188,
                },
                action,
                QICUT_ACCENT,
            );
            return;
        }
        if let Some(project) = state.project.as_ref() {
            let filter = state.media_search.trim().to_lowercase();
            let assets: Vec<_> = project
                .assets
                .iter()
                .filter(|asset| {
                    asset.folder_id == state.media_folder_id
                        && super::qicut_editor::qicut_asset_matches_search(asset, &filter)
                })
                .collect();
            let folders = super::qicut_editor::qicut_media_bin_folders_for_state(state, project);
            let filtered_count = assets.len() + folders.len();
            let media_list_top = super::qicut_media_list_top(state.library_preview_title.is_some());
            let folder_label = state
                .media_folder_id
                .as_deref()
                .and_then(|folder_id| {
                    super::qicut_editor::qicut_media_folder_path(project, folder_id)
                })
                .unwrap_or_else(|| "Project bin".to_owned());
            let item_suffix = if filtered_count == 1 { "item" } else { "items" };
            let bin_summary = format!("{folder_label} ▾ · {filtered_count} {item_suffix}");
            qicut_draw_text(
                hdc,
                16,
                media_list_top - 21,
                &qicut_canvas_truncate(&bin_summary, ((panel_width - 120) / 7).max(8) as usize),
                QICUT_TEXT,
            );
            let sort_rect = RECT {
                left: (panel_width - 120).max(16),
                top: media_list_top - 24,
                right: panel_width - 10,
                bottom: media_list_top - 4,
            };
            if !super::qicut_d2d::qicut_d2d_draw_text(
                hdc,
                sort_rect,
                super::qicut_localization::qicut_translate("Sort: Name"),
                QICUT_TEXT_MUTED,
                super::qicut_d2d::QiCutD2DTextStyle::UiSmall,
                super::qicut_d2d::QiCutD2DTextAlign::Right,
            ) {
                qicut_draw_text(
                    hdc,
                    panel_width - 92,
                    media_list_top - 21,
                    "Sort: Name",
                    QICUT_TEXT_MUTED,
                );
            }
            if let Some(title) = state.library_preview_title.as_deref() {
                let preview_card = RECT {
                    left: 10,
                    top: 174,
                    right: panel_width - 10,
                    bottom: 222,
                };
                qicut_fill_rect(hdc, preview_card, QICUT_PANEL);
                let cover_rect = RECT {
                    left: 14,
                    top: 180,
                    right: 56,
                    bottom: 216,
                };
                qicut_fill_rect(hdc, cover_rect, QICUT_CANVAS);
                if let Some(image) = state.library_preview_image.as_ref() {
                    qicut_draw_frame(hdc, image, &cover_rect);
                } else {
                    qicut_draw_text(
                        hdc,
                        17,
                        191,
                        if state.library_preview_is_audio {
                            "AUDIO"
                        } else if state.library_preview_is_animated {
                            "ANIM"
                        } else if state.library_preview_is_local {
                            "LOCAL"
                        } else {
                            "POSTER"
                        },
                        QICUT_ACCENT,
                    );
                }
                let controls_visible = state.library_preview_has_transport;
                let title_reserve = if controls_visible { 160 } else { 132 };
                let title_capacity = ((panel_width - title_reserve).max(28) / 7) as usize;
                qicut_draw_text(
                    hdc,
                    62,
                    182,
                    &qicut_canvas_truncate(title, title_capacity),
                    QICUT_TEXT,
                );
                let detail = if state.library_preview_has_transport {
                    let seconds = state.library_preview_position_us / 1_000_000;
                    let duration = state.library_preview_duration_us / 1_000_000;
                    format!(
                        "{}{:02}:{:02} / {:02}:{:02}",
                        if state.library_preview_paused {
                            "PAUSED · "
                        } else if state.library_preview_is_animated {
                            "ANIMATION · "
                        } else {
                            "AUDIO · "
                        },
                        seconds / 60,
                        seconds % 60,
                        duration / 60,
                        duration % 60
                    )
                } else if state.library_preview_is_local {
                    "LOCAL VISUAL".to_owned()
                } else {
                    "STICKER POSTER".to_owned()
                };
                qicut_draw_text(hdc, 62, 201, &detail, QICUT_TEXT_MUTED);
                if state.library_preview_has_transport {
                    let left = 62;
                    let right = (panel_width - 16).max(left + 1);
                    let progress_width = right - left;
                    let progress = if state.library_preview_duration_us == 0 {
                        0
                    } else {
                        (u128::from(progress_width as u32)
                            * u128::from(
                                state
                                    .library_preview_position_us
                                    .min(state.library_preview_duration_us),
                            )
                            / u128::from(state.library_preview_duration_us))
                            as i32
                    };
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left,
                            top: 216,
                            right,
                            bottom: 220,
                        },
                        QICUT_CANVAS,
                    );
                    if progress > 0 {
                        qicut_fill_rect(
                            hdc,
                            RECT {
                                left,
                                top: 216,
                                right: left + progress,
                                bottom: 220,
                            },
                            QICUT_ACCENT,
                        );
                    }
                    let marker_x = (left + progress).clamp(left, right);
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: marker_x - 2,
                            top: 214,
                            right: marker_x + 2,
                            bottom: 222,
                        },
                        QICUT_TEXT,
                    );
                }
            }
            let list_bottom = bottom - super::QICUT_MEDIA_BOTTOM_RESERVE;
            let media_list_top = super::qicut_media_list_top(state.library_preview_title.is_some());
            if state.local_media_grid_active {
                qicut_draw_text(
                    hdc,
                    12,
                    media_list_top + 1,
                    &format!("LOCAL MEDIA · {} ITEMS", state.local_media_grid_items.len()),
                    QICUT_ACCENT,
                );
                qicut_draw_text(
                    hdc,
                    12,
                    media_list_top + 15,
                    "Click preview · double-click import",
                    QICUT_TEXT_MUTED,
                );
                let local_grid_top = super::qicut_local_media_grid_top(media_list_top);
                let visible_rows = ((list_bottom - local_grid_top).max(0)
                    / super::QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT)
                    as usize;
                let start = state
                    .local_media_grid_scroll
                    .saturating_mul(super::QICUT_LOCAL_MEDIA_GRID_COLUMNS);
                for (cell, item) in state
                    .local_media_grid_items
                    .iter()
                    .skip(start)
                    .take(visible_rows * super::QICUT_LOCAL_MEDIA_GRID_COLUMNS)
                    .enumerate()
                {
                    let column = cell % super::QICUT_LOCAL_MEDIA_GRID_COLUMNS;
                    let row = cell / super::QICUT_LOCAL_MEDIA_GRID_COLUMNS;
                    let left = 10
                        + column as i32
                            * (super::QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH
                                + super::QICUT_LOCAL_MEDIA_GRID_GAP);
                    let top =
                        local_grid_top + row as i32 * super::QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT;
                    let tile = RECT {
                        left,
                        top,
                        right: left + super::QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH,
                        bottom: top + super::QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT - 4,
                    };
                    qicut_fill_rect(
                        hdc,
                        tile,
                        if item.stale {
                            QICUT_CANVAS
                        } else {
                            QICUT_PANEL
                        },
                    );
                    let image = RECT {
                        left: left + 4,
                        top: top + 4,
                        right: left + super::QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH - 4,
                        bottom: top + 49,
                    };
                    qicut_fill_rect(hdc, image, 0x00110F0E);
                    if let Some(thumbnail) = state.local_media_grid_thumbnail_cache.get(&item.path)
                    {
                        qicut_draw_frame(hdc, thumbnail, &image);
                    } else {
                        let kind = match item.kind {
                            QiCutAssetKind::Video => "VIDEO",
                            QiCutAssetKind::Audio => "AUDIO",
                            QiCutAssetKind::Image => "IMAGE",
                        };
                        qicut_draw_text(hdc, left + 7, top + 21, kind, QICUT_ACCENT);
                    }
                    qicut_draw_text(
                        hdc,
                        left + 3,
                        top + 54,
                        &qicut_canvas_truncate(&item.file_name, 8),
                        QICUT_TEXT,
                    );
                    qicut_draw_text(
                        hdc,
                        left + 3,
                        top + 67,
                        if item.stale {
                            "STALE"
                        } else {
                            match item.kind {
                                QiCutAssetKind::Video => "VIDEO",
                                QiCutAssetKind::Audio => "AUDIO",
                                QiCutAssetKind::Image => "IMAGE",
                            }
                        },
                        QICUT_TEXT_MUTED,
                    );
                }
                if state.local_media_grid_items.is_empty() {
                    qicut_draw_text(
                        hdc,
                        12,
                        local_grid_top + 12,
                        "No local media matches.",
                        QICUT_TEXT_MUTED,
                    );
                }
            } else {
                let visible_rows = ((list_bottom - media_list_top).max(0)
                    / super::qicut_media_row_height()) as usize;
                let total_rows = filtered_count.div_ceil(super::QICUT_MEDIA_GRID_COLUMNS);
                let scroll_row = state.media_asset_scroll / super::QICUT_MEDIA_GRID_COLUMNS;
                qicut_draw_library_scrollbar(
                    hdc,
                    panel_width,
                    media_list_top,
                    list_bottom,
                    total_rows,
                    visible_rows,
                    scroll_row,
                );
                let start = state.media_asset_scroll;
                let visible_slots = visible_rows * super::QICUT_MEDIA_GRID_COLUMNS;
                let cell_width = (panel_width - 16 - super::qicut_workspace_layout::QICUT_LIBRARY_SCROLLBAR_GUTTER)
                    / super::QICUT_MEDIA_GRID_COLUMNS as i32;
                for (index, (folder_id, name, item_count)) in
                    folders.iter().skip(start).take(visible_slots).enumerate()
                {
                    let column = index % super::QICUT_MEDIA_GRID_COLUMNS;
                    let row = index / super::QICUT_MEDIA_GRID_COLUMNS;
                    let x = 17 + column as i32 * cell_width;
                    let y = media_list_top + row as i32 * super::qicut_media_row_height();
                    let image = RECT {
                        left: x + 2,
                        top: y + 2,
                        right: x + cell_width - 8,
                        bottom: y + 2 + super::qicut_media_image_height(panel_width),
                    };
                    let is_drop_target =
                        state.media_folder_drop_target_id.as_deref() == Some(folder_id.as_str());
                    qicut_fill_rect(
                        hdc,
                        image,
                        if is_drop_target {
                            QICUT_ACCENT_PRESSED
                        } else {
                            QICUT_PANEL_ALT
                        },
                    );
                    qicut_draw_panel_border(hdc, image);
                    let folder_body = RECT {
                        left: image.left + 18,
                        top: image.top + 26,
                        right: (image.left + 94).min(image.right - 12),
                        bottom: image.bottom - 18,
                    };
                    qicut_fill_rect(
                        hdc,
                        folder_body,
                        if is_drop_target {
                            QICUT_TEXT
                        } else {
                            QICUT_ACCENT
                        },
                    );
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: folder_body.left,
                            top: folder_body.top - 7,
                            right: (folder_body.left + 32).min(folder_body.right),
                            bottom: folder_body.top + 2,
                        },
                        if is_drop_target {
                            QICUT_TEXT
                        } else {
                            QICUT_ACCENT
                        },
                    );
                    let folder_detail = if is_drop_target {
                        "DROP HERE".to_owned()
                    } else if *item_count == 1 {
                        "1 item".to_owned()
                    } else {
                        format!("{item_count} items")
                    };
                    qicut_draw_text(
                        hdc,
                        image.right - 62,
                        image.bottom - 19,
                        &folder_detail,
                        QICUT_TEXT,
                    );
                    qicut_draw_text(
                        hdc,
                        x + 3,
                        image.bottom + 5,
                        &qicut_canvas_truncate(name, ((cell_width - 8) / 7).max(1) as usize),
                        QICUT_TEXT,
                    );
                }
                let visible_folder_slots = folders.len().saturating_sub(start).min(visible_slots);
                let visible_asset_slots = visible_slots.saturating_sub(visible_folder_slots);
                let asset_start = start.saturating_sub(folders.len());
                for (index, asset) in assets
                    .iter()
                    .skip(asset_start)
                    .take(visible_asset_slots)
                    .enumerate()
                {
                    let grid_slot = visible_folder_slots + index;
                    let column = grid_slot % super::QICUT_MEDIA_GRID_COLUMNS;
                    let row = grid_slot / super::QICUT_MEDIA_GRID_COLUMNS;
                    let x = 17 + column as i32 * cell_width;
                    let y = media_list_top + row as i32 * super::qicut_media_row_height();
                    let selected = state.selected_asset_ids.contains(&asset.id)
                        || state.selected_asset_id.as_ref() == Some(&asset.id);
                    let image = RECT {
                        left: x + 2,
                        top: y + 2,
                        right: x + cell_width - 8,
                        bottom: y + 2 + super::qicut_media_image_height(panel_width),
                    };
                    qicut_fill_round_rect(
                        hdc,
                        image,
                        if selected { QICUT_ACCENT } else { QICUT_PANEL },
                        super::qicut_workspace_layout::QICUT_MEDIA_CARD_RADIUS_PX * 2,
                    );
                    if let Some(frame) = state.media_thumbnail_cache.get(&(
                        asset.id.clone(),
                        asset.relative_path.clone(),
                        0,
                    )) {
                        qicut_draw_frame_cover_rounded(
                            hdc,
                            frame,
                            &image,
                            super::qicut_workspace_layout::QICUT_MEDIA_CARD_RADIUS_PX,
                        );
                    } else {
                        let center_x = (image.left + image.right) / 2;
                        let center_y = (image.top + image.bottom) / 2;
                        let glyph_paths: &[&[(i32, i32)]] = match asset.kind {
                            QiCutAssetKind::Audio => &[
                                &[(-8, 2), (-8, -2)],
                                &[(-4, 6), (-4, -6)],
                                &[(0, 9), (0, -9)],
                                &[(4, 5), (4, -5)],
                                &[(8, 3), (8, -3)],
                            ],
                            QiCutAssetKind::Video => &[
                                &[(-9, -6), (5, -6), (5, 6), (-9, 6), (-9, -6)],
                                &[(5, -2), (10, -5), (10, 5), (5, 2)],
                            ],
                            QiCutAssetKind::Image => &[
                                &[(-9, -6), (9, -6), (9, 6), (-9, 6), (-9, -6)],
                                &[(-8, 4), (-3, -1), (2, 3), (5, 0), (8, 4)],
                            ],
                        };
                        let drew_icon = super::qicut_d2d::qicut_d2d_draw_stroke_paths(
                            hdc,
                            center_x as f32,
                            (center_y - 4) as f32,
                            image,
                            glyph_paths,
                            QICUT_TEXT_MUTED,
                            1.5,
                        );
                        if !drew_icon {
                            qicut_draw_text(
                                hdc,
                                x + 8,
                                y + 24,
                                match asset.kind {
                                    QiCutAssetKind::Audio => "AUDIO",
                                    QiCutAssetKind::Video => "VIDEO",
                                    QiCutAssetKind::Image => "IMAGE",
                                },
                                QICUT_TEXT_MUTED,
                            );
                        }
                    }
                    if let Some(duration) = asset.duration_us {
                        let seconds = duration / 1_000_000;
                        let badge = RECT {
                            left: (image.right - 50).max(image.left + 4),
                            top: (image.bottom - 24).max(image.top + 4),
                            right: image.right - 6,
                            bottom: image.bottom - 5,
                        };
                        qicut_fill_round_rect(
                            hdc,
                            badge,
                            QICUT_CANVAS,
                            super::qicut_workspace_layout::QICUT_MEDIA_DURATION_BADGE_RADIUS_PX * 2,
                        );
                        qicut_draw_text(
                            hdc,
                            badge.left + 5,
                            badge.top + 2,
                            &format!("{}:{:02}", seconds / 60, seconds % 60),
                            QICUT_TEXT,
                        );
                    }
                    let name = asset
                        .metadata
                        .display_name
                        .as_deref()
                        .or_else(|| {
                            Path::new(&asset.relative_path)
                                .file_name()
                                .and_then(|name| name.to_str())
                        })
                        .unwrap_or(&asset.relative_path);
                    qicut_draw_text(
                        hdc,
                        x + 3,
                        image.bottom + 5,
                        &qicut_canvas_truncate(name, ((cell_width - 8) / 7).max(1) as usize),
                        if selected { QICUT_ACCENT } else { QICUT_TEXT },
                    );
                }
                if assets.is_empty() && folders.is_empty() {
                    qicut_draw_text(
                        hdc,
                        16,
                        media_list_top + 6,
                        if project.assets.is_empty() {
                            "Use Import to add footage."
                        } else if state.media_folder_id.is_some() && state.media_search.is_empty() {
                            "No media in this folder. Use the folder menu to add or browse."
                        } else {
                            "No assets match this filter."
                        },
                        QICUT_TEXT_MUTED,
                    );
                }
            }
        } else {
            qicut_draw_text(hdc, 16, 90, "No project open", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                16,
                116,
                "Create or open a QiCut project.",
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_transition_library(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    panel_width: i32,
    bottom: i32,
) {
    unsafe {
        let selected_count =
            state
                .selected_clip_ids
                .len()
                .max(if state.selected_clip_id.is_some() {
                    1
                } else {
                    0
                });
        let presets = qicut_editor::qicut_library_transitions(&state.library_catalog_search);
        qicut_draw_text(
            hdc,
            16,
            136,
            &format!("Transitions · {}", presets.len()),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            16,
            154,
            if selected_count == 2 {
                "Two clips selected · choose a transition"
            } else {
                "Select two clips, then choose a transition"
            },
            QICUT_TEXT_MUTED,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: panel_width - 76,
                top: 134,
                right: panel_width - 10,
                bottom: 162,
            },
            "More…",
            QICUT_ACCENT,
        );

        let content_bottom = bottom - super::qicut_workspace_layout::QICUT_MEDIA_BOTTOM_RESERVE;
        let row_height = super::qicut_workspace_layout::QICUT_LIBRARY_CARD_HEIGHT
            + super::qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
        let visible_rows =
            ((content_bottom - super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
                / row_height) as usize;
        let total_rows = presets
            .len()
            .div_ceil(super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS);
        qicut_draw_library_scrollbar(
            hdc,
            panel_width,
            super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP,
            content_bottom,
            total_rows,
            visible_rows,
            state.library_transition_scroll_rows,
        );
        let first = state.library_transition_scroll_rows
            * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
        for slot in 0..visible_rows * 2 {
            let Some(preset) = first
                .checked_add(slot)
                .and_then(|index| presets.get(index).copied())
            else {
                break;
            };
            let card = super::qicut_workspace_layout::qicut_library_card_bounds(panel_width, slot);
            if card.bottom > content_bottom {
                continue;
            }
            if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
                hdc,
                card,
                QICUT_PANEL,
                1.0,
                QICUT_BORDER,
                1.0,
                5.0,
                1.0,
            ) {
                qicut_fill_rect(hdc, card, QICUT_PANEL);
                qicut_draw_panel_border_with_radius(hdc, card, 10);
            }
            let preview = RECT {
                left: card.left + 7,
                top: card.top + 7,
                right: card.left + 45,
                bottom: card.bottom - 7,
            };
            qicut_fill_round_rect(hdc, preview, QICUT_CANVAS, 8);
            let inset = RECT {
                left: preview.left + 5,
                top: preview.top + 6,
                right: preview.right - 5,
                bottom: preview.bottom - 6,
            };
            qicut_fill_round_rect(
                hdc,
                inset,
                if slot.is_multiple_of(2) {
                    QICUT_OVERLAY_TRACK
                } else {
                    QICUT_VIDEO_TRACK
                },
                6,
            );
            let direction = match preset {
                QiCutTimelineMovePreset::PushLeft
                | QiCutTimelineMovePreset::SlideLeft
                | QiCutTimelineMovePreset::RevealLeft
                | QiCutTimelineMovePreset::WipeLeft => "←",
                QiCutTimelineMovePreset::PushRight
                | QiCutTimelineMovePreset::SlideRight
                | QiCutTimelineMovePreset::WipeRight => "→",
                QiCutTimelineMovePreset::PushUp
                | QiCutTimelineMovePreset::SlideUp
                | QiCutTimelineMovePreset::WipeUp => "↑",
                QiCutTimelineMovePreset::PushDown
                | QiCutTimelineMovePreset::SlideDown
                | QiCutTimelineMovePreset::WipeDown => "↓",
                QiCutTimelineMovePreset::CameraWhipLeft => "⇇",
                QiCutTimelineMovePreset::CameraWhipRight => "⇉",
                QiCutTimelineMovePreset::CameraWhipUp => "⇈",
                QiCutTimelineMovePreset::CameraWhipDown => "⇊",
                QiCutTimelineMovePreset::Iris => "◎",
                QiCutTimelineMovePreset::Diamond => "◇",
                QiCutTimelineMovePreset::Flip
                | QiCutTimelineMovePreset::Spin
                | QiCutTimelineMovePreset::CameraSpin
                | QiCutTimelineMovePreset::CameraSpinBack => "↻",
                QiCutTimelineMovePreset::ZoomIn | QiCutTimelineMovePreset::CameraZoomThrough => "↗",
                QiCutTimelineMovePreset::ZoomOut | QiCutTimelineMovePreset::CameraPullBack => "↙",
                QiCutTimelineMovePreset::FlashDissolve
                | QiCutTimelineMovePreset::CameraFlashZoom => "✦",
                QiCutTimelineMovePreset::BlurDissolve
                | QiCutTimelineMovePreset::BlurRush
                | QiCutTimelineMovePreset::CameraBlur => "»",
                QiCutTimelineMovePreset::CameraShake => "↯",
                _ => "↔",
            };
            qicut_draw_text(
                hdc,
                preview.left + 9,
                preview.top + 6,
                direction,
                QICUT_TEXT,
            );
            let text_left = preview.right + 8;
            let text_width = ((card.right - text_left - 6) / 7).max(5) as usize;
            qicut_draw_text(
                hdc,
                text_left,
                card.top + 13,
                &qicut_canvas_truncate(preset.label(), text_width),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                text_left,
                card.top + 37,
                &if preset.group() == "camera_cut" {
                    format!(
                        "CAMERA CUT · {:.1}s",
                        preset.default_duration_us() as f64 / 1_000_000.0
                    )
                } else {
                    format!("MOVE · {} ms", preset.default_duration_us() / 1_000)
                },
                QICUT_TEXT_MUTED,
            );
        }
        let range_start = first + 1;
        let range_end = (first + visible_rows * 2).min(presets.len());
        if visible_rows > 0 {
            qicut_draw_text(
                hdc,
                panel_width - 88,
                content_bottom - 18,
                &format!("{range_start}–{range_end} / {}", presets.len()),
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_effect_library(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    panel_width: i32,
    bottom: i32,
) {
    unsafe {
        let templates = match qicut_editor::qicut_library_effects(&state.library_catalog_search) {
            Ok(templates) => templates,
            Err(error) => {
                qicut_draw_text(hdc, 16, 136, "OpenFilm effects unavailable", QICUT_TEXT);
                qicut_draw_text(hdc, 16, 158, &error, QICUT_TEXT_MUTED);
                return;
            }
        };
        qicut_draw_text(
            hdc,
            16,
            136,
            &format!("OpenFilm effects · {} · CC0", templates.len()),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            16,
            154,
            if state.project.is_some() {
                "Click a template to add an editable overlay effect"
            } else {
                "Open a project to add an effect template"
            },
            QICUT_TEXT_MUTED,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: panel_width - 76,
                top: 134,
                right: panel_width - 10,
                bottom: 162,
            },
            "Looks…",
            QICUT_ACCENT,
        );

        let content_bottom = bottom - super::qicut_workspace_layout::QICUT_MEDIA_BOTTOM_RESERVE;
        let card_height =
            super::qicut_workspace_layout::qicut_page_template_card_height(panel_width);
        let row_height = card_height + super::qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
        let visible_rows =
            ((content_bottom - super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
                / row_height) as usize;
        let total_rows = templates
            .len()
            .div_ceil(super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS);
        qicut_draw_library_scrollbar(
            hdc,
            panel_width,
            super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP,
            content_bottom,
            total_rows,
            visible_rows,
            state.library_effect_scroll_rows,
        );
        let first = state.library_effect_scroll_rows
            * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
        for slot in 0..visible_rows * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
            let Some(template) = first
                .checked_add(slot)
                .and_then(|index| templates.get(index).copied())
            else {
                break;
            };
            let card =
                super::qicut_workspace_layout::qicut_page_template_card_bounds(panel_width, slot);
            if card.bottom > content_bottom {
                continue;
            }
            if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
                hdc,
                card,
                QICUT_PANEL,
                1.0,
                QICUT_BORDER,
                1.0,
                5.0,
                1.0,
            ) {
                qicut_fill_rect(hdc, card, QICUT_PANEL);
                qicut_draw_panel_border_with_radius(hdc, card, 10);
            }
            let preview = RECT {
                left: card.left + 4,
                top: card.top + 4,
                right: card.right - 4,
                bottom: card.top + 4 + (card.right - card.left - 8) * 9 / 16,
            };
            qicut_fill_round_rect(hdc, preview, QICUT_CANVAS, 8);
            if let Some(frame) = qicut_effect_template_poster_cache().get(&template.id) {
                qicut_draw_frame_cover_rounded(hdc, frame, &preview, 4);
            }
            let title_top = preview.bottom + 6;
            let text_width = ((card.right - card.left - 16) / 8).max(5) as usize;
            qicut_draw_text(
                hdc,
                card.left + 8,
                title_top,
                &qicut_canvas_truncate(&template.name, text_width),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                card.left + 8,
                title_top + 20,
                &format!(
                    "{} · {:.1} s",
                    template.category,
                    template.duration_us as f64 / 1_000_000.0
                ),
                QICUT_TEXT_MUTED,
            );
        }
        let range_start = first + if templates.is_empty() { 0 } else { 1 };
        let range_end = (first + visible_rows * 2).min(templates.len());
        if visible_rows > 0 && !templates.is_empty() {
            qicut_draw_text(
                hdc,
                panel_width - 88,
                content_bottom - 18,
                &format!("{range_start}–{range_end} / {}", templates.len()),
                QICUT_TEXT_MUTED,
            );
        } else if templates.is_empty() {
            qicut_draw_text(
                hdc,
                16,
                190,
                "No effect templates match this search.",
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_audio_library(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    panel_width: i32,
    bottom: i32,
) {
    unsafe {
        qicut_draw_search_icon(hdc, 24, 101, QICUT_TEXT_MUTED);
        let sounds = qicut_editor::qicut_library_sounds(&state.library_catalog_search);
        let preview_visible =
            state.library_preview_title.is_some() && state.library_preview_is_audio;
        let previewed_builtin_sound = state
            .library_preview_asset_id
            .as_deref()
            .and_then(|asset_id| asset_id.strip_prefix("qicut://library/cc0/"));
        if let Some(recording) = state.audio_recording.as_ref() {
            let elapsed = recording.started_at.elapsed().as_secs();
            qicut_draw_text(hdc, 16, 136, "Voice-over recording", QICUT_TEXT);
            qicut_draw_text(
                hdc,
                16,
                156,
                &format!(
                    "REC · {:02}:{:02} · captured at playhead",
                    elapsed / 60,
                    elapsed % 60
                ),
                QICUT_ACCENT,
            );
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: panel_width - 154,
                    top: 132,
                    right: panel_width - 82,
                    bottom: 164,
                },
                "Stop",
                QICUT_ACCENT,
            );
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: panel_width - 76,
                    top: 132,
                    right: panel_width - 12,
                    bottom: 164,
                },
                "Discard",
                QICUT_PANEL_ALT,
            );
            let peak_db = recording.recording.input_peak_level_db();
            qicut_draw_text(hdc, 16, 182, "Input peak", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                panel_width - 88,
                182,
                &format!("{peak_db:.0} dBFS"),
                if peak_db >= -3.0 {
                    0x0000_00FF
                } else {
                    QICUT_TEXT
                },
            );
            let meter = RECT {
                left: 16,
                top: 190,
                right: panel_width - 16,
                bottom: 198,
            };
            qicut_fill_rect(hdc, meter, QICUT_CANVAS);
            let meter_width = (meter.right - meter.left).max(0);
            let meter_fraction = ((peak_db + 60.0) / 60.0).clamp(0.0, 1.0);
            let active_width = (meter_width as f32 * meter_fraction).round() as i32;
            let meter_color = if peak_db >= -3.0 {
                0x0000_00FF
            } else if peak_db >= -12.0 {
                0x0000_BFFF
            } else {
                QICUT_ACCENT
            };
            if active_width > 0 {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        right: meter.left + active_width,
                        ..meter
                    },
                    meter_color,
                );
            }
        } else {
            let heading = if state.audio_recording_starting {
                "Opening microphone…".to_owned()
            } else if state.audio_recording_stopping {
                "Saving voice-over…".to_owned()
            } else if state.audio_input_scan_pending {
                "Searching for microphone…".to_owned()
            } else {
                format!("CC0 sound effects · {}", sounds.len())
            };
            let helper = if state.audio_recording_starting {
                "Recording will begin at the current playhead"
            } else if state.audio_recording_stopping {
                "Finalizing WAV and adding it to the timeline"
            } else if state.audio_input_scan_pending {
                "Reading Windows audio input devices"
            } else if state.project.is_some() && previewed_builtin_sound.is_some() {
                "Preview the sound, then add it at the playhead"
            } else if state.project.is_some() {
                "Preview a sound or record a voice-over"
            } else {
                "Preview a sound · open a project to record or add"
            };
            qicut_draw_text(hdc, 16, 136, &heading, QICUT_TEXT);
            qicut_draw_text(hdc, 16, 156, helper, QICUT_TEXT_MUTED);

            let primary_label = if state.audio_recording_starting {
                "Starting…"
            } else if state.audio_recording_stopping {
                "Saving…"
            } else if state.audio_input_scan_pending {
                "Searching…"
            } else if previewed_builtin_sound.is_some() {
                "Add"
            } else {
                "Record"
            };
            let primary_color = if state.audio_recording_starting
                || state.audio_recording_stopping
                || state.audio_input_scan_pending
            {
                QICUT_PANEL_ALT
            } else {
                QICUT_ACCENT
            };
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: panel_width - 154,
                    top: 132,
                    right: panel_width - 82,
                    bottom: 164,
                },
                primary_label,
                primary_color,
            );
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: panel_width - 76,
                    top: 132,
                    right: panel_width - 12,
                    bottom: 164,
                },
                "More…",
                QICUT_ACCENT,
            );
        }

        if preview_visible && let Some(title) = state.library_preview_title.as_deref() {
            let preview_card = RECT {
                left: 10,
                top: 174,
                right: panel_width - 10,
                bottom: 222,
            };
            qicut_fill_rect(hdc, preview_card, QICUT_PANEL);
            let audio_badge = RECT {
                left: 14,
                top: 180,
                right: 56,
                bottom: 216,
            };
            qicut_fill_rect(hdc, audio_badge, QICUT_CANVAS);
            qicut_draw_text(hdc, 17, 191, "AUDIO", QICUT_ACCENT);
            let title_capacity = ((panel_width - 176).max(28) / 7) as usize;
            qicut_draw_text(
                hdc,
                62,
                182,
                &qicut_canvas_truncate(title, title_capacity),
                QICUT_TEXT,
            );
            let seconds = state.library_preview_position_us / 1_000_000;
            let duration = state.library_preview_duration_us / 1_000_000;
            let detail = format!(
                "{}{:02}:{:02} / {:02}:{:02}",
                if state.library_preview_paused {
                    "PAUSED · "
                } else {
                    "AUDIO · "
                },
                seconds / 60,
                seconds % 60,
                duration / 60,
                duration % 60
            );
            qicut_draw_text(hdc, 62, 201, &detail, QICUT_TEXT_MUTED);
            let left = 62;
            let right = (panel_width - 16).max(left + 1);
            let progress = if state.library_preview_duration_us == 0 {
                0
            } else {
                (u128::from((right - left) as u32)
                    * u128::from(
                        state
                            .library_preview_position_us
                            .min(state.library_preview_duration_us),
                    )
                    / u128::from(state.library_preview_duration_us)) as i32
            };
            qicut_fill_rect(
                hdc,
                RECT {
                    left,
                    top: 216,
                    right,
                    bottom: 220,
                },
                QICUT_CANVAS,
            );
            if progress > 0 {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left,
                        top: 216,
                        right: left + progress,
                        bottom: 220,
                    },
                    QICUT_ACCENT,
                );
            }
        }

        let card_top = super::qicut_workspace_layout::qicut_audio_library_card_top(
            preview_visible,
            state.audio_recording.is_some(),
        );
        let content_bottom = bottom - super::qicut_workspace_layout::QICUT_MEDIA_BOTTOM_RESERVE;
        let row_height = super::qicut_workspace_layout::QICUT_LIBRARY_CARD_HEIGHT
            + super::qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
        let visible_rows = ((content_bottom - card_top).max(0) / row_height) as usize;
        let total_rows = sounds
            .len()
            .div_ceil(super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS);
        qicut_draw_library_scrollbar(
            hdc,
            panel_width,
            card_top,
            content_bottom,
            total_rows,
            visible_rows,
            state.library_audio_scroll_rows,
        );
        let first = state.library_audio_scroll_rows
            * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
        for slot in 0..visible_rows * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
            let Some(sound) = first.checked_add(slot).and_then(|index| sounds.get(index)) else {
                break;
            };
            let card = super::qicut_workspace_layout::qicut_library_card_bounds_at(
                panel_width,
                slot,
                card_top,
            );
            if card.bottom > content_bottom {
                continue;
            }
            let selected = previewed_builtin_sound == Some(sound.id);
            let card_border = if selected { QICUT_ACCENT } else { QICUT_BORDER };
            if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
                hdc,
                card,
                QICUT_PANEL,
                1.0,
                card_border,
                1.0,
                5.0,
                1.0,
            ) {
                qicut_fill_rect(hdc, card, QICUT_PANEL);
                qicut_draw_panel_border_with_radius(hdc, card, 10);
            }

            let icon = RECT {
                left: card.left + 7,
                top: card.top + 7,
                right: card.left + 45,
                bottom: card.bottom - 7,
            };
            let icon_color = match sound.collection {
                "ambience" => QICUT_AUDIO_TRACK,
                "foley" => QICUT_OVERLAY_TRACK,
                "music" => QICUT_CLIP_COMPOSITION,
                _ => QICUT_VIDEO_TRACK,
            };
            qicut_fill_round_rect(hdc, icon, icon_color, 8);
            if !super::qicut_d2d::qicut_d2d_draw_text(
                hdc,
                icon,
                "SFX",
                QICUT_TEXT,
                super::qicut_d2d::QiCutD2DTextStyle::UiSmall,
                super::qicut_d2d::QiCutD2DTextAlign::Center,
            ) {
                qicut_draw_text(hdc, icon.left + 7, icon.top + 13, "SFX", QICUT_TEXT);
            }

            let text_left = icon.right + 8;
            let text_width = ((card.right - text_left - 6) / 8).max(5) as usize;
            qicut_draw_text(
                hdc,
                text_left,
                card.top + 8,
                &qicut_canvas_truncate(sound.title, text_width),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                text_left,
                card.top + 29,
                &qicut_canvas_truncate(sound.title_zh, text_width),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                text_left,
                card.top + 44,
                &qicut_canvas_truncate(
                    &format!(
                        "{} · {:.1}s",
                        sound.collection.to_uppercase(),
                        sound.duration_us as f64 / 1_000_000.0
                    ),
                    text_width,
                ),
                QICUT_TEXT_MUTED,
            );
        }
        if sounds.is_empty() {
            qicut_draw_text(
                hdc,
                16,
                card_top + 8,
                "No bundled sound matches this search.",
                QICUT_TEXT_MUTED,
            );
        } else if visible_rows > 0 {
            let range_start = first + 1;
            let range_end = (first + visible_rows * 2).min(sounds.len());
            qicut_draw_text(
                hdc,
                panel_width - 88,
                content_bottom - 18,
                &format!("{range_start}–{range_end} / {}", sounds.len()),
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_title_library(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    panel_width: i32,
    bottom: i32,
) {
    unsafe {
        let templates = match qicut_openfilm::qicut_openfilm_search_title_templates(
            &state.library_catalog_search,
        ) {
            Ok(templates) => templates,
            Err(error) => {
                qicut_draw_text(
                    hdc,
                    16,
                    140,
                    "Title library could not be loaded",
                    QICUT_TEXT,
                );
                qicut_draw_text(hdc, 16, 164, &error, QICUT_TEXT_MUTED);
                return;
            }
        };
        qicut_draw_text(
            hdc,
            16,
            136,
            &format!("OpenFilm titles · {} · CC0", templates.len()),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            16,
            154,
            if state.project.is_some() {
                "Click a template to add editable title layers"
            } else {
                "Open a project to add a title template"
            },
            QICUT_TEXT_MUTED,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: panel_width - 96,
                top: 134,
                right: panel_width - 10,
                bottom: 162,
            },
            "New title",
            QICUT_ACCENT,
        );

        let content_bottom = bottom - super::qicut_workspace_layout::QICUT_MEDIA_BOTTOM_RESERVE;
        let card_height =
            super::qicut_workspace_layout::qicut_page_template_card_height(panel_width);
        let row_height = card_height + super::qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
        let visible_rows =
            ((content_bottom - super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
                / row_height) as usize;
        let total_rows = templates
            .len()
            .div_ceil(super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS);
        qicut_draw_library_scrollbar(
            hdc,
            panel_width,
            super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP,
            content_bottom,
            total_rows,
            visible_rows,
            state.library_title_scroll_rows,
        );
        let first = state.library_title_scroll_rows
            * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
        for slot in 0..visible_rows * super::qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
            let Some(template) = first
                .checked_add(slot)
                .and_then(|index| templates.get(index).copied())
            else {
                break;
            };
            let card =
                super::qicut_workspace_layout::qicut_page_template_card_bounds(panel_width, slot);
            if card.bottom > content_bottom {
                continue;
            }
            if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
                hdc,
                card,
                QICUT_PANEL,
                1.0,
                QICUT_BORDER,
                1.0,
                5.0,
                1.0,
            ) {
                qicut_fill_rect(hdc, card, QICUT_PANEL);
                qicut_draw_panel_border_with_radius(hdc, card, 10);
            }
            let card_width = card.right - card.left;
            let card_height = card.bottom - card.top;
            let preview_height = (card_width * 9 / 16).min(card_height - 40).max(64);
            let preview = RECT {
                left: card.left + 4,
                top: card.top + 4,
                right: card.right - 4,
                bottom: card.top + 4 + preview_height,
            };
            qicut_fill_round_rect(hdc, preview, QICUT_CANVAS, 8);
            if let Some(frame) = qicut_title_template_poster_cache().get(&template.id) {
                qicut_draw_frame_cover_rounded(hdc, frame, &preview, 4);
            }
            let title_top = preview.bottom + 6;
            let text_width = ((card_width - 16) / 8).max(5) as usize;
            qicut_draw_text(
                hdc,
                card.left + 8,
                title_top,
                &qicut_canvas_truncate(&template.name, text_width),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                card.left + 8,
                title_top + 20,
                &format!(
                    "{} · {:.1} s",
                    template.category,
                    template.duration_us as f64 / 1_000_000.0
                ),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_panel_border(hdc, card);
        }
        if templates.is_empty() {
            qicut_draw_text(
                hdc,
                16,
                super::qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP + 8,
                if state.library_catalog_search.trim().is_empty() {
                    "No bundled title templates are available."
                } else {
                    "No title templates match this search."
                },
                QICUT_TEXT_MUTED,
            );
        } else if visible_rows > 0 {
            let range_start = first + 1;
            let range_end = (first + visible_rows * 2).min(templates.len());
            qicut_draw_text(
                hdc,
                panel_width - 88,
                content_bottom - 18,
                &format!("{range_start}–{range_end} / {}", templates.len()),
                QICUT_TEXT_MUTED,
            );
        }
    }
}

fn qicut_title_template_poster_cache() -> &'static HashMap<String, QiCutPreviewFrame> {
    static POSTERS: OnceLock<HashMap<String, QiCutPreviewFrame>> = OnceLock::new();
    POSTERS.get_or_init(|| {
        qicut_openfilm::qicut_openfilm_title_template_catalog()
            .map(|templates| {
                templates
                    .iter()
                    .filter_map(|template| {
                        super::qicut_library_preview::qicut_decode_library_image(
                            &template.poster_jpeg,
                        )
                        .ok()
                        .map(|frame| (template.id.clone(), frame))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn qicut_effect_template_poster_cache() -> &'static HashMap<String, QiCutPreviewFrame> {
    static POSTERS: OnceLock<HashMap<String, QiCutPreviewFrame>> = OnceLock::new();
    POSTERS.get_or_init(|| {
        qicut_openfilm::qicut_openfilm_effect_template_catalog()
            .map(|templates| {
                templates
                    .iter()
                    .filter_map(|template| {
                        super::qicut_library_preview::qicut_decode_library_image(
                            &template.poster_jpeg,
                        )
                        .ok()
                        .map(|frame| (template.id.clone(), frame))
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

unsafe fn qicut_draw_preview_panel(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    client_width: i32,
    top: i32,
    bottom: i32,
) {
    unsafe {
        let header_band = RECT {
            left,
            top,
            right,
            bottom: (top + 42).min(bottom),
        };
        qicut_fill_round_rect(hdc, header_band, QICUT_PANEL_ALT, 12);
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 1,
                top: top + 22,
                right: right - 1,
                bottom: header_band.bottom,
            },
            QICUT_PANEL_ALT,
        );
        let controls_band = RECT {
            left,
            top: (bottom - 64).max(top),
            right,
            bottom,
        };
        qicut_fill_round_rect(hdc, controls_band, QICUT_PANEL_ALT, 12);
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 1,
                top: controls_band.top,
                right: right - 1,
                bottom: (bottom - 22).max(controls_band.top),
            },
            QICUT_PANEL_ALT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 1,
                top: header_band.bottom,
                right: right - 1,
                bottom: header_band.bottom + 1,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 1,
                top: controls_band.top,
                right: right - 1,
                bottom: controls_band.top + 1,
            },
            QICUT_BORDER,
        );
        let sequence = qicut_selected_sequence(state);
        qicut_draw_text(
            hdc,
            left + 18,
            top + 14,
            sequence
                .map_or_else(
                    || "节目预览 · 预览".to_owned(),
                    |sequence| format!("节目预览 · {}", sequence.name),
                )
                .as_str(),
            QICUT_TEXT,
        );
        let skim_target_us = state.timeline_skim_preview_time_us;
        let style_hover_active = skim_target_us.is_none()
            && !state.busy
            && qicut_editor::qicut_color_style_hover_preview_playback_allowed(state)
            && state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::ColorStyles
            && state.color_style_hover_target.is_some();
        let style_preview = style_hover_active
            .then_some(state.color_style_hover_preview.as_ref())
            .flatten();
        let (preview, rendered_skim_time_us) = state
            .timeline_skim_preview
            .as_ref()
            .map(|(time_us, preview)| (Some(preview), Some(*time_us)))
            .unwrap_or((style_preview.or(state.preview.as_ref()), None));
        let style_preview_label =
            state
                .color_style_hover_target
                .as_ref()
                .map(|(filter_id, amount)| {
                    filter_id.as_ref().map_or_else(
                        || "STYLE · NO FILTER".to_owned(),
                        |filter_id| format!("STYLE · {filter_id} · {amount}%"),
                    )
                });
        let preview_label = match (skim_target_us, rendered_skim_time_us) {
            (Some(target_us), Some(rendered_us)) if target_us == rendered_us => {
                format!("SKIM · {rendered_us} us")
            }
            (Some(target_us), Some(rendered_us)) => {
                format!("SKIM… {target_us} us · showing {rendered_us} us")
            }
            (Some(target_us), None) => format!("SKIM… {target_us} us"),
            (None, _) if style_hover_active => {
                let label = style_preview_label.as_deref().unwrap_or("STYLE PREVIEW");
                if state.color_style_hover_error.is_some() {
                    format!("{label} · FAILED")
                } else if style_preview.is_some() {
                    label.to_owned()
                } else {
                    format!("{label} · RENDERING")
                }
            }
            (None, _) => format!("PLAYHEAD · {} us", state.playhead_us),
        };
        if let Some(sequence) = sequence
            && right - left > 420
        {
            qicut_draw_text(
                hdc,
                right - 155,
                top + 14,
                &format!(
                    "{}×{} · {} fps",
                    sequence.width,
                    sequence.height,
                    super::qicut_workspace_layout::qicut_frame_rate_label(
                        sequence.frame_rate.numerator,
                        sequence.frame_rate.denominator,
                    )
                ),
                QICUT_TEXT_MUTED,
            );
        }
        if skim_target_us.is_some() || style_hover_active {
            qicut_draw_text(hdc, left + 18, top + 42, &preview_label, QICUT_TEXT_MUTED);
        }
        if let Some(shuttle_label) = super::qicut_timeline_navigation::qicut_shuttle_label() {
            qicut_draw_text(hdc, left + 18, top + 42, shuttle_label, QICUT_ACCENT);
        }
        let timecode = super::qicut_workspace_layout::qicut_timecode(
            state.playhead_us,
            sequence
                .map(|s| (s.frame_rate.numerator, s.frame_rate.denominator))
                .unwrap_or((24, 1)),
        );
        qicut_draw_text(hdc, left + 18, bottom - 42, &timecode, QICUT_ACCENT);
        if let Some(sequence) = sequence.filter(|_| right - left >= 380) {
            let duration = super::qicut_timeline::qicut_sequence_duration_us(sequence);
            let total = super::qicut_workspace_layout::qicut_timecode(
                duration,
                (
                    sequence.frame_rate.numerator,
                    sequence.frame_rate.denominator,
                ),
            );
            qicut_draw_text(
                hdc,
                left + 112,
                bottom - 42,
                &format!("/ {total}"),
                QICUT_TEXT_MUTED,
            );
        }
        let filmstrip_bounds = qicut_editor::qicut_color_desk_mode(state.inspector_mode)
            .then(|| qicut_editor::qicut_preview_color_shot_filmstrip_bounds(client_width, bottom))
            .flatten();
        let scope_bounds = qicut_color_scope_sidecar_bounds(state, client_width, bottom);
        let frame_rect = super::qicut_workspace_layout::qicut_program_frame(
            left,
            scope_bounds.map_or(right, |bounds| bounds.left - 14),
            top,
            filmstrip_bounds.map_or(bottom, |(_, strip_top, _, _)| strip_top - 8),
        );
        qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
        if let Some(preview) = preview {
            let image_rect = super::qicut_workspace_layout::qicut_program_image_bounds_for_zoom(
                frame_rect,
                preview.width,
                preview.height,
                state.preview_zoom_percent,
                state.preview_pan_x,
                state.preview_pan_y,
            )
            .unwrap_or(frame_rect);
            let saved_dc = SaveDC(hdc);
            if saved_dc != 0 {
                IntersectClipRect(
                    hdc,
                    frame_rect.left,
                    frame_rect.top,
                    frame_rect.right,
                    frame_rect.bottom,
                );
            }
            qicut_draw_frame(hdc, preview, &image_rect);
            qicut_draw_title_safe_guide(
                hdc,
                super::qicut_workspace_layout::qicut_title_safe_bounds(image_rect),
            );
            if skim_target_us.is_some()
                && let Some(error) = state.timeline_skim_error.as_deref()
            {
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 20,
                    frame_rect.top + 30,
                    &format!("Timeline preview failed: {error}"),
                    QICUT_TEXT_MUTED,
                );
            }
            if skim_target_us.is_none() {
                let layer_overlay = qicut_editor::qicut_composition_layer_drag_bounds(state)
                    .or_else(|| qicut_editor::qicut_selected_composition_layer_overlay(state))
                    .or_else(|| qicut_editor::qicut_selected_clip_transform_overlay(state));
                if let Some(overlay) = layer_overlay {
                    qicut_draw_composition_layer_overlay(hdc, preview, &image_rect, overlay);
                }
                if let Some(overlay) = qicut_editor::qicut_selected_clip_crop_overlay(state) {
                    qicut_draw_clip_crop_overlay(hdc, preview, &image_rect, overlay);
                }
                if let Some(overlay) = qicut_editor::qicut_selected_clip_mask_overlay(state) {
                    qicut_draw_clip_mask_overlay(hdc, preview, &image_rect, overlay);
                }
                let selected_note_id = state.selected_review_annotation_id.as_ref();
                let selected_region = state
                    .review_region_preview
                    .as_ref()
                    .filter(|(note_id, _)| Some(note_id) == selected_note_id)
                    .map(|(_, region)| *region)
                    .or_else(|| {
                        state.project.as_ref().and_then(|project| {
                            project
                                .review_annotations
                                .iter()
                                .find(|annotation| Some(&annotation.id) == selected_note_id)
                                .and_then(|annotation| annotation.region)
                        })
                    });
                if state.review_panel_open
                    && let Some(region) = selected_region
                {
                    qicut_draw_review_region(hdc, preview, &image_rect, region);
                }
            }
            if saved_dc != 0 {
                RestoreDC(hdc, saved_dc);
            }
        } else if state.project.is_none() {
            qicut_draw_welcome_monitor(hdc, frame_rect);
        } else if let Some(error) = state.timeline_skim_error.as_deref() {
            qicut_draw_text(
                hdc,
                frame_rect.left + 20,
                frame_rect.top + 30,
                &format!("Timeline preview failed: {error}"),
                QICUT_TEXT_MUTED,
            );
        } else {
            let empty_sequence = qicut_selected_sequence(state).is_some_and(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .all(|track| track.clips.is_empty() && track.captions.is_empty())
            });
            if empty_sequence {
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 20,
                    frame_rect.top + 30,
                    "Import media, then add a clip to the timeline.",
                    QICUT_TEXT_MUTED,
                );
            } else {
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 20,
                    frame_rect.top + 30,
                    if state.status.starts_with("Preparing native audio preview") {
                        "Preparing native audio preview…"
                    } else {
                        "Render a frame to preview the current edit."
                    },
                    QICUT_TEXT_MUTED,
                );
            }
        }
        if let Some((strip_left, strip_top, strip_right, strip_bottom)) = filmstrip_bounds {
            qicut_draw_preview_color_shot_filmstrip(
                hdc,
                state,
                strip_left,
                strip_top,
                strip_right,
                strip_bottom,
            );
        }
        if let Some(bounds) = scope_bounds {
            super::qicut_color_scopes_view::qicut_draw_color_scope_sidecar(hdc, state, bounds);
        }
        qicut_draw_panel_border(
            hdc,
            RECT {
                left,
                top,
                right,
                bottom,
            },
        );
    }
}

unsafe fn qicut_draw_title_safe_guide(hdc: windows_sys::Win32::Graphics::Gdi::HDC, rect: RECT) {
    let pen = unsafe { CreatePen(PS_DOT, 1, QICUT_TEXT_MUTED) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let old = SelectObject(hdc, pen.cast());
        MoveToEx(hdc, rect.left, rect.top, std::ptr::null_mut());
        LineTo(hdc, rect.right, rect.top);
        LineTo(hdc, rect.right, rect.bottom);
        LineTo(hdc, rect.left, rect.bottom);
        LineTo(hdc, rect.left, rect.top);
        SelectObject(hdc, old);
        DeleteObject(pen.cast());
    }
}

pub(super) fn qicut_color_scope_sidecar_bounds(
    state: &QiCutDesktopState,
    width: i32,
    height: i32,
) -> Option<RECT> {
    if !matches!(
        state.inspector_mode,
        qicut_editor::QiCutDesktopInspectorMode::Color
            | qicut_editor::QiCutDesktopInspectorMode::ColorWheels
            | qicut_editor::QiCutDesktopInspectorMode::ColorCurves
    ) {
        return None;
    }
    let preview_right = (width - super::qicut_editor::qicut_inspector_panel_width(width)).max(400);
    let right = preview_right - 18;
    let left = right - QICUT_COLOR_SCOPE_SIDECAR_WIDTH;
    let top = 106;
    let bottom = qicut_editor::qicut_preview_color_shot_filmstrip_bounds(width, height)
        .map_or_else(
            || super::qicut_timeline::qicut_timeline_top(height) - 18,
            |(_, strip_top, _, _)| strip_top - 12,
        );
    let preview_frame_left = 238;
    let preview_frame_right = left - 14;
    (preview_frame_right - preview_frame_left >= 300 && bottom - top >= 180 && bottom <= height)
        .then_some(RECT {
            left,
            top,
            right,
            bottom,
        })
}

unsafe fn qicut_draw_preview_color_shot_filmstrip(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    let shots = qicut_editor::qicut_color_shots(state);
    if shots.is_empty() {
        return;
    }
    let stride = qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH
        + qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_GAP;
    let visible_count = ((right - left + qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_GAP) / stride)
        .clamp(
            1,
            qicut_editor::QICUT_COLOR_SHOT_THUMBNAIL_REQUEST_BATCH as i32,
        ) as usize;
    let first_shot = state
        .preview_color_shot_strip_scroll
        .min(shots.len().saturating_sub(visible_count));
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left,
                top,
                right,
                bottom,
            },
            QICUT_PANEL_ALT,
        );
        let picking = state.color_shot_pick.as_ref();
        let strip_heading = match picking.map(|(mode, _)| mode) {
            Some(qicut_editor::QiCutDesktopColorShotPickMode::Match) => {
                "MATCH TO · PICK TARGET · ESC CANCEL"
            }
            Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) => {
                "COPY TO · PICK TARGET · ESC CANCEL"
            }
            None => "COLOR SHOTS · FILMSTRIP",
        };
        qicut_draw_text(
            hdc,
            left,
            top + 13,
            strip_heading,
            if picking.is_some() {
                QICUT_ACCENT
            } else {
                QICUT_TEXT_MUTED
            },
        );
        for (visible_index, (shot_index, shot)) in shots
            .iter()
            .enumerate()
            .skip(first_shot)
            .take(visible_count)
            .enumerate()
        {
            let card_left = left + visible_index as i32 * stride;
            let card_right = card_left + qicut_editor::QICUT_PREVIEW_COLOR_SHOT_CARD_WIDTH;
            if card_right > right {
                break;
            }
            let card_top = top + 18;
            let card_bottom = (card_top + 64).min(bottom - 3);
            let selected = state.selected_clip_id.as_deref() == Some(shot.clip_id.as_str())
                || state.selected_clip_ids.iter().any(|id| id == &shot.clip_id);
            let reference =
                qicut_editor::qicut_color_reference_clip_id(state) == Some(shot.clip_id.as_str());
            let pick_target = picking.is_some_and(|(_, source_id)| source_id != &shot.clip_id);
            let card_rect = RECT {
                left: card_left,
                top: card_top,
                right: card_right,
                bottom: card_bottom,
            };
            qicut_fill_rect(
                hdc,
                card_rect,
                if selected { QICUT_PANEL } else { QICUT_CANVAS },
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: card_left,
                    top: card_top,
                    right: card_right,
                    bottom: card_top + 2,
                },
                if pick_target || selected || reference {
                    QICUT_ACCENT
                } else {
                    QICUT_BORDER
                },
            );
            let frame_rect = RECT {
                left: card_left + 3,
                top: card_top + 4,
                right: card_right - 3,
                bottom: (card_top + 47).min(card_bottom - 14),
            };
            qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
            if let Some(frame) = state
                .color_shot_thumbnail_cache
                .get(&shot.rendered_thumbnail_key)
            {
                qicut_draw_frame_cover(hdc, frame, &frame_rect);
            } else {
                let status = if state
                    .color_shot_thumbnail_failed
                    .contains(&shot.rendered_thumbnail_key)
                {
                    "FAILED"
                } else {
                    "RENDERING"
                };
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 4,
                    frame_rect.top + 13,
                    status,
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_draw_text(
                hdc,
                card_left + 3,
                card_bottom - 11,
                &format!(
                    "{:02} · {}{}",
                    shot_index + 1,
                    if reference { "REF " } else { "" },
                    shot.name.chars().take(14).collect::<String>()
                ),
                if selected {
                    QICUT_TEXT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
            if state.playhead_us >= shot.start_us
                && state.playhead_us < shot.start_us.saturating_add(shot.duration_us)
                && shot.duration_us > 0
            {
                let progress = state.playhead_us.saturating_sub(shot.start_us) as f64
                    / shot.duration_us as f64;
                let marker_x = frame_rect.left
                    + (progress * f64::from(frame_rect.right - frame_rect.left)) as i32;
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: marker_x.clamp(frame_rect.left, frame_rect.right - 1),
                        top: frame_rect.top,
                        right: (marker_x + 2).min(frame_rect.right),
                        bottom: frame_rect.bottom,
                    },
                    QICUT_TEXT,
                );
            }
        }
    }
}

unsafe fn qicut_draw_inspector(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    bottom: i32,
) {
    let scroll = if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Transform {
        qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
            .load(std::sync::atomic::Ordering::Relaxed)
            .clamp(
                0,
                super::qicut_workspace_layout::qicut_transform_inspector_scroll_limit(bottom),
            )
    } else {
        0
    };
    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        IntersectClipRect(hdc, left, 90, right, bottom);
        SetWindowOrgEx(hdc, 0, scroll, std::ptr::null_mut());
    }
    unsafe { qicut_draw_inspector_content(hdc, state, left, right, bottom) };
    if saved != 0 {
        unsafe { RestoreDC(hdc, saved) };
    }
    let scroll_limit =
        super::qicut_workspace_layout::qicut_transform_inspector_scroll_limit(bottom);
    if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Transform
        && scroll_limit > 0
    {
        let track_top = 94;
        let track_bottom = (bottom - 8).max(track_top + 1);
        let track_height = track_bottom - track_top;
        let content_height = track_height + scroll_limit;
        let thumb_height = (track_height * track_height / content_height).clamp(22, track_height);
        let thumb_top = track_top + scroll * (track_height - thumb_height) / scroll_limit;
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: right - 5,
                    top: thumb_top,
                    right: right - 3,
                    bottom: thumb_top + thumb_height,
                },
                if scroll == 0 {
                    QICUT_BORDER
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
    if !state.canvas_panel_open && !state.sequence_settings_open && !state.review_panel_open {
        unsafe {
            for (index, (label, mode)) in super::qicut_workspace_layout::QICUT_INSPECTOR_TABS
                .iter()
                .enumerate()
            {
                let rect =
                    super::qicut_workspace_layout::qicut_inspector_tab_bounds(left, right, index);
                let active = state.inspector_mode == *mode;
                qicut_draw_text(
                    hdc,
                    rect.left + 3,
                    rect.top + 5,
                    label,
                    if active { QICUT_TEXT } else { QICUT_TEXT_MUTED },
                );
                if active {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            top: rect.bottom - 2,
                            ..rect
                        },
                        QICUT_ACCENT,
                    );
                }
            }
        }
    }
}

unsafe fn qicut_draw_inspector_reset_button(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    header_top: i32,
) {
    let bounds =
        super::qicut_workspace_layout::qicut_inspector_reset_bounds(left, right, header_top);
    unsafe { qicut_draw_text(hdc, bounds.left + 3, bounds.top + 1, "↶", QICUT_TEXT_MUTED) };
}

unsafe fn qicut_draw_inspector_content(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    bottom: i32,
) {
    unsafe {
        if !state.canvas_panel_open && !state.sequence_settings_open && !state.review_panel_open {
            for (index, (label, mode)) in super::qicut_workspace_layout::QICUT_INSPECTOR_TABS
                .iter()
                .enumerate()
            {
                let rect =
                    super::qicut_workspace_layout::qicut_inspector_tab_bounds(left, right, index);
                let active = state.inspector_mode == *mode;
                qicut_draw_text(
                    hdc,
                    rect.left + 3,
                    rect.top + 5,
                    label,
                    if active { QICUT_TEXT } else { QICUT_TEXT_MUTED },
                );
                if active {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            top: rect.bottom - 2,
                            ..rect
                        },
                        QICUT_ACCENT,
                    );
                }
            }
        } else {
            qicut_draw_text(hdc, left + 16, 60, "Inspector", QICUT_TEXT);
        }
        let Some(project) = state.project.as_ref() else {
            qicut_draw_text(
                hdc,
                left + 16,
                92,
                if state.review_panel_open {
                    "Open a project to review notes."
                } else {
                    "Open a project to inspect clips."
                },
                QICUT_TEXT_MUTED,
            );
            return;
        };
        if state.canvas_panel_open {
            qicut_draw_canvas_inspector(hdc, state, left, right);
            return;
        }
        if state.sequence_settings_open {
            let Some(sequence) = project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            else {
                qicut_draw_text(
                    hdc,
                    left + 16,
                    92,
                    "Select a sequence to edit its settings.",
                    QICUT_TEXT_MUTED,
                );
                return;
            };
            qicut_draw_text(hdc, left + 16, 94, "SEQUENCE SETTINGS", QICUT_TEXT);
            if bottom < 480 || right - left < 280 {
                qicut_draw_text(
                    hdc,
                    left + 16,
                    130,
                    "Resize the window to edit sequence settings.",
                    QICUT_TEXT_MUTED,
                );
                return;
            }
            qicut_draw_text(hdc, left + 16, 130, "Name", QICUT_TEXT_MUTED);
            qicut_draw_text(hdc, left + 16, 182, "Width", QICUT_TEXT_MUTED);
            qicut_draw_text(hdc, left + 150, 182, "Height", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                left + 16,
                234,
                "Frame rate numerator",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(hdc, left + 150, 234, "Denominator", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                left + 16,
                286,
                "Audio sample rate (Hz)",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                426,
                &format!(
                    "Current: {}×{} · {}/{} fps · {} Hz",
                    sequence.width,
                    sequence.height,
                    sequence.frame_rate.numerator,
                    sequence.frame_rate.denominator,
                    sequence.audio_sample_rate
                ),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                450,
                "Resize & Fit remaps picture placement and keeps one undo step.",
                QICUT_TEXT_MUTED,
            );
            return;
        }
        if state.review_panel_open {
            qicut_draw_review_panel(hdc, state, project, left, right, bottom);
            return;
        }
        if let Some((sequence, track, cue)) = project.sequences.iter().find_map(|sequence| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .captions
                    .iter()
                    .find(|cue| Some(&cue.id) == state.selected_caption_id.as_ref())
                    .map(|cue| (sequence, track, cue))
            })
        }) {
            let duration = cue.end_us.saturating_sub(cue.start_us);
            if super::QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
                qicut_draw_text(
                    hdc,
                    left + 16,
                    94,
                    &format!("Caption Visual · {}", track.name),
                    QICUT_TEXT,
                );
                return;
            }
            let available_width = (right - left - 32).max(1);
            let field_width = ((available_width - 38) / 2).max(1);
            qicut_draw_text(
                hdc,
                left + 16,
                94,
                &format!("Caption · {}", track.name),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                114,
                &format!("{} · {:.3}s", sequence.name, duration as f64 / 1_000_000.0),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(hdc, left + 16, 124, "Caption text", QICUT_TEXT_MUTED);
            qicut_draw_text(hdc, left + 16, 244, "Start (seconds)", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                left + 22 + field_width,
                244,
                "End (seconds)",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                343,
                "Save applies one undoable edit · Delete removes cue",
                QICUT_TEXT_MUTED,
            );
            return;
        }
        let Some((sequence, track, clip)) = project.sequences.iter().find_map(|sequence| {
            sequence.tracks.iter().find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| Some(&clip.id) == state.selected_clip_id.as_ref())
                    .map(|clip| (sequence, track, clip))
            })
        }) else {
            let selected_track = project
                .sequences
                .iter()
                .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
                });
            if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Audio
                && let Some(track) = selected_track
                    .filter(|track| track.kind != qicut_project::QiCutTrackKind::Captions)
            {
                qicut_draw_text(
                    hdc,
                    left + 16,
                    94,
                    &format!("Track mix · {}", track.name),
                    QICUT_TEXT,
                );
                qicut_draw_inspector_slider(
                    hdc,
                    (left, right),
                    160,
                    "Track gain",
                    100.0 * (track.audio_gain / 100.0).cbrt(),
                    (0.0, 100.0),
                    &format!("{:.2}×", track.audio_gain),
                );
                qicut_draw_inspector_slider(
                    hdc,
                    (left, right),
                    190,
                    "Track pan",
                    track.audio_pan,
                    (-1.0, 1.0),
                    &format!("{:+.1}", track.audio_pan),
                );
                qicut_draw_text(
                    hdc,
                    left + 16,
                    228,
                    "Applies to every audio clip on this track.",
                    QICUT_TEXT_MUTED,
                );
                return;
            }
            qicut_draw_text(hdc, left + 16, 92, "NOTHING SELECTED", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                left + 16,
                114,
                "Select a timeline clip to edit it.",
                QICUT_TEXT_MUTED,
            );
            return;
        };
        let source_name = match &clip.source {
            QiCutClipSource::Asset { asset_id } => project
                .assets
                .iter()
                .find(|asset| &asset.id == asset_id)
                .map_or_else(|| asset_id.as_str(), |asset| asset.relative_path.as_str()),
            QiCutClipSource::Composition { composition_id } => composition_id.as_str(),
        };
        let duration = clip.timeline_duration_us().unwrap_or_default();
        if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Audio {
            qicut_draw_text(hdc, left + 16, 94, "Audio", QICUT_TEXT);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                166,
                &format!("Gain: {:.2}×", clip.audio_gain),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                190,
                &format!("Pan: {:+.1}", clip.audio_pan),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                214,
                &format!(
                    "Fade in: {:.2}s",
                    clip.audio_fade_in_us as f64 / 1_000_000.0
                ),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                238,
                &format!(
                    "Fade out: {:.2}s",
                    clip.audio_fade_out_us as f64 / 1_000_000.0
                ),
            );
            qicut_draw_text(hdc, left + 16, 280, "Track mix", QICUT_TEXT);
            qicut_draw_inspector_slider(
                hdc,
                (left, right),
                300,
                "Track gain",
                100.0 * (track.audio_gain / 100.0).cbrt(),
                (0.0, 100.0),
                &format!("{:.2}×", track.audio_gain),
            );
            qicut_draw_inspector_slider(
                hdc,
                (left, right),
                330,
                "Track pan",
                track.audio_pan,
                (-1.0, 1.0),
                &format!("{:+.1}", track.audio_pan),
            );
            return;
        }
        if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Speed {
            qicut_draw_text(hdc, left + 16, 94, "Speed", QICUT_TEXT);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                166,
                &format!(
                    "Playback rate: {:.2}×",
                    f64::from(clip.playback_rate.numerator)
                        / f64::from(clip.playback_rate.denominator.max(1))
                ),
            );
            qicut_draw_text(hdc, left + 16, 198, "Presets", QICUT_TEXT_MUTED);
            qicut_draw_speed_preset_buttons(hdc, left, right, clip.playback_rate);
            return;
        }
        if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Color {
            qicut_draw_text(hdc, left + 16, 98, "Color correction", QICUT_TEXT);
            qicut_draw_inspector_reset_button(hdc, left, right, 96);
            let color = qicut_editor::qicut_inspector_shared_color_grade_layer(state)
                .map_or(&clip.visual.color_adjust, |layer| &layer.grade.color_adjust);
            for (index, (label, value, limit)) in [
                ("Exposure", color.exposure, 4.0),
                ("Contrast", color.contrast, 100.0),
                ("Saturation", color.saturation, 100.0),
                ("Temperature", color.temperature, 100.0),
                ("Tint", color.tint, 100.0),
                ("Highlights", color.highlights, 100.0),
                ("Shadows", color.shadows, 100.0),
            ]
            .into_iter()
            .enumerate()
            {
                qicut_draw_inspector_slider(
                    hdc,
                    (left, right),
                    132 + index as i32 * 24,
                    label,
                    value,
                    (-limit, limit),
                    &format!("{value:+.2}"),
                );
            }
            qicut_draw_inspector_mode_tabs(hdc, state, left, right);
            return;
        }
        if state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Transform
            && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
        {
            qicut_draw_text(hdc, left + 16, 108, "Transform", QICUT_TEXT);
            qicut_draw_inspector_reset_button(hdc, left, right, 106);
            qicut_draw_text(hdc, right - 28, 108, "⌄", QICUT_TEXT_MUTED);
            for (index, label) in ["X", "Y", "W", "H"].into_iter().enumerate() {
                let field =
                    super::qicut_workspace_layout::qicut_transform_field_bounds(left, right, index);
                qicut_fill_rect(hdc, field, QICUT_CANVAS);
                qicut_draw_panel_border(hdc, field);
                qicut_draw_text(hdc, field.left + 8, field.top + 6, label, QICUT_TEXT_MUTED);
            }
            qicut_draw_inspector_slider(
                hdc,
                (left, right),
                216,
                "Rotation",
                clip.visual.rotation_deg,
                (-180.0, 180.0),
                &format!("{:.1}°", clip.visual.rotation_deg),
            );
            qicut_draw_inspector_slider(
                hdc,
                (left, right),
                248,
                "Opacity",
                clip.visual.opacity,
                (0.0, 1.0),
                &format!("{:.0}%", clip.visual.opacity * 100.0),
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: 280,
                    right: right - 12,
                    bottom: 281,
                },
                QICUT_BORDER,
            );
            qicut_draw_text(hdc, left + 16, 294, "Color correction", QICUT_TEXT);
            qicut_draw_inspector_reset_button(hdc, left, right, 292);
            let color = qicut_editor::qicut_inspector_shared_color_grade_layer(state)
                .map_or(&clip.visual.color_adjust, |layer| &layer.grade.color_adjust);
            for (index, (label, value, limit, display)) in [
                (
                    "Exposure",
                    color.exposure,
                    4.0,
                    format!("{:+.2}", color.exposure),
                ),
                (
                    "Contrast",
                    color.contrast,
                    100.0,
                    format!("{:+.0}", color.contrast),
                ),
                (
                    "Saturation",
                    color.saturation,
                    100.0,
                    format!("{:+.0}", color.saturation),
                ),
                (
                    "Temp.",
                    color.temperature,
                    100.0,
                    format!("{:+.0}", color.temperature),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                qicut_draw_inspector_slider(
                    hdc,
                    (left, right),
                    super::qicut_workspace_layout::QICUT_TRANSFORM_COLOR_SLIDER_TOP
                        + index as i32
                            * super::qicut_workspace_layout::QICUT_TRANSFORM_COLOR_SLIDER_ROW_HEIGHT,
                    label,
                    value,
                    (-limit, limit),
                    &display,
                );
            }
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: 446,
                    right: right - 12,
                    bottom: 447,
                },
                QICUT_BORDER,
            );
            qicut_draw_text(hdc, left + 16, 458, "Stabilization", QICUT_TEXT);
            qicut_draw_inspector_reset_button(hdc, left, right, 456);
            qicut_draw_text(hdc, right - 28, 458, "⌄", QICUT_TEXT_MUTED);
            let stabilized = clip
                .visual
                .effects
                .iter()
                .any(|effect| matches!(effect, QiCutEffect::VideoStabilization {}));
            qicut_draw_inspector_switch(hdc, left, right, 486, "Motion stabilizer", stabilized);
            qicut_draw_inspector_anchor(hdc, left, right, bottom, clip.visual.anchor);
            return;
        }
        qicut_draw_text(
            hdc,
            left + 16,
            94,
            &format!("Clip: {}", clip.id),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            118,
            &format!("Source: {source_name}"),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            142,
            &format!(
                "Start {:.2}s · Length {:.2}s",
                clip.start_us as f64 / 1_000_000.0,
                duration as f64 / 1_000_000.0
            ),
            QICUT_TEXT,
        );
        qicut_draw_inspector_step_row(
            hdc,
            left,
            right,
            166,
            &format!(
                "Speed: {:.2}×",
                f64::from(clip.playback_rate.numerator)
                    / f64::from(clip.playback_rate.denominator.max(1))
            ),
        );
        let supports_visual = matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay);
        if supports_visual {
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                202,
                &format!("X: {:.1}px", clip.visual.x_px),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                226,
                &format!("Y: {:.1}px", clip.visual.y_px),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                250,
                &format!("Opacity: {:.0}%", clip.visual.opacity * 100.0),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                274,
                &format!("Rotation: {:.1}°", clip.visual.rotation_deg),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                298,
                &format!(
                    "Size: {} × {}px",
                    clip.visual.width_px.unwrap_or(sequence.width),
                    clip.visual.height_px.unwrap_or(sequence.height)
                ),
            );
            qicut_draw_text(
                hdc,
                left + 16,
                184,
                &format!(
                    "Animation tracks: {} · local {:.3}s",
                    clip.animations.len(),
                    clip.animation_offset_us
                        .saturating_add(state.playhead_us.saturating_sub(clip.start_us))
                        as f64
                        / 1_000_000.0
                ),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                346,
                &format!("Audio pan: {:+.1}", clip.audio_pan),
            );
            qicut_draw_inspector_toggle_row(hdc, left, right, 370, "Enabled", clip.enabled);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                394,
                &if clip.audio_fade_in_us == clip.visual_fade_in_us {
                    format!(
                        "Fade in P+A: {:.2}s",
                        clip.visual_fade_in_us as f64 / 1_000_000.0
                    )
                } else {
                    format!(
                        "Fade in P {:.2}s / A {:.2}s",
                        clip.visual_fade_in_us as f64 / 1_000_000.0,
                        clip.audio_fade_in_us as f64 / 1_000_000.0
                    )
                },
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                418,
                &if clip.audio_fade_out_us == clip.visual_fade_out_us {
                    format!(
                        "Fade out P+A: {:.2}s",
                        clip.visual_fade_out_us as f64 / 1_000_000.0
                    )
                } else {
                    format!(
                        "Fade out P {:.2}s / A {:.2}s",
                        clip.visual_fade_out_us as f64 / 1_000_000.0,
                        clip.audio_fade_out_us as f64 / 1_000_000.0
                    )
                },
            );
        } else {
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                226,
                &format!("Audio pan: {:+.1}", clip.audio_pan),
            );
            qicut_draw_inspector_toggle_row(hdc, left, right, 250, "Enabled", clip.enabled);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                274,
                &format!(
                    "Audio fade in: {:.2}s",
                    clip.audio_fade_in_us as f64 / 1_000_000.0
                ),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                298,
                &format!(
                    "Audio fade out: {:.2}s",
                    clip.audio_fade_out_us as f64 / 1_000_000.0
                ),
            );
        }
        qicut_draw_inspector_step_row(
            hdc,
            left,
            right,
            if supports_visual { 322 } else { 202 },
            &format!("Audio gain: {:.2}×", clip.audio_gain),
        );
        if !supports_visual {
            qicut_draw_text(
                hdc,
                left + 16,
                322,
                "Click −/+ to edit · Ctrl+Z to undo",
                QICUT_TEXT_MUTED,
            );
        }
        if supports_visual
            || qicut_editor::qicut_selected_clip_supports_audio_animation_in_state(state)
        {
            qicut_draw_inspector_mode_tabs(hdc, state, left, right);
            match state.inspector_mode {
                super::qicut_editor::QiCutDesktopInspectorMode::Audio
                | super::qicut_editor::QiCutDesktopInspectorMode::Speed => {}
                super::qicut_editor::QiCutDesktopInspectorMode::Animation => {
                    if supports_visual && !state.composition_layer_animation_target {
                        qicut_draw_clip_motion_slots(hdc, clip, left, right);
                    } else {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            440,
                            "ANIMATION · Set adds a playhead keyframe",
                            QICUT_TEXT_MUTED,
                        );
                    }
                    if state.composition_layer_animation_target
                        && let Some(projection) = qicut_editor::
                            qicut_selected_composition_layer_transform_projection_in_state(state)
                    {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            super::qicut_workspace_layout::QICUT_LAYER_PROJECTION_TOP + 5,
                            "3D Projection",
                            QICUT_TEXT_MUTED,
                        );
                        qicut_draw_inspector_button(
                            hdc,
                            super::qicut_workspace_layout::qicut_transform_projection_bounds_at(
                                left,
                                right,
                                super::qicut_workspace_layout::QICUT_LAYER_PROJECTION_TOP,
                            ),
                            match projection {
                                QiCutTransformProjection::Perspective => "Perspective",
                                QiCutTransformProjection::Orthographic => "Orthographic",
                            },
                            QICUT_ACCENT,
                        );
                    } else if supports_visual {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            562,
                            "Static base · scale relative to sequence",
                            QICUT_TEXT_MUTED,
                        );
                    } else {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            562,
                            "Audio gain · clip-local keyframes · 0–100×",
                            QICUT_TEXT_MUTED,
                        );
                    }
                    qicut_draw_keyframe_bezier_graph(hdc, state, left, right, bottom);
                }
                super::qicut_editor::QiCutDesktopInspectorMode::TextAnimation => {
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        440,
                        "TEXT SPLIT · native composition text",
                        QICUT_TEXT_MUTED,
                    );
                    qicut_draw_text(hdc, left + 16, 483, "Preset", QICUT_TEXT_MUTED);
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        520,
                        "Split · Order · Direction",
                        QICUT_TEXT_MUTED,
                    );
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        557,
                        "Start · Stagger · Duration (seconds)",
                        QICUT_TEXT_MUTED,
                    );
                    if !qicut_editor::qicut_selected_composition_has_text_layers_in_state(state) {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            462,
                            "Select a composition clip with text layers.",
                            QICUT_TEXT_MUTED,
                        );
                    }
                }
                super::qicut_editor::QiCutDesktopInspectorMode::LayerEffects => {
                    if super::qicut_composition_workspace::qicut_text_editor_open() {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            462,
                            "Edit the selected text layer, then Apply Text or Cancel.",
                            QICUT_TEXT_MUTED,
                        );
                    } else if qicut_editor::qicut_selected_composition_layers_in_state(state)
                        .is_empty()
                    {
                        qicut_draw_text(
                            hdc,
                            left + 16,
                            462,
                            "Select a native composition clip to edit layer effects.",
                            QICUT_TEXT_MUTED,
                        );
                    } else {
                        let effects =
                            qicut_editor::qicut_selected_composition_layer_effects_in_state(state);
                        qicut_draw_inspector_effects(hdc, state, left, right, bottom, &effects)
                    }
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Color => {
                    let color_adjust =
                        super::qicut_editor::qicut_inspector_shared_color_grade_layer(state)
                            .map_or(&clip.visual.color_adjust, |layer| &layer.grade.color_adjust);
                    qicut_draw_inspector_color(hdc, state, left, right, bottom, color_adjust)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorScopes => {
                    super::qicut_color_scopes_view::qicut_draw_color_scopes(
                        hdc, state, left, right, bottom,
                    )
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorWheels => {
                    let color_wheels =
                        super::qicut_editor::qicut_inspector_shared_color_grade_layer(state)
                            .map_or(clip.visual.color_wheels.as_ref(), |layer| {
                                &layer.grade.color_wheels
                            });
                    qicut_draw_inspector_color_wheels(hdc, state, left, right, color_wheels)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorCurves => {
                    let effects = state
                        .inspector_curve_graph_drag
                        .as_ref()
                        .filter(|drag| {
                            drag.clip_id == clip.id
                                && drag.shared_color_grade_layer_id
                                    == state.inspector_color_grade_layer_id
                        })
                        .map(|drag| drag.preview_effects.clone())
                        .unwrap_or_else(|| {
                            super::qicut_editor::qicut_inspector_color_effects(state)
                        });
                    qicut_draw_inspector_color_curves(hdc, state, left, right, bottom, &effects);
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Effects => {
                    let effects = state
                        .inspector_curve_graph_drag
                        .as_ref()
                        .filter(|drag| drag.clip_id == clip.id)
                        .map_or(clip.visual.effects.as_slice(), |drag| {
                            drag.preview_effects.as_slice()
                        });
                    qicut_draw_inspector_effects(hdc, state, left, right, bottom, effects)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Blend => {
                    qicut_draw_inspector_blend(
                        hdc,
                        state,
                        left,
                        right,
                        bottom,
                        clip.visual.blend_mode,
                    )
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Crop => qicut_draw_inspector_crop(
                    hdc,
                    left,
                    right,
                    bottom,
                    clip.visual.crop,
                    clip.visual.object_position,
                ),
                super::qicut_editor::QiCutDesktopInspectorMode::Mask => {
                    let (sequence_width, sequence_height) = state
                        .project
                        .as_ref()
                        .and_then(|project| {
                            project.sequences.iter().find(|sequence| {
                                Some(&sequence.id) == state.selected_sequence_id.as_ref()
                            })
                        })
                        .map_or((1920, 1080), |sequence| (sequence.width, sequence.height));
                    let corner_radii = clip.visual.mask.map(|mask| {
                        qicut_editor::qicut_mask_corner_radii(mask, sequence_width, sequence_height)
                    });
                    qicut_draw_inspector_mask(
                        hdc,
                        left,
                        right,
                        bottom,
                        QiCutMaskInspectorView {
                            mask: clip.visual.mask,
                            custom_mask_css: clip.visual.custom_mask_css.is_some(),
                            corner_radii,
                            radius_target: state.inspector_mask_radius_target,
                            fade: clip.visual.mask_fade,
                            stroke: clip.visual.mask_stroke.as_ref(),
                        },
                    )
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Transform => {
                    qicut_draw_inspector_anchor(hdc, left, right, bottom, clip.visual.anchor)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorGradeLayers => {
                    qicut_draw_inspector_color_grade_layers(hdc, state, left, right, bottom)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorShots => {
                    qicut_draw_inspector_color_shots(hdc, state, left, right, bottom)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorActivity => {
                    qicut_draw_inspector_color_activity(hdc, state, left, right, bottom)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::ColorStyles => {
                    qicut_draw_inspector_color_styles(hdc, state, left, right, bottom)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Source => {
                    qicut_draw_inspector_source_bar(hdc, state, left, right)
                }
            }
        }
    }
}

unsafe fn qicut_draw_clip_motion_slots(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    clip: &QiCutClip,
    left: i32,
    right: i32,
) {
    for (index, (slot, label)) in [
        (QiCutClipMotionSlot::In, "In"),
        (QiCutClipMotionSlot::Out, "Out"),
        (QiCutClipMotionSlot::Loop, "Loop"),
    ]
    .into_iter()
    .enumerate()
    {
        let bounds =
            super::qicut_workspace_layout::qicut_clip_motion_slot_bounds(left, right, index);
        let active = clip.motion_presets.iter().find(|state| state.slot == slot);
        let value = active.map_or_else(
            || format!("{label} +"),
            |state| {
                let name = qicut_clip_motion_preset_name(&state.preset_id).unwrap_or("Preset");
                format!("{label}: {}", qicut_canvas_truncate(name, 8))
            },
        );
        unsafe {
            qicut_draw_inspector_button(
                hdc,
                bounds,
                &value,
                if active.is_some() {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
}

fn qicut_clip_motion_preset_name(preset_id: &str) -> Option<&'static str> {
    static PRESETS: OnceLock<Vec<qicut_project::QiCutClipMotionPresetDescriptor>> = OnceLock::new();
    PRESETS
        .get_or_init(qicut_clip_motion_preset_catalog)
        .iter()
        .find(|preset| preset.id == preset_id)
        .map(|preset| preset.name)
}

unsafe fn qicut_draw_canvas_inspector(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    _right: i32,
) {
    let project = state.project.as_ref();
    let board = project.and_then(|project| {
        project
            .canvases
            .iter()
            .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
    });
    let selected_node = board.and_then(|board| {
        state
            .selected_canvas_node_ids
            .first()
            .and_then(|id| board.nodes.iter().find(|node| &node.id == id))
    });
    unsafe {
        qicut_draw_text(hdc, left + 16, 60, "CANVAS INSPECTOR", QICUT_TEXT);
        let Some(board) = board else {
            qicut_draw_text(
                hdc,
                left + 16,
                96,
                "Select or create a board.",
                QICUT_TEXT_MUTED,
            );
            return;
        };
        qicut_draw_text(
            hdc,
            left + 16,
            88,
            &qicut_canvas_truncate(&board.name, 28),
            QICUT_ACCENT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            108,
            &format!("{} nodes · {} links", board.nodes.len(), board.edges.len()),
            QICUT_TEXT_MUTED,
        );
        match selected_node.map(|node| &node.kind) {
            Some(QiCutCanvasNodeKind::Note { versions, .. }) => {
                qicut_draw_text(hdc, left + 16, 132, "NOTE TEXT", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 286, "TITLE", QICUT_TEXT_MUTED);
                if !versions.is_empty() {
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        390,
                        &format!(
                            "{} saved versions · right-click for history",
                            versions.len()
                        ),
                        QICUT_ACCENT,
                    );
                }
                qicut_draw_text(
                    hdc,
                    left + 16,
                    416,
                    "Save adds the previous text to note history.",
                    QICUT_TEXT_MUTED,
                );
            }
            Some(QiCutCanvasNodeKind::Asset { asset_id, .. }) => {
                qicut_draw_text(hdc, left + 16, 148, "MEDIA CARD", QICUT_TEXT_MUTED);
                qicut_draw_text(
                    hdc,
                    left + 16,
                    176,
                    &qicut_canvas_truncate(asset_id, 30),
                    QICUT_TEXT,
                );
                qicut_draw_text(
                    hdc,
                    left + 16,
                    212,
                    "Shift-click a cut, then Connect.",
                    QICUT_TEXT_MUTED,
                );
            }
            Some(QiCutCanvasNodeKind::Generation { task }) => {
                qicut_draw_text(hdc, left + 16, 148, "GENERATION BRIEF", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 132, "PROMPT", QICUT_TEXT_MUTED);
                qicut_draw_text(
                    hdc,
                    left + 16,
                    176,
                    &qicut_canvas_truncate(&task.prompt, 48),
                    QICUT_TEXT,
                );
                qicut_draw_text(
                    hdc,
                    left + 16,
                    212,
                    task.active_asset_id
                        .as_deref()
                        .unwrap_or("Waiting for a provider result"),
                    QICUT_TEXT_MUTED,
                );
                if task.output_asset_ids.len() > 1 {
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        236,
                        &format!(
                            "{} saved results · right-click to choose",
                            task.output_asset_ids.len()
                        ),
                        QICUT_ACCENT,
                    );
                }
                qicut_draw_text(hdc, left + 16, 266, "TITLE", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 314, "PROVIDER SERVICE ID", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 362, "MODEL ID", QICUT_TEXT_MUTED);
                qicut_draw_text(
                    hdc,
                    left + 16,
                    492,
                    "Save Brief stores prompt, service, and model.",
                    QICUT_TEXT_MUTED,
                );
            }
            Some(QiCutCanvasNodeKind::Cut) => {
                qicut_draw_text(hdc, left + 16, 148, "CUT ORDER", QICUT_TEXT_MUTED);
                qicut_draw_text(
                    hdc,
                    left + 16,
                    176,
                    "Shift-click source cards, then Connect.",
                    QICUT_TEXT,
                );
                qicut_draw_text(
                    hdc,
                    left + 16,
                    202,
                    "Send places the ordered cut at the playhead.",
                    QICUT_TEXT_MUTED,
                );
            }
            Some(QiCutCanvasNodeKind::Group { name, .. }) => {
                qicut_draw_text(hdc, left + 16, 148, "GROUP", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 176, name, QICUT_TEXT);
            }
            None => {
                qicut_draw_text(
                    hdc,
                    left + 16,
                    148,
                    "Select a node to inspect it.",
                    QICUT_TEXT_MUTED,
                );
                qicut_draw_text(
                    hdc,
                    left + 16,
                    180,
                    "Create a note, select media, or add a cut node.",
                    QICUT_TEXT_MUTED,
                );
            }
        }
        qicut_draw_text(
            hdc,
            left + 16,
            444,
            "Canvas edits share Ctrl+Z / Ctrl+Y history.",
            QICUT_TEXT_MUTED,
        );
    }
}

unsafe fn qicut_draw_inspector_mode_tabs(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    _right: i32,
) {
    use super::qicut_editor::QICUT_INSPECTOR_MODE_TOP;
    let label = super::qicut_workspace_layout::QICUT_INSPECTOR_MODES
        .iter()
        .find(|(mode, _)| *mode == state.inspector_mode)
        .map_or("Animation", |(_, label)| *label);
    unsafe {
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: left + 12,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: _right - 12,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            &format!("{label}  ▾"),
            QICUT_ACCENT,
        );
    }
}

unsafe fn qicut_draw_inspector_source_bar(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
) {
    let Some(snapshot) = qicut_editor::qicut_source_bar_snapshot_in_state(state) else {
        unsafe {
            qicut_draw_text(hdc, left + 16, 448, "SOURCE RANGE", QICUT_TEXT);
            qicut_draw_text(
                hdc,
                left + 16,
                474,
                "Select a video clip with a known source duration.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    };
    let bar_left = left + 16;
    let bar_right = (right - 16).max(bar_left + 1);
    let bar_width = bar_right - bar_left;
    let (source_in_us, source_out_us) =
        super::qicut_source_bar::qicut_preview_range(&snapshot.clip_id)
            .unwrap_or((snapshot.source_in_us, snapshot.source_out_us));
    let x_for = |time_us: u64| {
        bar_left
            + (u128::from(time_us.min(snapshot.source_duration_us)) * bar_width as u128
                / u128::from(snapshot.source_duration_us.max(1))) as i32
    };
    let selection_left = x_for(source_in_us).clamp(bar_left, bar_right - 1);
    let selection_right = x_for(source_out_us).clamp(selection_left + 1, bar_right);
    let range_label = format!(
        "{:.3}s — {:.3}s     Source {:.3}s",
        source_in_us as f64 / 1_000_000.0,
        source_out_us as f64 / 1_000_000.0,
        snapshot.source_duration_us as f64 / 1_000_000.0
    );
    unsafe {
        qicut_draw_text(hdc, left + 16, 448, "SOURCE RANGE", QICUT_TEXT);
        qicut_draw_text(
            hdc,
            left + 16,
            470,
            if snapshot.track_locked {
                "Track locked · source range is read-only"
            } else {
                "Drag window to slip · drag either edge to trim"
            },
            QICUT_TEXT_MUTED,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: bar_left,
                top: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP,
                right: bar_right,
                bottom: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP + 22,
            },
            QICUT_PANEL_ALT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: selection_left,
                top: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP + 2,
                right: selection_right,
                bottom: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP + 20,
            },
            if snapshot.track_locked {
                QICUT_BORDER
            } else {
                QICUT_ACCENT
            },
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: selection_left,
                top: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP,
                right: (selection_left + 3).min(bar_right),
                bottom: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP + 22,
            },
            QICUT_TEXT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: (selection_right - 3).max(bar_left),
                top: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP,
                right: selection_right,
                bottom: super::qicut_source_bar::QICUT_SOURCE_BAR_TOP + 22,
            },
            QICUT_TEXT,
        );
        qicut_draw_text(hdc, left + 16, 520, &range_label, QICUT_TEXT_MUTED);
        qicut_draw_text(
            hdc,
            left + 16,
            544,
            "Edits snap to the sequence frame rate and are undoable.",
            QICUT_TEXT_MUTED,
        );
    }
}

unsafe fn qicut_draw_inspector_color_activity(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    bottom: i32,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP, QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT,
    };

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            444,
            "COLOR ACTIVITY · YOU + EXTERNAL",
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            462,
            "Recent grading changes · click a shot to inspect",
            QICUT_TEXT_MUTED,
        );
    }

    if state.color_activity.is_empty() {
        unsafe {
            qicut_draw_text(
                hdc,
                left + 16,
                QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP + 10,
                "Color edits will appear here.",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP + 30,
                "External changes include MCP clients.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    }

    let row_count = (bottom - QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP - 8)
        .max(0)
        .checked_div(QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT)
        .unwrap_or_default() as usize;
    if row_count == 0 {
        return;
    }
    let first = state
        .color_activity_scroll
        .min(state.color_activity.len().saturating_sub(row_count));
    for (row_index, entry) in state
        .color_activity
        .iter()
        .rev()
        .skip(first)
        .take(row_count)
        .enumerate()
    {
        let row_top = QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP
            + row_index as i32 * QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT;
        let row = RECT {
            left: left + 10,
            top: row_top,
            right: right - 8,
            bottom: row_top + QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT - 5,
        };
        unsafe {
            qicut_fill_rect(hdc, row, QICUT_PANEL_ALT);
            qicut_draw_text(
                hdc,
                row.left + 8,
                row.top + 5,
                match entry.actor {
                    super::qicut_editor::QiCutColorActivityActor::You => "YOU",
                    super::qicut_editor::QiCutColorActivityActor::External => "EXTERNAL",
                },
                match entry.actor {
                    super::qicut_editor::QiCutColorActivityActor::You => QICUT_ACCENT,
                    super::qicut_editor::QiCutColorActivityActor::External => QICUT_TEXT_MUTED,
                },
            );
            qicut_draw_text(
                hdc,
                row.left + 8,
                row.top + 21,
                &entry
                    .shots
                    .first()
                    .map(|(_, name)| {
                        if entry.shots.len() == 1 {
                            name.chars().take(24).collect::<String>()
                        } else {
                            format!(
                                "{} + {} more shots",
                                name.chars().take(15).collect::<String>(),
                                entry.shots.len() - 1
                            )
                        }
                    })
                    .unwrap_or_else(|| "Unknown shot".to_owned()),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                row.left + 8,
                row.top + 38,
                &entry.summary.chars().take(30).collect::<String>(),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                row.right - 54,
                row.top + 5,
                &super::qicut_editor::qicut_color_activity_age_label(entry.at_ms),
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_inspector_color_styles(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    bottom: i32,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP, QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING,
        QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP,
    };

    let current = qicut_editor::qicut_color_style_current(state);
    let catalog = qicut_editor::qicut_color_style_catalog();
    let current_name = current.as_ref().map_or_else(
        || "No Filter".to_owned(),
        |(filter_id, _)| {
            catalog
                .iter()
                .find(|filter| filter.id == *filter_id)
                .and_then(|filter| filter.names.get("en").or_else(|| filter.names.get("zh-CN")))
                .cloned()
                .unwrap_or_else(|| filter_id.clone())
        },
    );
    let displayed_amount = state
        .color_style_strength_drag
        .as_ref()
        .map(|drag| drag.preview_amount)
        .or_else(|| current.as_ref().map(|(_, amount)| *amount));
    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            444,
            "COLOR STYLES · OPENFILM FILTERS",
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            462,
            &current_name.chars().take(22).collect::<String>(),
            QICUT_TEXT_MUTED,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            486,
            &displayed_amount.map_or_else(
                || "STRENGTH · —".to_owned(),
                |amount| format!("STRENGTH · {:>3}%", (amount * 100.0).round() as u8),
            ),
            QICUT_TEXT_MUTED,
        );
        let bar_left = left + 112;
        let bar_right = right - 16;
        let bar_width = (bar_right - bar_left).max(1);
        let amount = displayed_amount.unwrap_or(0.0);
        let fill_right = bar_left + (f64::from(bar_width) * amount.clamp(0.0, 1.0)).round() as i32;
        qicut_fill_rect(
            hdc,
            RECT {
                left: bar_left,
                top: 496,
                right: bar_right,
                bottom: 501,
            },
            QICUT_BORDER,
        );
        if current.is_some() {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: bar_left,
                    top: 496,
                    right: fill_right,
                    bottom: 501,
                },
                QICUT_ACCENT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: fill_right - 3,
                    top: 493,
                    right: fill_right + 3,
                    bottom: 504,
                },
                QICUT_TEXT,
            );
        }
    }

    if state.selected_clip_ids.len() > 1 && state.inspector_color_grade_layer_id.is_none() {
        unsafe {
            qicut_draw_text(
                hdc,
                left + 16,
                508,
                "Select one shot to apply a style.",
                QICUT_ACCENT,
            );
        }
    }
    let total_count = catalog.len() + 1;
    let panel_width = right - left;
    let columns = qicut_editor::qicut_color_style_grid_columns(panel_width);
    let tile_height = qicut_editor::qicut_color_style_tile_height(panel_width);
    let visible_count = qicut_editor::qicut_color_style_visible_count(bottom, panel_width);
    if visible_count == 0 {
        return;
    }
    let visible_rows = qicut_editor::qicut_color_style_visible_rows(bottom, panel_width);
    let first = qicut_editor::qicut_color_style_scroll_offset(
        state.color_style_scroll,
        total_count,
        visible_rows,
        columns,
    );
    let tile_width = qicut_editor::qicut_color_style_grid_tile_width(panel_width);
    for position in 0..visible_count {
        let style_index = first + position;
        if style_index >= total_count {
            break;
        }
        let filter = style_index
            .checked_sub(1)
            .and_then(|index| catalog.get(index));
        let filter_id = filter.map_or_else(String::new, |filter| filter.id.clone());
        let is_current = current
            .as_ref()
            .map_or(filter_id.is_empty(), |(current_id, _)| {
                current_id == &filter_id
            });
        let column = (position % columns) as i32;
        let row = (position / columns) as i32;
        let tile_left = left
            + QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING
            + column * (tile_width + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP);
        let tile_top = QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP + row * tile_height;
        let tile_rect = RECT {
            left: tile_left,
            top: tile_top,
            right: tile_left + tile_width,
            bottom: tile_top + tile_height - 4,
        };
        let thumbnail_height = tile_width * 9 / 16;
        let frame_rect = RECT {
            left: tile_rect.left + 2,
            top: tile_rect.top + 2,
            right: tile_rect.right - 2,
            bottom: tile_rect.top + 2 + thumbnail_height,
        };
        let thumbnail_key = state.project.as_ref().and_then(|project| {
            Some((
                project.project_id.clone(),
                project.revision,
                state.selected_sequence_id.clone()?,
                state.selected_clip_id.clone()?,
                filter_id,
                100,
            ))
        });
        unsafe {
            qicut_fill_rect(
                hdc,
                tile_rect,
                if is_current {
                    QICUT_PANEL
                } else {
                    QICUT_CANVAS
                },
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: tile_rect.left,
                    top: tile_rect.top,
                    right: tile_rect.right,
                    bottom: tile_rect.top + 2,
                },
                if is_current {
                    QICUT_ACCENT
                } else {
                    QICUT_BORDER
                },
            );
            qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
            if let Some(key) = thumbnail_key.as_ref()
                && let Some(frame) = state.color_shot_thumbnail_cache.get(key)
            {
                qicut_draw_frame_cover(hdc, frame, &frame_rect);
            } else {
                let failed = thumbnail_key
                    .as_ref()
                    .is_some_and(|key| state.color_shot_thumbnail_failed.contains(key));
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 8,
                    frame_rect.top + 18,
                    if failed { "FAILED" } else { "PREVIEW" },
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_draw_text(
                hdc,
                tile_rect.left + 4,
                tile_rect.bottom - 16,
                &filter
                    .map_or_else(
                        || "No Filter".to_owned(),
                        |filter| {
                            filter
                                .names
                                .get("en")
                                .or_else(|| filter.names.get("zh-CN"))
                                .cloned()
                                .unwrap_or_else(|| filter.id.clone())
                        },
                    )
                    .chars()
                    .take(20)
                    .collect::<String>(),
                if is_current {
                    QICUT_TEXT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
}

unsafe fn qicut_draw_inspector_color_curves(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
    effects: &[QiCutEffect],
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_GAP, QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH,
        QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT, QICUT_INSPECTOR_CURVE_CHANNEL_TOP,
        QICUT_INSPECTOR_CURVE_PICKER_TOP,
    };
    let heading = super::qicut_editor::qicut_inspector_shared_color_grade_layer(state).map_or_else(
        || "COLOR CURVES · edit clip grading".to_owned(),
        |layer| {
            format!(
                "COLOR CURVES · {}",
                layer.name.chars().take(18).collect::<String>()
            )
        },
    );

    unsafe {
        qicut_draw_text(hdc, left + 16, 440, &heading, QICUT_TEXT_MUTED);
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 62,
                top: 437,
                right: right - 10,
                bottom: 458,
            },
            "HIST",
            QICUT_TEXT_MUTED,
        );
    }
    let curve_effects = effects
        .iter()
        .enumerate()
        .filter_map(|(index, effect)| {
            matches!(
                effect,
                QiCutEffect::RgbCurves { .. } | QiCutEffect::HueCurves { .. }
            )
            .then_some((index, effect))
        })
        .collect::<Vec<_>>();
    let selected_index = qicut_editor::qicut_curve_effect_selected(state, effects);
    let selected_effect = selected_index.and_then(|index| effects.get(index));
    let selected_position = selected_index.and_then(|index| {
        curve_effects
            .iter()
            .position(|(candidate, _)| *candidate == index)
    });
    let picker_label = match (selected_effect, selected_position) {
        (Some(QiCutEffect::RgbCurves { .. }), Some(position)) => {
            format!("RGB CURVES  {}/{}", position + 1, curve_effects.len())
        }
        (Some(QiCutEffect::HueCurves { .. }), Some(position)) => {
            format!("HUE CURVES  {}/{}", position + 1, curve_effects.len())
        }
        _ => "No curve selected · add or select one in FX".to_owned(),
    };
    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_CURVE_PICKER_TOP + 3,
            &picker_label,
            QICUT_TEXT,
        );
        for (button_left, label) in [(right - 58, "‹"), (right - 30, "›")] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_CURVE_PICKER_TOP,
                    right: button_left + 22,
                    bottom: QICUT_INSPECTOR_CURVE_PICKER_TOP + 20,
                },
                label,
                QICUT_ACCENT,
            );
        }
    }
    let Some(effect) = selected_effect else {
        unsafe {
            qicut_draw_text(
                hdc,
                left + 16,
                QICUT_INSPECTOR_CURVE_CHANNEL_TOP + 8,
                "Add RGB Curves or Hue Curves from the FX tab, then select it here.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    };
    let (labels, selected_channel_index) = match effect {
        QiCutEffect::RgbCurves { .. } => (
            ["Master", "Red", "Green", "Blue", "", "", "", ""],
            match state.inspector_rgb_curve_channel {
                qicut_editor::QiCutRgbCurveChannel::Master => 0,
                qicut_editor::QiCutRgbCurveChannel::Red => 1,
                qicut_editor::QiCutRgbCurveChannel::Green => 2,
                qicut_editor::QiCutRgbCurveChannel::Blue => 3,
            },
        ),
        QiCutEffect::HueCurves { .. } => (
            ["H-H", "H-S", "H-L", "L-S", "S-S", "L-L", "S-L", "H-Fx"],
            match state.inspector_hue_curve_channel {
                qicut_editor::QiCutHueCurveChannel::HueHue => 0,
                qicut_editor::QiCutHueCurveChannel::HueSat => 1,
                qicut_editor::QiCutHueCurveChannel::HueLum => 2,
                qicut_editor::QiCutHueCurveChannel::LumSat => 3,
                qicut_editor::QiCutHueCurveChannel::SatSat => 4,
                qicut_editor::QiCutHueCurveChannel::LumLum => 5,
                qicut_editor::QiCutHueCurveChannel::SatLum => 6,
                qicut_editor::QiCutHueCurveChannel::HueFx => 7,
            },
        ),
        _ => return,
    };
    for (index, label) in labels
        .into_iter()
        .enumerate()
        .filter(|(_, label)| !label.is_empty())
    {
        let column = (index % 4) as i32;
        let row = (index / 4) as i32;
        let button_left = left
            + 16
            + column
                * (QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH
                    + QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_GAP);
        let button_top = QICUT_INSPECTOR_CURVE_CHANNEL_TOP
            + row * (QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT + 2);
        unsafe {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: button_top,
                    right: button_left + QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH,
                    bottom: button_top + QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT,
                },
                label,
                if index == selected_channel_index {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
    if let Some((graph_top, graph_height)) =
        qicut_editor::qicut_color_curve_graph_geometry(timeline_top, effect)
    {
        let histogram = matches!(effect, QiCutEffect::RgbCurves { .. })
            .then(|| super::qicut_color_scopes_view::qicut_current_clip_scope_result(state))
            .flatten()
            .map(|result| result.scopes.histogram.luma.as_slice());
        unsafe {
            qicut_draw_curve_graph(
                hdc,
                state,
                left,
                right,
                QiCutCurveGraphView {
                    effect,
                    graph_top,
                    graph_height,
                    histogram,
                },
            );
        }
    }
}

unsafe fn qicut_draw_inspector_color_wheels(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    wheels: &qicut_project::QiCutColorWheels,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y, QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP,
        QICUT_INSPECTOR_COLOR_WHEEL_RADIUS, QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP,
        QICUT_INSPECTOR_PANEL_TOP, QiCutDesktopColorWheelZone,
    };
    let heading = super::qicut_editor::qicut_inspector_shared_color_grade_layer(state).map_or_else(
        || "COLOR WHEELS · CLIP · SDR".to_owned(),
        |layer| {
            format!(
                "COLOR WHEELS · {}",
                layer.name.chars().take(19).collect::<String>()
            )
        },
    );

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            &heading,
            QICUT_TEXT,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 56,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 12,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            "Reset",
            QICUT_TEXT_MUTED,
        );
    }
    for (index, zone) in [
        QiCutDesktopColorWheelZone::Shadows,
        QiCutDesktopColorWheelZone::Midtones,
        QiCutDesktopColorWheelZone::Highlights,
    ]
    .into_iter()
    .enumerate()
    {
        let button_left = left + 12 + index as i32 * 84;
        let selected = state.inspector_color_wheel_zone == zone;
        unsafe {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP,
                    right: button_left + 78,
                    bottom: QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP + 20,
                },
                zone.qicut_short_label(),
                if selected {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
    let wheel = match state.inspector_color_wheel_zone {
        QiCutDesktopColorWheelZone::Shadows => wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => wheels.highlights,
    };
    unsafe {
        qicut_draw_text(
            hdc,
            left + 38,
            QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y - QICUT_INSPECTOR_COLOR_WHEEL_RADIUS - 5,
            &format!(
                "R {:.2}  G {:.2}  B {:.2}",
                wheel.red, wheel.green, wheel.blue
            ),
            QICUT_TEXT_MUTED,
        );
    }
    let center_x = (left + right) / 2;
    unsafe {
        qicut_draw_color_wheel_disk(
            hdc,
            center_x,
            QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y,
            QICUT_INSPECTOR_COLOR_WHEEL_RADIUS,
        );
    }
    let mean = (wheel.red + wheel.green + wheel.blue) / 3.0;
    let puck_x = (wheel.red - mean) - (wheel.green - mean) / 2.0 - (wheel.blue - mean) / 2.0;
    let puck_y = (3.0_f64.sqrt() / 2.0) * ((wheel.green - mean) - (wheel.blue - mean));
    let puck_far = (puck_x.hypot(puck_y) / 0.3).min(1.0);
    let puck_hue = if puck_far > f64::EPSILON {
        puck_y.atan2(puck_x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
    } else {
        0.0
    };
    let puck_radius = (puck_far * f64::from(QICUT_INSPECTOR_COLOR_WHEEL_RADIUS)) as i32;
    let puck_angle = puck_hue * std::f64::consts::TAU;
    let puck_x = center_x + (puck_radius as f64 * puck_angle.cos()).round() as i32;
    let puck_y = QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y
        - (puck_radius as f64 * puck_angle.sin()).round() as i32;
    unsafe {
        qicut_draw_crosshair(hdc, puck_x, puck_y, QICUT_CANVAS, 5, 3);
        qicut_draw_crosshair(hdc, puck_x, puck_y, QICUT_TEXT, 4, 1);
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 12,
                top: QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP,
                right: right - 8,
                bottom: QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP + 22,
            },
            QICUT_PANEL_ALT,
        );
        qicut_draw_text(
            hdc,
            left + 18,
            QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP + 5,
            &format!("Master: {:.2}", wheel.master),
            QICUT_TEXT,
        );
        for (button_left, button_label) in [(right - 56, "−"), (right - 30, "+")] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP + 2,
                    right: button_left + 22,
                    bottom: QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP + 20,
                },
                button_label,
                QICUT_ACCENT,
            );
        }
    }
}

unsafe fn qicut_draw_color_wheel_disk(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    center_x: i32,
    center_y: i32,
    radius: i32,
) {
    let diameter = (radius * 2 + 1) as usize;
    let row_bytes = diameter * 3;
    let stride = (row_bytes + 3) & !3;
    let mut pixels = vec![0_u8; stride * diameter];
    let background = [
        QICUT_PANEL as u8,
        (QICUT_PANEL >> 8) as u8,
        (QICUT_PANEL >> 16) as u8,
    ];
    for y in 0..diameter {
        let dy = radius - y as i32;
        for x in 0..diameter {
            let dx = x as i32 - radius;
            let distance_squared = dx * dx + dy * dy;
            let offset = y * stride + x * 3;
            let (red, green, blue) = if distance_squared <= radius * radius {
                let saturation = f64::from(distance_squared).sqrt() / f64::from(radius);
                let hue = f64::from(dy)
                    .atan2(f64::from(dx))
                    .rem_euclid(std::f64::consts::TAU)
                    / std::f64::consts::TAU;
                qicut_color_wheel_rgb(hue, saturation)
            } else {
                (background[0], background[1], background[2])
            };
            pixels[offset] = blue;
            pixels[offset + 1] = green;
            pixels[offset + 2] = red;
        }
    }
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: diameter as i32,
            biHeight: -(diameter as i32),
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
            center_x - radius,
            center_y - radius,
            diameter as i32,
            diameter as i32,
            0,
            0,
            diameter as i32,
            diameter as i32,
            pixels.as_ptr().cast::<c_void>(),
            &bitmap,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

fn qicut_color_wheel_rgb(hue: f64, saturation: f64) -> (u8, u8, u8) {
    let sector = hue.rem_euclid(1.0) * 6.0;
    let fraction = sector.fract();
    let chroma = saturation.clamp(0.0, 1.0);
    let secondary = chroma * (1.0 - (fraction.rem_euclid(2.0) - 1.0).abs());
    let light_offset = 0.5 - chroma * 0.5;
    let (red, green, blue) = match sector as u8 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let channel = |value: f64| ((value + light_offset) * 255.0).round() as u8;
    (channel(red), channel(green), channel(blue))
}

unsafe fn qicut_draw_crosshair(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    color: COLORREF,
    radius: i32,
    width: i32,
) {
    let pen = unsafe { CreatePen(PS_SOLID, width, color) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let previous = SelectObject(hdc, pen as _);
        if !previous.is_null() && previous as isize != -1 {
            let _ = MoveToEx(hdc, x - radius, y, std::ptr::null_mut());
            let _ = LineTo(hdc, x + radius + 1, y);
            let _ = MoveToEx(hdc, x, y - radius, std::ptr::null_mut());
            let _ = LineTo(hdc, x, y + radius + 1);
            SelectObject(hdc, previous);
        }
        DeleteObject(pen as _);
    }
}

unsafe fn qicut_draw_inspector_anchor(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    timeline_top: i32,
    anchor: qicut_project::QiCutTransformAnchor,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_ANCHOR_LIST_TOP, QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT,
        QICUT_INSPECTOR_ANCHOR_SECTION_TOP,
    };
    let scroll = qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
        .load(std::sync::atomic::Ordering::Relaxed)
        .clamp(
            0,
            super::qicut_workspace_layout::qicut_transform_inspector_scroll_limit(timeline_top),
        );

    unsafe {
        let heading = if right - left < 360 {
            "Anchor offset"
        } else {
            "ANCHOR OFFSET · BOX CENTER (PX)"
        };
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_ANCHOR_SECTION_TOP,
            heading,
            QICUT_TEXT,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 56,
                top: QICUT_INSPECTOR_ANCHOR_SECTION_TOP - 3,
                right: right - 12,
                bottom: QICUT_INSPECTOR_ANCHOR_SECTION_TOP + 17,
            },
            "Reset",
            QICUT_TEXT_MUTED,
        );
        let rows = [("X", anchor.x_offset_px), ("Y", anchor.y_offset_px)];
        let visible_rows = (timeline_top + scroll - 10 - QICUT_INSPECTOR_ANCHOR_LIST_TOP).max(0)
            / QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT;
        for (row, (label, value)) in rows.iter().take(visible_rows as usize).enumerate() {
            let row_top =
                QICUT_INSPECTOR_ANCHOR_LIST_TOP + row as i32 * QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT;
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                row_top,
                &format!("{label}: {value:+.1}px"),
            );
        }
    }
}

unsafe fn qicut_draw_inspector_crop(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    timeline_top: i32,
    crop: qicut_project::QiCutCrop,
    object_position: qicut_project::QiCutObjectPosition,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_CROP_LIST_TOP, QICUT_INSPECTOR_CROP_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            "CROP & FRAME · INSET / PAN (%)",
            QICUT_TEXT,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 56,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 12,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            "Reset",
            QICUT_TEXT_MUTED,
        );
        let rows = [
            ("Top", crop.top_percent, false),
            ("Right", crop.right_percent, false),
            ("Bottom", crop.bottom_percent, false),
            ("Left", crop.left_percent, false),
            ("Frame X", object_position.x_percent, true),
            ("Frame Y", object_position.y_percent, true),
        ];
        let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_CROP_LIST_TOP).max(0)
            / QICUT_INSPECTOR_CROP_ROW_HEIGHT;
        for (row, (label, value, is_position)) in
            rows.iter().take(visible_rows as usize).enumerate()
        {
            let row_top =
                QICUT_INSPECTOR_CROP_LIST_TOP + row as i32 * QICUT_INSPECTOR_CROP_ROW_HEIGHT;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + 22,
                },
                if row % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            qicut_draw_text(
                hdc,
                left + 16,
                row_top + 4,
                &if *is_position {
                    format!("{label}: {value:.1}%")
                } else {
                    format!("{label}: {value:+.1}%")
                },
                QICUT_TEXT,
            );
            for (button_left, button_label) in [(right - 56, "−"), (right - 30, "+")] {
                qicut_draw_inspector_button(
                    hdc,
                    RECT {
                        left: button_left,
                        top: row_top + 2,
                        right: button_left + 22,
                        bottom: row_top + 20,
                    },
                    button_label,
                    QICUT_ACCENT,
                );
            }
        }
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_CROP_LIST_TOP + QICUT_INSPECTOR_CROP_ROW_HEIGHT * 6 + 2,
            "Frame X/Y use 0–100%.",
            QICUT_TEXT_MUTED,
        );
    }
}

unsafe fn qicut_draw_inspector_mask(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    timeline_top: i32,
    view: QiCutMaskInspectorView<'_>,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_MASK_LIST_TOP, QICUT_INSPECTOR_MASK_ROW_COUNT,
        QICUT_INSPECTOR_MASK_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    let QiCutMaskInspectorView {
        mask,
        custom_mask_css,
        corner_radii,
        radius_target,
        fade,
        stroke,
    } = view;
    let label = if mask.is_some() { "Clear" } else { "Add" };
    let title = if mask.is_none() {
        "EDGE FADE"
    } else {
        "STATIC MASK"
    };
    unsafe {
        qicut_draw_text(hdc, left + 16, QICUT_INSPECTOR_PANEL_TOP, title, QICUT_TEXT);
        let Some(mask) = mask else {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: right - 108,
                    top: QICUT_INSPECTOR_PANEL_TOP - 3,
                    right: right - 60,
                    bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
                },
                "CSS",
                if custom_mask_css {
                    QICUT_ACCENT
                } else {
                    QICUT_PANEL_ALT
                },
            );
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: right - 56,
                    top: QICUT_INSPECTOR_PANEL_TOP - 3,
                    right: right - 12,
                    bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
                },
                label,
                QICUT_ACCENT,
            );
            qicut_draw_inspector_mask_fade_row(
                hdc,
                left,
                right,
                QICUT_INSPECTOR_MASK_LIST_TOP,
                fade,
            );
            return;
        };

        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 160,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 112,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            "CSS",
            if custom_mask_css {
                QICUT_ACCENT
            } else {
                QICUT_PANEL_ALT
            },
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 108,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 60,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            if mask.invert { "Inverted" } else { "Invert" },
            if mask.invert {
                QICUT_ACCENT
            } else {
                QICUT_PANEL_ALT
            },
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 56,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 12,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            label,
            QICUT_ACCENT,
        );

        let shape = match mask.shape {
            qicut_project::QiCutMaskShape::Linear => "Linear",
            qicut_project::QiCutMaskShape::Mirror => "Mirror",
            qicut_project::QiCutMaskShape::Ellipse => "Ellipse",
            qicut_project::QiCutMaskShape::Rect => "Rectangle",
            qicut_project::QiCutMaskShape::Diamond => "Diamond",
            qicut_project::QiCutMaskShape::Star => "Star",
            qicut_project::QiCutMaskShape::Heart => "Heart",
            qicut_project::QiCutMaskShape::Polygon => "Polygon",
        };
        let radius_label = if mask.shape != qicut_project::QiCutMaskShape::Rect {
            "Round: —".to_owned()
        } else {
            match (radius_target, corner_radii) {
                (super::qicut_editor::QiCutDesktopMaskRadiusTarget::All, _) => {
                    "Round: All".to_owned()
                }
                (target, Some(radii)) => {
                    let radius = match target {
                        super::qicut_editor::QiCutDesktopMaskRadiusTarget::All => unreachable!(),
                        super::qicut_editor::QiCutDesktopMaskRadiusTarget::TopLeft => {
                            radii.top_left
                        }
                        super::qicut_editor::QiCutDesktopMaskRadiusTarget::TopRight => {
                            radii.top_right
                        }
                        super::qicut_editor::QiCutDesktopMaskRadiusTarget::BottomRight => {
                            radii.bottom_right
                        }
                        super::qicut_editor::QiCutDesktopMaskRadiusTarget::BottomLeft => {
                            radii.bottom_left
                        }
                    };
                    format!(
                        "{} {:.0}/{:.0}%",
                        target.qicut_short_label(),
                        radius.x_percent,
                        radius.y_percent
                    )
                }
                (_, None) => "Round: —".to_owned(),
            }
        };
        let rows = [
            format!("Shape: {shape}"),
            format!("Center: {:.1} / {:.1}%", mask.x_percent, mask.y_percent),
            if mask.shape == qicut_project::QiCutMaskShape::Mirror {
                format!("Band: {:.1}%", mask.height_percent)
            } else if matches!(mask.shape, qicut_project::QiCutMaskShape::Linear) {
                "Size: —".to_owned()
            } else {
                format!(
                    "Size: {:.1} × {:.1}%",
                    mask.width_percent, mask.height_percent
                )
            },
            format!(
                "Turn: {:.0}° · Edge: {:.1}%",
                mask.rotation_deg, mask.feather_percent
            ),
            radius_label,
        ];
        let visible_rows = ((timeline_top - 10 - QICUT_INSPECTOR_MASK_LIST_TOP).max(0)
            / QICUT_INSPECTOR_MASK_ROW_HEIGHT)
            .min(QICUT_INSPECTOR_MASK_ROW_COUNT as i32);
        for (row, value) in rows.iter().enumerate().take(visible_rows as usize) {
            let row_top =
                QICUT_INSPECTOR_MASK_LIST_TOP + row as i32 * QICUT_INSPECTOR_MASK_ROW_HEIGHT;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + 22,
                },
                if row % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            qicut_draw_text(hdc, left + 16, row_top + 6, value, QICUT_TEXT);
            let controls = match row {
                0 => vec![(right - 56, "−", true), (right - 30, "+", true)],
                1 => vec![
                    (right - 108, "−", true),
                    (right - 82, "+", true),
                    (right - 56, "−", true),
                    (right - 30, "+", true),
                ],
                2 => {
                    let sized = matches!(
                        mask.shape,
                        qicut_project::QiCutMaskShape::Ellipse
                            | qicut_project::QiCutMaskShape::Rect
                            | qicut_project::QiCutMaskShape::Diamond
                            | qicut_project::QiCutMaskShape::Star
                            | qicut_project::QiCutMaskShape::Heart
                            | qicut_project::QiCutMaskShape::Polygon
                    );
                    let band = mask.shape == qicut_project::QiCutMaskShape::Mirror;
                    vec![
                        (right - 108, "−", sized),
                        (right - 82, "+", sized),
                        (right - 56, "−", sized || band),
                        (right - 30, "+", sized || band),
                    ]
                }
                3 => vec![
                    (
                        right - 108,
                        "−",
                        mask.shape != qicut_project::QiCutMaskShape::Ellipse,
                    ),
                    (
                        right - 82,
                        "+",
                        mask.shape != qicut_project::QiCutMaskShape::Ellipse,
                    ),
                    (
                        right - 56,
                        "−",
                        !matches!(
                            mask.shape,
                            qicut_project::QiCutMaskShape::Star
                                | qicut_project::QiCutMaskShape::Heart
                        ),
                    ),
                    (
                        right - 30,
                        "+",
                        !matches!(
                            mask.shape,
                            qicut_project::QiCutMaskShape::Star
                                | qicut_project::QiCutMaskShape::Heart
                        ),
                    ),
                ],
                4 => vec![
                    (
                        right - 164,
                        "‹",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                    (
                        right - 138,
                        "›",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                    (
                        right - 108,
                        "X−",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                    (
                        right - 82,
                        "X+",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                    (
                        right - 56,
                        "Y−",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                    (
                        right - 30,
                        "Y+",
                        mask.shape == qicut_project::QiCutMaskShape::Rect,
                    ),
                ],
                _ => Vec::new(),
            };
            for (button_left, button_label, enabled) in controls {
                qicut_draw_inspector_button(
                    hdc,
                    RECT {
                        left: button_left,
                        top: row_top + 4,
                        right: button_left + 22,
                        bottom: row_top + 22,
                    },
                    button_label,
                    if enabled {
                        QICUT_ACCENT
                    } else {
                        QICUT_TEXT_MUTED
                    },
                );
            }
        }
        let fade_row_top = QICUT_INSPECTOR_MASK_LIST_TOP
            + QICUT_INSPECTOR_MASK_ROW_HEIGHT * (QICUT_INSPECTOR_MASK_ROW_COUNT as i32 - 2);
        qicut_draw_inspector_mask_fade_row(hdc, left, right, fade_row_top, fade);
        let stroke_row_top = fade_row_top + QICUT_INSPECTOR_MASK_ROW_HEIGHT;
        if stroke_row_top + 22 <= timeline_top - 10 {
            qicut_draw_inspector_mask_stroke_row(hdc, left, right, stroke_row_top, stroke);
        }
    }
}

unsafe fn qicut_draw_inspector_mask_stroke_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    row_top: i32,
    stroke: Option<&qicut_project::QiCutMaskStroke>,
) {
    let label = stroke.map_or_else(
        || "Stroke: Off".to_owned(),
        |stroke| format!("Stroke: {:.1}%", stroke.width_percent),
    );
    let position = match stroke.map(|stroke| stroke.position) {
        Some(qicut_project::QiCutMaskStrokePosition::Inside) => "In",
        Some(qicut_project::QiCutMaskStrokePosition::Center) => "Ctr",
        Some(qicut_project::QiCutMaskStrokePosition::Outside) => "Out",
        None => "—",
    };
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 12,
                top: row_top,
                right: right - 8,
                bottom: row_top + 22,
            },
            QICUT_PANEL_ALT,
        );
        qicut_draw_text(hdc, left + 16, row_top + 4, &label, QICUT_TEXT);
        for (button_left, button_right, button_label, enabled) in [
            (left + 92, left + 126, "Color", stroke.is_some()),
            (left + 130, left + 192, position, stroke.is_some()),
            (
                right - 82,
                right - 60,
                if stroke.is_some() { "On" } else { "Off" },
                true,
            ),
            (right - 56, right - 34, "−", stroke.is_some()),
            (right - 30, right - 8, "+", stroke.is_some()),
        ] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: row_top + 2,
                    right: button_right,
                    bottom: row_top + 20,
                },
                button_label,
                if enabled {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
}

unsafe fn qicut_draw_inspector_mask_fade_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    row_top: i32,
    fade: Option<qicut_project::QiCutMaskFade>,
) {
    let size = fade.map_or("Off".to_owned(), |fade| {
        format!("{:.1}%", fade.size_percent)
    });
    let sides = [
        (fade.is_some_and(|fade| fade.left), "L"),
        (fade.is_some_and(|fade| fade.top), "T"),
        (fade.is_some_and(|fade| fade.right), "R"),
        (fade.is_some_and(|fade| fade.bottom), "B"),
    ];
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 12,
                top: row_top,
                right: right - 8,
                bottom: row_top + 22,
            },
            QICUT_PANEL_ALT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            row_top + 4,
            &format!("Fade: {size}"),
            QICUT_TEXT,
        );
        for (index, (enabled, label)) in sides.into_iter().enumerate() {
            let button_left = left + 78 + index as i32 * 28;
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: row_top + 2,
                    right: button_left + 22,
                    bottom: row_top + 20,
                },
                label,
                if enabled {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
        for (button_left, label) in [(right - 56, "−"), (right - 30, "+")] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: row_top + 2,
                    right: button_left + 22,
                    bottom: row_top + 20,
                },
                label,
                if fade.is_some() {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
}

unsafe fn qicut_draw_inspector_blend(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
    selected: qicut_project::QiCutBlendMode,
) {
    use super::qicut_editor::{QICUT_INSPECTOR_BLEND_LIST_TOP, QICUT_INSPECTOR_BLEND_ROW_HEIGHT};

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            super::qicut_editor::QICUT_INSPECTOR_PANEL_TOP,
            "OPENFILM CSS BLEND MODE",
            QICUT_TEXT,
        );
    }
    let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_BLEND_LIST_TOP).max(0)
        / QICUT_INSPECTOR_BLEND_ROW_HEIGHT;
    let first_row = state.inspector_blend_scroll.min(
        qicut_project::QiCutBlendMode::ALL
            .len()
            .saturating_sub(visible_rows as usize),
    );
    for (visible_index, mode) in qicut_project::QiCutBlendMode::ALL
        .iter()
        .copied()
        .skip(first_row)
        .take(visible_rows as usize)
        .enumerate()
    {
        let row_top = QICUT_INSPECTOR_BLEND_LIST_TOP
            + visible_index as i32 * QICUT_INSPECTOR_BLEND_ROW_HEIGHT;
        let is_selected = mode == selected;
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + 20,
                },
                if is_selected {
                    QICUT_CLIP_SELECTED
                } else if visible_index % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
        }
        let mode_label = if mode.is_separable() {
            mode.as_css_str().to_owned()
        } else {
            format!("{} · HSL", mode.as_css_str())
        };
        unsafe {
            qicut_draw_text(
                hdc,
                left + 18,
                row_top + 4,
                &mode_label,
                if is_selected {
                    QICUT_ACCENT
                } else if mode.is_separable() {
                    QICUT_TEXT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }
}

unsafe fn qicut_draw_inspector_color(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
    adjust: &qicut_project::QiCutColorAdjust,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_LIST_TOP, QICUT_INSPECTOR_COLOR_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    let heading = super::qicut_editor::qicut_inspector_shared_color_grade_layer(state).map_or_else(
        || "COLOR ADJUST · CLIP · SDR".to_owned(),
        |layer| {
            format!(
                "COLOR ADJUST · {}",
                layer.name.chars().take(17).collect::<String>()
            )
        },
    );
    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            &heading,
            QICUT_TEXT,
        );
        qicut_draw_inspector_button(
            hdc,
            RECT {
                left: right - 56,
                top: QICUT_INSPECTOR_PANEL_TOP - 3,
                right: right - 12,
                bottom: QICUT_INSPECTOR_PANEL_TOP + 17,
            },
            "Reset",
            QICUT_TEXT_MUTED,
        );
        let rows = [
            ("Temperature", adjust.temperature, false),
            ("Tint", adjust.tint, false),
            ("Exposure", adjust.exposure, true),
            ("Contrast", adjust.contrast, false),
            ("Highlights", adjust.highlights, false),
            ("Shadows", adjust.shadows, false),
            ("Saturation", adjust.saturation, false),
        ];
        let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_COLOR_LIST_TOP).max(0)
            / QICUT_INSPECTOR_COLOR_ROW_HEIGHT;
        let first_row = state
            .inspector_effect_scroll
            .min(rows.len().saturating_sub(visible_rows as usize));
        for (visible_index, (label, value, exposure)) in rows
            .iter()
            .skip(first_row)
            .take(visible_rows as usize)
            .enumerate()
        {
            let row_top = QICUT_INSPECTOR_COLOR_LIST_TOP
                + visible_index as i32 * QICUT_INSPECTOR_COLOR_ROW_HEIGHT;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + 20,
                },
                if visible_index % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            let display = if *exposure {
                format!("{value:+.2} EV")
            } else {
                format!("{value:+.0}")
            };
            qicut_draw_text(
                hdc,
                left + 16,
                row_top + 4,
                &format!("{label}: {display}"),
                QICUT_TEXT,
            );
            for (button_left, button_label) in [(right - 56, "−"), (right - 30, "+")] {
                qicut_draw_inspector_button(
                    hdc,
                    RECT {
                        left: button_left,
                        top: row_top + 1,
                        right: button_left + 22,
                        bottom: row_top + 19,
                    },
                    button_label,
                    QICUT_ACCENT,
                );
            }
        }
    }
}

unsafe fn qicut_draw_inspector_color_grade_layers(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP, QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP,
        QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            "COLOR GRADE LAYERS",
            QICUT_TEXT,
        );
    }

    let Some(project) = state.project.as_ref() else {
        unsafe {
            qicut_draw_text(
                hdc,
                left + 16,
                QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP,
                "Open a project to manage shared grades.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    };
    let active_clip = state.selected_clip_id.as_deref().and_then(|clip_id| {
        project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == clip_id)
    });
    let active_layer_id = state.inspector_color_grade_layer_id.as_deref();
    let mut selected_clip_ids = state.selected_clip_ids.clone();
    if let Some(clip) = active_clip
        && !selected_clip_ids.iter().any(|id| id == &clip.id)
    {
        selected_clip_ids.push(clip.id.clone());
    }
    let active_layer_attached = active_layer_id.is_some_and(|layer_id| {
        !selected_clip_ids.is_empty()
            && selected_clip_ids.iter().all(|clip_id| {
                project
                    .sequences
                    .iter()
                    .flat_map(|sequence| &sequence.tracks)
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == *clip_id)
                    .is_some_and(|clip| {
                        clip.visual
                            .color_grade_layer_ids
                            .iter()
                            .any(|id| id == layer_id)
                    })
            })
    });
    let active_layer_referenced = active_layer_id.is_some_and(|layer_id| {
        project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .any(|clip| {
                clip.visual
                    .color_grade_layer_ids
                    .iter()
                    .any(|id| id == layer_id)
            })
    });
    let action_top = QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP;
    for (button_left, label) in [
        (left + 12, "Add"),
        (
            left + 92,
            if active_layer_attached {
                "Detach"
            } else {
                "Attach"
            },
        ),
        (right - 82, "Remove"),
    ] {
        unsafe {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: action_top,
                    right: button_left + 70,
                    bottom: action_top + 22,
                },
                label,
                if (label == "Attach" || label == "Detach") && active_layer_id.is_none()
                    || label == "Remove" && active_layer_referenced
                {
                    QICUT_TEXT_MUTED
                } else {
                    QICUT_ACCENT
                },
            );
        }
    }
    let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP).max(0)
        / QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT;
    let total_rows = project.color_grade_layers.len() + 1;
    let first_row = state
        .inspector_effect_scroll
        .min(total_rows.saturating_sub(visible_rows as usize));
    if visible_rows == 0 {
        return;
    }
    for (visible_index, row_index) in (first_row..total_rows)
        .take(visible_rows as usize)
        .enumerate()
    {
        let row_top = QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP
            + visible_index as i32 * QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT;
        let (selected, name, attached) = if row_index == 0 {
            (
                active_layer_id.is_none(),
                "Clip · Local grade".to_owned(),
                true,
            )
        } else {
            let layer = &project.color_grade_layers[row_index - 1];
            (
                active_layer_id == Some(layer.id.as_str()),
                layer.name.chars().take(21).collect::<String>(),
                active_clip.is_some_and(|clip| {
                    clip.visual
                        .color_grade_layer_ids
                        .iter()
                        .any(|id| id == &layer.id)
                }),
            )
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT - 2,
                },
                if selected {
                    QICUT_CLIP_SELECTED
                } else if visible_index % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            qicut_draw_text(
                hdc,
                left + 18,
                row_top + 7,
                &name,
                if selected { QICUT_ACCENT } else { QICUT_TEXT },
            );
            if row_index > 0 {
                qicut_draw_text(
                    hdc,
                    right - 88,
                    row_top + 7,
                    if attached { "Attached" } else { "Project" },
                    if attached {
                        QICUT_ACCENT
                    } else {
                        QICUT_TEXT_MUTED
                    },
                );
            }
        }
    }
}

unsafe fn qicut_draw_inspector_color_shots(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP, QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP,
        QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT, QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH,
        QICUT_INSPECTOR_COLOR_SHOT_COMPARE_HEIGHT, QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP,
        QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP, QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT,
    };

    let shots = qicut_editor::qicut_color_shots(state);
    let reference_id = qicut_editor::qicut_color_reference_clip_id(state);
    let comparison_ids = qicut_editor::qicut_color_shot_comparison_ids(state, &shots);
    let list_top = qicut_editor::qicut_color_shot_list_top(comparison_ids.is_some());
    let active_id = state.selected_clip_id.as_deref();
    let active_pick = state.color_shot_pick.as_ref().map(|(mode, _)| *mode);
    let can_edit_reference = !state.busy && active_pick.is_none();
    let can_start_pick = !state.busy
        && (active_pick.is_some()
            || (state.selected_clip_ids.len() <= 1
                && active_id
                    .is_some_and(|clip_id| shots.iter().any(|shot| shot.clip_id == clip_id))));
    let can_run_color_actions = !state.busy && active_pick.is_none();
    let auto_running = super::qicut_color_balance_view::qicut_color_balance_running();
    unsafe {
        let heading = match active_pick {
            Some(qicut_editor::QiCutDesktopColorShotPickMode::Match) => {
                "MATCH TO · PICK TARGET · ESC CANCEL"
            }
            Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) => {
                "COPY TO · PICK TARGET · ESC CANCEL"
            }
            None => "COLOR SHOTS · SHOT STRIP",
        };
        qicut_draw_text(
            hdc,
            left + 16,
            444,
            heading,
            if active_pick.is_some() {
                QICUT_ACCENT
            } else {
                QICUT_TEXT
            },
        );
        for (button_left, button_right, label, enabled) in [
            (
                left + 10,
                left + 72,
                if active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) {
                    "All Clips"
                } else {
                    "Set Ref"
                },
                if active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) {
                    !state.busy && (2..=1_025).contains(&shots.len())
                } else {
                    can_edit_reference && active_id.is_some()
                },
            ),
            (
                left + 76,
                left + 124,
                "Clear",
                can_edit_reference && reference_id.is_some(),
            ),
            (
                left + 128,
                left + 182,
                if active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Match) {
                    "Cancel"
                } else {
                    "Match To"
                },
                !state.busy
                    && (active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Match)
                        || can_start_pick),
            ),
            (
                left + 186,
                right - 8,
                if active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) {
                    "Cancel"
                } else {
                    "Copy To"
                },
                !state.busy
                    && (active_pick == Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy)
                        || can_start_pick),
            ),
        ] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP,
                    right: button_right,
                    bottom: QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP + 22,
                },
                label,
                if enabled {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
        for (button_left, button_right, label, enabled) in [
            (
                left + 10,
                left + 72,
                if auto_running { "Working" } else { "Auto" },
                can_run_color_actions
                    && super::qicut_color_balance_view::qicut_color_balance_available(state),
            ),
            (
                left + 76,
                left + 124,
                "Reset",
                can_run_color_actions
                    && qicut_editor::qicut_selected_clip_color_grade_reset_available_for(state),
            ),
            (
                left + 128,
                right - 8,
                "Export LUT",
                can_run_color_actions
                    && qicut_editor::qicut_selected_clip_color_lut_export_available_for(state),
            ),
        ] {
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP,
                    right: button_right,
                    bottom: QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP + 22,
                },
                label,
                if enabled {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
    }

    if shots.is_empty() {
        unsafe {
            qicut_draw_text(
                hdc,
                left + 16,
                list_top + 12,
                "No visual clips in this sequence.",
                QICUT_TEXT_MUTED,
            );
        }
        return;
    }
    if let Some((reference_clip_id, selected_clip_id)) = comparison_ids {
        let reference = shots.iter().find(|shot| shot.clip_id == reference_clip_id);
        let selected = shots.iter().find(|shot| shot.clip_id == selected_clip_id);
        if let (Some(reference), Some(selected)) = (reference, selected) {
            let middle = (left + right) / 2;
            let reference_rect = RECT {
                left: left + 12,
                top: QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP + 18,
                right: middle - 4,
                bottom: QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP
                    + QICUT_INSPECTOR_COLOR_SHOT_COMPARE_HEIGHT
                    - 3,
            };
            let selected_rect = RECT {
                left: middle + 4,
                top: reference_rect.top,
                right: right - 12,
                bottom: reference_rect.bottom,
            };
            for (shot, label, frame_rect) in [
                (reference, "REF", reference_rect),
                (selected, "SHOT", selected_rect),
            ] {
                unsafe {
                    qicut_draw_text(
                        hdc,
                        frame_rect.left,
                        QICUT_INSPECTOR_COLOR_SHOT_COMPARE_TOP,
                        &format!(
                            "{label} · {}",
                            shot.name.chars().take(14).collect::<String>()
                        ),
                        if label == "REF" {
                            QICUT_ACCENT
                        } else {
                            QICUT_TEXT
                        },
                    );
                    qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
                    if let Some(frame) = state
                        .color_shot_thumbnail_cache
                        .get(&shot.rendered_thumbnail_key)
                    {
                        qicut_draw_frame_cover(hdc, frame, &frame_rect);
                    } else {
                        let status = if state
                            .color_shot_thumbnail_failed
                            .contains(&shot.rendered_thumbnail_key)
                        {
                            "FAILED"
                        } else {
                            "RENDERING"
                        };
                        qicut_draw_text(
                            hdc,
                            frame_rect.left + 8,
                            frame_rect.top + 14,
                            status,
                            QICUT_TEXT_MUTED,
                        );
                    }
                }
            }
        }
    }
    let strip_visible_count = qicut_editor::qicut_color_shot_strip_visible_count(left, right);
    let strip_first_shot = state
        .inspector_color_shot_strip_scroll
        .min(shots.len().saturating_sub(strip_visible_count));
    let stride = QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH + QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP;
    for (visible_index, (shot_index, shot)) in shots
        .iter()
        .enumerate()
        .skip(strip_first_shot)
        .take(strip_visible_count)
        .enumerate()
    {
        let card_left = left + 12 + visible_index as i32 * stride;
        let card_top = list_top + 1;
        let card_right = card_left + QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH;
        if card_right > right - 8 {
            break;
        }
        let selected = active_id == Some(shot.clip_id.as_str())
            || state.selected_clip_ids.iter().any(|id| id == &shot.clip_id);
        let is_reference = reference_id == Some(shot.clip_id.as_str());
        let is_pick_target = state
            .color_shot_pick
            .as_ref()
            .is_some_and(|(_, source_id)| source_id != &shot.clip_id);
        let frame_rect = RECT {
            left: card_left + 1,
            top: card_top + 2,
            right: card_right - 1,
            bottom: card_top + 29,
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: card_left,
                    top: card_top,
                    right: card_right,
                    bottom: card_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT - 1,
                },
                if selected {
                    0x00312D29
                } else if is_reference {
                    0x0034261E
                } else {
                    QICUT_PANEL_ALT
                },
            );
            if is_pick_target {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: card_left,
                        top: card_top,
                        right: card_right,
                        bottom: card_top + 2,
                    },
                    QICUT_ACCENT,
                );
            }
            qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
            if let Some(frame) = state
                .color_shot_thumbnail_cache
                .get(&shot.rendered_thumbnail_key)
            {
                qicut_draw_frame_cover(hdc, frame, &frame_rect);
            } else {
                let status = if state
                    .color_shot_thumbnail_failed
                    .contains(&shot.rendered_thumbnail_key)
                {
                    "FAILED"
                } else {
                    "..."
                };
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 4,
                    frame_rect.top + 7,
                    status,
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_draw_text(
                hdc,
                frame_rect.left + 2,
                frame_rect.top + 1,
                &format!("{:02}", shot_index + 1),
                QICUT_TEXT,
            );
            if is_reference {
                qicut_draw_text(
                    hdc,
                    frame_rect.right - 23,
                    frame_rect.top + 1,
                    "REF",
                    QICUT_ACCENT,
                );
            }
            let shot_end = shot.start_us.saturating_add(shot.duration_us);
            if shot.duration_us > 0 && (shot.start_us..shot_end).contains(&state.playhead_us) {
                let progress = state.playhead_us.saturating_sub(shot.start_us) as f64
                    / shot.duration_us as f64;
                let marker_x = frame_rect.left
                    + ((frame_rect.right - frame_rect.left - 1) as f64 * progress) as i32;
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: marker_x,
                        top: frame_rect.top,
                        right: marker_x + 1,
                        bottom: frame_rect.bottom,
                    },
                    QICUT_TEXT,
                );
            }
            qicut_draw_text(
                hdc,
                card_left + 2,
                card_top + 33,
                &shot.name.chars().take(10).collect::<String>(),
                if selected {
                    QICUT_TEXT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
            if shot.has_local_grade || shot.shared_layer_name.is_some() {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: card_left + 1,
                        top: card_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT - 2,
                        right: card_right - 1,
                        bottom: card_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT,
                    },
                    QICUT_ACCENT,
                );
            }
        }
    }
    let rows_top = list_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT + 6;
    let visible_rows =
        (timeline_top - 10 - rows_top).max(0) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT;
    let first_row = state
        .inspector_color_shot_scroll
        .min(shots.len().saturating_sub(visible_rows as usize));
    for (visible_index, (shot_index, shot)) in shots
        .iter()
        .enumerate()
        .skip(first_row)
        .take(visible_rows as usize)
        .enumerate()
    {
        let row_top = rows_top + visible_index as i32 * QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT;
        let selected = active_id == Some(shot.clip_id.as_str())
            || state.selected_clip_ids.iter().any(|id| id == &shot.clip_id);
        let is_reference = reference_id == Some(shot.clip_id.as_str());
        let is_pick_target = state
            .color_shot_pick
            .as_ref()
            .is_some_and(|(_, source_id)| source_id != &shot.clip_id);
        let frame_rect = RECT {
            left: left + 16,
            top: row_top + 5,
            right: left + 84,
            bottom: row_top + 43,
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 10,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT - 2,
                },
                if selected {
                    0x00312D29
                } else if visible_index % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            if is_pick_target {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: left + 10,
                        top: row_top,
                        right: left + 12,
                        bottom: row_top + QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT - 2,
                    },
                    QICUT_ACCENT,
                );
            }
            qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
            if let Some(frame) = state
                .color_shot_thumbnail_cache
                .get(&shot.rendered_thumbnail_key)
            {
                qicut_draw_frame_cover(hdc, frame, &frame_rect);
            } else {
                let status = if state
                    .color_shot_thumbnail_failed
                    .contains(&shot.rendered_thumbnail_key)
                {
                    "FAILED"
                } else {
                    "RENDERING"
                };
                qicut_draw_text(
                    hdc,
                    frame_rect.left + 8,
                    frame_rect.top + 13,
                    status,
                    QICUT_TEXT_MUTED,
                );
            }
            qicut_draw_text(
                hdc,
                frame_rect.left + 3,
                frame_rect.top + 2,
                &format!("{:02}", shot_index + 1),
                QICUT_TEXT,
            );
            qicut_draw_text(
                hdc,
                frame_rect.left + 3,
                frame_rect.bottom - 13,
                "GRADE",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 92,
                row_top + 5,
                &shot.name.chars().take(18).collect::<String>(),
                if selected {
                    QICUT_TEXT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
            qicut_draw_text(
                hdc,
                left + 92,
                row_top + 23,
                &format!(
                    "{} · {:.2}s",
                    shot.track_name.chars().take(8).collect::<String>(),
                    shot.start_us as f64 / 1_000_000.0
                ),
                QICUT_TEXT_MUTED,
            );
            let grade_label = shot
                .shared_layer_name
                .as_deref()
                .map(|name| format!("SHARED · {}", name.chars().take(11).collect::<String>()))
                .or_else(|| shot.has_local_grade.then(|| "LOCAL GRADE".to_owned()))
                .unwrap_or_else(|| "NO COLOR GRADE".to_owned());
            qicut_draw_text(
                hdc,
                left + 92,
                row_top + 40,
                &grade_label,
                if is_reference {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
            if shot.has_effects {
                qicut_draw_text(hdc, right - 34, row_top + 5, "FX", QICUT_TEXT_MUTED);
            }
            if is_reference {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: right - 5,
                        top: row_top + 2,
                        right,
                        bottom: row_top + QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT - 4,
                    },
                    QICUT_ACCENT,
                );
            }
        }
    }
}

unsafe fn qicut_draw_review_panel(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    project: &QiCutProject,
    left: i32,
    right: i32,
    bottom: i32,
) {
    unsafe {
        qicut_draw_text(hdc, left + 16, 94, "REVIEW NOTES", QICUT_TEXT);
        let sequence_id = state.selected_sequence_id.as_deref();
        let sequence_name =
            qicut_selected_sequence(state).map_or("No sequence", |s| s.name.as_str());
        qicut_draw_text(hdc, left + 16, 116, sequence_name, QICUT_TEXT_MUTED);

        let annotations = project
            .review_annotations
            .iter()
            .filter(|annotation| Some(annotation.sequence_id.as_str()) == sequence_id)
            .skip(state.review_annotation_scroll)
            .take(3)
            .collect::<Vec<_>>();
        if annotations.is_empty() {
            qicut_draw_text(
                hdc,
                left + 16,
                154,
                "No review notes in this sequence.",
                QICUT_TEXT_MUTED,
            );
        }
        for (row, annotation) in annotations.into_iter().enumerate() {
            let row_top = 136 + row as i32 * 40;
            let selected = Some(&annotation.id) == state.selected_review_annotation_id.as_ref();
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 12,
                    bottom: row_top + 36,
                },
                if selected {
                    QICUT_CLIP_SELECTED
                } else {
                    QICUT_PANEL_ALT
                },
            );
            let body = annotation
                .body
                .chars()
                .map(|character| {
                    if character.is_whitespace() {
                        ' '
                    } else {
                        character
                    }
                })
                .take(28)
                .collect::<String>();
            qicut_draw_text(hdc, left + 20, row_top + 8, &body, QICUT_TEXT);
            qicut_draw_text(
                hdc,
                left + 20,
                row_top + 24,
                &format!(
                    "{:.3}s · {}{}",
                    annotation.start_us as f64 / 1_000_000.0,
                    if annotation.resolved {
                        "Resolved"
                    } else {
                        "Open"
                    },
                    if annotation.region.is_some() {
                        " · Region"
                    } else {
                        ""
                    }
                ),
                QICUT_TEXT_MUTED,
            );
        }
        if project
            .review_annotations
            .iter()
            .filter(|note| Some(note.sequence_id.as_str()) == sequence_id)
            .count()
            > 3
        {
            qicut_draw_text(
                hdc,
                left + 16,
                260,
                "Scroll the list to see more notes.",
                QICUT_TEXT_MUTED,
            );
        }
        qicut_draw_text(hdc, left + 16, 270, "Comment", QICUT_TEXT_MUTED);
        qicut_draw_text(hdc, left + 16, 360, "Start (seconds)", QICUT_TEXT_MUTED);
        qicut_draw_text(hdc, left + 144, 360, "End (optional)", QICUT_TEXT_MUTED);
        let selected_annotation = state.selected_review_annotation_id.as_ref().and_then(|id| {
            project
                .review_annotations
                .iter()
                .find(|annotation| &annotation.id == id)
        });
        if let Some(annotation) = selected_annotation {
            qicut_draw_text(
                hdc,
                left + 16,
                470,
                &format!("THREAD · {} REPLIES", annotation.replies.len()),
                QICUT_TEXT_MUTED,
            );
            for (row, reply) in annotation
                .replies
                .iter()
                .skip(state.review_reply_scroll)
                .take(2)
                .enumerate()
            {
                let row_top = 482 + row as i32 * 18;
                let selected = state.selected_review_reply_id.as_ref() == Some(&reply.id);
                if selected {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: left + 12,
                            top: row_top,
                            right: right - 12,
                            bottom: row_top + 18,
                        },
                        QICUT_CLIP_SELECTED,
                    );
                }
                let body = reply
                    .body
                    .chars()
                    .map(|character| {
                        if character.is_whitespace() {
                            ' '
                        } else {
                            character
                        }
                    })
                    .take(28)
                    .collect::<String>();
                qicut_draw_text(
                    hdc,
                    left + 16,
                    row_top + 2,
                    &format!("{}: {body}", reply.author.as_deref().unwrap_or("Reply")),
                    QICUT_TEXT,
                );
            }
        }
        qicut_draw_text(
            hdc,
            left + 16,
            525,
            "Scroll/select replies to edit or delete; drag preview to mark a region.",
            QICUT_TEXT_MUTED,
        );
        if bottom < 874 {
            qicut_draw_text(
                hdc,
                left + 16,
                544,
                "Resize the window to add a thread reply.",
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_keyframe_bezier_graph(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
) {
    if state.sequence_settings_open || state.review_panel_open || state.canvas_panel_open {
        return;
    }
    let Some(property) = state.inspector_keyframe_property else {
        return;
    };
    let Some(plot) = qicut_editor::qicut_keyframe_bezier_graph_plot_rect(left, right, timeline_top)
    else {
        return;
    };
    if !state.inspector_keyframe_curve_editing {
        let Some(view) =
            qicut_editor::qicut_motion_graph_view_for_inspector_state(state, property, plot)
        else {
            return;
        };
        unsafe { qicut_draw_motion_graph(hdc, state, left, plot, &view) };
        return;
    }
    let Some(curve) = qicut_editor::qicut_keyframe_curve_for_inspector_state(state, property)
    else {
        return;
    };
    let panel = RECT {
        left: left + 12,
        top: qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_TOP
            + qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT
            + 38,
        right: right - 8,
        bottom: plot.bottom + 12,
    };
    unsafe {
        qicut_fill_rect(hdc, panel, QICUT_PANEL);
        qicut_draw_text(
            hdc,
            left + 16,
            panel.top + 4,
            "BEZIER EASING · drag handles · one undoable edit",
            QICUT_TEXT_MUTED,
        );
    }
    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    let guide_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_TEXT_MUTED) };
    let curve_pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_ACCENT) };
    unsafe {
        if !grid_pen.is_null() {
            let previous = SelectObject(hdc, grid_pen as _);
            for fraction in 0..=4 {
                let x = plot.left + (plot.right - plot.left) * fraction / 4;
                let y = plot.top + (plot.bottom - plot.top) * fraction / 4;
                let _ = MoveToEx(hdc, x, plot.top, std::ptr::null_mut());
                let _ = LineTo(hdc, x, plot.bottom);
                let _ = MoveToEx(hdc, plot.left, y, std::ptr::null_mut());
                let _ = LineTo(hdc, plot.right, y);
            }
            SelectObject(hdc, previous);
        }
        let handles = qicut_editor::qicut_keyframe_bezier_graph_handles(curve, plot);
        if !guide_pen.is_null() {
            let previous = SelectObject(hdc, guide_pen as _);
            let _ = MoveToEx(hdc, plot.left, plot.bottom, std::ptr::null_mut());
            let _ = LineTo(hdc, handles[0].0, handles[0].1);
            let _ = MoveToEx(hdc, plot.right, plot.top, std::ptr::null_mut());
            let _ = LineTo(hdc, handles[1].0, handles[1].1);
            SelectObject(hdc, previous);
        }
        if !curve_pen.is_null() {
            let previous = SelectObject(hdc, curve_pen as _);
            for index in 0..=64 {
                let t = f64::from(index) / 64.0;
                let inverse = 1.0 - t;
                let x = 3.0 * inverse * inverse * t * curve.x1
                    + 3.0 * inverse * t * t * curve.x2
                    + t * t * t;
                let y = 3.0 * inverse * inverse * t * curve.y1
                    + 3.0 * inverse * t * t * curve.y2
                    + t * t * t;
                let point_x = plot.left + (x * f64::from(plot.right - plot.left)).round() as i32;
                let point_y = plot.bottom - (y * f64::from(plot.bottom - plot.top)).round() as i32;
                if index == 0 {
                    let _ = MoveToEx(hdc, point_x, point_y, std::ptr::null_mut());
                } else {
                    let _ = LineTo(hdc, point_x, point_y);
                }
            }
            SelectObject(hdc, previous);
        }
        for (handle_x, handle_y) in handles {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: handle_x - 4,
                    top: handle_y - 4,
                    right: handle_x + 5,
                    bottom: handle_y + 5,
                },
                QICUT_ACCENT,
            );
        }
        if !grid_pen.is_null() {
            DeleteObject(grid_pen as _);
        }
        if !guide_pen.is_null() {
            DeleteObject(guide_pen as _);
        }
        if !curve_pen.is_null() {
            DeleteObject(curve_pen as _);
        }
    }
}

unsafe fn qicut_draw_motion_graph(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    plot: RECT,
    view: &qicut_editor::QiCutMotionGraphView,
) {
    let panel = RECT {
        left: left + 12,
        top: qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_TOP
            + qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT
            + 38,
        right: plot.right + 20,
        bottom: plot.bottom + 12,
    };
    unsafe {
        qicut_fill_rect(hdc, panel, QICUT_PANEL);
        qicut_draw_text(
            hdc,
            left + 16,
            panel.top + 4,
            &format!(
                "MOTION GRAPH · {} properties · active {:?} · drag a keyframe",
                view.curves.len(),
                view.selected_property
            ),
            QICUT_TEXT_MUTED,
        );
    }
    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    let playhead_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_TEXT_MUTED) };
    let selected_marker_pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_TEXT) };
    unsafe {
        if !grid_pen.is_null() {
            let previous = SelectObject(hdc, grid_pen as _);
            for fraction in 0..=4 {
                let x = plot.left + (plot.right - plot.left) * fraction / 4;
                let y = plot.top + (plot.bottom - plot.top) * fraction / 4;
                let _ = MoveToEx(hdc, x, plot.top, std::ptr::null_mut());
                let _ = LineTo(hdc, x, plot.bottom);
                let _ = MoveToEx(hdc, plot.left, y, std::ptr::null_mut());
                let _ = LineTo(hdc, plot.right, y);
            }
            SelectObject(hdc, previous);
        }
        if let Some(playhead_time_us) = view.playhead_time_us
            && !playhead_pen.is_null()
        {
            let playhead_x = view.x_for_time(playhead_time_us);
            let previous = SelectObject(hdc, playhead_pen as _);
            let _ = MoveToEx(hdc, playhead_x, plot.top, std::ptr::null_mut());
            let _ = LineTo(hdc, playhead_x, plot.bottom);
            SelectObject(hdc, previous);
        }
        let sample_count = (plot.right - plot.left).clamp(32, 320);
        for curve in &view.curves {
            for component in 0..curve.component_count() {
                let color = qicut_motion_graph_curve_color(curve.property, component);
                let curve_pen = CreatePen(
                    PS_SOLID,
                    if curve.property == view.selected_property {
                        2
                    } else {
                        1
                    },
                    color,
                );
                if curve_pen.is_null() {
                    continue;
                }
                let previous = SelectObject(hdc, curve_pen as _);
                for index in 0..=sample_count {
                    let x = plot.left + (plot.right - plot.left) * index / sample_count;
                    let time_us = view.time_for_x(x);
                    let Some(value) = curve.sample_component(time_us, component) else {
                        continue;
                    };
                    let Some(y) = curve.y_for_value(value, component, plot) else {
                        continue;
                    };
                    if index == 0 {
                        let _ = MoveToEx(hdc, x, y, std::ptr::null_mut());
                    } else {
                        let _ = LineTo(hdc, x, y);
                    }
                }
                SelectObject(hdc, previous);
                DeleteObject(curve_pen as _);
            }
        }
        let handle_pen = CreatePen(PS_SOLID, 1, QICUT_ACCENT);
        for (selected_property, selected_at_us) in &view.selected_keys {
            let Some(curve) = view
                .curves
                .iter()
                .find(|curve| curve.property == *selected_property)
            else {
                continue;
            };
            let Some(selected_index) = curve
                .track
                .keyframes
                .iter()
                .position(|keyframe| keyframe.at_us == *selected_at_us)
            else {
                continue;
            };
            for (segment_index, handle_index, endpoint_index) in [
                (Some(selected_index), 0, selected_index),
                (selected_index.checked_sub(1), 1, selected_index),
            ] {
                let Some(segment_index) = segment_index else {
                    continue;
                };
                for component in 0..curve.component_count() {
                    if !curve.component_shows_segment(segment_index, component) {
                        continue;
                    }
                    let Some(handle) =
                        curve.handle_point(segment_index, component, handle_index, view)
                    else {
                        continue;
                    };
                    let Some(endpoint) = curve
                        .track
                        .keyframes
                        .get(endpoint_index)
                        .and_then(|keyframe| curve.point_for_keyframe(keyframe, component, view))
                    else {
                        continue;
                    };
                    if !handle_pen.is_null() {
                        let previous = SelectObject(hdc, handle_pen as _);
                        let _ = MoveToEx(hdc, endpoint.0, endpoint.1, std::ptr::null_mut());
                        let _ = LineTo(hdc, handle.0, handle.1);
                        SelectObject(hdc, previous);
                    }
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: handle.0 - 3,
                            top: handle.1 - 3,
                            right: handle.0 + 4,
                            bottom: handle.1 + 4,
                        },
                        QICUT_ACCENT,
                    );
                }
            }
        }
        if !handle_pen.is_null() {
            DeleteObject(handle_pen as _);
        }
        for curve in &view.curves {
            for (keyframe_index, keyframe) in curve.track.keyframes.iter().enumerate() {
                for component in 0..curve.component_count() {
                    let Some((point_x, point_y)) =
                        curve.point_for_keyframe(keyframe, component, view)
                    else {
                        continue;
                    };
                    let selected = view
                        .selected_keys
                        .contains(&(curve.property, keyframe.at_us))
                        || state
                            .inspector_motion_graph_drag
                            .as_ref()
                            .is_some_and(|drag| {
                                drag.property == curve.property
                                    && drag.keyframe_index == keyframe_index
                                    && drag.component == component
                                    && drag.handle_index.is_none()
                            });
                    let color = if selected {
                        QICUT_TEXT
                    } else {
                        qicut_motion_graph_curve_color(curve.property, component)
                    };
                    if component == 0 {
                        qicut_fill_rect(
                            hdc,
                            RECT {
                                left: point_x - 4,
                                top: point_y - 4,
                                right: point_x + 5,
                                bottom: point_y + 5,
                            },
                            color,
                        );
                    } else {
                        let marker_pen = if selected {
                            selected_marker_pen
                        } else {
                            CreatePen(PS_SOLID, 2, color)
                        };
                        if !marker_pen.is_null() {
                            let previous = SelectObject(hdc, marker_pen as _);
                            let _ = MoveToEx(hdc, point_x, point_y - 6, std::ptr::null_mut());
                            let _ = LineTo(hdc, point_x + 6, point_y);
                            let _ = LineTo(hdc, point_x, point_y + 6);
                            let _ = LineTo(hdc, point_x - 6, point_y);
                            let _ = LineTo(hdc, point_x, point_y - 6);
                            SelectObject(hdc, previous);
                            if !selected {
                                DeleteObject(marker_pen as _);
                            }
                        }
                    }
                }
            }
        }
        if !grid_pen.is_null() {
            DeleteObject(grid_pen as _);
        }
        if !playhead_pen.is_null() {
            DeleteObject(playhead_pen as _);
        }
        if !selected_marker_pen.is_null() {
            DeleteObject(selected_marker_pen as _);
        }
        qicut_draw_text(
            hdc,
            plot.left,
            panel.bottom - 15,
            &format!("{:.3}s", view.minimum_time_us as f64 / 1_000_000.0),
            QICUT_TEXT_MUTED,
        );
        qicut_draw_text(
            hdc,
            (plot.right - 52).max(plot.left),
            panel.bottom - 15,
            &format!("{:.3}s", view.maximum_time_us as f64 / 1_000_000.0),
            QICUT_TEXT_MUTED,
        );
    }
}

fn qicut_motion_graph_curve_color(property: QiCutAnimatedProperty, component: usize) -> COLORREF {
    if matches!(
        property,
        QiCutAnimatedProperty::MaskCornerRadiiPercent
            | QiCutAnimatedProperty::BorderRadiusPercent
            | QiCutAnimatedProperty::FilterDropShadow
            | QiCutAnimatedProperty::FilterDropShadowAt { .. }
    ) {
        return [
            0x006B6BFF, 0x005FD38D, 0x00FFA86A, 0x00F08AC5, 0x00A875F7, 0x003FD3E8, 0x00D9D9D9,
            0x00E6A557,
        ][component % 8];
    }
    match property {
        QiCutAnimatedProperty::Position
        | QiCutAnimatedProperty::Scale
        | QiCutAnimatedProperty::Anchor
        | QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize => {
            if component == 0 {
                0x006B6BFF
            } else {
                0x005FD38D
            }
        }
        QiCutAnimatedProperty::RotationDeg
        | QiCutAnimatedProperty::AnchorX
        | QiCutAnimatedProperty::AnchorY
        | QiCutAnimatedProperty::RotationXDeg
        | QiCutAnimatedProperty::RotationYDeg
        | QiCutAnimatedProperty::MaskRotationDeg
        | QiCutAnimatedProperty::DepthPx => 0x00FFA86A,
        QiCutAnimatedProperty::Opacity => 0x00D9D9D9,
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterBlurPx
        | QiCutAnimatedProperty::FilterGlowPx => 0x00F08AC5,
        _ => QICUT_ACCENT,
    }
}

unsafe fn qicut_draw_inspector_effects(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
    effects: &[QiCutEffect],
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_EFFECT_ADD_TOP, QICUT_INSPECTOR_EFFECT_ROW_HEIGHT,
        QICUT_INSPECTOR_EFFECTS_TOP, QICUT_INSPECTOR_LAYER_EFFECT_ADD_TOP,
        QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP, QiCutDesktopInspectorMode,
    };

    let layer_mode = state.inspector_mode == QiCutDesktopInspectorMode::LayerEffects;
    let add_top = if layer_mode {
        QICUT_INSPECTOR_LAYER_EFFECT_ADD_TOP
    } else {
        QICUT_INSPECTOR_EFFECT_ADD_TOP
    };
    if timeline_top < add_top + 22 {
        return;
    }
    let list_top = if layer_mode {
        QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP
    } else {
        super::qicut_editor::qicut_effect_inspector_list_top(state, effects, timeline_top)
    };
    if !layer_mode
        && list_top == super::qicut_editor::QICUT_INSPECTOR_CURVE_LIST_TOP
        && let Some(effect_index) = super::qicut_editor::qicut_curve_effect_selected(state, effects)
        && let Some(effect) = effects.get(effect_index)
    {
        unsafe {
            qicut_draw_curve_graph(
                hdc,
                state,
                left,
                right,
                QiCutCurveGraphView {
                    effect,
                    graph_top: super::qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_TOP,
                    graph_height: super::qicut_editor::QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT,
                    histogram: None,
                },
            )
        };
    }
    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_EFFECTS_TOP,
            &format!(
                "{} · {}",
                if layer_mode {
                    "LAYER EFFECTS"
                } else {
                    "CLIP EFFECTS"
                },
                effects.len()
            ),
            QICUT_TEXT,
        );
        let row_limit = (timeline_top - 10 - list_top).max(0) / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
        if !layer_mode && effects.len() > row_limit as usize {
            qicut_draw_text(
                hdc,
                left + 132,
                QICUT_INSPECTOR_EFFECTS_TOP,
                "Wheel to scroll",
                QICUT_TEXT_MUTED,
            );
        } else if !layer_mode
            && effects.iter().any(|effect| {
                matches!(
                    effect,
                    QiCutEffect::ChromaKey { .. }
                        | QiCutEffect::VideoCutout { .. }
                        | QiCutEffect::FaceRetouch { .. }
                )
            })
        {
            qicut_draw_text(
                hdc,
                left + 134,
                QICUT_INSPECTOR_EFFECTS_TOP,
                "Click effect label to choose · +/- edit",
                QICUT_TEXT_MUTED,
            );
        } else if effects
            .iter()
            .any(|effect| matches!(effect, QiCutEffect::ColorMatch { .. }))
        {
            qicut_draw_text(
                hdc,
                left + 134,
                QICUT_INSPECTOR_EFFECTS_TOP,
                "Drag value · right-click to type",
                QICUT_TEXT_MUTED,
            );
        }
        qicut_draw_text(hdc, left + 16, add_top + 4, "Add", QICUT_TEXT_MUTED);
        for (index, label) in ["Bri", "Con", "Sat", "Gam", "Hue", "Blur", "More"]
            .into_iter()
            .enumerate()
        {
            let button_left = left + 46 + index as i32 * 29;
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: add_top,
                    right: button_left + 27,
                    bottom: add_top + 20,
                },
                label,
                QICUT_ACCENT,
            );
        }
        let available_rows =
            (timeline_top - 10 - list_top).max(0) / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
        let first_effect = state
            .inspector_effect_scroll
            .min(effects.len().saturating_sub(available_rows as usize));
        for (visible_index, (effect_index, effect)) in effects
            .iter()
            .enumerate()
            .skip(first_effect)
            .take(available_rows as usize)
            .enumerate()
        {
            let row_top = list_top + visible_index as i32 * QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
            let (label, color_match_value) = match effect {
                QiCutEffect::ColorMatch { .. } => {
                    let parameter = if state.inspector_color_match_offset_mode {
                        "offset"
                    } else {
                        "slope"
                    };
                    let value = state
                        .inspector_color_match_value_entry
                        .as_ref()
                        .filter(|entry| entry.effect_index == effect_index)
                        .map(|entry| entry.buffer.clone())
                        .or_else(|| {
                            state
                                .inspector_color_match_value_drag
                                .as_ref()
                                .filter(|drag| drag.effect_index == effect_index)
                                .map(|drag| format!("{:.3}", drag.preview_value))
                        })
                        .or_else(|| {
                            qicut_editor::qicut_color_match_value(
                                effect,
                                state.inspector_rgb_curve_channel,
                                state.inspector_color_match_offset_mode,
                            )
                            .map(|value| format!("{value:.3}"))
                        });
                    (
                        format!(
                            "Match {} {parameter}",
                            state.inspector_rgb_curve_channel.qicut_label()
                        ),
                        value,
                    )
                }
                _ => (
                    qicut_effect_inspector_label(
                        effect,
                        state.inspector_rgb_curve_channel,
                        state.inspector_color_match_offset_mode,
                        state.inspector_hue_curve_channel,
                        state.inspector_chroma_key_parameter,
                    ),
                    None,
                ),
            };
            qicut_fill_rect(
                hdc,
                RECT {
                    left: left + 12,
                    top: row_top,
                    right: right - 8,
                    bottom: row_top + 20,
                },
                if effect_index % 2 == 0 {
                    QICUT_PANEL_ALT
                } else {
                    QICUT_PANEL
                },
            );
            qicut_draw_text(hdc, left + 16, row_top + 4, &label, QICUT_TEXT);
            if let Some(value) = color_match_value {
                let editing = state
                    .inspector_color_match_value_entry
                    .as_ref()
                    .is_some_and(|entry| entry.effect_index == effect_index);
                let value_rect = RECT {
                    left: right - 136,
                    top: row_top + 2,
                    right: right - 86,
                    bottom: row_top + 19,
                };
                qicut_fill_rect(hdc, value_rect, QICUT_PANEL_ALT);
                if editing {
                    qicut_fill_rect(hdc, value_rect, QICUT_ACCENT);
                } else if let Some(slider_value) = state
                    .inspector_color_match_value_drag
                    .as_ref()
                    .filter(|drag| drag.effect_index == effect_index)
                    .map(|drag| drag.preview_value)
                    .or_else(|| value.parse::<f64>().ok())
                {
                    let (minimum, maximum) = if state.inspector_color_match_offset_mode {
                        (-1.7, 1.0)
                    } else {
                        (0.6, 1.7)
                    };
                    let fraction = ((slider_value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
                    let fill_right = value_rect.left + (50.0 * fraction).round() as i32;
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            right: fill_right,
                            ..value_rect
                        },
                        QICUT_ACCENT,
                    );
                }
                qicut_draw_text(hdc, right - 132, row_top + 4, &value, QICUT_TEXT);
            }
            for (button_left, button_label, color) in [
                (right - 82, "−", QICUT_ACCENT),
                (right - 56, "+", QICUT_ACCENT),
                (right - 30, "×", QICUT_TEXT_MUTED),
            ] {
                qicut_draw_inspector_button(
                    hdc,
                    RECT {
                        left: button_left,
                        top: row_top + 1,
                        right: button_left + 22,
                        bottom: row_top + 19,
                    },
                    button_label,
                    color,
                );
            }
        }
        if effects.is_empty() {
            qicut_draw_text(
                hdc,
                left + 16,
                list_top + 3,
                "Choose an effect above",
                QICUT_TEXT_MUTED,
            );
        }
    }
}

unsafe fn qicut_draw_curve_graph(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    view: QiCutCurveGraphView<'_>,
) {
    let QiCutCurveGraphView {
        effect,
        graph_top,
        graph_height,
        histogram,
    } = view;
    let Some(points) = qicut_editor::qicut_curve_points_for_inspector(
        effect,
        state.inspector_rgb_curve_channel,
        state.inspector_hue_curve_channel,
    ) else {
        return;
    };
    let graph_bottom = graph_top + graph_height - 5;
    let plot = qicut_editor::qicut_curve_graph_plot_rect_at(left, right, graph_top, graph_height);
    let (minimum_y, maximum_y, channel_label) = match effect {
        QiCutEffect::RgbCurves { .. } => {
            (0.0, 1.0, state.inspector_rgb_curve_channel.qicut_label())
        }
        QiCutEffect::HueCurves { .. } => {
            let range = qicut_editor::qicut_curve_y_range(
                points,
                qicut_editor::QiCutCurveChannelSelection::Hue(state.inspector_hue_curve_channel),
            );
            (
                range.0,
                range.1,
                state.inspector_hue_curve_channel.qicut_label(),
            )
        }
        _ => return,
    };
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: left + 12,
                top: graph_top,
                right: right - 8,
                bottom: graph_bottom,
            },
            QICUT_PANEL,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            graph_top + 3,
            &format!(
                "{} · Shift+drag:draw · click:add · drag:edit · right:delete",
                channel_label
            ),
            QICUT_TEXT_MUTED,
        );
    }
    if let Some(bins) = histogram {
        unsafe { qicut_draw_curve_histogram(hdc, plot, bins) };
    }
    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    let curve_pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_ACCENT) };
    unsafe {
        if !grid_pen.is_null() {
            let previous = SelectObject(hdc, grid_pen as _);
            for fraction in 0..=4 {
                let x = plot.left + (plot.right - plot.left) * fraction / 4;
                let y = plot.top + (plot.bottom - plot.top) * fraction / 4;
                let _ = MoveToEx(hdc, x, plot.top, std::ptr::null_mut());
                let _ = LineTo(hdc, x, plot.bottom);
                let _ = MoveToEx(hdc, plot.left, y, std::ptr::null_mut());
                let _ = LineTo(hdc, plot.right, y);
            }
            SelectObject(hdc, previous);
        }
        if !curve_pen.is_null() {
            let previous = SelectObject(hdc, curve_pen as _);
            let sampled = qicut_editor::qicut_curve_samples_for_inspector(
                effect,
                state.inspector_rgb_curve_channel,
                state.inspector_hue_curve_channel,
                96,
            )
            .unwrap_or_default();
            for (index, (input, value)) in sampled.iter().enumerate() {
                let x = plot.left + (input * f64::from(plot.right - plot.left)).round() as i32;
                let normalized = ((value - minimum_y) / (maximum_y - minimum_y)).clamp(0.0, 1.0);
                let y =
                    plot.bottom - (normalized * f64::from(plot.bottom - plot.top)).round() as i32;
                if index == 0 {
                    let _ = MoveToEx(hdc, x, y, std::ptr::null_mut());
                } else {
                    let _ = LineTo(hdc, x, y);
                }
            }
            for point in points {
                let x = plot.left
                    + (point[0].clamp(0.0, 1.0) * f64::from(plot.right - plot.left)).round() as i32;
                let normalized = ((point[1] - minimum_y) / (maximum_y - minimum_y)).clamp(0.0, 1.0);
                let y =
                    plot.bottom - (normalized * f64::from(plot.bottom - plot.top)).round() as i32;
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: x - 3,
                        top: y - 3,
                        right: x + 4,
                        bottom: y + 4,
                    },
                    QICUT_TEXT,
                );
            }
            SelectObject(hdc, previous);
        }
        if !grid_pen.is_null() {
            DeleteObject(grid_pen as _);
        }
        if !curve_pen.is_null() {
            DeleteObject(curve_pen as _);
        }
    }
}

unsafe fn qicut_draw_curve_histogram(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    plot: RECT,
    bins: &[u32],
) {
    let Some(maximum) = bins
        .iter()
        .copied()
        .skip(2)
        .take(252)
        .max()
        .filter(|maximum| *maximum > 0)
    else {
        return;
    };
    let mut points = Vec::with_capacity(258);
    points.push(windows_sys::Win32::Foundation::POINT {
        x: plot.left,
        y: plot.bottom,
    });
    for (index, count) in bins.iter().copied().enumerate().take(256) {
        let x = plot.left + ((plot.right - plot.left) as f64 * index as f64 / 255.0).round() as i32;
        let fraction = (f64::from(count) / f64::from(maximum)).sqrt().min(1.0);
        let height = (fraction * f64::from(plot.bottom - plot.top)).round() as i32;
        points.push(windows_sys::Win32::Foundation::POINT {
            x,
            y: plot.bottom - height,
        });
    }
    points.push(windows_sys::Win32::Foundation::POINT {
        x: plot.right,
        y: plot.bottom,
    });
    let brush = unsafe { CreateSolidBrush(QICUT_PANEL_ALT) };
    let pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_PANEL_ALT) };
    if brush.is_null() || pen.is_null() {
        unsafe {
            if !brush.is_null() {
                DeleteObject(brush as _);
            }
            if !pen.is_null() {
                DeleteObject(pen as _);
            }
        }
        return;
    }
    unsafe {
        let previous_brush = SelectObject(hdc, brush as _);
        let previous = SelectObject(hdc, pen as _);
        let _ =
            windows_sys::Win32::Graphics::Gdi::Polygon(hdc, points.as_ptr(), points.len() as i32);
        SelectObject(hdc, previous);
        SelectObject(hdc, previous_brush);
        DeleteObject(brush as _);
        DeleteObject(pen as _);
    }
}

unsafe fn qicut_draw_inspector_button(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    label: &str,
    label_color: COLORREF,
) {
    unsafe {
        qicut_fill_rect(hdc, rect, QICUT_PANEL);
        qicut_fill_rect(
            hdc,
            RECT {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.top + 1,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: rect.left,
                top: rect.bottom - 1,
                right: rect.right,
                bottom: rect.bottom,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: rect.left,
                top: rect.top,
                right: rect.left + 1,
                bottom: rect.bottom,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: rect.right - 1,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            },
            QICUT_BORDER,
        );
        qicut_draw_text(hdc, rect.left + 6, rect.top + 2, label, label_color);
    }
}

fn qicut_effect_inspector_label(
    effect: &QiCutEffect,
    rgb_curve_channel: super::qicut_editor::QiCutRgbCurveChannel,
    color_match_offset_mode: bool,
    hue_curve_channel: super::qicut_editor::QiCutHueCurveChannel,
    chroma_key_parameter: super::qicut_editor::QiCutChromaKeyParameter,
) -> String {
    match effect {
        QiCutEffect::Brightness { value } => format!("Brightness {value:+.2}"),
        QiCutEffect::Contrast { value } => format!("Contrast {value:.2}"),
        QiCutEffect::Saturation { value } => format!("Saturation {value:.2}"),
        QiCutEffect::Gamma { value } => format!("Gamma {value:.2}"),
        QiCutEffect::Hue { degrees } => format!("Hue {degrees:.0}°"),
        QiCutEffect::BoxBlur { radius_px } => format!("Blur {radius_px:.0}px"),
        QiCutEffect::GaussianBlur { sigma_px } => format!("Gaussian blur {sigma_px:.0}px"),
        QiCutEffect::CssGlow { sigma_px } => format!("OpenFilm glow {sigma_px:.0}px"),
        QiCutEffect::CssDropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            spread_px,
            color,
            ..
        } => format!(
            "Drop shadow {offset_x_px:.0},{offset_y_px:.0} blur {sigma_px:.0}px spread {spread_px:.0}px #{color}"
        ),
        QiCutEffect::FilterBrightness { factor } => format!("CSS brightness {factor:.2}"),
        QiCutEffect::FilterContrast { factor } => format!("CSS contrast {factor:.2}"),
        QiCutEffect::FilterSaturation { factor } => format!("CSS saturation {factor:.2}"),
        QiCutEffect::FilterGrayscale { amount } => format!("CSS grayscale {amount:.2}"),
        QiCutEffect::FilterSepia { amount } => format!("CSS sepia {amount:.2}"),
        QiCutEffect::FilterInvert { amount } => format!("CSS invert {amount:.2}"),
        QiCutEffect::OpenFilmFilter {
            filter_id, amount, ..
        } => format!(
            "OpenFilm · {} · {:.0}%",
            filter_id.rsplit('/').next().unwrap_or(filter_id),
            amount * 100.0
        ),
        QiCutEffect::ChromaKey {
            color,
            similarity,
            blend,
            algorithm,
            edge,
            shrink,
            despill,
        } => {
            let value = match chroma_key_parameter {
                super::qicut_editor::QiCutChromaKeyParameter::Algorithm => match algorithm {
                    qicut_project::QiCutChromaKeyAlgorithm::FfmpegYuv => "FFmpeg YUV".to_owned(),
                    qicut_project::QiCutChromaKeyAlgorithm::OpenFilmRgb => {
                        "OpenFilm RGB".to_owned()
                    }
                },
                super::qicut_editor::QiCutChromaKeyParameter::Similarity => {
                    format!("{similarity:.3}")
                }
                super::qicut_editor::QiCutChromaKeyParameter::Blend => format!("{blend:.3}"),
                super::qicut_editor::QiCutChromaKeyParameter::Edge
                    if *algorithm == qicut_project::QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                {
                    format!("{edge:.3}")
                }
                super::qicut_editor::QiCutChromaKeyParameter::Shrink
                    if *algorithm == qicut_project::QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                {
                    format!("{shrink:+.3}")
                }
                super::qicut_editor::QiCutChromaKeyParameter::Despill
                    if *algorithm == qicut_project::QiCutChromaKeyAlgorithm::OpenFilmRgb =>
                {
                    format!("{despill:.3}")
                }
                _ => "n/a".to_owned(),
            };
            format!("{} {value} · #{color}", chroma_key_parameter.qicut_label())
        }
        QiCutEffect::VideoCutout {
            model,
            edge,
            shrink,
            temporal_stability,
        } => {
            let (label, value) = match chroma_key_parameter {
                super::qicut_editor::QiCutChromaKeyParameter::Model => (
                    "Model",
                    match model {
                        qicut_project::QiCutVideoCutoutModel::PersonFast => "Fast person",
                        qicut_project::QiCutVideoCutoutModel::Portrait => "Portrait",
                        qicut_project::QiCutVideoCutoutModel::Subject => "Subject",
                        qicut_project::QiCutVideoCutoutModel::VitMatte => "Refine",
                    }
                    .to_owned(),
                ),
                super::qicut_editor::QiCutChromaKeyParameter::Edge => {
                    ("Edge", format!("{edge:.2}"))
                }
                super::qicut_editor::QiCutChromaKeyParameter::Shrink => {
                    ("Shrink", format!("{shrink:+.2}"))
                }
                super::qicut_editor::QiCutChromaKeyParameter::TemporalStability => {
                    ("Temporal", format!("{temporal_stability:.2}"))
                }
                _ => ("Edge", format!("{edge:.2}")),
            };
            format!("AI cutout · {label} {value}")
        }
        QiCutEffect::FaceRetouch {
            smooth,
            light,
            warm,
            rosy,
            detail,
            even,
            blemish,
            highlights,
            dark_circles,
            eye_bright,
            teeth,
            slim,
            jaw,
            chin,
            eyes,
            nose,
            lip,
            blush,
            shadow,
            quality,
            protect_glasses,
            lip_color: _,
            blush_color: _,
            shadow_color: _,
            texture_retention,
        } => {
            let (label, value) = match chroma_key_parameter {
                super::qicut_editor::QiCutChromaKeyParameter::FaceLight => ("Light", *light),
                super::qicut_editor::QiCutChromaKeyParameter::FaceWarm => ("Warm", *warm),
                super::qicut_editor::QiCutChromaKeyParameter::FaceRosy => ("Rosy", *rosy),
                super::qicut_editor::QiCutChromaKeyParameter::FaceDetail => ("Detail", *detail),
                super::qicut_editor::QiCutChromaKeyParameter::FaceEven => ("Even", *even),
                super::qicut_editor::QiCutChromaKeyParameter::FaceBlemish => ("Blemish", *blemish),
                super::qicut_editor::QiCutChromaKeyParameter::FaceHighlights => {
                    ("Highlights", *highlights)
                }
                super::qicut_editor::QiCutChromaKeyParameter::FaceDarkCircles => {
                    ("Dark circles", *dark_circles)
                }
                super::qicut_editor::QiCutChromaKeyParameter::FaceEyeBright => {
                    ("Eye bright", *eye_bright)
                }
                super::qicut_editor::QiCutChromaKeyParameter::FaceTeeth => ("Teeth", *teeth),
                super::qicut_editor::QiCutChromaKeyParameter::FaceSlim => ("Slim", *slim),
                super::qicut_editor::QiCutChromaKeyParameter::FaceJaw => ("Jaw", *jaw),
                super::qicut_editor::QiCutChromaKeyParameter::FaceChin => ("Chin", *chin),
                super::qicut_editor::QiCutChromaKeyParameter::FaceEyes => ("Eyes", *eyes),
                super::qicut_editor::QiCutChromaKeyParameter::FaceNose => ("Nose", *nose),
                super::qicut_editor::QiCutChromaKeyParameter::FaceLip => ("Lip", *lip),
                super::qicut_editor::QiCutChromaKeyParameter::FaceBlush => ("Blush", *blush),
                super::qicut_editor::QiCutChromaKeyParameter::FaceShadow => ("Shadow", *shadow),
                super::qicut_editor::QiCutChromaKeyParameter::FaceQuality => ("Quality", *quality),
                super::qicut_editor::QiCutChromaKeyParameter::FaceProtectGlasses => {
                    ("Protect glasses", *protect_glasses)
                }
                super::qicut_editor::QiCutChromaKeyParameter::FaceTexture => {
                    ("Texture", *texture_retention)
                }
                _ => ("Smooth", *smooth),
            };
            format!("AI face · {label} {value:+.2}")
        }
        QiCutEffect::VideoStabilization {} => "Motion stabilization".to_owned(),
        QiCutEffect::RgbCurves {
            master,
            red,
            green,
            blue,
        } => {
            let points = match rgb_curve_channel {
                super::qicut_editor::QiCutRgbCurveChannel::Master => master,
                super::qicut_editor::QiCutRgbCurveChannel::Red => red,
                super::qicut_editor::QiCutRgbCurveChannel::Green => green,
                super::qicut_editor::QiCutRgbCurveChannel::Blue => blue,
            };
            let point = points
                .iter()
                .min_by(|left, right| (left[0] - 0.5).abs().total_cmp(&(right[0] - 0.5).abs()))
                .map_or(0.5, |point| point[1]);
            format!(
                "RGB curve · {} mid {point:.2}",
                rgb_curve_channel.qicut_label()
            )
        }
        QiCutEffect::HueCurves { curves } => {
            let points = match hue_curve_channel {
                super::qicut_editor::QiCutHueCurveChannel::HueHue => &curves.hue_hue,
                super::qicut_editor::QiCutHueCurveChannel::HueSat => &curves.hue_sat,
                super::qicut_editor::QiCutHueCurveChannel::HueLum => &curves.hue_lum,
                super::qicut_editor::QiCutHueCurveChannel::LumSat => &curves.lum_sat,
                super::qicut_editor::QiCutHueCurveChannel::SatSat => &curves.sat_sat,
                super::qicut_editor::QiCutHueCurveChannel::LumLum => &curves.lum_lum,
                super::qicut_editor::QiCutHueCurveChannel::SatLum => &curves.sat_lum,
                super::qicut_editor::QiCutHueCurveChannel::HueFx => &curves.hue_fx,
            };
            let point = points
                .iter()
                .min_by(|left, right| (left[0] - 0.5).abs().total_cmp(&(right[0] - 0.5).abs()))
                .map_or(0.0, |point| point[1]);
            format!(
                "Hue curve · {} mid {point:.2}",
                hue_curve_channel.qicut_label()
            )
        }
        QiCutEffect::ColorMatch {
            reference_clip_id,
            reference_asset_id,
            slope,
            offset,
        } => {
            let channel_index = match rgb_curve_channel {
                super::qicut_editor::QiCutRgbCurveChannel::Master => None,
                super::qicut_editor::QiCutRgbCurveChannel::Red => Some(0),
                super::qicut_editor::QiCutRgbCurveChannel::Green => Some(1),
                super::qicut_editor::QiCutRgbCurveChannel::Blue => Some(2),
            };
            let values = if color_match_offset_mode {
                offset
            } else {
                slope
            };
            let value = channel_index.map_or_else(
                || values.iter().sum::<f64>() / values.len() as f64,
                |index| values[index],
            );
            let parameter = if color_match_offset_mode {
                "offset"
            } else {
                "slope"
            };
            let formatted_value = if color_match_offset_mode {
                format!("{value:+.2}")
            } else {
                format!("{value:.2}")
            };
            let reference = reference_clip_id
                .as_deref()
                .map(|id| format!("clip {id}"))
                .or_else(|| {
                    reference_asset_id
                        .as_deref()
                        .map(|id| format!("image {id}"))
                })
                .unwrap_or_else(|| "reference missing".to_owned());
            format!(
                "Match {} {parameter} {formatted_value} · {reference}",
                match rgb_curve_channel {
                    super::qicut_editor::QiCutRgbCurveChannel::Master => "M",
                    super::qicut_editor::QiCutRgbCurveChannel::Red => "R",
                    super::qicut_editor::QiCutRgbCurveChannel::Green => "G",
                    super::qicut_editor::QiCutRgbCurveChannel::Blue => "B",
                }
            )
        }
        QiCutEffect::Lut3d { lut_id } => format!("3D LUT {lut_id}"),
        QiCutEffect::ColorInputTransform { lut_id } => {
            format!("Input transform {lut_id}")
        }
        QiCutEffect::ColorOutputTransform { lut_id } => {
            format!("Output transform {lut_id}")
        }
    }
}

unsafe fn qicut_draw_inspector_slider(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    (left, right): (i32, i32),
    y: i32,
    label: &str,
    value: f64,
    range: (f64, f64),
    display: &str,
) {
    let start = left + 100;
    let end = (right - 74).max(start + 8);
    let fraction = ((value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
    let knob = start + ((end - start) as f64 * fraction).round() as i32;
    let value_box = RECT {
        left: right - 66,
        top: y - 3,
        right: right - 10,
        bottom: y + 19,
    };
    unsafe {
        qicut_draw_text(hdc, left + 16, y, label, QICUT_TEXT_MUTED);
        if !super::qicut_d2d::qicut_d2d_draw_slider(
            hdc,
            start,
            end,
            y + 9,
            knob,
            QICUT_BORDER,
            QICUT_ACCENT,
            QICUT_TEXT,
            QICUT_CANVAS,
        ) {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: start,
                    top: y + 7,
                    right: end,
                    bottom: y + 11,
                },
                QICUT_BORDER,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: start,
                    top: y + 7,
                    right: knob,
                    bottom: y + 11,
                },
                QICUT_ACCENT,
            );
            let brush = CreateSolidBrush(QICUT_TEXT);
            if !brush.is_null() {
                let previous = SelectObject(hdc, brush.cast());
                RoundRect(hdc, knob - 5, y + 4, knob + 6, y + 15, 11, 11);
                SelectObject(hdc, previous);
                DeleteObject(brush.cast());
            }
        }
        if !super::qicut_d2d::qicut_d2d_fill_stroke_rounded_rect(
            hdc,
            value_box,
            QICUT_CANVAS,
            1.0,
            QICUT_BORDER,
            0.85,
            4.0,
            1.0,
        ) {
            qicut_fill_rect(hdc, value_box, QICUT_CANVAS);
        }
        if !super::qicut_d2d::qicut_d2d_draw_text(
            hdc,
            RECT {
                left: value_box.left + 4,
                top: value_box.top,
                right: value_box.right - 6,
                bottom: value_box.bottom,
            },
            display,
            QICUT_TEXT,
            super::qicut_d2d::QiCutD2DTextStyle::Mono,
            super::qicut_d2d::QiCutD2DTextAlign::Right,
        ) {
            qicut_draw_text(hdc, right - 62, y, display, QICUT_TEXT);
        }
    }
}

unsafe fn qicut_draw_inspector_step_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    y: i32,
    label: &str,
) {
    let minus_left = right - 56;
    let plus_left = right - 30;
    unsafe {
        qicut_draw_text(hdc, left + 16, y, label, QICUT_TEXT);
        for (button_left, symbol) in [(minus_left, "-"), (plus_left, "+")] {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: button_left,
                    top: y - 4,
                    right: button_left + 22,
                    bottom: y + 14,
                },
                QICUT_PANEL,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: button_left,
                    top: y - 4,
                    right: button_left + 22,
                    bottom: y - 3,
                },
                QICUT_BORDER,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: button_left,
                    top: y + 13,
                    right: button_left + 22,
                    bottom: y + 14,
                },
                QICUT_BORDER,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: button_left,
                    top: y - 4,
                    right: button_left + 1,
                    bottom: y + 14,
                },
                QICUT_BORDER,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: button_left + 21,
                    top: y - 4,
                    right: button_left + 22,
                    bottom: y + 14,
                },
                QICUT_BORDER,
            );
            qicut_draw_text(hdc, button_left + 8, y - 1, symbol, QICUT_ACCENT);
        }
    }
}

unsafe fn qicut_draw_speed_preset_buttons(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    current_rate: QiCutRational,
) {
    let presets = [
        (
            "0.5×",
            QiCutRational {
                numerator: 1,
                denominator: 2,
            },
        ),
        ("1×", QiCutRational::ONE),
        (
            "2×",
            QiCutRational {
                numerator: 2,
                denominator: 1,
            },
        ),
        (
            "4×",
            QiCutRational {
                numerator: 4,
                denominator: 1,
            },
        ),
    ];
    for (index, (label, rate)) in presets.into_iter().enumerate() {
        let bounds = super::qicut_workspace_layout::qicut_speed_preset_bounds(left, right, index);
        let selected = u64::from(rate.numerator) * u64::from(current_rate.denominator)
            == u64::from(current_rate.numerator) * u64::from(rate.denominator);
        unsafe {
            if selected {
                qicut_fill_rect(hdc, bounds, QICUT_ACCENT);
                qicut_draw_text(hdc, bounds.left + 6, bounds.top + 2, label, QICUT_TEXT);
            } else {
                qicut_draw_inspector_button(hdc, bounds, label, QICUT_TEXT);
            }
        }
    }
}

unsafe fn qicut_draw_inspector_toggle_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    y: i32,
    label: &str,
    enabled: bool,
) {
    let button_left = right - 52;
    unsafe {
        qicut_draw_text(hdc, left + 16, y, label, QICUT_TEXT);
        qicut_fill_rect(
            hdc,
            RECT {
                left: button_left,
                top: y - 4,
                right: button_left + 44,
                bottom: y + 14,
            },
            QICUT_PANEL,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: button_left,
                top: y - 4,
                right: button_left + 44,
                bottom: y - 3,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: button_left,
                top: y + 13,
                right: button_left + 44,
                bottom: y + 14,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: button_left,
                top: y - 4,
                right: button_left + 1,
                bottom: y + 14,
            },
            QICUT_BORDER,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: button_left + 43,
                top: y - 4,
                right: button_left + 44,
                bottom: y + 14,
            },
            QICUT_BORDER,
        );
        qicut_draw_text(
            hdc,
            button_left + 11,
            y - 1,
            if enabled { "On" } else { "Off" },
            if enabled {
                QICUT_ACCENT
            } else {
                QICUT_TEXT_MUTED
            },
        );
    }
}

unsafe fn qicut_draw_inspector_switch(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    y: i32,
    label: &str,
    enabled: bool,
) {
    let switch = RECT {
        left: right - 50,
        top: y - 8,
        right: right - 18,
        bottom: y + 10,
    };
    unsafe {
        qicut_draw_text(hdc, left + 16, y - 2, label, QICUT_TEXT_MUTED);
        if super::qicut_d2d::qicut_d2d_draw_switch(
            hdc,
            switch,
            enabled,
            QICUT_ACCENT,
            QICUT_CANVAS,
            QICUT_BORDER,
            QICUT_TEXT,
        ) {
            return;
        }
    }
    let background = unsafe { CreateSolidBrush(if enabled { QICUT_ACCENT } else { QICUT_BORDER }) };
    let knob = unsafe { CreateSolidBrush(QICUT_TEXT) };
    unsafe {
        if !background.is_null() {
            let previous = SelectObject(hdc, background.cast());
            RoundRect(
                hdc,
                switch.left,
                switch.top,
                switch.right,
                switch.bottom,
                18,
                18,
            );
            if !previous.is_null() && previous as isize != -1 {
                SelectObject(hdc, previous);
            }
            DeleteObject(background.cast());
        }
        if !knob.is_null() {
            let knob_x = if enabled {
                switch.right - 10
            } else {
                switch.left + 10
            };
            let previous = SelectObject(hdc, knob.cast());
            Ellipse(hdc, knob_x - 6, y - 6, knob_x + 6, y + 6);
            if !previous.is_null() && previous as isize != -1 {
                SelectObject(hdc, previous);
            }
            DeleteObject(knob.cast());
        }
    }
}

unsafe fn qicut_draw_timeline(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    track_left: i32,
    right: i32,
    top: i32,
    bottom: i32,
) {
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top,
                right,
                bottom,
            },
            QICUT_PANEL,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top,
                right,
                bottom: top + 1,
            },
            QICUT_BORDER,
        );
        let Some(sequence) = qicut_selected_sequence(state) else {
            qicut_draw_text(hdc, 18, top + 24, "TIMELINE", QICUT_TEXT);
            qicut_draw_text(
                hdc,
                18,
                top + 58,
                "Open a project to edit a sequence.",
                QICUT_TEXT_MUTED,
            );
            return;
        };
        let has_range = state
            .timeline_range
            .as_ref()
            .is_some_and(|(range_sequence_id, _)| range_sequence_id == &sequence.id);
        let height_override = state
            .timeline_track_resize
            .as_ref()
            .map(|drag| (drag.track_id.as_str(), drag.current_height_px));
        let visible_rows = super::qicut_timeline::qicut_visible_track_rows_for_state(
            sequence,
            state.timeline_track_scroll,
            state,
            height_override,
        );
        let track_area_top = top + super::qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
        let sequence_name = sequence.name.chars().take(16).collect::<String>();
        let track_summary = if visible_rows.len() < sequence.tracks.len() {
            match (visible_rows.first(), visible_rows.last()) {
                (Some(first), Some(last)) => format!(
                    "tracks {}–{}/{} · wheel",
                    first.track_index + 1,
                    last.track_index + 1,
                    sequence.tracks.len()
                ),
                _ => format!("0/{} tracks visible · wheel", sequence.tracks.len()),
            }
        } else {
            format!("{} tracks", sequence.tracks.len())
        };
        if right < 1000 {
            let compact_summary = if visible_rows.len() < sequence.tracks.len() {
                format!("{sequence_name} · {track_summary}")
            } else {
                sequence_name.clone()
            };
            let compact_left = track_left + 12;
            let right_reserve = if has_range { 370 } else { 190 };
            let compact_characters =
                ((right - compact_left - right_reserve).max(0) / 7).max(3) as usize;
            qicut_draw_text(
                hdc,
                compact_left,
                top + 15,
                &qicut_canvas_truncate(&compact_summary, compact_characters),
                QICUT_TEXT,
            );
        }
        if has_range {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 630,
                    top: top + 10,
                    right: 684,
                    bottom: top + 38,
                },
                QICUT_PANEL_ALT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 688,
                    top: top + 10,
                    right: 752,
                    bottom: top + 38,
                },
                QICUT_PANEL_ALT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 755,
                    top: top + 10,
                    right: 817,
                    bottom: top + 38,
                },
                QICUT_PANEL_ALT,
            );
            qicut_draw_text(hdc, 641, top + 17, "PLAY", QICUT_ACCENT);
            qicut_draw_text(hdc, 693, top + 17, "EXPORT", QICUT_TEXT_MUTED);
            qicut_draw_text(hdc, 763, top + 17, "CLEAR", QICUT_TEXT_MUTED);
        }
        if let Some((_, range)) = state
            .timeline_range
            .as_ref()
            .filter(|(range_sequence_id, _)| range_sequence_id == &sequence.id)
        {
            qicut_draw_text(
                hdc,
                830,
                top + 15,
                &format!(
                    "RANGE {:.1}-{:.1}s",
                    range.start_us as f64 / 1_000_000.0,
                    range.end_us as f64 / 1_000_000.0
                ),
                QICUT_ACCENT,
            );
        }
        if right >= 1000 {
            let summary_duration_us =
                super::qicut_timeline::qicut_timeline_display_duration_us(sequence);
            let summary_duration = qicut_format_duration(summary_duration_us);
            let summary = format!(
                "{}  ·  {}  ·  {summary_duration}",
                sequence_name, track_summary
            );
            let summary_width = summary.chars().count() as i32 * 7;
            let summary_left_bound = if has_range { 830 } else { track_left + 60 };
            let summary_right_bound = super::qicut_workspace_layout::QiCutZoomBar::new(right, top)
                .map_or(right - 12, |bar| bar.left - 12);
            let summary_center = (summary_left_bound + summary_right_bound).saturating_div(2);
            let summary_left = (summary_center - summary_width / 2).clamp(
                summary_left_bound,
                (summary_right_bound - summary_width).max(summary_left_bound),
            );
            qicut_draw_text(hdc, summary_left, top + 15, &summary, QICUT_TEXT_MUTED);
        }
        let duration_us = super::qicut_timeline::qicut_timeline_display_duration_us(sequence);
        let timeline_width = (right - track_left - 12).max(1) as f64;
        let (view_start_us, view_duration_us) = super::qicut_timeline::qicut_timeline_view_range(
            duration_us,
            state.timeline_zoom,
            state.timeline_scroll_us,
        );
        let view_end_us = view_start_us.saturating_add(view_duration_us);
        let zoom_label = format!(
            "{:.1}×  {:.1}–{:.1}s",
            state.timeline_zoom.max(1.0),
            view_start_us as f64 / 1_000_000.0,
            view_end_us as f64 / 1_000_000.0
        );
        if let Some(bar) = super::qicut_workspace_layout::QiCutZoomBar::new(right, top) {
            for (offset, width, label) in [(0, 24, "−"), (144, 24, "+"), (172, 32, "Fit")] {
                qicut_draw_inspector_button(hdc, bar.button(offset, width), label, QICUT_TEXT);
            }
            let knob = bar.knob(state.timeline_zoom);
            let rail = RECT {
                left: bar.left + 34,
                right: bar.left + 134,
                top: bar.top + 12,
                bottom: bar.top + 16,
            };
            qicut_fill_rect(hdc, rail, QICUT_BORDER);
            qicut_fill_rect(
                hdc,
                RECT {
                    right: knob,
                    ..rail
                },
                QICUT_ACCENT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: knob - 3,
                    right: knob + 4,
                    top: bar.top + 8,
                    bottom: bar.top + 20,
                },
                QICUT_TEXT,
            );
            if right >= 1520 && !has_range {
                qicut_draw_text(hdc, bar.left - 166, top + 15, &zoom_label, QICUT_TEXT_MUTED);
            }
        } else if !has_range {
            qicut_draw_text(
                hdc,
                (right - 168).max(track_left + 180),
                top + 15,
                &zoom_label,
                QICUT_ACCENT,
            );
        }
        qicut_draw_time_ruler(
            hdc,
            track_left,
            timeline_width,
            top,
            view_start_us,
            view_duration_us,
        );
        let track_badges = super::qicut_timeline::qicut_timeline_track_badges(sequence);
        for row in &visible_rows {
            let Some(track) = sequence.tracks.get(row.track_index) else {
                continue;
            };
            let track_badge = track_badges.get(row.track_index).and_then(Option::as_deref);
            qicut_draw_track_row(
                hdc,
                track,
                track_badge,
                state,
                QiCutTimelineRowLayout {
                    left: track_left,
                    right,
                    y: track_area_top + row.y_offset,
                    base_height_px: row.base_height_px,
                    height_px: row.visible_height_px,
                    timeline_width,
                    view_start_us,
                    view_duration_us,
                },
            );
        }
        qicut_draw_timeline_transitions(
            hdc,
            state,
            sequence,
            &visible_rows,
            QiCutTimelineViewport {
                left: track_left,
                top,
                width: timeline_width,
                view_start_us,
                view_duration_us,
            },
        );
        if let Some(drop_preview) = state
            .timeline_asset_drop
            .as_ref()
            .filter(|drop| drop.dragged && drop.sequence_id == sequence.id)
            .and_then(|drop| drop.preview.as_ref())
            && let Some(row) = visible_rows.iter().find(|row| {
                sequence
                    .tracks
                    .get(row.track_index)
                    .is_some_and(|track| track.id == drop_preview.track_id)
            })
        {
            let left = track_left
                + ((drop_preview.start_us.saturating_sub(view_start_us) as f64
                    / view_duration_us as f64)
                    * timeline_width)
                    .round() as i32;
            let width_px = ((drop_preview.duration_us as f64 / view_duration_us as f64)
                * timeline_width)
                .round()
                .clamp(4.0, timeline_width.max(4.0)) as i32;
            let content_right = (right - 8).max(track_left + 1);
            let ghost_left = left.clamp(track_left, content_right - 1);
            let ghost_right = ghost_left.saturating_add(width_px).min(content_right);
            let ghost_top = track_area_top + row.y_offset + 3;
            let ghost_bottom =
                (track_area_top + row.y_offset + row.visible_height_px - 3).max(ghost_top + 4);
            if ghost_right > ghost_left {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: ghost_left,
                        top: ghost_top,
                        right: ghost_right,
                        bottom: ghost_top + 2,
                    },
                    QICUT_ACCENT,
                );
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: ghost_left,
                        top: ghost_bottom - 2,
                        right: ghost_right,
                        bottom: ghost_bottom,
                    },
                    QICUT_ACCENT,
                );
                for edge_x in [ghost_left, ghost_right - 2] {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: edge_x,
                            top: ghost_top,
                            right: edge_x + 2,
                            bottom: ghost_bottom,
                        },
                        QICUT_ACCENT,
                    );
                }
            }
        }
        if let Some(drag) = state.timeline_drag.as_ref().filter(|drag| {
            drag.preview_track_id
                .as_deref()
                .is_some_and(|track_id| track_id != drag.source_track_id)
        }) && let Some(destination_track_id) = drag.preview_track_id.as_deref()
            && let Some(row) = visible_rows.iter().find(|row| {
                sequence
                    .tracks
                    .get(row.track_index)
                    .is_some_and(|track| track.id == destination_track_id)
            })
        {
            for target in &drag.move_targets {
                let Some(clip) = sequence
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == target.clip_id)
                else {
                    continue;
                };
                let (Some(clip_start_us), Some(clip_duration_us)) = (
                    qicut_editor::qicut_timeline_preview_start(state, &clip.id),
                    clip.timeline_duration_us(),
                ) else {
                    continue;
                };
                let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
                if clip_end_us > view_start_us && clip_start_us < view_end_us {
                    let visible_start_us = clip_start_us.max(view_start_us);
                    let visible_end_us = clip_end_us.min(view_end_us);
                    let ghost_left = (track_left
                        + ((visible_start_us - view_start_us) as f64 / view_duration_us as f64
                            * timeline_width) as i32)
                        .max(track_left);
                    let content_right = (right - 8).max(track_left + 1);
                    let ghost_right = (track_left
                        + ((visible_end_us - view_start_us) as f64 / view_duration_us as f64
                            * timeline_width) as i32)
                        .max(ghost_left + 4)
                        .min(content_right);
                    let ghost_top = track_area_top + row.y_offset + 3;
                    let ghost_bottom = (ghost_top + row.visible_height_px - 6).max(ghost_top + 4);
                    if ghost_right > ghost_left {
                        qicut_fill_rect(
                            hdc,
                            RECT {
                                left: ghost_left,
                                top: ghost_top,
                                right: ghost_right,
                                bottom: ghost_top + 2,
                            },
                            QICUT_ACCENT,
                        );
                        qicut_fill_rect(
                            hdc,
                            RECT {
                                left: ghost_left,
                                top: ghost_bottom - 2,
                                right: ghost_right,
                                bottom: ghost_bottom,
                            },
                            QICUT_ACCENT,
                        );
                        for edge_x in [ghost_left, ghost_right - 2] {
                            qicut_fill_rect(
                                hdc,
                                RECT {
                                    left: edge_x,
                                    top: ghost_top,
                                    right: edge_x + 2,
                                    bottom: ghost_bottom,
                                },
                                QICUT_ACCENT,
                            );
                        }
                    }
                }
            }
        }
        if let Some(drag) = state
            .timeline_drag
            .as_ref()
            .filter(|drag| !drag.preview_move_tracks.is_empty())
        {
            let mut painted_new_tracks = std::collections::HashSet::new();
            let mut previews = drag.preview_move_tracks.values().collect::<Vec<_>>();
            previews
                .sort_by_key(|preview| (preview.destination_track_index, preview.clip_id.as_str()));
            for preview in previews {
                let Some(clip) = sequence
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|clip| clip.id == preview.clip_id)
                else {
                    continue;
                };
                let (Some(clip_start_us), Some(clip_duration_us)) = (
                    qicut_editor::qicut_timeline_preview_start(state, &clip.id),
                    clip.timeline_duration_us(),
                ) else {
                    continue;
                };
                if preview.creates_track {
                    if !painted_new_tracks.insert(preview.destination_track_id.as_str()) {
                        continue;
                    }
                    let Some(source_row) = visible_rows.iter().find(|row| {
                        sequence
                            .tracks
                            .get(row.track_index)
                            .is_some_and(|track| track.id == preview.source_track_id)
                    }) else {
                        continue;
                    };
                    let band_height: i32 = 12;
                    let lane_offset = preview
                        .destination_track_index
                        .saturating_sub(source_row.track_index.saturating_add(1));
                    let source_row_top = track_area_top + source_row.y_offset;
                    let lane_offset_px = i32::try_from(lane_offset).unwrap_or(i32::MAX);
                    let band_top = (source_row_top + source_row.visible_height_px
                        - band_height.saturating_mul(lane_offset_px.saturating_add(1)))
                    .max(source_row_top + 2);
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: 8,
                            top: band_top,
                            right,
                            bottom: band_top + band_height,
                        },
                        QICUT_PANEL,
                    );
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: 8,
                            top: band_top,
                            right,
                            bottom: band_top + 1,
                        },
                        QICUT_ACCENT,
                    );
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: 8,
                            top: band_top + band_height - 1,
                            right,
                            bottom: band_top + band_height,
                        },
                        QICUT_ACCENT,
                    );
                    qicut_draw_text(hdc, 52, band_top + 1, "NEW QiCut TRACK", QICUT_ACCENT);
                    qicut_draw_timeline_move_preview_outline(
                        hdc,
                        clip_start_us,
                        clip_duration_us,
                        QiCutTimelineRowLayout {
                            left: track_left,
                            right,
                            y: band_top + 1,
                            base_height_px: band_height - 2,
                            height_px: band_height - 2,
                            timeline_width,
                            view_start_us,
                            view_duration_us,
                        },
                    );
                } else if let Some(destination_row) = visible_rows.iter().find(|row| {
                    sequence
                        .tracks
                        .get(row.track_index)
                        .is_some_and(|track| track.id == preview.destination_track_id)
                }) {
                    qicut_draw_timeline_move_preview_outline(
                        hdc,
                        clip_start_us,
                        clip_duration_us,
                        QiCutTimelineRowLayout {
                            left: track_left,
                            right,
                            y: track_area_top + destination_row.y_offset + 3,
                            base_height_px: destination_row.visible_height_px - 6,
                            height_px: destination_row.visible_height_px - 6,
                            timeline_width,
                            view_start_us,
                            view_duration_us,
                        },
                    );
                }
            }
        }
        let track_reorder_marker_y = state
            .timeline_track_reorder
            .as_ref()
            .filter(|reorder| reorder.sequence_id == sequence.id && reorder.dragged)
            .and_then(|reorder| reorder.insertion_index)
            .and_then(|insertion_index| {
                visible_rows
                    .iter()
                    .find(|row| row.track_index == insertion_index)
                    .map(|row| track_area_top + row.y_offset)
                    .or_else(|| {
                        visible_rows
                            .iter()
                            .rev()
                            .find(|row| row.track_index.saturating_add(1) == insertion_index)
                            .map(|row| track_area_top + row.y_offset + row.visible_height_px)
                    })
            });
        if let Some(marker_y) = track_reorder_marker_y {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 8,
                    top: marker_y.saturating_sub(1),
                    right,
                    bottom: marker_y.saturating_add(2),
                },
                QICUT_ACCENT,
            );
        }
        if let Some(marquee) = state.timeline_marquee.as_ref() {
            let left = marquee.start_x.min(marquee.current_x);
            let right = marquee.start_x.max(marquee.current_x).max(left + 1);
            let top = marquee.start_y.min(marquee.current_y);
            let bottom = marquee.start_y.max(marquee.current_y).max(top + 1);
            let edge = 1;
            qicut_fill_rect(
                hdc,
                RECT {
                    left,
                    top,
                    right,
                    bottom: top + edge,
                },
                QICUT_ACCENT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left,
                    top: bottom - edge,
                    right,
                    bottom,
                },
                QICUT_ACCENT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left,
                    top,
                    right: left + edge,
                    bottom,
                },
                QICUT_ACCENT,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: right - edge,
                    top,
                    right,
                    bottom,
                },
                QICUT_ACCENT,
            );
        }
        let marked_range = state
            .timeline_range
            .as_ref()
            .filter(|(range_sequence_id, _)| range_sequence_id == &sequence.id)
            .map(|(_, range)| (range.start_us, range.end_us));
        let draft_range = state
            .timeline_range_drag
            .as_ref()
            .filter(|drag| drag.sequence_id == sequence.id && drag.dragged)
            .map(|drag| {
                (
                    drag.anchor_us.min(drag.current_us),
                    drag.anchor_us.max(drag.current_us),
                )
            });
        if let Some((range_start_us, range_end_us)) = draft_range.or(marked_range)
            && range_start_us < view_end_us
            && range_end_us > view_start_us
        {
            let range_left = track_left
                + ((range_start_us
                    .max(view_start_us)
                    .saturating_sub(view_start_us) as f64
                    / view_duration_us as f64)
                    * timeline_width) as i32;
            let range_right = track_left
                + ((range_end_us.min(view_end_us).saturating_sub(view_start_us) as f64
                    / view_duration_us as f64)
                    * timeline_width) as i32;
            let range_right = range_right.max(range_left + 2);
            let range_bottom = bottom - super::qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: range_left,
                    top: top + 69,
                    right: range_right,
                    bottom: top + 71,
                },
                0x00614EFF,
            );
            for edge_x in [range_left, range_right - 2] {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: edge_x,
                        top: top + 69,
                        right: edge_x + 2,
                        bottom: range_bottom,
                    },
                    QICUT_ACCENT,
                );
            }
            qicut_fill_rect(
                hdc,
                RECT {
                    left: range_left,
                    top: range_bottom - 2,
                    right: range_right,
                    bottom: range_bottom,
                },
                QICUT_ACCENT,
            );
        }
        if (state.timeline_drag.is_some()
            || state
                .timeline_asset_drop
                .as_ref()
                .is_some_and(|drop| drop.dragged))
            && let Some(snap_guide_us) = state.timeline_snap_guide_us
            && (view_start_us..=view_end_us).contains(&snap_guide_us)
        {
            let guide_x = track_left
                + ((snap_guide_us.saturating_sub(view_start_us) as f64 / view_duration_us as f64)
                    * timeline_width) as i32;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: guide_x,
                    top: top + 69,
                    right: guide_x + 1,
                    bottom: bottom - super::qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX,
                },
                QICUT_WAVEFORM,
            );
        }
        let marker_preview = state
            .timeline_marker_drag
            .as_ref()
            .filter(|drag| drag.sequence_id == sequence.id);
        for marker in &sequence.markers {
            let Some(marker_time_us) = qicut_timeline_marker_position_us(sequence, marker) else {
                continue;
            };
            let marker_time_us = marker_preview
                .filter(|drag| drag.marker_id == marker.id)
                .map_or(marker_time_us, |drag| drag.current_time_us);
            if !(view_start_us..=view_end_us).contains(&marker_time_us) {
                continue;
            }
            let marker_x = track_left
                + ((marker_time_us.saturating_sub(view_start_us) as f64 / view_duration_us as f64)
                    * timeline_width) as i32;
            let content_right = (right - 8).max(track_left + 1);
            if marker_x < track_left || marker_x >= content_right {
                continue;
            }
            let selected = state.selected_timeline_marker_id.as_deref() == Some(marker.id.as_str());
            let color = if selected {
                QICUT_TEXT
            } else {
                qicut_timeline_marker_color(marker.color)
            };
            qicut_fill_rect(
                hdc,
                RECT {
                    left: marker_x,
                    top: top + 72,
                    right: marker_x + if selected { 2 } else { 1 },
                    bottom: bottom - super::qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX,
                },
                color,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: marker_x - 3,
                    top: top + 65,
                    right: marker_x + 4,
                    bottom: top + 72,
                },
                color,
            );
            if selected {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: marker_x - 4,
                        top: top + 64,
                        right: marker_x + 5,
                        bottom: top + 65,
                    },
                    color,
                );
            }
        }
        if let Some(skim_time_us) = state.timeline_skim_preview_time_us
            && (view_start_us..=view_end_us).contains(&skim_time_us)
        {
            let skim_x = track_left
                + ((skim_time_us.saturating_sub(view_start_us) as f64 / view_duration_us as f64)
                    * timeline_width) as i32;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: skim_x,
                    top: top + 69,
                    right: skim_x + 1,
                    bottom: bottom - super::qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX,
                },
                QICUT_TEXT_MUTED,
            );
        }
        if (view_start_us..=view_end_us).contains(&state.playhead_us) {
            let playhead_x = track_left
                + ((state.playhead_us.saturating_sub(view_start_us) as f64
                    / view_duration_us as f64)
                    * timeline_width) as i32;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: playhead_x,
                    top: top + 69,
                    right: playhead_x + 2,
                    bottom: bottom - super::qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX,
                },
                0x00614EFF,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: playhead_x - 5,
                    top: top + 69,
                    right: playhead_x + 7,
                    bottom: top + 72,
                },
                0x00614EFF,
            );
        }
    }
}

fn qicut_timeline_marker_color(color: QiCutTimelineMarkerColor) -> COLORREF {
    match color {
        QiCutTimelineMarkerColor::Blue => 0x00FF_8D4C,
        QiCutTimelineMarkerColor::Green => 0x006F_BF3F,
        QiCutTimelineMarkerColor::Yellow => 0x0047_C5E8,
        QiCutTimelineMarkerColor::Orange => 0x003C_8AF0,
        QiCutTimelineMarkerColor::Red => 0x004D_48E5,
        QiCutTimelineMarkerColor::Purple => 0x00F0_7CA5,
    }
}

unsafe fn qicut_draw_time_ruler(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    width: f64,
    top: i32,
    start_us: u64,
    duration_us: u64,
) {
    const INTERVALS_US: [u64; 15] = [
        1_000_000,
        2_000_000,
        5_000_000,
        10_000_000,
        15_000_000,
        30_000_000,
        60_000_000,
        120_000_000,
        300_000_000,
        600_000_000,
        900_000_000,
        1_800_000_000,
        3_600_000_000,
        7_200_000_000,
        14_400_000_000,
    ];
    let interval_us = INTERVALS_US
        .into_iter()
        .find(|interval| *interval as f64 / duration_us as f64 * width >= 76.0)
        .unwrap_or(14_400_000_000);
    let mut tick_us = (start_us / interval_us) * interval_us;
    if tick_us < start_us {
        let Some(next_tick) = tick_us.checked_add(interval_us) else {
            return;
        };
        tick_us = next_tick;
    }
    let end_us = start_us.saturating_add(duration_us);
    let ruler_right = left + width.max(0.0).floor() as i32;
    while tick_us <= end_us {
        let x =
            left + ((tick_us.saturating_sub(start_us) as f64 / duration_us as f64) * width) as i32;
        if x > ruler_right {
            break;
        }
        let label = qicut_format_timecode(tick_us);
        let label_width = label.len() as i32 * 8;
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: x,
                    top: top + 67,
                    right: x + 1,
                    bottom: top + 76,
                },
                QICUT_BORDER,
            );
            if x + 4 + label_width <= ruler_right {
                let text_rect = RECT {
                    left: x + 4,
                    top: top + 49,
                    right: (x + 4 + label_width + 6).min(ruler_right),
                    bottom: top + 67,
                };
                if !super::qicut_d2d::qicut_d2d_draw_text(
                    hdc,
                    text_rect,
                    &label,
                    QICUT_TEXT_MUTED,
                    super::qicut_d2d::QiCutD2DTextStyle::Mono,
                    super::qicut_d2d::QiCutD2DTextAlign::Left,
                ) {
                    qicut_draw_text(hdc, x + 3, top + 50, &label, QICUT_TEXT_MUTED);
                }
            }
        }
        let Some(next_tick) = tick_us.checked_add(interval_us) else {
            break;
        };
        tick_us = next_tick;
    }
}

fn qicut_format_timecode(time_us: u64) -> String {
    let total_seconds = time_us / 1_000_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn qicut_format_duration(time_us: u64) -> String {
    let total_seconds = time_us / 1_000_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{}:{seconds:02}", total_seconds / 60)
    }
}

struct QiCutTimelineRowLayout {
    left: i32,
    right: i32,
    y: i32,
    base_height_px: i32,
    height_px: i32,
    timeline_width: f64,
    view_start_us: u64,
    view_duration_us: u64,
}

struct QiCutTimelineViewport {
    left: i32,
    top: i32,
    width: f64,
    view_start_us: u64,
    view_duration_us: u64,
}

unsafe fn qicut_draw_timeline_transitions(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    sequence: &QiCutSequence,
    visible_rows: &[super::qicut_timeline::QiCutVisibleTrackRow],
    viewport: QiCutTimelineViewport,
) {
    let Some(project) = state.project.as_ref() else {
        return;
    };
    let transition_viewport = super::qicut_timeline::QiCutTimelineTransitionViewport {
        left: viewport.left,
        width: viewport.width,
        track_area_top: viewport.top + super::qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX,
        view_start_us: viewport.view_start_us,
        view_duration_us: viewport.view_duration_us,
    };
    for transition in project
        .transitions
        .iter()
        .filter(|transition| transition.sequence_id == sequence.id)
    {
        let Some(block) = super::qicut_timeline::qicut_timeline_transition_block(
            state,
            sequence,
            transition,
            visible_rows,
            transition_viewport,
        ) else {
            continue;
        };
        let (block_left, block_right, block_top, block_bottom) =
            (block.left, block.right, block.top, block.bottom);
        let selected = state.selected_timeline_transition_id.as_deref() == Some(&transition.id);
        let fill = if selected {
            QICUT_ACCENT
        } else if transition.kind == qicut_project::QiCutTimelineTransitionKind::Crossfade {
            QICUT_WAVEFORM
        } else {
            QICUT_OVERLAY_TRACK
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: block_left,
                    top: block_top,
                    right: block_right,
                    bottom: block_bottom,
                },
                QICUT_PANEL,
            );
            qicut_fill_rect(
                hdc,
                RECT {
                    left: block_left,
                    top: block_top,
                    right: block_right,
                    bottom: block_top + 2,
                },
                fill,
            );
            for edge_x in [block_left, block_right - 2] {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: edge_x,
                        top: block_top,
                        right: edge_x + 2,
                        bottom: block_bottom,
                    },
                    if selected { QICUT_TEXT } else { fill },
                );
            }
            qicut_fill_rect(
                hdc,
                RECT {
                    left: block_left,
                    top: block_bottom - 2,
                    right: block_right,
                    bottom: block_bottom,
                },
                if selected { QICUT_TEXT } else { fill },
            );
            let preview_duration_us =
                qicut_editor::qicut_timeline_transition_preview(state, &transition.id)
                    .unwrap_or(transition.duration_us);
            if preview_duration_us != transition.duration_us {
                qicut_draw_text(
                    hdc,
                    block_right + 4,
                    block_top,
                    &format!("{:.2}s", preview_duration_us as f64 / 1_000_000.0),
                    QICUT_TEXT,
                );
            } else if block_right - block_left >= 72 {
                qicut_draw_text(
                    hdc,
                    block_left + 5,
                    block_top + 1,
                    qicut_timeline_transition_label(transition.kind),
                    QICUT_TEXT,
                );
            }
        }
    }
}

fn qicut_timeline_transition_label(
    kind: qicut_project::QiCutTimelineTransitionKind,
) -> &'static str {
    use qicut_project::QiCutTimelineTransitionKind as Kind;
    match kind {
        Kind::FadeIn => "Fade In",
        Kind::FadeOut => "Fade Out",
        Kind::DipBlack => "Dip Black",
        Kind::DipWhite => "Dip White",
        Kind::Dissolve => "Dissolve",
        Kind::Crossfade => "Crossfade",
        Kind::Move => "Move",
    }
}

unsafe fn qicut_draw_timeline_move_preview_outline(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    clip_start_us: u64,
    clip_duration_us: u64,
    layout: QiCutTimelineRowLayout,
) {
    let view_end_us = layout.view_start_us.saturating_add(layout.view_duration_us);
    let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
    if clip_end_us <= layout.view_start_us || clip_start_us >= view_end_us {
        return;
    }
    let visible_start_us = clip_start_us.max(layout.view_start_us);
    let visible_end_us = clip_end_us.min(view_end_us);
    let ghost_left = (layout.left
        + ((visible_start_us - layout.view_start_us) as f64 / layout.view_duration_us as f64
            * layout.timeline_width) as i32)
        .max(layout.left);
    let content_right = (layout.right - 8).max(layout.left + 1);
    let ghost_right = (layout.left
        + ((visible_end_us - layout.view_start_us) as f64 / layout.view_duration_us as f64
            * layout.timeline_width) as i32)
        .max(ghost_left + 4)
        .min(content_right);
    let ghost_top = layout.y;
    let ghost_bottom = (layout.y + layout.height_px).max(layout.y + 4);
    if ghost_right <= ghost_left {
        return;
    }
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: ghost_left,
                top: ghost_top,
                right: ghost_right,
                bottom: ghost_top + 2,
            },
            QICUT_ACCENT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: ghost_left,
                top: ghost_bottom - 2,
                right: ghost_right,
                bottom: ghost_bottom,
            },
            QICUT_ACCENT,
        );
        for edge_x in [ghost_left, ghost_right - 2] {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: edge_x,
                    top: ghost_top,
                    right: edge_x + 2,
                    bottom: ghost_bottom,
                },
                QICUT_ACCENT,
            );
        }
    }
}

unsafe fn qicut_draw_track_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    track: &QiCutTrack,
    track_badge: Option<&str>,
    state: &QiCutDesktopState,
    layout: QiCutTimelineRowLayout,
) {
    unsafe {
        let selected_track = Some(&track.id) == state.selected_track_id.as_ref();
        let base_height_px = layout.base_height_px.min(layout.height_px);
        let track_center_y = layout.y + (base_height_px - 14).max(0) / 2;
        qicut_fill_rect(
            hdc,
            RECT {
                left: 8,
                top: layout.y,
                right: layout.right,
                bottom: layout.y + layout.height_px,
            },
            if selected_track {
                QICUT_PANEL
            } else {
                QICUT_PANEL_ALT
            },
        );
        if selected_track {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 8,
                    top: layout.y,
                    right: 11,
                    bottom: layout.y + layout.height_px,
                },
                QICUT_ACCENT,
            );
        }
        let (kind_label, kind_color) = match track.kind {
            QiCutTrackKind::Video => ("V", QICUT_VIDEO_TRACK),
            QiCutTrackKind::Audio => ("A", QICUT_AUDIO_TRACK),
            QiCutTrackKind::Overlay => ("O", QICUT_OVERLAY_TRACK),
            QiCutTrackKind::Captions => ("CC", QICUT_CAPTION_TRACK),
        };
        qicut_fill_rect(
            hdc,
            RECT {
                left: 18,
                top: layout.y + (base_height_px - 20).max(0) / 2,
                right: 44,
                bottom: layout.y + (base_height_px - 20).max(0) / 2 + 20,
            },
            if track.enabled {
                kind_color
            } else {
                QICUT_CLIP_DISABLED
            },
        );
        let badge = track_badge.unwrap_or(kind_label);
        qicut_draw_text(
            hdc,
            if badge.len() > 2 { 19 } else { 22 },
            track_center_y,
            badge,
            QICUT_TEXT,
        );
        let track_label_font = *QICUT_TIMELINE_TRACK_LABEL_FONT.get_or_init(|| {
            let mut description = LOGFONTW {
                lfHeight: -13,
                lfWidth: 6,
                lfWeight: 400,
                ..LOGFONTW::default()
            };
            description.lfFaceName[..8].copy_from_slice(&[83, 101, 103, 111, 101, 32, 85, 73]);
            CreateFontIndirectW(&description) as isize
        });
        let previous_track_label_font = if track_label_font != 0 {
            Some(SelectObject(hdc, track_label_font as *mut _))
        } else {
            None
        };
        let track_label = qicut_timeline_elide_label_to_width(hdc, &track.name, 66);
        qicut_draw_text(
            hdc,
            48,
            track_center_y,
            &track_label,
            if !track.enabled {
                QICUT_TEXT_MUTED
            } else if selected_track {
                QICUT_ACCENT
            } else {
                QICUT_TEXT_MUTED
            },
        );
        if let Some(previous_font) = previous_track_label_font
            && !previous_font.is_null()
            && previous_font as isize != -1
        {
            SelectObject(hdc, previous_font);
        }
        qicut_fill_rect(
            hdc,
            RECT {
                left: 8,
                top: layout.y + layout.height_px - 1,
                right: layout.right,
                bottom: layout.y + layout.height_px,
            },
            QICUT_BORDER,
        );
        let content_left = layout.left;
        let content_right = (layout.right - 8).max(content_left + 1);
        let view_end_us = layout.view_start_us.saturating_add(layout.view_duration_us);
        let mut keyframe_marker_budget =
            super::qicut_timeline::QICUT_TIMELINE_KEYFRAME_MARKER_BUDGET;
        let motion_lanes = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            })
            .map(|sequence| {
                super::qicut_timeline::qicut_motion_lane_rows_for_state(state, sequence, &track.id)
            })
            .unwrap_or_default();
        let expanded_clip_id = (!motion_lanes.is_empty())
            .then_some(state.selected_clip_id.as_deref())
            .flatten();
        for clip in &track.clips {
            let Some(original_clip_duration) = clip.timeline_duration_us() else {
                continue;
            };
            let (clip_start_us, clip_duration) =
                qicut_editor::qicut_timeline_preview_clip_range(state, clip)
                    .unwrap_or((clip.start_us, original_clip_duration));
            let clip_end = clip_start_us.saturating_add(clip_duration);
            if clip_end <= layout.view_start_us || clip_start_us >= view_end_us {
                continue;
            }
            let visible_clip_start = clip_start_us.max(layout.view_start_us);
            let visible_clip_end = clip_end.min(view_end_us);
            let clip_x = content_left
                + ((visible_clip_start - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let clip_right = content_left
                + ((visible_clip_end - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let selected = Some(&clip.id) == state.selected_clip_id.as_ref()
                || state
                    .selected_clip_ids
                    .iter()
                    .any(|clip_id| clip_id == &clip.id)
                || state
                    .timeline_marquee
                    .as_ref()
                    .is_some_and(|marquee| marquee.hit_clip_ids.contains(&clip.id));
            let color = qicut_timeline_clip_color(track, clip, state);
            let clip_left = clip_x.max(content_left);
            let clip_right = clip_right.max(clip_x + 8).min(content_right);
            let clip_rect = RECT {
                left: clip_left,
                top: layout.y + 4,
                right: clip_right,
                bottom: layout.y + base_height_px - 4,
            };
            let clip_height = (clip_rect.bottom - clip_rect.top).max(0);
            let clip_radius = ((clip_right - clip_left).min(clip_height) / 4).clamp(0, 9);
            let mut clip_saved_dc = SaveDC(hdc);
            let clip_region = CreateRoundRectRgn(
                clip_rect.left,
                clip_rect.top,
                clip_rect.right,
                clip_rect.bottom,
                clip_radius * 2,
                clip_radius * 2,
            );
            let clip_is_rounded = clip_saved_dc != 0
                && !clip_region.is_null()
                && SelectClipRgn(hdc, clip_region) != 0;
            if !clip_is_rounded && clip_saved_dc != 0 {
                RestoreDC(hdc, clip_saved_dc);
                clip_saved_dc = 0;
            }
            if !clip_region.is_null() {
                DeleteObject(clip_region.cast());
            }
            if clip_right - clip_left < 16 || clip_height < 10 {
                qicut_fill_rect(hdc, clip_rect, color);
            } else {
                qicut_fill_clip_gradient(hdc, clip_rect, color);
            }
            if track.enabled
                && clip.enabled
                && matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay)
                && let (QiCutClipSource::Asset { asset_id }, Some(project)) =
                    (&clip.source, state.project.as_ref())
                && let Some(asset) = project.assets.iter().find(|asset| asset.id == *asset_id)
                && asset.kind == QiCutAssetKind::Video
            {
                let (source_in_us, source_out_us) =
                    qicut_editor::qicut_timeline_preview_clip_source_range(state, clip);
                let sample_times = super::qicut_timeline::qicut_timeline_thumbnail_sample_times(
                    clip_start_us,
                    clip_duration,
                    source_in_us,
                    source_out_us,
                    visible_clip_start,
                    visible_clip_end,
                    (clip_right - clip_left).max(0),
                );
                let has_thumbnails = !sample_times.is_empty();
                let cell_count = sample_times.len() as i32;
                let clip_width = (clip_right - clip_left).max(0);
                for (index, time_us) in sample_times.into_iter().enumerate() {
                    let cell_left = clip_left
                        + (i64::from(clip_width) * index as i64 / i64::from(cell_count)) as i32;
                    let cell_right = clip_left
                        + (i64::from(clip_width) * (index + 1) as i64 / i64::from(cell_count))
                            as i32;
                    let thumbnail_key = (asset.id.clone(), asset.relative_path.clone(), time_us);
                    if let Some(thumbnail) = state.media_thumbnail_cache.get(&thumbnail_key) {
                        qicut_draw_frame_cover(
                            hdc,
                            thumbnail,
                            &RECT {
                                left: cell_left,
                                top: layout.y + 4,
                                right: cell_right,
                                bottom: layout.y + base_height_px - 4,
                            },
                        );
                    }
                }
                if has_thumbnails && clip_right - clip_left > 42 {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: clip_left + 2,
                            top: layout.y + 4,
                            right: clip_right - 2,
                            bottom: layout.y + 19,
                        },
                        0x00110F0E,
                    );
                }
            }
            if selected && clip_right - clip_left >= 8 {
                let handle_width = 4.min((clip_right - clip_left) / 2);
                if clip_start_us >= layout.view_start_us {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: clip_left,
                            top: layout.y + 5,
                            right: clip_left + handle_width,
                            bottom: layout.y + base_height_px - 5,
                        },
                        QICUT_TEXT,
                    );
                }
                if clip_end <= view_end_us {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: clip_right - handle_width,
                            top: layout.y + 5,
                            right: clip_right,
                            bottom: layout.y + base_height_px - 5,
                        },
                        QICUT_TEXT,
                    );
                }
            }
            if matches!(track.kind, QiCutTrackKind::Audio | QiCutTrackKind::Video)
                && let (QiCutClipSource::Asset { asset_id }, Some(project), Some(project_path)) = (
                    &clip.source,
                    state.project.as_ref(),
                    state.manifest_path.as_ref(),
                )
                && let Some(asset) = project.assets.iter().find(|asset| asset.id == *asset_id)
                && super::qicut_timeline_audio_gain::qicut_clip_has_timeline_audio(
                    project, track, clip,
                )
                && let Some(points) = state.waveform_cache.get(&(
                    project_path.clone(),
                    asset.id.clone(),
                    asset.relative_path.clone(),
                ))
            {
                let clip_audio_top = layout.y + 5;
                let clip_audio_bottom = layout.y + base_height_px - 5;
                let audio_band_top = if track.kind == QiCutTrackKind::Audio
                    && clip_audio_bottom.saturating_sub(clip_audio_top) >= 34
                {
                    // Reserve a crisp top strip for the clip filename so waveforms never cover text.
                    clip_audio_top + 19
                } else {
                    super::qicut_timeline_audio_gain::qicut_audio_gain_band_top(
                        track.kind,
                        clip_audio_top,
                        clip_audio_bottom,
                    )
                };
                if track.kind == QiCutTrackKind::Video
                    || (track.kind == QiCutTrackKind::Audio
                        && audio_band_top > clip_audio_top)
                {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: clip_left,
                            top: audio_band_top,
                            right: clip_right,
                            bottom: clip_audio_bottom,
                        },
                        QICUT_PANEL,
                    );
                }
                let (source_in_us, source_out_us) =
                    qicut_editor::qicut_timeline_preview_clip_source_range(state, clip);
                let clip_source_range = source_in_us..source_out_us;
                let peak_reference = super::qicut_timeline_waveform::qicut_clip_peak_reference(
                    state,
                    project_path,
                    asset_id,
                    &asset.relative_path,
                    clip_source_range.clone(),
                    points,
                );
                let (source_in_us, source_out_us) = super::qicut_timeline_waveform::visible_source(
                    clip_source_range,
                    clip_duration,
                    (visible_clip_start - clip_start_us)..(visible_clip_end - clip_start_us),
                );
                qicut_draw_audio_waveform(
                    hdc,
                    QiCutAudioWaveformLayout {
                        left: clip_left,
                        right: clip_right,
                        row_y: audio_band_top,
                        row_height_px: clip_audio_bottom.saturating_sub(audio_band_top),
                        source_in_us,
                        source_out_us,
                        volume: qicut_editor::qicut_timeline_audio_gain_preview(state, &clip.id)
                            .unwrap_or(clip.audio_gain),
                        peak_reference,
                    },
                    points,
                );
            }
            let (audio_fade_supported, visual_fade_supported) = state
                .project
                .as_ref()
                .map(|project| qicut_timeline_fade_capabilities(project, track, clip))
                .unwrap_or_default();
            qicut_draw_timeline_clip_fades(
                hdc,
                QiCutTimelineFadeDraw {
                    clip,
                    selected,
                    audio_supported: audio_fade_supported,
                    visual_supported: visual_fade_supported,
                    preview: qicut_editor::qicut_timeline_fade_preview(state, &clip.id),
                    clip_start_us,
                    clip_duration_us: clip_duration,
                    timeline_left: content_left,
                    timeline_width: layout.timeline_width,
                    view_start_us: layout.view_start_us,
                    view_duration_us: layout.view_duration_us,
                    clip_bounds: RECT {
                        left: clip_left,
                        top: layout.y + 5,
                        right: clip_right,
                        bottom: layout.y + base_height_px - 5,
                    },
                },
            );
            let gain_preview = qicut_editor::qicut_timeline_audio_gain_preview(state, &clip.id);
            let gain_line_is_visible = gain_preview.is_some()
                || (state.timeline_audio_gain_drag.is_none()
                    && state.timeline_hover_audio_clip_id.as_deref() == Some(&clip.id));
            if gain_line_is_visible
                && !track.locked
                && let Some(project) = state.project.as_ref()
                && super::qicut_timeline_audio_gain::qicut_clip_has_timeline_audio(
                    project, track, clip,
                )
            {
                qicut_draw_timeline_audio_gain_line(
                    hdc,
                    track,
                    RECT {
                        left: clip_left,
                        top: layout.y + 5,
                        right: clip_right,
                        bottom: layout.y + base_height_px - 5,
                    },
                    gain_preview.unwrap_or(clip.audio_gain),
                );
            }
            if Some(clip.id.as_str()) != expanded_clip_id {
                for animation in &clip.animations {
                    for keyframe in &animation.keyframes {
                        if keyframe_marker_budget == 0 {
                            break;
                        }
                        keyframe_marker_budget -= 1;
                        let keyframe_at_us = qicut_editor::qicut_timeline_keyframe_preview_at(
                            state,
                            &track.id,
                            &clip.id,
                            animation.property,
                            keyframe.at_us,
                        )
                        .unwrap_or(keyframe.at_us);
                        let Some(keyframe_time_us) =
                            qicut_editor::qicut_timeline_keyframe_global_time_us(
                                clip_start_us,
                                clip,
                                keyframe_at_us,
                            )
                        else {
                            continue;
                        };
                        if !(layout.view_start_us..=view_end_us).contains(&keyframe_time_us) {
                            continue;
                        }
                        let marker_x = content_left
                            + ((keyframe_time_us.saturating_sub(layout.view_start_us) as f64
                                / layout.view_duration_us as f64)
                                * layout.timeline_width) as i32;
                        if marker_x < clip_left || marker_x >= clip_right {
                            continue;
                        }
                        qicut_draw_timeline_keyframe_marker(
                            hdc,
                            marker_x,
                            layout.y + 10,
                            if state.timeline_selected_keyframes.iter().any(|selected| {
                                selected.track_id == track.id
                                    && selected.clip_id == clip.id
                                    && selected.property == animation.property
                                    && selected.at_us == keyframe.at_us
                            }) {
                                QICUT_TEXT
                            } else {
                                qicut_timeline_keyframe_color(animation.property)
                            },
                        );
                    }
                    if keyframe_marker_budget == 0 {
                        break;
                    }
                }
            }
            if clip_right - clip_x > 42 {
                let label = qicut_timeline_clip_label(clip, state);
                let visible_chars = ((clip_right - clip_left - 12).max(0) / 8) as usize;
                let label = qicut_timeline_elide_label(&label, visible_chars);
                let label_y = layout.y + 5;
                qicut_draw_text(hdc, clip_x + 7, label_y, &label, QICUT_TEXT);
            }
            qicut_draw_timeline_card_border(
                hdc,
                clip_rect,
                if selected {
                    QICUT_TEXT
                } else {
                    qicut_timeline_clip_edge_color(color)
                },
                clip_radius,
            );
            if clip_saved_dc != 0 {
                RestoreDC(hdc, clip_saved_dc);
            }
        }
        if !motion_lanes.is_empty() && base_height_px + 4 < layout.height_px {
            let lane_top = layout.y + base_height_px + 4;
            qicut_fill_rect(
                hdc,
                RECT {
                    left: 8,
                    top: layout.y + base_height_px,
                    right: layout.right,
                    bottom: layout.y + base_height_px + 1,
                },
                QICUT_BORDER,
            );
            for (lane_index, lane) in motion_lanes.iter().enumerate() {
                let row_top = lane_top + lane_index as i32 * 18;
                let row_bottom = (row_top + 18).min(layout.y + layout.height_px);
                if row_bottom <= row_top {
                    break;
                }
                let property_selected = state.inspector_keyframe_property == Some(lane.property);
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: 8,
                        top: row_top,
                        right: layout.right,
                        bottom: row_bottom,
                    },
                    if property_selected {
                        0x002D2A27
                    } else {
                        QICUT_PANEL
                    },
                );
                let label = match lane.property {
                    QiCutAnimatedProperty::FilterDropShadowAt { index } => {
                        format!("Shadow {}", index + 1)
                    }
                    _ => qicut_timeline_motion_property_label(lane.property).to_owned(),
                };
                qicut_draw_text(
                    hdc,
                    52,
                    row_top + 3,
                    &label,
                    if property_selected {
                        QICUT_ACCENT
                    } else {
                        QICUT_TEXT_MUTED
                    },
                );
                for (button_index, button_label) in ["‹", "+", "−", "›"].iter().enumerate() {
                    let button_left = [105, 130, 155, 180][button_index];
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: button_left,
                            top: row_top + 1,
                            right: button_left + 22,
                            bottom: (row_top + 17).min(row_bottom),
                        },
                        0x00322F2C,
                    );
                    qicut_draw_text(
                        hdc,
                        button_left + 7,
                        row_top + 3,
                        button_label,
                        QICUT_TEXT_MUTED,
                    );
                }
                let selected_clip = expanded_clip_id
                    .and_then(|clip_id| track.clips.iter().find(|clip| clip.id == clip_id));
                let Some(clip) = selected_clip else {
                    continue;
                };
                let Some(original_duration_us) = clip.timeline_duration_us() else {
                    continue;
                };
                let (clip_start_us, _clip_duration_us) =
                    qicut_editor::qicut_timeline_preview_clip_range(state, clip)
                        .unwrap_or((clip.start_us, original_duration_us));
                for keyframe in &lane.keyframes {
                    if keyframe_marker_budget == 0 {
                        break;
                    }
                    keyframe_marker_budget -= 1;
                    let keyframe_at_us = qicut_editor::qicut_timeline_keyframe_preview_at(
                        state,
                        &track.id,
                        &clip.id,
                        lane.property,
                        keyframe.at_us,
                    )
                    .unwrap_or(keyframe.at_us);
                    let Some(keyframe_time_us) =
                        qicut_editor::qicut_timeline_keyframe_global_time_us(
                            clip_start_us,
                            clip,
                            keyframe_at_us,
                        )
                    else {
                        continue;
                    };
                    if !(layout.view_start_us..=view_end_us).contains(&keyframe_time_us) {
                        continue;
                    }
                    let marker_x = content_left
                        + ((keyframe_time_us.saturating_sub(layout.view_start_us) as f64
                            / layout.view_duration_us as f64)
                            * layout.timeline_width) as i32;
                    if marker_x >= content_left && marker_x < content_right {
                        qicut_draw_timeline_keyframe_marker(
                            hdc,
                            marker_x,
                            row_top + 9,
                            if state.timeline_selected_keyframes.iter().any(|selected| {
                                selected.track_id == track.id
                                    && selected.clip_id == clip.id
                                    && selected.property == lane.property
                                    && selected.at_us == keyframe.at_us
                            }) {
                                QICUT_TEXT
                            } else {
                                qicut_timeline_keyframe_color(lane.property)
                            },
                        );
                    }
                }
            }
        }
        for cue in &track.captions {
            let (cue_start_us, cue_end_us) =
                qicut_editor::qicut_timeline_preview_caption_range(state, cue)
                    .unwrap_or((cue.start_us, cue.end_us));
            if cue_end_us <= layout.view_start_us || cue_start_us >= view_end_us {
                continue;
            }
            let visible_cue_start = cue_start_us.max(layout.view_start_us);
            let visible_cue_end = cue_end_us.min(view_end_us);
            let cue_left = content_left
                + ((visible_cue_start - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let cue_right = content_left
                + ((visible_cue_end - layout.view_start_us) as f64 / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let selected = Some(&cue.id) == state.selected_caption_id.as_ref()
                || state
                    .selected_timeline_caption_ids
                    .iter()
                    .any(|(track_id, caption_id)| track_id == &track.id && caption_id == &cue.id);
            let cue_color = if selected {
                QICUT_CLIP_SELECTED
            } else {
                QICUT_CAPTION
            };
            let cue_rect = RECT {
                left: cue_left.max(content_left),
                top: layout.y + 4,
                right: cue_right.max(cue_left + 10).min(content_right),
                bottom: layout.y + layout.height_px - 4,
            };
            let cue_height = (cue_rect.bottom - cue_rect.top).max(0);
            let cue_radius = ((cue_rect.right - cue_rect.left).min(cue_height) / 4).clamp(0, 6);
            let mut cue_saved_dc = SaveDC(hdc);
            let cue_region = CreateRoundRectRgn(
                cue_rect.left,
                cue_rect.top,
                cue_rect.right,
                cue_rect.bottom,
                cue_radius * 2,
                cue_radius * 2,
            );
            let cue_is_rounded =
                cue_saved_dc != 0 && !cue_region.is_null() && SelectClipRgn(hdc, cue_region) != 0;
            if !cue_is_rounded && cue_saved_dc != 0 {
                RestoreDC(hdc, cue_saved_dc);
                cue_saved_dc = 0;
            }
            if !cue_region.is_null() {
                DeleteObject(cue_region.cast());
            }
            qicut_fill_clip_gradient(hdc, cue_rect, cue_color);
            if selected {
                for handle_x in [cue_left.max(content_left), cue_right.min(content_right) - 2] {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: handle_x,
                            top: layout.y + 4,
                            right: handle_x + 2,
                            bottom: layout.y + layout.height_px - 4,
                        },
                        QICUT_TEXT,
                    );
                }
            }
            if cue_right - cue_left > 48 {
                let label = cue.text.lines().next().unwrap_or_default();
                let label = label.chars().take(24).collect::<String>();
                qicut_draw_text(
                    hdc,
                    cue_left + 5,
                    layout.y + (layout.height_px - 14).max(0) / 2,
                    &label,
                    QICUT_TEXT,
                );
            }
            qicut_draw_timeline_card_border(
                hdc,
                cue_rect,
                if selected {
                    QICUT_TEXT
                } else {
                    qicut_timeline_clip_edge_color(cue_color)
                },
                cue_radius,
            );
            if cue_saved_dc != 0 {
                RestoreDC(hdc, cue_saved_dc);
            }
        }
    }
}

fn qicut_timeline_keyframe_color(property: QiCutAnimatedProperty) -> COLORREF {
    match property {
        QiCutAnimatedProperty::Position
        | QiCutAnimatedProperty::Scale
        | QiCutAnimatedProperty::Anchor
        | QiCutAnimatedProperty::AnchorX
        | QiCutAnimatedProperty::AnchorY
        | QiCutAnimatedProperty::RotationDeg
        | QiCutAnimatedProperty::DepthPx
        | QiCutAnimatedProperty::PerspectiveStrength
        | QiCutAnimatedProperty::RotationXDeg
        | QiCutAnimatedProperty::RotationYDeg => QICUT_ACCENT,
        QiCutAnimatedProperty::Opacity
        | QiCutAnimatedProperty::AudioGain
        | QiCutAnimatedProperty::AudioPan
        | QiCutAnimatedProperty::Text => QICUT_WAVEFORM,
        QiCutAnimatedProperty::FaceRetouch { .. }
        | QiCutAnimatedProperty::FaceRetouchColor { .. } => QICUT_VIDEO_TRACK,
        QiCutAnimatedProperty::MaskPosition
        | QiCutAnimatedProperty::MaskSize
        | QiCutAnimatedProperty::MaskRotationDeg
        | QiCutAnimatedProperty::MaskFeatherPercent
        | QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::BorderRadiusPercent
        | QiCutAnimatedProperty::StrokeTrimPercent
        | QiCutAnimatedProperty::TextGradientPosition
        | QiCutAnimatedProperty::TextGradientSize
        | QiCutAnimatedProperty::TextLetterSpacingPx
        | QiCutAnimatedProperty::TextColor
        | QiCutAnimatedProperty::ShapeColor
        | QiCutAnimatedProperty::BackgroundGradientPosition
        | QiCutAnimatedProperty::BackgroundImagePosition
        | QiCutAnimatedProperty::BackgroundImageSize
        | QiCutAnimatedProperty::BackgroundGradientSize
        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
        | QiCutAnimatedProperty::TextGradientStopColorAt { .. } => QICUT_OVERLAY_TRACK,
        QiCutAnimatedProperty::FilterBrightness
        | QiCutAnimatedProperty::FilterContrast
        | QiCutAnimatedProperty::FilterSaturation
        | QiCutAnimatedProperty::FilterHueDeg
        | QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert
        | QiCutAnimatedProperty::FilterBlurPx
        | QiCutAnimatedProperty::FilterGlowPx
        | QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. }
        | QiCutAnimatedProperty::CustomMaskCss => QICUT_VIDEO_TRACK,
    }
}

fn qicut_timeline_motion_property_label(property: QiCutAnimatedProperty) -> &'static str {
    match property {
        QiCutAnimatedProperty::Position => "Position",
        QiCutAnimatedProperty::Scale => "Scale",
        QiCutAnimatedProperty::Anchor => "Anchor",
        QiCutAnimatedProperty::AnchorX => "Anchor X",
        QiCutAnimatedProperty::AnchorY => "Anchor Y",
        QiCutAnimatedProperty::StrokeTrimPercent => "Stroke trim",
        QiCutAnimatedProperty::RotationDeg => "Rotation",
        QiCutAnimatedProperty::DepthPx => "Depth",
        QiCutAnimatedProperty::PerspectiveStrength => "Perspective strength",
        QiCutAnimatedProperty::RotationXDeg => "Rotate X",
        QiCutAnimatedProperty::RotationYDeg => "Rotate Y",
        QiCutAnimatedProperty::Opacity => "Opacity",
        QiCutAnimatedProperty::AudioGain => "Audio gain",
        QiCutAnimatedProperty::AudioPan => "Audio pan",
        QiCutAnimatedProperty::MaskPosition => "Mask pos",
        QiCutAnimatedProperty::MaskSize => "Mask size",
        QiCutAnimatedProperty::TextGradientPosition => "Gradient position",
        QiCutAnimatedProperty::TextGradientSize => "Gradient size",
        QiCutAnimatedProperty::TextLetterSpacingPx => "Letter spacing",
        QiCutAnimatedProperty::TextColor => "Text color",
        QiCutAnimatedProperty::ShapeColor => "Shape color",
        QiCutAnimatedProperty::BackgroundGradientPosition => "Background gradient position",
        QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => match index {
            0 => "Gradient stop 1 color",
            1 => "Gradient stop 2 color",
            2 => "Gradient stop 3 color",
            3 => "Gradient stop 4 color",
            4 => "Gradient stop 5 color",
            5 => "Gradient stop 6 color",
            6 => "Gradient stop 7 color",
            7 => "Gradient stop 8 color",
            8 => "Gradient stop 9 color",
            9 => "Gradient stop 10 color",
            10 => "Gradient stop 11 color",
            11 => "Gradient stop 12 color",
            12 => "Gradient stop 13 color",
            13 => "Gradient stop 14 color",
            14 => "Gradient stop 15 color",
            _ => "Gradient stop 16 color",
        },
        QiCutAnimatedProperty::TextGradientStopColorAt { index } => match index {
            0 => "Text gradient stop 1 color",
            1 => "Text gradient stop 2 color",
            2 => "Text gradient stop 3 color",
            3 => "Text gradient stop 4 color",
            4 => "Text gradient stop 5 color",
            5 => "Text gradient stop 6 color",
            6 => "Text gradient stop 7 color",
            7 => "Text gradient stop 8 color",
            8 => "Text gradient stop 9 color",
            9 => "Text gradient stop 10 color",
            10 => "Text gradient stop 11 color",
            11 => "Text gradient stop 12 color",
            12 => "Text gradient stop 13 color",
            13 => "Text gradient stop 14 color",
            14 => "Text gradient stop 15 color",
            _ => "Text gradient stop 16 color",
        },
        QiCutAnimatedProperty::BackgroundImagePosition => "Background image position",
        QiCutAnimatedProperty::BackgroundImageSize => "Background image size",
        QiCutAnimatedProperty::BackgroundGradientSize => "Background gradient size",
        QiCutAnimatedProperty::MaskRotationDeg => "Mask rot",
        QiCutAnimatedProperty::MaskFeatherPercent => "Feather",
        QiCutAnimatedProperty::MaskRadiusPercent => "Radius",
        QiCutAnimatedProperty::MaskCornerRadiiPercent => "Corners",
        QiCutAnimatedProperty::BorderRadiusPercent => "Border radius",
        QiCutAnimatedProperty::CustomMaskCss => "Mask CSS",
        QiCutAnimatedProperty::FilterBrightness => "Brightness",
        QiCutAnimatedProperty::FilterContrast => "Contrast",
        QiCutAnimatedProperty::FilterSaturation => "Saturation",
        QiCutAnimatedProperty::FilterHueDeg => "Hue",
        QiCutAnimatedProperty::FilterGrayscale => "Grayscale",
        QiCutAnimatedProperty::FilterSepia => "Sepia",
        QiCutAnimatedProperty::FilterInvert => "Invert",
        QiCutAnimatedProperty::FilterBlurPx => "Blur",
        QiCutAnimatedProperty::FilterGlowPx => "Glow",
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => "Shadow",
        QiCutAnimatedProperty::FaceRetouch { parameter } => match parameter {
            QiCutFaceRetouchParameter::Smooth => "Face smooth",
            QiCutFaceRetouchParameter::Light => "Face light",
            QiCutFaceRetouchParameter::Warm => "Face warmth",
            QiCutFaceRetouchParameter::Rosy => "Face rosy",
            QiCutFaceRetouchParameter::Detail => "Face detail",
            QiCutFaceRetouchParameter::Even => "Face evenness",
            QiCutFaceRetouchParameter::Blemish => "Face blemish",
            QiCutFaceRetouchParameter::Highlights => "Face highlights",
            QiCutFaceRetouchParameter::DarkCircles => "Face dark circles",
            QiCutFaceRetouchParameter::EyeBright => "Face eye brightness",
            QiCutFaceRetouchParameter::Teeth => "Face teeth",
            QiCutFaceRetouchParameter::Slim => "Face slim",
            QiCutFaceRetouchParameter::Jaw => "Face jaw",
            QiCutFaceRetouchParameter::Chin => "Face chin",
            QiCutFaceRetouchParameter::Eyes => "Face eyes",
            QiCutFaceRetouchParameter::Nose => "Face nose",
            QiCutFaceRetouchParameter::Lip => "Face lip",
            QiCutFaceRetouchParameter::Blush => "Face blush",
            QiCutFaceRetouchParameter::Shadow => "Face shadow",
            QiCutFaceRetouchParameter::Quality => "Face quality",
            QiCutFaceRetouchParameter::ProtectGlasses => "Protect glasses",
            QiCutFaceRetouchParameter::TextureRetention => "Texture retention",
        },
        QiCutAnimatedProperty::FaceRetouchColor { pigment } => match pigment {
            qicut_project::QiCutFaceRetouchPigment::Lip => "Face lip pigment",
            qicut_project::QiCutFaceRetouchPigment::Blush => "Face blush pigment",
            qicut_project::QiCutFaceRetouchPigment::Shadow => "Face shadow pigment",
        },
        QiCutAnimatedProperty::Text => "Text",
    }
}

unsafe fn qicut_draw_timeline_keyframe_marker(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    center_x: i32,
    center_y: i32,
    color: COLORREF,
) {
    for (row_offset, half_width) in [(-2, 1), (-1, 2), (0, 3), (1, 2), (2, 1)] {
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: center_x - half_width,
                    top: center_y + row_offset,
                    right: center_x + half_width + 1,
                    bottom: center_y + row_offset + 1,
                },
                color,
            );
        }
    }
}

fn qicut_timeline_clip_color(
    track: &QiCutTrack,
    clip: &QiCutClip,
    state: &QiCutDesktopState,
) -> COLORREF {
    if !track.enabled || !clip.enabled {
        return QICUT_CLIP_DISABLED;
    }
    match &clip.source {
        QiCutClipSource::Composition { .. } => QICUT_CLIP_COMPOSITION,
        QiCutClipSource::Asset { asset_id } => {
            let asset = state
                .project
                .as_ref()
                .and_then(|project| project.assets.iter().find(|asset| asset.id == *asset_id));
            match asset.map(|asset| asset.kind) {
                Some(QiCutAssetKind::Audio) => qicut_timeline_audio_role_color(track),
                Some(QiCutAssetKind::Image | QiCutAssetKind::Video) => asset
                    .map_or(QICUT_CLIP_IMAGE, |asset| {
                        qicut_timeline_media_clip_color(&asset.id)
                    }),
                None => match track.kind {
                    QiCutTrackKind::Video => QICUT_VIDEO_TRACK,
                    QiCutTrackKind::Audio => QICUT_AUDIO_TRACK,
                    QiCutTrackKind::Overlay => QICUT_OVERLAY_TRACK,
                    QiCutTrackKind::Captions => QICUT_CAPTION_TRACK,
                },
            }
        }
    }
}

fn qicut_timeline_audio_role_color(track: &QiCutTrack) -> COLORREF {
    match track.audio_role_override {
        Some(QiCutAudioRole::Sfx) => QICUT_AUDIO_SFX_TRACK,
        Some(QiCutAudioRole::Music) => QICUT_AUDIO_MUSIC_TRACK,
        Some(QiCutAudioRole::Footage) => QICUT_AUDIO_FOOTAGE_TRACK,
        Some(QiCutAudioRole::Voice) | None => QICUT_AUDIO_TRACK,
    }
}

fn qicut_timeline_media_clip_color(asset_id: &str) -> COLORREF {
    let hash = asset_id.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte.to_ascii_lowercase())).wrapping_mul(0x100000001b3)
    });
    QICUT_TIMELINE_MEDIA_CLIP_COLORS[hash as usize % QICUT_TIMELINE_MEDIA_CLIP_COLORS.len()]
}

fn qicut_timeline_clip_label(clip: &QiCutClip, state: &QiCutDesktopState) -> String {
    let raw = match &clip.source {
        QiCutClipSource::Asset { asset_id } => state
            .project
            .as_ref()
            .and_then(|project| project.assets.iter().find(|asset| asset.id == *asset_id))
            .map(|asset| {
                asset
                    .metadata
                    .display_name
                    .as_deref()
                    .filter(|name| !name.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let path = asset
                            .linked_source_path
                            .as_deref()
                            .unwrap_or(&asset.relative_path);
                        Path::new(path)
                            .file_name()
                            .or_else(|| Path::new(&asset.relative_path).file_name())
                            .map_or_else(
                                || asset_id.clone(),
                                |name| name.to_string_lossy().into_owned(),
                            )
                    })
            })
            .unwrap_or_else(|| asset_id.clone()),
        QiCutClipSource::Composition { composition_id } => state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .compositions
                    .iter()
                    .find(|composition| composition.id == *composition_id)
            })
            .map_or_else(
                || composition_id.clone(),
                |composition| composition.name.clone(),
            ),
    };
    let label = raw
        .chars()
        .filter(|character| !character.is_control())
        .take(96)
        .collect::<String>();
    if label.trim().is_empty() {
        clip.id.clone()
    } else {
        label
    }
}

fn qicut_timeline_elide_label(label: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut characters = label.chars();
    let prefix = characters.by_ref().take(max_chars).collect::<String>();
    if characters.next().is_none() {
        prefix
    } else if max_chars == 1 {
        "…".to_owned()
    } else {
        format!(
            "{}…",
            prefix.chars().take(max_chars - 1).collect::<String>()
        )
    }
}

fn qicut_timeline_elide_label_to_width(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    label: &str,
    max_width: i32,
) -> String {
    let text_width = |text: &str| {
        let wide = text.encode_utf16().collect::<Vec<_>>();
        let mut extent = windows_sys::Win32::Foundation::SIZE::default();
        let result = unsafe {
            windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
                hdc,
                wide.as_ptr(),
                wide.len().min(i32::MAX as usize) as i32,
                &mut extent,
            )
        };
        (result != 0).then_some(extent.cx)
    };
    let Some(label_width) = text_width(label) else {
        return qicut_timeline_elide_label(label, max_width.max(0) as usize / 7);
    };
    if label_width <= max_width {
        return label.to_owned();
    }
    let mut prefix = String::new();
    for character in label.chars() {
        let candidate = format!("{prefix}{character}…");
        match text_width(&candidate) {
            Some(width) if width <= max_width => {}
            Some(_) => break,
            None => {
                return qicut_timeline_elide_label(label, max_width.max(0) as usize / 7);
            }
        }
        prefix.push(character);
    }
    if prefix.is_empty() {
        "…".to_owned()
    } else {
        format!("{prefix}…")
    }
}

unsafe fn qicut_draw_timeline_clip_fades(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    layout: QiCutTimelineFadeDraw<'_>,
) {
    if layout.clip_duration_us == 0 || layout.view_duration_us == 0 {
        return;
    }
    let x_for_local_time = |local_us: u64| {
        let absolute_us = i128::from(layout.clip_start_us) + i128::from(local_us);
        let relative_us = absolute_us - i128::from(layout.view_start_us);
        layout.timeline_left
            + (relative_us as f64 / layout.view_duration_us as f64 * layout.timeline_width).round()
                as i32
    };
    let height = (layout.clip_bounds.bottom - layout.clip_bounds.top).max(0);
    if height < 8 || layout.clip_bounds.right - layout.clip_bounds.left < 2 {
        return;
    }
    let visual_top = layout.clip_bounds.top + 3;
    let visual_bottom = layout.clip_bounds.top + (height * 2 / 3).max(5);
    let audio_top = layout.clip_bounds.top + (height / 3).max(4);
    let audio_bottom = layout.clip_bounds.bottom - 3;
    let (visual_fade_in_us, visual_fade_out_us, visual_origin_us, visual_offset_us) =
        if let Some(preview) = layout
            .preview
            .filter(|preview| preview.channel == qicut_editor::QiCutDesktopFadeChannel::Visual)
        {
            let (fade_in_us, fade_out_us) = match preview.edge {
                qicut_editor::QiCutDesktopFadeEdge::In => {
                    (preview.duration_us, preview.opposite_duration_us)
                }
                qicut_editor::QiCutDesktopFadeEdge::Out => {
                    (preview.opposite_duration_us, preview.duration_us)
                }
            };
            (fade_in_us, fade_out_us, layout.clip_duration_us, 0)
        } else {
            (
                layout.clip.visual_fade_in_us,
                layout.clip.visual_fade_out_us,
                layout.clip.visual_fade_origin_duration_us,
                layout.clip.visual_fade_offset_us,
            )
        };
    let (audio_fade_in_us, audio_fade_out_us, audio_origin_us, audio_offset_us) =
        if let Some(preview) = layout
            .preview
            .filter(|preview| preview.channel == qicut_editor::QiCutDesktopFadeChannel::Audio)
        {
            let (fade_in_us, fade_out_us) = match preview.edge {
                qicut_editor::QiCutDesktopFadeEdge::In => {
                    (preview.duration_us, preview.opposite_duration_us)
                }
                qicut_editor::QiCutDesktopFadeEdge::Out => {
                    (preview.opposite_duration_us, preview.duration_us)
                }
            };
            (fade_in_us, fade_out_us, layout.clip_duration_us, 0)
        } else {
            (
                layout.clip.audio_fade_in_us,
                layout.clip.audio_fade_out_us,
                layout.clip.audio_fade_origin_duration_us,
                layout.clip.audio_fade_offset_us,
            )
        };
    let mut ranges: [Option<QiCutTimelineFadeRamp>; 4] = std::array::from_fn(|_| None);
    let mut range_index = 0;
    for (fade_ranges, color, top, bottom) in [
        (
            qicut_timeline_clip_fade_ranges(
                visual_fade_in_us,
                visual_fade_out_us,
                visual_origin_us,
                visual_offset_us,
                layout.clip_duration_us,
            ),
            QICUT_TEXT,
            visual_top,
            visual_bottom,
        ),
        (
            qicut_timeline_clip_fade_ranges(
                audio_fade_in_us,
                audio_fade_out_us,
                audio_origin_us,
                audio_offset_us,
                layout.clip_duration_us,
            ),
            QICUT_WAVEFORM,
            audio_top,
            audio_bottom,
        ),
    ] {
        for (start_us, end_us, fade_in) in fade_ranges.into_iter().flatten() {
            if end_us <= start_us {
                continue;
            }
            let (start_y, end_y) = if fade_in {
                (bottom, top)
            } else {
                (top, bottom)
            };
            ranges[range_index] = Some(QiCutTimelineFadeRamp {
                clip_bounds: layout.clip_bounds,
                start: (x_for_local_time(start_us), start_y),
                end: (x_for_local_time(end_us), end_y),
                color,
            });
            range_index += 1;
        }
    }
    for ramp in ranges.into_iter().flatten() {
        unsafe { qicut_draw_timeline_fade_ramp(hdc, ramp) };
    }
    for handle in qicut_timeline_fade_handles(layout) {
        let Some(handle) = handle else {
            continue;
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: handle.x - 3,
                    top: handle.y - 3,
                    right: handle.x + 4,
                    bottom: handle.y + 4,
                },
                handle.color,
            );
        }
    }
}

fn qicut_timeline_fade_handles(
    layout: QiCutTimelineFadeDraw<'_>,
) -> [Option<QiCutTimelineFadeHandle>; 4] {
    let none = || [None, None, None, None];
    let bounds = layout.clip_bounds;
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    if !layout.selected
        || width < 14
        || height < 12
        || layout.clip_duration_us == 0
        || layout.view_duration_us == 0
    {
        return none();
    }
    let effective_ranges = |channel| {
        let preview = layout.preview.filter(|preview| preview.channel == channel);
        let (fade_in_us, fade_out_us, origin_duration_us, offset_us) =
            if let Some(preview) = preview {
                match preview.edge {
                    qicut_editor::QiCutDesktopFadeEdge::In => (
                        preview.duration_us,
                        preview.opposite_duration_us,
                        layout.clip_duration_us,
                        0,
                    ),
                    qicut_editor::QiCutDesktopFadeEdge::Out => (
                        preview.opposite_duration_us,
                        preview.duration_us,
                        layout.clip_duration_us,
                        0,
                    ),
                }
            } else if channel == qicut_editor::QiCutDesktopFadeChannel::Visual {
                (
                    layout.clip.visual_fade_in_us,
                    layout.clip.visual_fade_out_us,
                    layout.clip.visual_fade_origin_duration_us,
                    layout.clip.visual_fade_offset_us,
                )
            } else {
                (
                    layout.clip.audio_fade_in_us,
                    layout.clip.audio_fade_out_us,
                    layout.clip.audio_fade_origin_duration_us,
                    layout.clip.audio_fade_offset_us,
                )
            };
        qicut_timeline_clip_fade_ranges(
            fade_in_us,
            fade_out_us,
            origin_duration_us,
            offset_us,
            layout.clip_duration_us,
        )
    };
    let fade_length = |ranges: [Option<(u64, u64, bool)>; 2], fade_in: bool| {
        ranges
            .into_iter()
            .flatten()
            .find(|(_, _, is_fade_in)| *is_fade_in == fade_in)
            .map(|(start_us, end_us, _)| end_us.saturating_sub(start_us))
            .unwrap_or(0)
    };
    let x_for_local_time = |local_us: u64| {
        let absolute_us = i128::from(layout.clip_start_us) + i128::from(local_us);
        let relative_us = absolute_us - i128::from(layout.view_start_us);
        layout.timeline_left
            + (relative_us as f64 / layout.view_duration_us as f64 * layout.timeline_width).round()
                as i32
    };
    let point = |channel: qicut_editor::QiCutDesktopFadeChannel,
                 edge: qicut_editor::QiCutDesktopFadeEdge,
                 duration_us: (u64, u64),
                 color: COLORREF,
                 y: i32| {
        let local_us = match edge {
            qicut_editor::QiCutDesktopFadeEdge::In => duration_us.0,
            qicut_editor::QiCutDesktopFadeEdge::Out => {
                layout.clip_duration_us.saturating_sub(duration_us.1)
            }
        };
        let raw_x = x_for_local_time(local_us);
        if raw_x < bounds.left || raw_x > bounds.right {
            return None;
        }
        let x = raw_x.clamp(bounds.left + 4, bounds.right - 4);
        Some(QiCutTimelineFadeHandle {
            channel,
            edge,
            x,
            y,
            color,
        })
    };
    let visual_y = bounds.top + (height / 3).clamp(4, height - 4);
    let audio_y = bounds.top + ((height * 2) / 3).clamp(4, height - 4);
    let visual_ranges = effective_ranges(qicut_editor::QiCutDesktopFadeChannel::Visual);
    let audio_ranges = effective_ranges(qicut_editor::QiCutDesktopFadeChannel::Audio);
    let visual_fades = (
        fade_length(visual_ranges, true),
        fade_length(visual_ranges, false),
    );
    let audio_fades = (
        fade_length(audio_ranges, true),
        fade_length(audio_ranges, false),
    );
    [
        if layout.visual_supported {
            point(
                qicut_editor::QiCutDesktopFadeChannel::Visual,
                qicut_editor::QiCutDesktopFadeEdge::In,
                visual_fades,
                QICUT_TEXT,
                visual_y,
            )
        } else {
            None
        },
        if layout.visual_supported {
            point(
                qicut_editor::QiCutDesktopFadeChannel::Visual,
                qicut_editor::QiCutDesktopFadeEdge::Out,
                visual_fades,
                QICUT_TEXT,
                visual_y,
            )
        } else {
            None
        },
        if layout.audio_supported {
            point(
                qicut_editor::QiCutDesktopFadeChannel::Audio,
                qicut_editor::QiCutDesktopFadeEdge::In,
                audio_fades,
                QICUT_WAVEFORM,
                audio_y,
            )
        } else {
            None
        },
        if layout.audio_supported {
            point(
                qicut_editor::QiCutDesktopFadeChannel::Audio,
                qicut_editor::QiCutDesktopFadeEdge::Out,
                audio_fades,
                QICUT_WAVEFORM,
                audio_y,
            )
        } else {
            None
        },
    ]
}

unsafe fn qicut_draw_timeline_fade_ramp(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    ramp: QiCutTimelineFadeRamp,
) {
    if ramp.start == ramp.end {
        return;
    }
    unsafe {
        let saved_dc = SaveDC(hdc);
        if saved_dc == 0 {
            return;
        }
        IntersectClipRect(
            hdc,
            ramp.clip_bounds.left,
            ramp.clip_bounds.top,
            ramp.clip_bounds.right,
            ramp.clip_bounds.bottom,
        );
        let pen = CreatePen(PS_SOLID, 2, ramp.color);
        if !pen.is_null() {
            let previous = SelectObject(hdc, pen as _);
            if !previous.is_null() && previous as isize != -1 {
                let _ = MoveToEx(hdc, ramp.start.0, ramp.start.1, std::ptr::null_mut());
                let _ = LineTo(hdc, ramp.end.0, ramp.end.1);
                let _ = SelectObject(hdc, previous);
            }
            DeleteObject(pen as _);
        }
        let _ = RestoreDC(hdc, saved_dc);
    }
}

struct QiCutAudioWaveformLayout {
    left: i32,
    right: i32,
    row_y: i32,
    row_height_px: i32,
    source_in_us: u64,
    source_out_us: u64,
    volume: f64,
    peak_reference: f32,
}

unsafe fn qicut_draw_audio_waveform(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    layout: QiCutAudioWaveformLayout,
    points: &[qicut_render::QiCutWaveformPoint],
) {
    let width = (layout.right - layout.left).max(0) as usize;
    let source_duration_us = layout.source_out_us.saturating_sub(layout.source_in_us);
    if width < 4 || layout.row_height_px < 9 || source_duration_us == 0 {
        return;
    }
    let columns = super::qicut_timeline_waveform::qicut_peak_columns(
        points,
        layout.source_in_us..layout.source_out_us,
        width,
    );

    unsafe {
        let pen = CreatePen(PS_SOLID, 1, QICUT_AUDIO_WAVEFORM);
        if pen.is_null() {
            return;
        }
        let previous = SelectObject(hdc, pen as _);
        if previous.is_null() || previous as isize == -1 {
            DeleteObject(pen as _);
            return;
        }
        let peak_height = super::qicut_timeline_waveform::qicut_timeline_waveform_peak_height(
            layout.row_height_px,
        );
        let volume = if layout.volume.is_finite() {
            layout.volume.clamp(0.0, 5.0) as f32
        } else {
            1.0
        };
        let center_y = layout.row_y + layout.row_height_px / 2;
        let top_limit = layout.row_y + 4;
        let bottom_limit = layout.row_y + layout.row_height_px - 4;
        for (index, bounds) in columns.into_iter().enumerate() {
            let Some((minimum, maximum)) = bounds else {
                continue;
            };
            let amplitude = minimum.abs().max(maximum.abs()).clamp(0.0, 1.0);
            if amplitude == 0.0 || layout.peak_reference <= 0.0 || volume <= 0.0 {
                continue;
            }
            let level = super::qicut_timeline_waveform::qicut_timeline_waveform_display_level(
                amplitude / layout.peak_reference
                    * super::qicut_timeline_waveform::QICUT_WAVEFORM_NORMALIZED_PEAK_LEVEL,
                volume,
            );
            let bar_height = (level * peak_height).round() as i32;
            let rendered_height = bar_height.max(1);
            let top = center_y
                .saturating_sub(rendered_height / 2)
                .clamp(top_limit, bottom_limit);
            let bottom = top
                .saturating_add(rendered_height)
                .clamp(top.saturating_add(1), bottom_limit);
            let x = layout.left + index as i32;
            let _ = MoveToEx(hdc, x, top, std::ptr::null_mut());
            let _ = LineTo(hdc, x, bottom);
        }
        SelectObject(hdc, previous);
        DeleteObject(pen as _);
    }
}

unsafe fn qicut_draw_timeline_audio_gain_line(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    track: &QiCutTrack,
    clip_bounds: RECT,
    gain: f64,
) {
    let area_top = super::qicut_timeline_audio_gain::qicut_audio_gain_band_top(
        track.kind,
        clip_bounds.top,
        clip_bounds.bottom,
    );
    let area_height = clip_bounds.bottom.saturating_sub(area_top);
    let line_left = clip_bounds.left.saturating_add(3);
    let line_right = clip_bounds.right.saturating_sub(3);
    if area_height < 8 || line_right.saturating_sub(line_left) < 12 {
        return;
    }
    let line_y = area_top
        .saturating_add(
            super::qicut_timeline_audio_gain::qicut_audio_gain_line_offset(gain, area_height),
        )
        .clamp(
            area_top.saturating_add(4),
            clip_bounds.bottom.saturating_sub(4),
        );
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: line_left,
                top: line_y.saturating_sub(1),
                right: line_right,
                bottom: line_y.saturating_add(2),
            },
            QICUT_PANEL,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: line_left,
                top: line_y,
                right: line_right,
                bottom: line_y.saturating_add(1),
            },
            QICUT_TEXT,
        );
        let label = super::qicut_timeline_audio_gain::qicut_audio_gain_label(gain);
        let label_width = label.chars().count() as i32 * 7 + 8;
        if line_right.saturating_sub(line_left) >= label_width + 16 {
            let label_left = line_right.saturating_sub(label_width);
            qicut_fill_rect(
                hdc,
                RECT {
                    left: label_left,
                    top: line_y.saturating_sub(8),
                    right: line_right,
                    bottom: line_y.saturating_add(8),
                },
                0x00110F0E,
            );
            qicut_draw_text(
                hdc,
                label_left.saturating_add(4),
                line_y.saturating_sub(7),
                &label,
                QICUT_TEXT,
            );
        }
    }
}

pub(super) unsafe fn qicut_draw_frame(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (target_width as f64 / preview.width as f64)
        .min(target_height as f64 / preview.height as f64);
    let width = (preview.width as f64 * scale).round() as i32;
    let height = (preview.height as f64 * scale).round() as i32;
    let left = target.left + (target_width - width) / 2;
    let top = target.top + (target_height - height) / 2;
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: preview.width as i32,
            biHeight: -(preview.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: preview.bgra_pixels.len().min(u32::MAX as usize) as u32,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    unsafe {
        let saved_dc = SaveDC(hdc);
        SetStretchBltMode(hdc, HALFTONE);
        SetBrushOrgEx(hdc, 0, 0, std::ptr::null_mut());
        StretchDIBits(
            hdc,
            left,
            top,
            width,
            height,
            0,
            0,
            preview.width as i32,
            preview.height as i32,
            preview.bgra_pixels.as_ptr().cast::<c_void>(),
            &bitmap,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if saved_dc != 0 {
            RestoreDC(hdc, saved_dc);
        }
    }
}

unsafe fn qicut_draw_frame_cover(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let target_aspect = target_width as f64 / target_height as f64;
    let source_aspect = preview.width as f64 / preview.height as f64;
    let (source_x, source_y, source_width, source_height) = if source_aspect > target_aspect {
        let source_width = (preview.height as f64 * target_aspect)
            .round()
            .clamp(1.0, f64::from(preview.width)) as i32;
        (
            (preview.width as i32 - source_width) / 2,
            0,
            source_width,
            preview.height as i32,
        )
    } else {
        let source_height = (preview.width as f64 / target_aspect)
            .round()
            .clamp(1.0, f64::from(preview.height)) as i32;
        (
            0,
            (preview.height as i32 - source_height) / 2,
            preview.width as i32,
            source_height,
        )
    };
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: preview.width as i32,
            biHeight: -(preview.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: preview.bgra_pixels.len().min(u32::MAX as usize) as u32,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    unsafe {
        StretchDIBits(
            hdc,
            target.left,
            target.top,
            target_width,
            target_height,
            source_x,
            source_y,
            source_width,
            source_height,
            preview.bgra_pixels.as_ptr().cast::<c_void>(),
            &bitmap,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

unsafe fn qicut_draw_frame_cover_rounded(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
    radius: i32,
) {
    if target.right <= target.left || target.bottom <= target.top {
        return;
    }
    let radius = radius
        .max(0)
        .min(((target.right - target.left).min(target.bottom - target.top) / 2).max(0));
    if radius == 0 {
        unsafe { qicut_draw_frame_cover(hdc, preview, target) };
        return;
    }
    let saved_dc = unsafe { SaveDC(hdc) };
    let clip_region = unsafe {
        CreateRoundRectRgn(
            target.left,
            target.top,
            target.right,
            target.bottom,
            radius * 2,
            radius * 2,
        )
    };
    let clipped =
        saved_dc != 0 && !clip_region.is_null() && unsafe { SelectClipRgn(hdc, clip_region) } != 0;
    if !clipped && saved_dc != 0 {
        unsafe { RestoreDC(hdc, saved_dc) };
    }
    if !clip_region.is_null() {
        unsafe { DeleteObject(clip_region.cast()) };
    }
    unsafe { qicut_draw_frame_cover(hdc, preview, target) };
    if clipped {
        unsafe { RestoreDC(hdc, saved_dc) };
    }
}

unsafe fn qicut_draw_review_region(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
    region: QiCutReviewRegion,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (target_width as f64 / preview.width as f64)
        .min(target_height as f64 / preview.height as f64);
    let image_width = (preview.width as f64 * scale).round() as i32;
    let image_height = (preview.height as f64 * scale).round() as i32;
    let image_left = target.left + (target_width - image_width) / 2;
    let image_top = target.top + (target_height - image_height) / 2;
    let left = image_left + (region.x * image_width as f64).round() as i32;
    let top = image_top + (region.y * image_height as f64).round() as i32;
    let right = image_left + ((region.x + region.width) * image_width as f64).round() as i32;
    let bottom = image_top + ((region.y + region.height) * image_height as f64).round() as i32;
    let pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_ACCENT) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let previous = SelectObject(hdc, pen as _);
        let _ = MoveToEx(hdc, left, top, std::ptr::null_mut());
        let _ = LineTo(hdc, right, top);
        let _ = LineTo(hdc, right, bottom);
        let _ = LineTo(hdc, left, bottom);
        let _ = LineTo(hdc, left, top);
        SelectObject(hdc, previous);
        DeleteObject(pen as _);
    }
}

unsafe fn qicut_draw_composition_layer_overlay(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
    overlay: qicut_editor::QiCutCompositionLayerOverlay,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (f64::from(target_width) / f64::from(preview.width))
        .min(f64::from(target_height) / f64::from(preview.height));
    let image_width = (f64::from(preview.width) * scale).round() as i32;
    let image_height = (f64::from(preview.height) * scale).round() as i32;
    let image_left = target.left + (target_width - image_width) / 2;
    let image_top = target.top + (target_height - image_height) / 2;
    let image_rect = (
        image_left,
        image_top,
        image_left + image_width,
        image_top + image_height,
    );
    let Some(points) =
        qicut_editor::qicut_composition_layer_overlay_screen_points(image_rect, overlay)
    else {
        return;
    };
    let pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_ACCENT) };
    if pen.is_null() {
        return;
    }
    let saved_dc = unsafe { SaveDC(hdc) };
    if saved_dc != 0 {
        let _ = unsafe {
            IntersectClipRect(hdc, image_rect.0, image_rect.1, image_rect.2, image_rect.3)
        };
    }
    unsafe {
        let previous = SelectObject(hdc, pen as _);
        let _ = MoveToEx(
            hdc,
            points.boundary[0].0,
            points.boundary[0].1,
            std::ptr::null_mut(),
        );
        for (x, y) in points.boundary.iter().skip(1).copied() {
            let _ = LineTo(hdc, x, y);
        }
        let _ = LineTo(hdc, points.boundary[0].0, points.boundary[0].1);
        let top_mid_x = (points.boundary[0].0 + points.boundary[1].0) / 2;
        let top_mid_y = (points.boundary[0].1 + points.boundary[1].1) / 2;
        let _ = MoveToEx(hdc, top_mid_x, top_mid_y, std::ptr::null_mut());
        let _ = LineTo(hdc, points.rotation_handle.0, points.rotation_handle.1);
        SelectObject(hdc, previous);
        DeleteObject(pen as _);
    }
    for (x, y) in points.scale_handles {
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: x - 4,
                    top: y - 4,
                    right: x + 5,
                    bottom: y + 5,
                },
                QICUT_TEXT,
            );
        }
    }
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: points.rotation_handle.0 - 5,
                top: points.rotation_handle.1 - 5,
                right: points.rotation_handle.0 + 6,
                bottom: points.rotation_handle.1 + 6,
            },
            QICUT_ACCENT,
        );
    }
    if let Some(mask_points) = points.mask {
        unsafe { qicut_draw_mask_overlay_points(hdc, image_rect, mask_points) };
    }
    if saved_dc != 0 {
        let _ = unsafe { RestoreDC(hdc, saved_dc) };
    }
}

unsafe fn qicut_draw_clip_mask_overlay(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
    overlay: qicut_editor::QiCutCompositionLayerOverlay,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (f64::from(target_width) / f64::from(preview.width))
        .min(f64::from(target_height) / f64::from(preview.height));
    let image_width = (f64::from(preview.width) * scale).round() as i32;
    let image_height = (f64::from(preview.height) * scale).round() as i32;
    let image_left = target.left + (target_width - image_width) / 2;
    let image_top = target.top + (target_height - image_height) / 2;
    let image_rect = (
        image_left,
        image_top,
        image_left + image_width,
        image_top + image_height,
    );
    if let Some(points) =
        qicut_editor::qicut_composition_layer_overlay_screen_points(image_rect, overlay)
        && let Some(mask_points) = points.mask
    {
        unsafe { qicut_draw_mask_overlay_points(hdc, image_rect, mask_points) };
    }
}

unsafe fn qicut_draw_clip_crop_overlay(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    preview: &QiCutPreviewFrame,
    target: &RECT,
    overlay: qicut_editor::QiCutClipCropOverlay,
) {
    if preview.width == 0 || preview.height == 0 {
        return;
    }
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (f64::from(target_width) / f64::from(preview.width))
        .min(f64::from(target_height) / f64::from(preview.height));
    let image_width = (f64::from(preview.width) * scale).round() as i32;
    let image_height = (f64::from(preview.height) * scale).round() as i32;
    let image_left = target.left + (target_width - image_width) / 2;
    let image_top = target.top + (target_height - image_height) / 2;
    let image_rect = (
        image_left,
        image_top,
        image_left + image_width,
        image_top + image_height,
    );
    let Some(points) = qicut_editor::qicut_clip_crop_overlay_screen_points(image_rect, overlay)
    else {
        return;
    };
    let saved_dc = unsafe { SaveDC(hdc) };
    if saved_dc != 0 {
        let _ = unsafe {
            IntersectClipRect(hdc, image_rect.0, image_rect.1, image_rect.2, image_rect.3)
        };
    }
    let clip_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_TEXT_MUTED) };
    if !clip_pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, clip_pen as _);
            let _ = MoveToEx(
                hdc,
                points.clip_boundary[0].0,
                points.clip_boundary[0].1,
                std::ptr::null_mut(),
            );
            for (x, y) in points.clip_boundary.iter().skip(1).copied() {
                let _ = LineTo(hdc, x, y);
            }
            let _ = LineTo(hdc, points.clip_boundary[0].0, points.clip_boundary[0].1);
            SelectObject(hdc, previous);
            DeleteObject(clip_pen as _);
        }
    }
    let crop_pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_ACCENT) };
    if !crop_pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, crop_pen as _);
            let _ = MoveToEx(
                hdc,
                points.crop_boundary[0].0,
                points.crop_boundary[0].1,
                std::ptr::null_mut(),
            );
            for (x, y) in points.crop_boundary.iter().skip(1).copied() {
                let _ = LineTo(hdc, x, y);
            }
            let _ = LineTo(hdc, points.crop_boundary[0].0, points.crop_boundary[0].1);
            SelectObject(hdc, previous);
            DeleteObject(crop_pen as _);
        }
    }
    for (x, y) in points.edge_handles {
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: x - 5,
                    top: y - 5,
                    right: x + 6,
                    bottom: y + 6,
                },
                QICUT_ACCENT,
            );
        }
    }
    if saved_dc != 0 {
        let _ = unsafe { RestoreDC(hdc, saved_dc) };
    }
}

unsafe fn qicut_draw_mask_overlay_points(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    image_rect: (i32, i32, i32, i32),
    points: qicut_editor::QiCutCompositionLayerMaskOverlayScreenPoints,
) {
    let saved_dc = unsafe { SaveDC(hdc) };
    if saved_dc != 0 {
        let _ = unsafe {
            IntersectClipRect(hdc, image_rect.0, image_rect.1, image_rect.2, image_rect.3)
        };
    }
    let pen = unsafe { CreatePen(PS_SOLID, 2, QICUT_WAVEFORM) };
    if !pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, pen as _);
            let _ = MoveToEx(
                hdc,
                points.boundary[0].0,
                points.boundary[0].1,
                std::ptr::null_mut(),
            );
            for (x, y) in points.boundary.iter().skip(1).copied() {
                let _ = LineTo(hdc, x, y);
            }
            let _ = LineTo(hdc, points.boundary[0].0, points.boundary[0].1);
            if let Some((x, y)) = points.rotation_handle {
                let _ = MoveToEx(
                    hdc,
                    (points.boundary[0].0 + points.boundary[1].0) / 2,
                    (points.boundary[0].1 + points.boundary[1].1) / 2,
                    std::ptr::null_mut(),
                );
                let _ = LineTo(hdc, x, y);
            }
            SelectObject(hdc, previous);
            DeleteObject(pen as _);
        }
    }
    for ((x, y), enabled) in points.resize_handles.into_iter().zip(points.resize_enabled) {
        if enabled {
            unsafe {
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: x - 4,
                        top: y - 4,
                        right: x + 5,
                        bottom: y + 5,
                    },
                    QICUT_WAVEFORM,
                );
            }
        }
    }
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left: points.move_handle.0 - 5,
                top: points.move_handle.1 - 5,
                right: points.move_handle.0 + 6,
                bottom: points.move_handle.1 + 6,
            },
            QICUT_TEXT,
        );
    }
    if let Some((x, y)) = points.rotation_handle {
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: x - 5,
                    top: y - 5,
                    right: x + 6,
                    bottom: y + 6,
                },
                QICUT_WAVEFORM,
            );
        }
    }
    if saved_dc != 0 {
        let _ = unsafe { RestoreDC(hdc, saved_dc) };
    }
}

// The empty monitor is an application welcome card and is never used as a rendered frame.
unsafe fn qicut_draw_welcome_monitor(hdc: windows_sys::Win32::Graphics::Gdi::HDC, frame: RECT) {
    let Some(image) = super::qicut_workspace_layout::qicut_program_image_bounds(frame, 16, 9)
    else {
        return;
    };
    let width = image.right - image.left;
    let height = image.bottom - image.top;
    if width < 80 || height < 45 {
        return;
    }
    unsafe {
        for row in 0..64 {
            let mix = |a: u32, b: u32| (a * (63 - row) + b * row) / 63;
            let color = mix(255, 38) | (mix(183, 23) << 8) | (mix(30, 53) << 16);
            qicut_fill_rect(
                hdc,
                RECT {
                    left: image.left,
                    top: image.top + height * row as i32 / 64,
                    right: image.right,
                    bottom: image.top + height * (row as i32 + 1) / 64,
                },
                color,
            );
        }
        let sun_size = (height / 5).max(4);
        let sun = RECT {
            left: image.left + width / 2 - sun_size / 2,
            top: image.top + height * 46 / 100,
            right: image.left + width / 2 + sun_size / 2,
            bottom: image.top + height * 46 / 100 + sun_size,
        };
        let brush = CreateSolidBrush(0x00CC_F5FF);
        let pen = CreatePen(PS_SOLID, 1, 0x00CC_F5FF);
        if !brush.is_null() && !pen.is_null() {
            let old_brush = SelectObject(hdc, brush.cast());
            let old_pen = SelectObject(hdc, pen.cast());
            windows_sys::Win32::Graphics::Gdi::Ellipse(
                hdc, sun.left, sun.top, sun.right, sun.bottom,
            );
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_brush);
        }
        if !brush.is_null() {
            DeleteObject(brush.cast());
        }
        if !pen.is_null() {
            DeleteObject(pen.cast());
        }
        for (color, points) in [
            (
                0x003A_2443,
                [0, 77, 16, 61, 31, 79, 43, 68, 56, 82, 75, 70, 100, 88],
            ),
            (
                0x0020_1328,
                [0, 86, 21, 75, 39, 90, 55, 78, 80, 91, 100, 81, 100, 100],
            ),
        ] {
            let mut polygon: Vec<POINT> = points
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| POINT {
                    x: image.left + width * p[0] / 100,
                    y: image.top + height * p[1] / 100,
                })
                .collect();
            polygon.push(POINT {
                x: image.right,
                y: image.bottom,
            });
            polygon.push(POINT {
                x: image.left,
                y: image.bottom,
            });
            let brush = CreateSolidBrush(color);
            let pen = CreatePen(PS_SOLID, 1, color);
            if !brush.is_null() && !pen.is_null() {
                let old_brush = SelectObject(hdc, brush.cast());
                let old_pen = SelectObject(hdc, pen.cast());
                Polygon(hdc, polygon.as_ptr(), polygon.len() as i32);
                SelectObject(hdc, old_pen);
                SelectObject(hdc, old_brush);
            }
            if !brush.is_null() {
                DeleteObject(brush.cast());
            }
            if !pen.is_null() {
                DeleteObject(pen.cast());
            }
        }
        for (caption, size, weight, y) in [
            (
                "SUMMER ROAD TRIP",
                (height / 10).clamp(16, 72),
                700,
                height / 6,
            ),
            (
                "Chapter 03 — Golden hour",
                (height / 25).clamp(10, 30),
                400,
                height * 33 / 100,
            ),
        ] {
            let mut description = LOGFONTW {
                lfHeight: -size,
                lfWeight: weight,
                ..LOGFONTW::default()
            };
            description.lfFaceName[..8].copy_from_slice(&[83, 101, 103, 111, 101, 32, 85, 73]);
            let font = CreateFontIndirectW(&description);
            if font.is_null() {
                continue;
            }
            let previous = SelectObject(hdc, font.cast());
            let wide = caption.encode_utf16().collect::<Vec<_>>();
            let mut extent = windows_sys::Win32::Foundation::SIZE::default();
            windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut extent,
            );
            qicut_draw_text(
                hdc,
                image.left + (width - extent.cx) / 2,
                image.top + y,
                caption,
                0x00FF_FFFF,
            );
            SelectObject(hdc, previous);
            DeleteObject(font.cast());
        }
    }
}
unsafe fn qicut_draw_panel_border(hdc: windows_sys::Win32::Graphics::Gdi::HDC, rect: RECT) {
    unsafe { qicut_draw_panel_border_with_radius(hdc, rect, 12) };
}

unsafe fn qicut_draw_panel_border_with_radius(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    corner_diameter: i32,
) {
    if rect.right <= rect.left + 2 || rect.bottom <= rect.top + 2 {
        return;
    }
    if super::qicut_d2d::qicut_d2d_stroke_rounded_rect(
        hdc,
        rect,
        QICUT_PANEL_EDGE,
        (corner_diameter as f32) * 0.5,
        1.0,
        1.0,
    ) {
        return;
    }
    let pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_PANEL_EDGE) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let old_pen = SelectObject(hdc, pen.cast());
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            corner_diameter,
            corner_diameter,
        );
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen.cast());
    }
}

/// Paint a rounded workspace surface with an anti-aliased Direct2D edge.
unsafe fn qicut_fill_round_rect(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
    radius: i32,
) {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    if super::qicut_d2d::qicut_d2d_fill_rounded_rect(
        hdc,
        rect,
        color,
        (radius as f32) * 0.5,
        1.0,
    ) {
        return;
    }
    let brush = unsafe { CreateSolidBrush(color) };
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    if brush.is_null() || pen.is_null() {
        if !brush.is_null() {
            unsafe { DeleteObject(brush.cast()) };
        }
        if !pen.is_null() {
            unsafe { DeleteObject(pen.cast()) };
        }
        return;
    }
    unsafe {
        let old_brush = SelectObject(hdc, brush.cast());
        let old_pen = SelectObject(hdc, pen.cast());
        RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius,
            radius,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen.cast());
        DeleteObject(brush.cast());
    }
}

/// Paint a subtle left-to-right media strip gradient while preserving its identifying hue.
unsafe fn qicut_fill_clip_gradient(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
) {
    let height = rect.bottom - rect.top;
    if height <= 0 || rect.right <= rect.left {
        return;
    }
    let brighter = qicut_timeline_clip_gradient_end_color(color);
    let vertex = |x, y, color: COLORREF| TRIVERTEX {
        x,
        y,
        Red: ((color & 0xff) as u16) << 8,
        Green: (((color >> 8) & 0xff) as u16) << 8,
        Blue: (((color >> 16) & 0xff) as u16) << 8,
        Alpha: 0,
    };
    let vertices = [
        vertex(rect.left, rect.top, color),
        vertex(rect.right, rect.bottom, brighter),
    ];
    let gradient = GRADIENT_RECT {
        UpperLeft: 0,
        LowerRight: 1,
    };
    if unsafe {
        GradientFill(
            hdc,
            vertices.as_ptr(),
            vertices.len() as u32,
            (&gradient as *const GRADIENT_RECT).cast::<c_void>(),
            1,
            GRADIENT_FILL_RECT_H,
        )
    } != 0
    {
        return;
    }
    for band in 0..8 {
        let top = rect.top + height * band / 8;
        let bottom = rect.top + height * (band + 1) / 8;
        if bottom <= top {
            continue;
        }
        let shade = |shift: u32| {
            let channel = (color >> shift) & 0xff;
            (channel * (100 - band as u32 * 3) / 100) << shift
        };
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    top,
                    bottom,
                    ..rect
                },
                shade(0) | shade(8) | shade(16),
            );
        }
    }
}

unsafe fn qicut_draw_timeline_card_border(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: RECT,
    color: COLORREF,
    radius: i32,
) {
    if rect.right <= rect.left + 2 || rect.bottom <= rect.top + 2 {
        return;
    }
    if super::qicut_d2d::qicut_d2d_stroke_rounded_rect(hdc, rect, color, radius as f32, 1.0, 1.0) {
        return;
    }
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    if pen.is_null() {
        return;
    }
    unsafe {
        let old_pen = SelectObject(hdc, pen.cast());
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen.cast());
    }
}

fn qicut_timeline_clip_edge_color(color: COLORREF) -> COLORREF {
    let lighten = |shift: u32| {
        let channel = (color >> shift) & 0xff;
        (channel + ((255 - channel) * 18 / 100)) << shift
    };
    lighten(0) | lighten(8) | lighten(16)
}

fn qicut_timeline_clip_gradient_end_color(color: COLORREF) -> COLORREF {
    // DaVinci Resolve-style subtle tonal lift without shifting track hues into rainbow purple.
    let lift = |shift: u32| {
        let channel = (color >> shift) & 0xff;
        (channel + ((255 - channel) * 8 / 100)) << shift
    };
    lift(0) | lift(8) | lift(16)
}

unsafe fn qicut_fill_rect(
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

/// Draw a slim DaVinci Resolve-style anti-aliased vertical scrollbar for library tabs.
unsafe fn qicut_draw_library_scrollbar(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    panel_width: i32,
    top: i32,
    bottom: i32,
    total_rows: usize,
    visible_rows: usize,
    scroll_row: usize,
) {
    if visible_rows == 0 || total_rows <= visible_rows || bottom <= top + 24 {
        return;
    }
    let track = RECT {
        left: panel_width - 7,
        top: top + 2,
        right: panel_width - 2,
        bottom: bottom - 2,
    };
    let track_height = (track.bottom - track.top).max(1);
    let thumb_height =
        ((track_height as f64) * (visible_rows as f64 / total_rows as f64)).round() as i32;
    let thumb_height = thumb_height.clamp(24, track_height);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    let clamped_scroll = scroll_row.min(max_scroll);
    let travel = (track_height - thumb_height).max(0);
    let thumb_top = if max_scroll == 0 {
        track.top
    } else {
        track.top + ((travel as f64) * (clamped_scroll as f64 / max_scroll as f64)).round() as i32
    };
    let thumb = RECT {
        left: track.left,
        top: thumb_top,
        right: track.right,
        bottom: (thumb_top + thumb_height).min(track.bottom),
    };
    if !super::qicut_d2d::qicut_d2d_fill_rounded_rect(hdc, track, QICUT_CANVAS, 2.5, 0.7) {
        unsafe { qicut_fill_round_rect(hdc, track, QICUT_CANVAS, 5) };
    }
    if !super::qicut_d2d::qicut_d2d_fill_rounded_rect(hdc, thumb, QICUT_BORDER, 2.5, 1.0) {
        unsafe { qicut_fill_round_rect(hdc, thumb, QICUT_BORDER, 5) };
    }
}

unsafe fn qicut_draw_search_icon(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    color: COLORREF,
) {
    if super::qicut_d2d::qicut_d2d_draw_search_icon(hdc, x, y, color) {
        return;
    }
    let pen = unsafe { CreatePen(PS_SOLID, 2, color) };
    if pen.is_null() {
        return;
    }
    let previous_pen = unsafe { SelectObject(hdc, pen.cast()) };
    let previous_brush = unsafe { SelectObject(hdc, GetStockObject(NULL_BRUSH)) };
    unsafe {
        Ellipse(hdc, x, y, x + 9, y + 9);
        MoveToEx(hdc, x + 7, y + 7, std::ptr::null_mut());
        LineTo(hdc, x + 12, y + 12);
        SelectObject(hdc, previous_brush);
        SelectObject(hdc, previous_pen);
        DeleteObject(pen.cast());
    }
}

unsafe fn qicut_draw_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    text: &str,
    color: COLORREF,
) {
    let wide = super::qicut_localization::qicut_translate(text)
        .encode_utf16()
        .collect::<Vec<_>>();
    let length = wide.len().min(i32::MAX as usize) as i32;
    unsafe {
        SetTextColor(hdc, color);
        TextOutW(hdc, x, y, wide.as_ptr(), length);
    }
}

fn qicut_selected_sequence(state: &QiCutDesktopState) -> Option<&QiCutSequence> {
    let project: &QiCutProject = state.project.as_ref()?;
    project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
}

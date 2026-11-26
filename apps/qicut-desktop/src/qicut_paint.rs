use std::{ffi::c_void, mem::size_of};

use qicut_project::{
    QiCutAssetKind, QiCutCanvasNode, QiCutCanvasNodeKind, QiCutClipSource, QiCutEffect,
    QiCutProject, QiCutReviewRegion, QiCutSequence, QiCutTrack, QiCutTrackKind,
};
use windows_sys::Win32::{
    Foundation::{COLORREF, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreatePen, CreateSolidBrush, DIB_RGB_COLORS,
        DeleteObject, FillRect, LineTo, MoveToEx, PS_SOLID, SRCCOPY, SelectObject, SetBkMode,
        SetTextColor, StretchDIBits, TRANSPARENT, TextOutW,
    },
};

use super::qicut_editor::{QiCutDesktopState, QiCutPreviewFrame};

const QICUT_PANEL: COLORREF = 0x001C1B1A;
const QICUT_PANEL_ALT: COLORREF = 0x00262422;
const QICUT_CANVAS: COLORREF = 0x00110F0E;
// Map the dark desktop surface/border tokens to QiCut's established charcoal palette and keep its cobalt accent.
const QICUT_ACCENT: COLORREF = 0x003878F0;
const QICUT_CLIP: COLORREF = 0x00254CA3;
const QICUT_CLIP_SELECTED: COLORREF = 0x003878F0;
const QICUT_CAPTION: COLORREF = 0x003C7468;
const QICUT_WAVEFORM: COLORREF = 0x0062CFC5;
const QICUT_TEXT: COLORREF = 0x00E6E1DC;
const QICUT_TEXT_MUTED: COLORREF = 0x00958F89;
const QICUT_BORDER: COLORREF = 0x00383430;

pub(super) unsafe fn qicut_draw_workspace(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    client: &RECT,
    state: &QiCutDesktopState,
) {
    if state.canvas_panel_open {
        unsafe { qicut_draw_canvas_workspace(hdc, client, state) };
        return;
    }
    let width = client.right.max(0);
    let height = client.bottom.max(0);
    let left_width = 220;
    let right_width = 280;
    let toolbar_bottom = 46;
    let timeline_top = super::qicut_timeline::qicut_timeline_top(height);
    let preview_right = (width - right_width).max(left_width + 180);
    let timeline_left = left_width + 170;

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
        qicut_fill_rect(
            hdc,
            RECT {
                left: 0,
                top: toolbar_bottom,
                right: left_width,
                bottom: timeline_top,
            },
            QICUT_PANEL_ALT,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: left_width,
                top: toolbar_bottom,
                right: preview_right,
                bottom: timeline_top,
            },
            QICUT_CANVAS,
        );
        qicut_fill_rect(
            hdc,
            RECT {
                left: preview_right,
                top: toolbar_bottom,
                right: width,
                bottom: timeline_top,
            },
            QICUT_PANEL_ALT,
        );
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
            left_width,
            preview_right,
            toolbar_bottom,
            timeline_top,
        );
        qicut_draw_inspector(hdc, state, preview_right, width, timeline_top);
        qicut_draw_timeline(
            hdc,
            state,
            timeline_left,
            preview_right,
            timeline_top,
            height,
        );
        qicut_draw_text(hdc, 10, height - 19, &state.status, QICUT_TEXT_MUTED);
        if state.busy {
            qicut_draw_text(hdc, width - 150, height - 19, "WORKING…", QICUT_ACCENT);
        }
    }
}

unsafe fn qicut_draw_canvas_workspace(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    client: &RECT,
    state: &QiCutDesktopState,
) {
    let width = client.right.max(0);
    let height = client.bottom.max(0);
    let right_width = 280;
    let left_width = 220;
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
    use super::qicut_editor::{
        QICUT_CANVAS_CARD_HEIGHT, QICUT_CANVAS_CARD_WIDTH, QICUT_CANVAS_ORIGIN_X,
        QICUT_CANVAS_ORIGIN_Y,
    };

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
    let origin_x = QICUT_CANVAS_ORIGIN_X + state.canvas_pan_x;
    let origin_y = QICUT_CANVAS_ORIGIN_Y + state.canvas_pan_y;
    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, QICUT_BORDER) };
    if !grid_pen.is_null() {
        unsafe {
            let previous = SelectObject(hdc, grid_pen as _);
            let mut x = content.left + (origin_x - content.left).rem_euclid(32);
            while x < content.right {
                let _ = MoveToEx(hdc, x, content.top, std::ptr::null_mut());
                let _ = LineTo(hdc, x, content.bottom);
                x += 32;
            }
            let mut y = content.top + (origin_y - content.top).rem_euclid(32);
            while y < content.bottom {
                let _ = MoveToEx(hdc, content.left, y, std::ptr::null_mut());
                let _ = LineTo(hdc, content.right, y);
                y += 32;
            }
            SelectObject(hdc, previous);
            DeleteObject(grid_pen as _);
        }
    }
    let visible_nodes = board
        .nodes
        .iter()
        .filter_map(|node| {
            let rect = qicut_canvas_node_rect(
                node,
                origin_x,
                origin_y,
                QICUT_CANVAS_CARD_WIDTH,
                QICUT_CANVAS_CARD_HEIGHT,
            );
            (rect.right > content.left
                && rect.left < content.right
                && rect.bottom > content.top
                && rect.top < content.bottom)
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
        let clipped = RECT {
            left: rect.left.max(content.left),
            top: rect.top.max(content.top),
            right: rect.right.min(content.right),
            bottom: rect.bottom.min(content.bottom),
        };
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
        let clipped = RECT {
            left: rect.left.max(content.left),
            top: rect.top.max(content.top),
            right: rect.right.min(content.right),
            bottom: rect.bottom.min(content.bottom),
        };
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
            .and_then(|key| state.canvas_thumbnail_cache.get(key));
        let thumbnail_failed = thumbnail_key
            .as_ref()
            .is_some_and(|key| state.canvas_thumbnail_failed.contains(key));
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
    unsafe {
        qicut_draw_text(
            hdc,
            content.left + 16,
            content.bottom - 24,
            "Drag cards · Shift-click to select/connect · Group to organize · Wheel to pan",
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
}

fn qicut_canvas_node_rect(
    node: &QiCutCanvasNode,
    origin_x: i32,
    origin_y: i32,
    default_width: i32,
    default_height: i32,
) -> RECT {
    let left = origin_x.saturating_add(node.x_px.round() as i32);
    let top = origin_y.saturating_add(node.y_px.round() as i32);
    let is_group = matches!(&node.kind, QiCutCanvasNodeKind::Group { .. });
    let width = node
        .width_px
        .unwrap_or(f64::from(default_width))
        .round()
        .clamp(160.0, if is_group { 8_000.0 } else { 360.0 }) as i32;
    let height = node
        .height_px
        .unwrap_or(f64::from(default_height))
        .round()
        .clamp(96.0, if is_group { 8_000.0 } else { 240.0 }) as i32;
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
) -> Option<(String, String)> {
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
        .then(|| (asset.id.clone(), asset.relative_path.clone()))
}

fn qicut_canvas_node_labels(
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
        qicut_draw_text(hdc, 16, 60, "MEDIA", QICUT_TEXT);
        if let Some(project) = state.project.as_ref() {
            let filter = state.media_search.trim().to_lowercase();
            let assets: Vec<_> = project
                .assets
                .iter()
                .filter(|asset| super::qicut_editor::qicut_asset_matches_search(asset, &filter))
                .collect();
            let filtered_count = assets.len();
            qicut_draw_text(hdc, 16, 86, &project.name, QICUT_ACCENT);
            qicut_draw_text(
                hdc,
                16,
                108,
                &format!("{} / {} assets", filtered_count, project.assets.len()),
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(hdc, 16, 128, "FILTER · name, path, type", QICUT_TEXT_MUTED);
            let list_bottom = bottom - 44;
            let visible_rows = ((list_bottom - super::QICUT_MEDIA_LIST_TOP).max(0)
                / super::QICUT_MEDIA_ROW_HEIGHT) as usize;
            let start = state.media_asset_scroll.min(assets.len());
            for (row, asset) in assets.iter().skip(start).take(visible_rows).enumerate() {
                let y = super::QICUT_MEDIA_LIST_TOP + row as i32 * super::QICUT_MEDIA_ROW_HEIGHT;
                let selected = state.selected_asset_id.as_ref() == Some(&asset.id);
                qicut_fill_rect(
                    hdc,
                    RECT {
                        left: 10,
                        top: y - 4,
                        right: panel_width - 10,
                        bottom: y + 42,
                    },
                    if selected {
                        QICUT_CLIP_SELECTED
                    } else {
                        QICUT_PANEL
                    },
                );
                let thumbnail_key =
                    matches!(asset.kind, QiCutAssetKind::Image | QiCutAssetKind::Video)
                        .then(|| (asset.id.clone(), asset.relative_path.clone()));
                let text_left = if let Some(key) = thumbnail_key.as_ref() {
                    let thumbnail_rect = RECT {
                        left: 14,
                        top: y - 1,
                        right: 56,
                        bottom: y + 35,
                    };
                    qicut_fill_rect(hdc, thumbnail_rect, 0x00110F0E);
                    if let Some(thumbnail) = state.canvas_thumbnail_cache.get(key) {
                        qicut_draw_frame(hdc, thumbnail, &thumbnail_rect);
                    }
                    62
                } else {
                    16
                };
                let text_capacity = ((panel_width - text_left - 16).max(32) / 7) as usize;
                qicut_draw_text(
                    hdc,
                    text_left,
                    y,
                    &qicut_canvas_truncate(
                        &format!("{:?} · {}", asset.kind, asset.id),
                        text_capacity,
                    ),
                    QICUT_TEXT,
                );
                qicut_draw_text(
                    hdc,
                    text_left,
                    y + 17,
                    &qicut_canvas_truncate(&asset.relative_path, text_capacity),
                    QICUT_TEXT_MUTED,
                );
            }
            if assets.is_empty() {
                qicut_draw_text(
                    hdc,
                    16,
                    super::QICUT_MEDIA_LIST_TOP + 6,
                    if project.assets.is_empty() {
                        "Use Add Media to import footage."
                    } else {
                        "No assets match this filter."
                    },
                    QICUT_TEXT_MUTED,
                );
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

unsafe fn qicut_draw_preview_panel(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
) {
    unsafe {
        let sequence = qicut_selected_sequence(state);
        qicut_draw_text(
            hdc,
            left + 18,
            top + 20,
            sequence.map_or("PREVIEW", |sequence| sequence.name.as_str()),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 18,
            top + 42,
            &format!("{} us", state.playhead_us),
            QICUT_TEXT_MUTED,
        );
        let frame_rect = RECT {
            left: left + 18,
            top: top + 60,
            right: (right - 18).max(left + 40),
            bottom: (bottom - 18).max(top + 100),
        };
        qicut_fill_rect(hdc, frame_rect, QICUT_CANVAS);
        if let Some(preview) = state.preview.as_ref() {
            qicut_draw_frame(hdc, preview, &frame_rect);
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
                qicut_draw_review_region(hdc, preview, &frame_rect, region);
            }
        } else {
            qicut_draw_text(
                hdc,
                frame_rect.left + 20,
                frame_rect.top + 30,
                if state
                    .status
                    .starts_with("Preparing silent preview playback")
                {
                    "Preparing silent playback frames…"
                } else {
                    "Render a frame to preview the current edit."
                },
                QICUT_TEXT_MUTED,
            );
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
    unsafe {
        qicut_fill_rect(
            hdc,
            RECT {
                left,
                top: 47,
                right: left + 1,
                bottom,
            },
            QICUT_BORDER,
        );
        qicut_draw_text(hdc, left + 16, 60, "INSPECTOR", QICUT_TEXT);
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
            if bottom < 440 || right - left < 212 {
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
                386,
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
                410,
                "Save creates one undoable edit.",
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
            qicut_draw_text(hdc, left + 16, 92, "CAPTIONS", QICUT_TEXT_MUTED);
            qicut_draw_text(
                hdc,
                left + 16,
                114,
                "Add a cue at the current playhead.",
                QICUT_TEXT_MUTED,
            );
            qicut_draw_text(
                hdc,
                left + 16,
                180,
                "QiCut creates a caption track when needed.",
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
            &format!("Start: {:.3}s", clip.start_us as f64 / 1_000_000.0),
            QICUT_TEXT,
        );
        qicut_draw_text(
            hdc,
            left + 16,
            166,
            &format!("Length: {:.3}s", duration as f64 / 1_000_000.0),
            QICUT_TEXT,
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
            qicut_draw_inspector_toggle_row(hdc, left, right, 346, "Enabled", clip.enabled);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                370,
                &format!(
                    "Fade in: {:.2}s",
                    clip.audio_fade_in_us as f64 / 1_000_000.0
                ),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                394,
                &format!(
                    "Fade out: {:.2}s",
                    clip.audio_fade_out_us as f64 / 1_000_000.0
                ),
            );
        } else {
            qicut_draw_inspector_toggle_row(hdc, left, right, 226, "Enabled", clip.enabled);
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                250,
                &format!(
                    "Fade in: {:.2}s",
                    clip.audio_fade_in_us as f64 / 1_000_000.0
                ),
            );
            qicut_draw_inspector_step_row(
                hdc,
                left,
                right,
                274,
                &format!(
                    "Fade out: {:.2}s",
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
                298,
                "Click −/+ to edit · Ctrl+Z to undo",
                QICUT_TEXT_MUTED,
            );
        }
        if supports_visual {
            qicut_draw_inspector_mode_tabs(hdc, state, left, right);
            match state.inspector_mode {
                super::qicut_editor::QiCutDesktopInspectorMode::Animation => {
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        440,
                        "ANIMATION · Set adds a playhead keyframe",
                        QICUT_TEXT_MUTED,
                    );
                    qicut_draw_text(
                        hdc,
                        left + 16,
                        562,
                        "Static base · scale relative to sequence",
                        QICUT_TEXT_MUTED,
                    );
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Color => {
                    qicut_draw_inspector_color(
                        hdc,
                        state,
                        left,
                        right,
                        bottom,
                        &clip.visual.color_adjust,
                    )
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Effects => {
                    qicut_draw_inspector_effects(
                        hdc,
                        state,
                        left,
                        right,
                        bottom,
                        &clip.visual.effects,
                    )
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
                super::qicut_editor::QiCutDesktopInspectorMode::Crop => {
                    qicut_draw_inspector_crop(hdc, left, right, bottom, clip.visual.crop)
                }
                super::qicut_editor::QiCutDesktopInspectorMode::Transform => {
                    qicut_draw_inspector_anchor(hdc, left, right, bottom, clip.visual.anchor)
                }
            }
        }
    }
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
            Some(QiCutCanvasNodeKind::Note { .. }) => {
                qicut_draw_text(hdc, left + 16, 132, "NOTE TEXT", QICUT_TEXT_MUTED);
                qicut_draw_text(hdc, left + 16, 286, "TITLE", QICUT_TEXT_MUTED);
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
                qicut_draw_text(hdc, left + 16, 286, "TITLE", QICUT_TEXT_MUTED);
                qicut_draw_text(
                    hdc,
                    left + 16,
                    416,
                    "Save Brief stores the prompt and title.",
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
    use super::qicut_editor::{QICUT_INSPECTOR_MODE_TOP, QiCutDesktopInspectorMode};

    for (mode, rect, label) in [
        (
            QiCutDesktopInspectorMode::Animation,
            RECT {
                left: left + 8,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 46,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "ANIM",
        ),
        (
            QiCutDesktopInspectorMode::Color,
            RECT {
                left: left + 50,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 92,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "COLOR",
        ),
        (
            QiCutDesktopInspectorMode::Effects,
            RECT {
                left: left + 96,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 124,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "FX",
        ),
        (
            QiCutDesktopInspectorMode::Blend,
            RECT {
                left: left + 128,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 170,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "BLEND",
        ),
        (
            QiCutDesktopInspectorMode::Crop,
            RECT {
                left: left + 174,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 212,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "CROP",
        ),
        (
            QiCutDesktopInspectorMode::Transform,
            RECT {
                left: left + 216,
                top: QICUT_INSPECTOR_MODE_TOP,
                right: left + 264,
                bottom: QICUT_INSPECTOR_MODE_TOP + 20,
            },
            "ANCHOR",
        ),
    ] {
        unsafe {
            qicut_draw_inspector_button(
                hdc,
                rect,
                label,
                if state.inspector_mode == mode {
                    QICUT_ACCENT
                } else {
                    QICUT_TEXT_MUTED
                },
            );
        }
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
        QICUT_INSPECTOR_PANEL_TOP,
    };

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            "ANCHOR OFFSET · BOX CENTER (PX)",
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
        let rows = [("X", anchor.x_offset_px), ("Y", anchor.y_offset_px)];
        let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_ANCHOR_LIST_TOP).max(0)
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
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_CROP_LIST_TOP, QICUT_INSPECTOR_CROP_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            "RECTANGULAR CROP · INSET (%)",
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
            ("Top", crop.top_percent),
            ("Right", crop.right_percent),
            ("Bottom", crop.bottom_percent),
            ("Left", crop.left_percent),
        ];
        let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_CROP_LIST_TOP).max(0)
            / QICUT_INSPECTOR_CROP_ROW_HEIGHT;
        for (row, (label, value)) in rows.iter().take(visible_rows as usize).enumerate() {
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
                &format!("{label}: {value:+.1}%"),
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
            QICUT_INSPECTOR_CROP_LIST_TOP + QICUT_INSPECTOR_CROP_ROW_HEIGHT * 4 + 2,
            "Insets are relative to the fitted clip box.",
            QICUT_TEXT_MUTED,
        );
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

    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_PANEL_TOP,
            "COLOR ADJUST · SDR",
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

unsafe fn qicut_draw_inspector_effects(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    state: &QiCutDesktopState,
    left: i32,
    right: i32,
    timeline_top: i32,
    effects: &[QiCutEffect],
) {
    use super::qicut_editor::{
        QICUT_INSPECTOR_EFFECT_ADD_TOP, QICUT_INSPECTOR_EFFECT_LIST_TOP,
        QICUT_INSPECTOR_EFFECT_ROW_HEIGHT, QICUT_INSPECTOR_EFFECTS_TOP,
    };

    if timeline_top < QICUT_INSPECTOR_EFFECT_ADD_TOP + 22 {
        return;
    }
    unsafe {
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_EFFECTS_TOP,
            &format!("EFFECTS · {}", effects.len()),
            QICUT_TEXT,
        );
        let row_limit = (timeline_top - 10 - QICUT_INSPECTOR_EFFECT_LIST_TOP).max(0)
            / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
        if effects.len() > row_limit as usize {
            qicut_draw_text(
                hdc,
                left + 132,
                QICUT_INSPECTOR_EFFECTS_TOP,
                "Wheel to scroll",
                QICUT_TEXT_MUTED,
            );
        }
        qicut_draw_text(
            hdc,
            left + 16,
            QICUT_INSPECTOR_EFFECT_ADD_TOP + 4,
            "Add",
            QICUT_TEXT_MUTED,
        );
        for (index, label) in ["Bri", "Con", "Sat", "Gam", "Hue", "Blur", "More"]
            .into_iter()
            .enumerate()
        {
            let button_left = left + 46 + index as i32 * 29;
            qicut_draw_inspector_button(
                hdc,
                RECT {
                    left: button_left,
                    top: QICUT_INSPECTOR_EFFECT_ADD_TOP,
                    right: button_left + 27,
                    bottom: QICUT_INSPECTOR_EFFECT_ADD_TOP + 20,
                },
                label,
                QICUT_ACCENT,
            );
        }
        let available_rows = (timeline_top - 10 - QICUT_INSPECTOR_EFFECT_LIST_TOP).max(0)
            / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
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
            let row_top = QICUT_INSPECTOR_EFFECT_LIST_TOP
                + visible_index as i32 * QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
            let label = qicut_effect_inspector_label(effect);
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
                QICUT_INSPECTOR_EFFECT_LIST_TOP + 3,
                "Choose an effect above",
                QICUT_TEXT_MUTED,
            );
        }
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

fn qicut_effect_inspector_label(effect: &QiCutEffect) -> String {
    match effect {
        QiCutEffect::Brightness { value } => format!("Brightness {value:+.2}"),
        QiCutEffect::Contrast { value } => format!("Contrast {value:.2}"),
        QiCutEffect::Saturation { value } => format!("Saturation {value:.2}"),
        QiCutEffect::Gamma { value } => format!("Gamma {value:.2}"),
        QiCutEffect::Hue { degrees } => format!("Hue {degrees:.0}°"),
        QiCutEffect::BoxBlur { radius_px } => format!("Blur {radius_px:.0}px"),
        QiCutEffect::GaussianBlur { sigma_px } => format!("Gaussian blur {sigma_px:.0}px"),
        QiCutEffect::CssGlow { sigma_px } => format!("OpenFilm glow {sigma_px:.0}px"),
        QiCutEffect::FilterBrightness { factor } => format!("CSS brightness {factor:.2}"),
        QiCutEffect::FilterContrast { factor } => format!("CSS contrast {factor:.2}"),
        QiCutEffect::FilterSaturation { factor } => format!("CSS saturation {factor:.2}"),
        QiCutEffect::FilterGrayscale { amount } => format!("CSS grayscale {amount:.2}"),
        QiCutEffect::FilterInvert { amount } => format!("CSS invert {amount:.2}"),
        QiCutEffect::Lut3d { lut_id } => format!("3D LUT {lut_id}"),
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
        qicut_draw_text(hdc, 18, top + 10, "TIMELINE", QICUT_TEXT);
        qicut_draw_text(hdc, 78, top + 10, "SEQUENCE", QICUT_TEXT_MUTED);
        qicut_draw_text(
            hdc,
            640,
            top + 10,
            &format!(
                "{} × {}  ·  {}/{} fps",
                sequence.width,
                sequence.height,
                sequence.frame_rate.numerator,
                sequence.frame_rate.denominator
            ),
            QICUT_TEXT_MUTED,
        );
        qicut_draw_text(hdc, 222, top + 31, "ON     MUTE    LOCK", QICUT_TEXT_MUTED);
        let duration_us = super::qicut_timeline::qicut_sequence_duration_us(sequence);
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
        qicut_draw_text(
            hdc,
            (right - 168).max(track_left + 180),
            top + 10,
            &zoom_label,
            QICUT_ACCENT,
        );
        qicut_draw_time_ruler(
            hdc,
            track_left,
            timeline_width,
            top,
            view_start_us,
            view_duration_us,
        );
        for (index, track) in sequence
            .tracks
            .iter()
            .skip(state.timeline_track_scroll)
            .take(4)
            .enumerate()
        {
            let y = top + 54 + index as i32 * 40;
            qicut_draw_track_row(
                hdc,
                track,
                state,
                QiCutTimelineRowLayout {
                    left: track_left,
                    right,
                    y,
                    timeline_width,
                    view_start_us,
                    view_duration_us,
                },
            );
        }
        if state.timeline_drag.is_some()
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
                    top: top + 46,
                    right: guide_x + 1,
                    bottom: bottom - 25,
                },
                QICUT_WAVEFORM,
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
                    top: top + 46,
                    right: playhead_x + 2,
                    bottom: bottom - 25,
                },
                QICUT_ACCENT,
            );
        }
        if state.timeline_track_scroll > 0 {
            qicut_draw_text(hdc, 18, top + 222, "More tracks above…", QICUT_TEXT_MUTED);
        }
        if state.timeline_track_scroll + 4 < sequence.tracks.len() {
            qicut_draw_text(hdc, 18, top + 240, "More tracks below…", QICUT_TEXT_MUTED);
        }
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
        .find(|interval| *interval as f64 / duration_us as f64 * width >= 90.0)
        .unwrap_or(14_400_000_000);
    let mut tick_us = (start_us / interval_us) * interval_us;
    if tick_us < start_us {
        let Some(next_tick) = tick_us.checked_add(interval_us) else {
            return;
        };
        tick_us = next_tick;
    }
    let end_us = start_us.saturating_add(duration_us);
    while tick_us <= end_us {
        let x =
            left + ((tick_us.saturating_sub(start_us) as f64 / duration_us as f64) * width) as i32;
        unsafe {
            qicut_fill_rect(
                hdc,
                RECT {
                    left: x,
                    top: top + 46,
                    right: x + 1,
                    bottom: top + 53,
                },
                QICUT_BORDER,
            );
            qicut_draw_text(
                hdc,
                x + 3,
                top + 31,
                &qicut_format_timecode(tick_us),
                QICUT_TEXT_MUTED,
            );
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
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

struct QiCutTimelineRowLayout {
    left: i32,
    right: i32,
    y: i32,
    timeline_width: f64,
    view_start_us: u64,
    view_duration_us: u64,
}

unsafe fn qicut_draw_track_row(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    track: &QiCutTrack,
    state: &QiCutDesktopState,
    layout: QiCutTimelineRowLayout,
) {
    unsafe {
        let selected_track = Some(&track.id) == state.selected_track_id.as_ref();
        qicut_fill_rect(
            hdc,
            RECT {
                left: 8,
                top: layout.y,
                right: layout.right,
                bottom: layout.y + 35,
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
                    bottom: layout.y + 35,
                },
                QICUT_ACCENT,
            );
        }
        qicut_draw_text(
            hdc,
            18,
            layout.y + 12,
            &track.name,
            if selected_track {
                QICUT_ACCENT
            } else {
                QICUT_TEXT_MUTED
            },
        );
        let content_left = layout.left;
        let content_right = (layout.right - 8).max(content_left + 1);
        let view_end_us = layout.view_start_us.saturating_add(layout.view_duration_us);
        for clip in &track.clips {
            let Some(clip_duration) = clip.timeline_duration_us() else {
                continue;
            };
            let clip_end = clip.start_us.saturating_add(clip_duration);
            if clip_end <= layout.view_start_us || clip.start_us >= view_end_us {
                continue;
            }
            let visible_clip_start = clip.start_us.max(layout.view_start_us);
            let visible_clip_end = clip_end.min(view_end_us);
            let clip_x = content_left
                + ((visible_clip_start - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let clip_right = content_left
                + ((visible_clip_end - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let selected = Some(&clip.id) == state.selected_clip_id.as_ref();
            let color = if selected {
                QICUT_CLIP_SELECTED
            } else {
                QICUT_CLIP
            };
            let clip_left = clip_x.max(content_left);
            let clip_right = clip_right.max(clip_x + 8).min(content_right);
            qicut_fill_rect(
                hdc,
                RECT {
                    left: clip_left,
                    top: layout.y + 4,
                    right: clip_right,
                    bottom: layout.y + 31,
                },
                color,
            );
            if selected && clip_right - clip_left >= 8 {
                let handle_width = 4.min((clip_right - clip_left) / 2);
                if clip.start_us >= layout.view_start_us {
                    qicut_fill_rect(
                        hdc,
                        RECT {
                            left: clip_left,
                            top: layout.y + 5,
                            right: clip_left + handle_width,
                            bottom: layout.y + 30,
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
                            bottom: layout.y + 30,
                        },
                        QICUT_TEXT,
                    );
                }
            }
            if track.kind == QiCutTrackKind::Audio
                && let (QiCutClipSource::Asset { asset_id }, Some(project), Some(project_path)) = (
                    &clip.source,
                    state.project.as_ref(),
                    state.manifest_path.as_ref(),
                )
                && let Some(asset) = project.assets.iter().find(|asset| asset.id == *asset_id)
                && let Some(points) = state.waveform_cache.get(&(
                    project_path.clone(),
                    asset.id.clone(),
                    asset.relative_path.clone(),
                ))
            {
                qicut_draw_audio_waveform(
                    hdc,
                    clip_left,
                    clip_right,
                    layout.y,
                    clip.source_in_us,
                    clip.source_out_us,
                    points,
                );
            }
            if clip_right - clip_x > 42 {
                qicut_draw_text(hdc, clip_x + 7, layout.y + 11, &clip.id, QICUT_TEXT);
            }
        }
        for cue in &track.captions {
            if cue.end_us <= layout.view_start_us || cue.start_us >= view_end_us {
                continue;
            }
            let visible_cue_start = cue.start_us.max(layout.view_start_us);
            let visible_cue_end = cue.end_us.min(view_end_us);
            let cue_left = content_left
                + ((visible_cue_start - layout.view_start_us) as f64
                    / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let cue_right = content_left
                + ((visible_cue_end - layout.view_start_us) as f64 / layout.view_duration_us as f64
                    * layout.timeline_width) as i32;
            let cue_color = if Some(&cue.id) == state.selected_caption_id.as_ref() {
                QICUT_CLIP_SELECTED
            } else {
                QICUT_CAPTION
            };
            qicut_fill_rect(
                hdc,
                RECT {
                    left: cue_left.max(content_left),
                    top: layout.y + 4,
                    right: cue_right.max(cue_left + 10).min(content_right),
                    bottom: layout.y + 31,
                },
                cue_color,
            );
            if cue_right - cue_left > 48 {
                let label = cue.text.lines().next().unwrap_or_default();
                let label = label.chars().take(24).collect::<String>();
                qicut_draw_text(hdc, cue_left + 5, layout.y + 11, &label, QICUT_TEXT);
            }
        }
    }
}

unsafe fn qicut_draw_audio_waveform(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    left: i32,
    right: i32,
    row_y: i32,
    source_in_us: u64,
    source_out_us: u64,
    points: &[qicut_render::QiCutWaveformPoint],
) {
    let width = (right - left).max(0) as usize;
    let source_duration_us = source_out_us.saturating_sub(source_in_us);
    if width < 4 || source_duration_us == 0 {
        return;
    }
    let mut columns = vec![None::<(f32, f32)>; width];
    for point in points {
        if point.end_us <= source_in_us || point.start_us >= source_out_us {
            continue;
        }
        if !point.min_amplitude.is_finite() || !point.max_amplitude.is_finite() {
            continue;
        }
        let midpoint_us = point.start_us.saturating_add(point.end_us) / 2;
        let relative_us = midpoint_us
            .saturating_sub(source_in_us)
            .min(source_duration_us);
        let column = ((relative_us as f64 / source_duration_us as f64) * width as f64) as usize;
        let column = column.min(width - 1);
        let low = point.min_amplitude.clamp(-1.0, 1.0);
        let high = point.max_amplitude.clamp(-1.0, 1.0);
        let bounds = columns[column].get_or_insert((low, high));
        bounds.0 = bounds.0.min(low);
        bounds.1 = bounds.1.max(high);
    }

    unsafe {
        let pen = CreatePen(PS_SOLID, 1, QICUT_WAVEFORM);
        if pen.is_null() {
            return;
        }
        let previous = SelectObject(hdc, pen as _);
        if previous.is_null() || previous as isize == -1 {
            DeleteObject(pen as _);
            return;
        }
        let center_y = row_y + 23;
        for (index, bounds) in columns.into_iter().enumerate() {
            let Some((low, high)) = bounds else {
                continue;
            };
            let top = (center_y - (high * 5.0).round() as i32).clamp(row_y + 17, row_y + 29);
            let bottom = (center_y - (low * 5.0).round() as i32).clamp(row_y + 17, row_y + 29);
            let x = left + index as i32;
            let _ = MoveToEx(hdc, x, top.min(bottom), std::ptr::null_mut());
            let _ = LineTo(hdc, x, top.max(bottom) + 1);
        }
        SelectObject(hdc, previous);
        DeleteObject(pen as _);
    }
}

unsafe fn qicut_draw_frame(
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

unsafe fn qicut_draw_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    text: &str,
    color: COLORREF,
) {
    let wide = text.encode_utf16().collect::<Vec<_>>();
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

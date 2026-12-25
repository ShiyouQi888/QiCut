//! Shared geometry for the native program monitor and its transport controls.

use super::qicut_editor::QiCutDesktopInspectorMode;
use windows_sys::Win32::Foundation::{COLORREF, RECT};

// DaVinci Resolve-inspired neutral dark charcoal palette (Win32 COLORREF: 0x00BB_GGRR).
pub(super) const QICUT_ACCENT: COLORREF = 0x0036_82D9; // #D98236 restrained Resolve amber
pub(super) const QICUT_ACCENT_PRESSED: COLORREF = 0x0026_6BBD; // #BD6B26 pressed amber
pub(super) const QICUT_PANEL: COLORREF = 0x001D_1918; // #18191D primary slate panel
pub(super) const QICUT_PANEL_ALT: COLORREF = 0x0026_2120; // #202126 elevated card / control band
pub(super) const QICUT_CANVAS: COLORREF = 0x0012_0F0F; // #0F0F12 deep workspace gutter / viewer
pub(super) const QICUT_BORDER: COLORREF = 0x0038_302E; // #2E3038 quiet 1px hairline border
pub(super) const QICUT_TEXT: COLORREF = 0x00EC_E8E6; // #E6E8EC crisp low-glare primary text
pub(super) const QICUT_TEXT_MUTED: COLORREF = 0x009E_938E; // #8E939E balanced secondary label
pub(super) const QICUT_CONTROL: COLORREF = 0x0030_2826; // #262830 resting control surface
pub(super) const QICUT_CONTROL_HOVER: COLORREF = 0x003E_3431; // #31343E hover control surface
pub(super) const QICUT_CONTROL_DISABLED: COLORREF = 0x0021_1C1B; // #1B1C21 disabled control
pub(super) const QICUT_FOCUS: COLORREF = 0x0066_A8EC; // #ECA866 crisp amber focus ring
pub(super) const QICUT_ON_ACCENT: COLORREF = 0x0010_1214; // #141210 high-contrast ink on amber
pub(super) const QICUT_CONTROL_RADIUS: i32 = 5;
pub(super) const QICUT_BRAND_MARK_LEFT_PX: i32 = 14;
pub(super) const QICUT_BRAND_MARK_TOP_PX: i32 = 12;
pub(super) const QICUT_BRAND_MARK_SIZE_PX: i32 = 22;
pub(super) const QICUT_BRAND_WORDMARK_LEFT_PX: i32 = 43;
pub(super) const QICUT_WORKSPACE_MENU_START_PX: i32 = 104;
pub(super) const QICUT_HEADER_ACTION_TOP_PX: i32 = 8;
pub(super) const QICUT_HEADER_ACTION_HEIGHT_PX: i32 = 30;
pub(super) const QICUT_HEADER_ACTION_GAP_PX: i32 = 10;
pub(super) const QICUT_HEADER_RIGHT_MARGIN_PX: i32 = 12;
pub(super) const QICUT_HEADER_SHARE_WIDTH_PX: i32 = 82;
pub(super) const QICUT_HEADER_EXPORT_WIDTH_PX: i32 = 88;
pub(super) const QICUT_PREVIEW_CONTROLS_MIN_PREVIEW_WIDTH: i32 = 480;
pub(super) const QICUT_WORKSPACE_FONT_HEIGHT: i32 = -16;

/// Format a timeline timestamp using the sequence's rational frame rate.
pub(super) fn qicut_timecode(time_us: u64, rate: (u32, u32)) -> String {
    let (numerator, denominator) = (rate.0.max(1), rate.1.max(1));
    let frames =
        u128::from(time_us) * u128::from(numerator) / (1_000_000 * u128::from(denominator));
    let nominal = u128::from(numerator)
        .div_ceil(u128::from(denominator))
        .max(1);
    let seconds = frames / nominal;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        frames % nominal
    )
}

/// Use compact sequence-rate labels while keeping fractional rates readable.
pub(super) fn qicut_frame_rate_label(numerator: u32, denominator: u32) -> String {
    let numerator = numerator.max(1);
    let denominator = denominator.max(1);
    if numerator.is_multiple_of(denominator) {
        (numerator / denominator).to_string()
    } else {
        format!("{:.2}", f64::from(numerator) / f64::from(denominator))
    }
}

pub(super) const QICUT_INSPECTOR_MODES: &[(QiCutDesktopInspectorMode, &str)] = &[
    (QiCutDesktopInspectorMode::Transform, "Transform"),
    (QiCutDesktopInspectorMode::Animation, "Animation"),
    (QiCutDesktopInspectorMode::TextAnimation, "Text animation"),
    (QiCutDesktopInspectorMode::Color, "Color correction"),
    (QiCutDesktopInspectorMode::ColorScopes, "Color scopes"),
    (QiCutDesktopInspectorMode::ColorWheels, "Color wheels"),
    (QiCutDesktopInspectorMode::ColorCurves, "Color curves"),
    (QiCutDesktopInspectorMode::ColorGradeLayers, "Grade layers"),
    (QiCutDesktopInspectorMode::ColorShots, "Shot matching"),
    (QiCutDesktopInspectorMode::ColorActivity, "Color history"),
    (QiCutDesktopInspectorMode::ColorStyles, "Color styles"),
    (QiCutDesktopInspectorMode::Effects, "Effects"),
    (QiCutDesktopInspectorMode::LayerEffects, "Layer effects"),
    (QiCutDesktopInspectorMode::Blend, "Blend"),
    (QiCutDesktopInspectorMode::Crop, "Crop"),
    (QiCutDesktopInspectorMode::Mask, "Mask"),
    (QiCutDesktopInspectorMode::Source, "Source range"),
];

pub(super) const QICUT_INSPECTOR_TABS: &[(&str, QiCutDesktopInspectorMode)] = &[
    ("Video", QiCutDesktopInspectorMode::Transform),
    ("Audio", QiCutDesktopInspectorMode::Audio),
    ("Color", QiCutDesktopInspectorMode::Color),
    ("Speed", QiCutDesktopInspectorMode::Speed),
];

pub(super) const QICUT_LIBRARY_TABS: [&str; 5] =
    ["Media", "Effects", "Transitions", "Titles", "Audio"];
pub(super) const QICUT_LIBRARY_COMPACT_TABS: [&str; 5] =
    ["Media", "Effects", "Trans.", "Titles", "Audio"];
pub(super) const QICUT_LIBRARY_CARD_TOP: i32 = 176;
pub(super) const QICUT_LIBRARY_CARD_HEIGHT: i32 = 66;
pub(super) const QICUT_LIBRARY_CARD_GAP: i32 = 8;
pub(super) const QICUT_LIBRARY_CARD_COLUMNS: usize = 2;
pub(super) const QICUT_LIBRARY_CARD_PREVIEW_TOP: i32 = 230;
pub(super) const QICUT_AUDIO_LIBRARY_CARD_RECORDING_TOP: i32 = 214;
pub(super) const QICUT_MEDIA_BOTTOM_RESERVE: i32 = 16;
pub(super) const QICUT_MEDIA_CARD_RADIUS_PX: i32 = 5;
pub(super) const QICUT_MEDIA_DURATION_BADGE_RADIUS_PX: i32 = 3;
pub(super) const QICUT_WORKSPACE_PANEL_CORNER_DIAMETER_PX: i32 = 10;
pub(super) const QICUT_WORKSPACE_TAB_BOTTOM: i32 = 88;
pub(super) const QICUT_LIBRARY_SEARCH_TOP: i32 = 96;
pub(super) const QICUT_LIBRARY_SEARCH_HEIGHT: i32 = 30;
pub(super) const QICUT_LIBRARY_SCROLLBAR_GUTTER: i32 = 12;
pub(super) const QICUT_CLIP_MOTION_SLOT_TOP: i32 = 432;
pub(super) const QICUT_CLIP_MOTION_SLOT_HEIGHT: i32 = 22;
pub(super) const QICUT_CLIP_MOTION_SLOT_GAP: i32 = 4;
pub(super) const QICUT_TRANSFORM_COLOR_SLIDER_TOP: i32 = 326;
pub(super) const QICUT_TRANSFORM_COLOR_SLIDER_ROW_HEIGHT: i32 = 31;
pub(super) const QICUT_LAYER_PROJECTION_TOP: i32 = 552;
pub(super) const QICUT_SPEED_PRESET_TOP: i32 = 216;
pub(super) const QICUT_SPEED_PRESET_HEIGHT: i32 = 28;
pub(super) const QICUT_TRANSFORM_INSPECTOR_CONTENT_BOTTOM: i32 = 636;

pub(super) fn qicut_transform_inspector_scroll_limit(timeline_top: i32) -> i32 {
    (QICUT_TRANSFORM_INSPECTOR_CONTENT_BOTTOM - timeline_top).max(0)
}

pub(super) fn qicut_library_tab_bounds(right: i32, index: usize) -> RECT {
    let count = QICUT_LIBRARY_TABS.len() as i32;
    let left_edge = 14;
    let right_edge = (right - 2).max(left_edge + count);
    let width = right_edge - left_edge;
    let index = index.min(QICUT_LIBRARY_TABS.len().saturating_sub(1)) as i32;
    RECT {
        left: left_edge + width * index / count,
        right: left_edge + width * (index + 1) / count,
        top: 54,
        bottom: QICUT_WORKSPACE_TAB_BOTTOM,
    }
}

pub(super) fn qicut_library_tab_at(right: i32, x: i32, y: i32) -> Option<usize> {
    (0..QICUT_LIBRARY_TABS.len()).find(|index| {
        let bounds = qicut_library_tab_bounds(right, *index);
        (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
    })
}

pub(super) fn qicut_library_card_bounds(right: i32, slot: usize) -> RECT {
    qicut_library_card_bounds_at(right, slot, QICUT_LIBRARY_CARD_TOP)
}

pub(super) fn qicut_audio_library_card_top(preview_active: bool, recording_active: bool) -> i32 {
    if recording_active {
        QICUT_AUDIO_LIBRARY_CARD_RECORDING_TOP
    } else if preview_active {
        QICUT_LIBRARY_CARD_PREVIEW_TOP
    } else {
        QICUT_LIBRARY_CARD_TOP
    }
}

pub(super) fn qicut_library_card_bounds_at(right: i32, slot: usize, top: i32) -> RECT {
    let left_edge = 16;
    let right_edge = (right - QICUT_LIBRARY_SCROLLBAR_GUTTER).max(left_edge + 10);
    let width = right_edge - left_edge;
    let gap = QICUT_LIBRARY_CARD_GAP;
    let column_width = ((width - gap) / QICUT_LIBRARY_CARD_COLUMNS as i32).max(1);
    let column = slot % QICUT_LIBRARY_CARD_COLUMNS;
    let row = slot / QICUT_LIBRARY_CARD_COLUMNS;
    let left = left_edge + column as i32 * (column_width + gap);
    let top = top + row as i32 * (QICUT_LIBRARY_CARD_HEIGHT + QICUT_LIBRARY_CARD_GAP);
    RECT {
        left,
        top,
        right: (left + column_width).min(right_edge),
        bottom: top + QICUT_LIBRARY_CARD_HEIGHT,
    }
}

pub(super) fn qicut_page_template_card_height(right: i32) -> i32 {
    let left_edge = 16;
    let right_edge = (right - QICUT_LIBRARY_SCROLLBAR_GUTTER).max(left_edge + 10);
    let width = right_edge - left_edge;
    let column_width =
        ((width - QICUT_LIBRARY_CARD_GAP) / QICUT_LIBRARY_CARD_COLUMNS as i32).max(1);
    (column_width * 9 / 16 + 46).clamp(126, 252)
}

pub(super) fn qicut_page_template_card_bounds(right: i32, slot: usize) -> RECT {
    let left_edge = 16;
    let right_edge = (right - QICUT_LIBRARY_SCROLLBAR_GUTTER).max(left_edge + 10);
    let width = right_edge - left_edge;
    let gap = QICUT_LIBRARY_CARD_GAP;
    let column_width = ((width - gap) / QICUT_LIBRARY_CARD_COLUMNS as i32).max(1);
    let height = qicut_page_template_card_height(right);
    let column = slot % QICUT_LIBRARY_CARD_COLUMNS;
    let row = slot / QICUT_LIBRARY_CARD_COLUMNS;
    let left = left_edge + column as i32 * (column_width + gap);
    let top = QICUT_LIBRARY_CARD_TOP + row as i32 * (height + gap);
    RECT {
        left,
        top,
        right: (left + column_width).min(right_edge),
        bottom: top + height,
    }
}

pub(super) fn qicut_inspector_tab_bounds(left: i32, right: i32, index: usize) -> RECT {
    let count = QICUT_INSPECTOR_TABS.len() as i32;
    let width = (right - left - 24).max(0);
    RECT {
        left: left + 12 + width * index as i32 / count,
        right: left + 12 + width * (index as i32 + 1) / count,
        top: 54,
        bottom: QICUT_WORKSPACE_TAB_BOTTOM,
    }
}

pub(super) fn qicut_header_export_bounds(client_right: i32) -> RECT {
    let right = client_right - QICUT_HEADER_RIGHT_MARGIN_PX;
    RECT {
        left: right - QICUT_HEADER_EXPORT_WIDTH_PX,
        top: QICUT_HEADER_ACTION_TOP_PX,
        right,
        bottom: QICUT_HEADER_ACTION_TOP_PX + QICUT_HEADER_ACTION_HEIGHT_PX,
    }
}

pub(super) fn qicut_header_share_bounds(client_right: i32) -> RECT {
    let export = qicut_header_export_bounds(client_right);
    let right = export.left - QICUT_HEADER_ACTION_GAP_PX;
    RECT {
        left: right - QICUT_HEADER_SHARE_WIDTH_PX,
        top: QICUT_HEADER_ACTION_TOP_PX,
        right,
        bottom: QICUT_HEADER_ACTION_TOP_PX + QICUT_HEADER_ACTION_HEIGHT_PX,
    }
}

pub(super) fn qicut_speed_preset_bounds(left: i32, right: i32, index: usize) -> RECT {
    const COUNT: i32 = 4;
    const GAP: i32 = 4;
    let inner_left = left + 12;
    let inner_right = right - 12;
    let button_width = ((inner_right - inner_left - GAP * (COUNT - 1)) / COUNT).max(1);
    let index = (index.min((COUNT - 1) as usize)) as i32;
    let button_left = inner_left + index * (button_width + GAP);
    RECT {
        left: button_left,
        top: QICUT_SPEED_PRESET_TOP,
        right: (button_left + button_width).min(inner_right),
        bottom: QICUT_SPEED_PRESET_TOP + QICUT_SPEED_PRESET_HEIGHT,
    }
}

pub(super) fn qicut_clip_motion_slot_bounds(left: i32, right: i32, index: usize) -> RECT {
    let index = index.min(2) as i32;
    let available_width = (right - left - 24).max(3);
    let slot_width = ((available_width - 2 * QICUT_CLIP_MOTION_SLOT_GAP) / 3).max(1);
    let slot_left = left + 12 + index * (slot_width + QICUT_CLIP_MOTION_SLOT_GAP);
    RECT {
        left: slot_left,
        top: QICUT_CLIP_MOTION_SLOT_TOP,
        right: (slot_left + slot_width).min(right - 12),
        bottom: QICUT_CLIP_MOTION_SLOT_TOP + QICUT_CLIP_MOTION_SLOT_HEIGHT,
    }
}

pub(super) fn qicut_clip_motion_slot_at(left: i32, right: i32, x: i32, y: i32) -> Option<usize> {
    (0..3).find(|index| {
        let bounds = qicut_clip_motion_slot_bounds(left, right, *index);
        (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
    })
}

pub(super) fn qicut_transform_field_bounds(left: i32, right: i32, index: usize) -> RECT {
    let gap = 12;
    let column_width = ((right - left - 36) / 2).max(48);
    let column = (index % 2) as i32;
    let row = (index / 2) as i32;
    let field_left = left + 12 + column * (column_width + gap);
    let top = 135 + row * 41;
    RECT {
        left: field_left,
        top,
        right: (field_left + column_width).min(right - 12),
        bottom: top + 28,
    }
}

pub(super) fn qicut_inspector_reset_bounds(left: i32, right: i32, header_top: i32) -> RECT {
    let icon_right = (right - 38).max(left + 52);
    RECT {
        left: icon_right - 22,
        top: header_top + 2,
        right: icon_right,
        bottom: header_top + 24,
    }
}

pub(super) fn qicut_transform_field_value_bounds(field: RECT) -> RECT {
    RECT {
        left: field.left + 38,
        top: field.top + 3,
        right: field.right - 8,
        bottom: field.bottom - 3,
    }
}

pub(super) fn qicut_transform_projection_bounds_at(left: i32, right: i32, top: i32) -> RECT {
    RECT {
        left: (right - 132).max(left + 96),
        top,
        right: right - 12,
        bottom: top + 22,
    }
}

pub(super) fn qicut_program_frame(left: i32, right: i32, top: i32, bottom: i32) -> RECT {
    RECT {
        left: left + 53,
        top: top + 68,
        right: (right - 56).max(left + 40),
        bottom: (bottom - 86).max(top + 100),
    }
}

/// Match the letterboxed image bounds used by the native frame painter.
pub(super) fn qicut_program_image_bounds(target: RECT, width: u32, height: u32) -> Option<RECT> {
    if width == 0 || height == 0 || target.right <= target.left || target.bottom <= target.top {
        return None;
    }
    let tw = target.right - target.left;
    let th = target.bottom - target.top;
    let scale = (f64::from(tw) / f64::from(width)).min(f64::from(th) / f64::from(height));
    let w = (f64::from(width) * scale).round() as i32;
    let h = (f64::from(height) * scale).round() as i32;
    let left = target.left + (tw - w) / 2;
    let top = target.top + (th - h) / 2;
    Some(RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    })
}

pub(super) fn qicut_program_image_bounds_for_zoom(
    target: RECT,
    width: u32,
    height: u32,
    zoom_percent: u16,
    pan_x: i32,
    pan_y: i32,
) -> Option<RECT> {
    if zoom_percent == 0 {
        return qicut_program_image_bounds(target, width, height);
    }
    if width == 0 || height == 0 || target.right <= target.left || target.bottom <= target.top {
        return None;
    }
    let scale = f64::from(zoom_percent.clamp(25, 200)) / 100.0;
    let image_width = (f64::from(width) * scale)
        .round()
        .clamp(1.0, f64::from(i32::MAX / 4)) as i32;
    let image_height = (f64::from(height) * scale)
        .round()
        .clamp(1.0, f64::from(i32::MAX / 4)) as i32;
    let target_width = target.right - target.left;
    let target_height = target.bottom - target.top;
    let left = target.left + (target_width - image_width) / 2 + pan_x;
    let top = target.top + (target_height - image_height) / 2 + pan_y;
    Some(RECT {
        left,
        top,
        right: left.saturating_add(image_width),
        bottom: top.saturating_add(image_height),
    })
}

pub(super) fn qicut_title_safe_bounds(image: RECT) -> RECT {
    let dx = (image.right - image.left) / 20;
    let dy = (image.bottom - image.top) / 20;
    RECT {
        left: image.left + dx,
        top: image.top + dy,
        right: image.right - dx,
        bottom: image.bottom - dy,
    }
}

/// Coordinates shared by the time ruler toolbar and mouse capture.
pub(super) struct QiCutZoomBar {
    pub left: i32,
    pub top: i32,
}

impl QiCutZoomBar {
    pub fn new(width: i32, top: i32) -> Option<Self> {
        (width >= 1280).then_some(Self {
            left: width - 212,
            top: top + 10,
        })
    }

    pub fn button(&self, offset: i32, width: i32) -> RECT {
        RECT {
            left: self.left + offset,
            top: self.top,
            right: self.left + offset + width,
            bottom: self.top + 28,
        }
    }

    pub fn knob(&self, zoom: f64) -> i32 {
        self.left + 34 + (zoom.clamp(1.0, 32.0).log2() * 20.0).round() as i32
    }

    pub fn zoom(&self, x: i32) -> f64 {
        (f64::from((x - self.left - 34).clamp(0, 100)) / 20.0).exp2()
    }
}

#[test]
fn qicut_zoom_bar_round_trip_and_capture_limits() {
    assert!(QiCutZoomBar::new(1024, 600).is_none());
    let bar = QiCutZoomBar::new(1440, 600).unwrap();
    for zoom in [1., 2., 4., 8., 16., 32.] {
        assert_eq!(bar.zoom(bar.knob(zoom)), zoom);
    }
    assert_eq!(bar.zoom(-20), 1.);
    assert_eq!(bar.zoom(1500), 32.);
}

#[cfg(test)]
mod tests {
    use super::{
        qicut_inspector_tab_bounds, qicut_library_tab_bounds, qicut_program_image_bounds,
        qicut_timecode, qicut_title_safe_bounds,
    };
    use windows_sys::Win32::Foundation::RECT;

    #[test]
    fn tabs_share_the_available_width() {
        assert_eq!(qicut_library_tab_bounds(360, 4).right, 352);
        assert_eq!(qicut_inspector_tab_bounds(900, 1210, 3).right, 1198);
        for index in 0..4 {
            assert_eq!(
                qicut_library_tab_bounds(360, index).right,
                qicut_library_tab_bounds(360, index + 1).left
            );
        }
    }

    #[test]
    fn safe_guide_tracks_letterboxed_image() {
        let image = qicut_program_image_bounds(
            RECT {
                left: 0,
                top: 0,
                right: 400,
                bottom: 400,
            },
            1920,
            1080,
        )
        .unwrap();
        assert_eq!(
            (image.left, image.top, image.right, image.bottom),
            (0, 87, 400, 312)
        );
        let safe = qicut_title_safe_bounds(image);
        assert_eq!(
            (safe.left, safe.top, safe.right, safe.bottom),
            (20, 98, 380, 301)
        );
        assert!(qicut_program_image_bounds(image, 0, 1080).is_none());
    }

    #[test]
    fn formats_sequence_timecode() {
        assert_eq!(qicut_timecode(12_333_334, (24, 1)), "00:00:12:08");
        assert_eq!(qicut_timecode(3_600_000_000, (30_000, 1001)), "00:59:56:12");
        assert_eq!(qicut_timecode(0, (0, 0)), "00:00:00:00");
    }
}

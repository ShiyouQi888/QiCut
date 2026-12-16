//! Shared geometry for the native program monitor and its transport controls.

use super::qicut_editor::QiCutDesktopInspectorMode;
use windows_sys::Win32::Foundation::RECT;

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
    ("Color", QiCutDesktopInspectorMode::Color),
    ("Motion", QiCutDesktopInspectorMode::Animation),
    ("Effects", QiCutDesktopInspectorMode::Effects),
];

pub(super) fn qicut_inspector_tab_bounds(left: i32, right: i32, index: usize) -> RECT {
    let width = (right - left - 24).max(0);
    RECT {
        left: left + 12 + width * index as i32 / 4,
        right: left + 12 + width * (index as i32 + 1) / 4,
        top: 54,
        bottom: 82,
    }
}

pub(super) fn qicut_program_frame(left: i32, right: i32, top: i32, bottom: i32) -> RECT {
    RECT {
        left: left + 18,
        top: top + 60,
        right: (right - 18).max(left + 40),
        bottom: (bottom - 52).max(top + 100),
    }
}

#[cfg(test)]
mod tests {
    use super::qicut_timecode;

    #[test]
    fn formats_sequence_timecode() {
        assert_eq!(qicut_timecode(12_333_334, (24, 1)), "00:00:12:08");
        assert_eq!(qicut_timecode(3_600_000_000, (30_000, 1001)), "00:59:56:12");
        assert_eq!(qicut_timecode(0, (0, 0)), "00:00:00:00");
    }
}

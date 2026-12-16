//! Shared geometry for the native program monitor and its transport controls.

use super::qicut_editor::QiCutDesktopInspectorMode;
use windows_sys::Win32::Foundation::RECT;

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

pub(super) fn qicut_program_frame(left: i32, right: i32, top: i32, bottom: i32) -> RECT {
    RECT {
        left: left + 18,
        top: top + 60,
        right: (right - 18).max(left + 40),
        bottom: (bottom - 52).max(top + 100),
    }
}

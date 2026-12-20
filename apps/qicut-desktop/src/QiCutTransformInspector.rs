//! Editable X/Y/W/H controls for the native clip transform inspector.

use std::sync::atomic::Ordering;

use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::InvalidateRect,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::GetFocus,
        WindowsAndMessaging::{
            CreateWindowExW, EN_KILLFOCUS, ES_AUTOHSCROLL, ES_RIGHT, GetClientRect, GetDlgItem,
            IsWindowVisible, MoveWindow, SW_HIDE, SW_SHOW, SetWindowTextW, ShowWindow, WS_CHILD,
            WS_TABSTOP,
        },
    },
};

const QICUT_CONTROL_TRANSFORM_X: u16 = 5401;
const QICUT_CONTROL_TRANSFORM_Y: u16 = 5402;
const QICUT_CONTROL_TRANSFORM_WIDTH: u16 = 5403;
const QICUT_CONTROL_TRANSFORM_HEIGHT: u16 = 5404;
const QICUT_TRANSFORM_FIELD_CONTROLS: [u16; 4] = [
    QICUT_CONTROL_TRANSFORM_X,
    QICUT_CONTROL_TRANSFORM_Y,
    QICUT_CONTROL_TRANSFORM_WIDTH,
    QICUT_CONTROL_TRANSFORM_HEIGHT,
];

pub(super) unsafe fn qicut_create_controls(hwnd: HWND) {
    let edit_class = super::qicut_wide("EDIT");
    let empty = super::qicut_wide("");
    for id in QICUT_TRANSFORM_FIELD_CONTROLS {
        unsafe {
            CreateWindowExW(
                0,
                edit_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_RIGHT as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
        }
    }
}

pub(super) unsafe fn qicut_layout_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let right = client.right;
    let left = (right - super::qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let timeline_top = super::qicut_timeline::qicut_timeline_top(client.bottom);
    let (mut visible, scroll) =
        super::qicut_editor::qicut_lock_state().map_or((false, 0), |state| {
            let visible = state.inspector_mode
                == super::qicut_editor::QiCutDesktopInspectorMode::Transform
                && !state.canvas_panel_open
                && !state.preview_fullscreen
                && !state.sequence_settings_open
                && !state.review_panel_open
                && state.project.is_some();
            let scroll = if state.inspector_mode
                == super::qicut_editor::QiCutDesktopInspectorMode::Transform
            {
                super::qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
                    .load(Ordering::Relaxed)
                    .clamp(
                        0,
                        super::qicut_workspace_layout::qicut_transform_inspector_scroll_limit(
                            timeline_top,
                        ),
                    )
            } else {
                0
            };
            (visible, scroll)
        });
    visible &= super::qicut_editor::qicut_selected_clip_transform_fields().is_some();
    let values = qicut_transform_field_values();
    unsafe {
        for (index, id) in QICUT_TRANSFORM_FIELD_CONTROLS.into_iter().enumerate() {
            let control = GetDlgItem(hwnd, i32::from(id));
            let mut field =
                super::qicut_workspace_layout::qicut_transform_field_bounds(left, right, index);
            field.top -= scroll;
            field.bottom -= scroll;
            let value_bounds =
                super::qicut_workspace_layout::qicut_transform_field_value_bounds(field);
            MoveWindow(
                control,
                value_bounds.left,
                value_bounds.top,
                value_bounds.right - value_bounds.left,
                value_bounds.bottom - value_bounds.top,
                0,
            );
            let field_visible = visible && field.top >= 90 && field.bottom <= timeline_top;
            if !field_visible {
                if IsWindowVisible(control) != 0 {
                    ShowWindow(control, SW_HIDE);
                }
                continue;
            }
            if IsWindowVisible(control) == 0 {
                ShowWindow(control, SW_SHOW);
            }
            if GetFocus() != control
                && let Some(value) = values.as_ref().and_then(|values| values.get(index))
            {
                let current = super::qicut_read_control_text(hwnd, id).unwrap_or_default();
                if current != *value {
                    SetWindowTextW(control, super::qicut_wide(value).as_ptr());
                }
            }
        }
    }
}

pub(super) fn qicut_handle_notification(hwnd: HWND, id: u16, notification: u16) -> bool {
    if !QICUT_TRANSFORM_FIELD_CONTROLS.contains(&id) || notification != EN_KILLFOCUS as u16 {
        return false;
    }
    let index = QICUT_TRANSFORM_FIELD_CONTROLS
        .iter()
        .position(|control_id| *control_id == id);
    let text = unsafe { super::qicut_read_control_text(hwnd, id) }.unwrap_or_default();
    if index
        .and_then(|index| {
            qicut_transform_field_values().and_then(|values| values.get(index).cloned())
        })
        .is_some_and(|current| current == text.trim())
    {
        return true;
    }
    if let Err(error) = qicut_apply_transform_field(hwnd, id) {
        super::qicut_set_status(format!("Transform field edit failed: {error}"));
    }
    unsafe {
        qicut_layout_controls(hwnd);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    true
}

fn qicut_apply_transform_field(hwnd: HWND, id: u16) -> Result<(), String> {
    let text = unsafe { super::qicut_read_control_text(hwnd, id)? };
    let fields = super::qicut_editor::qicut_selected_clip_transform_fields()
        .ok_or_else(|| "Select a visual clip to edit its transform".to_owned())?;
    let text = text.trim();
    let has_pixels = text.ends_with("px");
    let has_percent = text.ends_with('%');
    if matches!(id, QICUT_CONTROL_TRANSFORM_X | QICUT_CONTROL_TRANSFORM_Y) && has_percent {
        return Err("Position fields use canvas pixels, without a percent sign".to_owned());
    }
    let numeric_text = text
        .strip_suffix("px")
        .or_else(|| text.strip_suffix('%'))
        .unwrap_or(text)
        .trim();
    let value = numeric_text
        .parse::<f64>()
        .map_err(|_| "Enter a finite number".to_owned())?;
    if !value.is_finite() {
        return Err("Transform values must be finite".to_owned());
    }
    use qicut_project::QiCutAnimatedProperty;
    let position_value = |next_x, next_y| {
        format!(
            "{:.6}, {:.6}",
            next_x - f64::from(fields.sequence_width) / 2.0,
            next_y - f64::from(fields.sequence_height) / 2.0
        )
    };
    match id {
        QICUT_CONTROL_TRANSFORM_X => qicut_set_transform_value(
            QiCutAnimatedProperty::Position,
            &position_value(value, fields.y_px),
            &position_value(value, fields.y_px),
        ),
        QICUT_CONTROL_TRANSFORM_Y => qicut_set_transform_value(
            QiCutAnimatedProperty::Position,
            &position_value(fields.x_px, value),
            &position_value(fields.x_px, value),
        ),
        QICUT_CONTROL_TRANSFORM_WIDTH => {
            let desired_width = if has_pixels {
                value
            } else {
                value / 100.0 * f64::from(fields.sequence_width)
            };
            qicut_set_transform_value(
                QiCutAnimatedProperty::Scale,
                &format!(
                    "{:.6}, {:.6}",
                    desired_width / f64::from(fields.sequence_width.max(1)),
                    fields.height_percent / 100.0
                ),
                &format!(
                    "{:.6}, {:.6}",
                    desired_width / f64::from(fields.base_width_px.max(1)),
                    fields.height_percent / 100.0 * f64::from(fields.sequence_height.max(1))
                        / f64::from(fields.base_height_px.max(1))
                ),
            )
        }
        QICUT_CONTROL_TRANSFORM_HEIGHT => {
            let desired_height = if has_pixels {
                value
            } else {
                value / 100.0 * f64::from(fields.sequence_height)
            };
            qicut_set_transform_value(
                QiCutAnimatedProperty::Scale,
                &format!(
                    "{:.6}, {:.6}",
                    fields.width_percent / 100.0,
                    desired_height / f64::from(fields.sequence_height.max(1))
                ),
                &format!(
                    "{:.6}, {:.6}",
                    fields.width_percent / 100.0 * f64::from(fields.sequence_width.max(1))
                        / f64::from(fields.base_width_px.max(1)),
                    desired_height / f64::from(fields.base_height_px.max(1))
                ),
            )
        }
        _ => Err("Unknown transform field".to_owned()),
    }
}

fn qicut_transform_field_values() -> Option<[String; 4]> {
    let fields = super::qicut_editor::qicut_selected_clip_transform_fields()?;
    let format_percentage = |value: f64| {
        if (value - value.round()).abs() < 0.05 {
            format!("{value:.0}%")
        } else {
            format!("{value:.1}%")
        }
    };
    Some([
        format!("{:.1}", fields.x_px),
        format!("{:.1}", fields.y_px),
        format_percentage(fields.width_percent),
        format_percentage(fields.height_percent),
    ])
}

fn qicut_set_transform_value(
    property: qicut_project::QiCutAnimatedProperty,
    static_value: &str,
    keyframe_value: &str,
) -> Result<(), String> {
    if super::qicut_editor::qicut_selected_clip_has_animation(property) {
        super::qicut_editor::qicut_set_selected_clip_keyframe(
            property,
            keyframe_value,
            super::qicut_editor::qicut_selected_clip_keyframe_easing(property)
                .unwrap_or(qicut_project::QiCutEasing::Linear),
        )
    } else {
        super::qicut_editor::qicut_set_selected_clip_static_transform(property, static_value)
    }
}

//! Native composition authoring controls for QiCut's Layer Effects inspector.

use std::ptr::null;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::InvalidateRect,
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus},
    UI::WindowsAndMessaging::{
        AppendMenuW, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE,
        CBN_SELENDCANCEL, CBN_SELENDOK, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CreatePopupMenu,
        CreateWindowExW, DestroyMenu, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN,
        GetClientRect, GetCursorPos, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, MF_STRING,
        MoveWindow, SW_HIDE, SW_SHOW, SendMessageW, SetWindowTextW, ShowWindow, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TrackPopupMenu, WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE, WS_TABSTOP,
        WS_VSCROLL,
    },
};

use super::{
    QICUT_STATE,
    qicut_editor::{self, QiCutDesktopCompositionLayerKind, QiCutDesktopInspectorMode},
    qicut_timeline,
};

const QICUT_CONTROL_COMPOSITION_CREATE: u16 = 16282;
const QICUT_CONTROL_COMPOSITION_ADD_LAYER: u16 = 16283;
const QICUT_CONTROL_COMPOSITION_TEXT: u16 = 16285;
const QICUT_CONTROL_COMPOSITION_APPLY_TEXT: u16 = 16286;
const QICUT_CONTROL_COMPOSITION_CANCEL_TEXT: u16 = 16287;
const QICUT_CONTROL_COMPOSITION_FONT_FAMILY: u16 = 16450;
const QICUT_CONTROL_COMPOSITION_FONT_SIZE: u16 = 16451;
const QICUT_CONTROL_COMPOSITION_TEXT_COLOR: u16 = 16452;
const QICUT_CONTROL_COMPOSITION_FONT_FAMILY_LABEL: u16 = 16453;
const QICUT_CONTROL_COMPOSITION_FONT_SIZE_LABEL: u16 = 16454;
const QICUT_CONTROL_COMPOSITION_TEXT_COLOR_LABEL: u16 = 16455;
const QICUT_CONTROL_COMPOSITION_APPLY_STYLE: u16 = 16456;
const QICUT_CONTROL_COMPOSITION_CANCEL_STYLE: u16 = 16457;
const QICUT_CONTROL_COMPOSITION_TEXT_ALIGN_LABEL: u16 = 16458;
const QICUT_CONTROL_COMPOSITION_TEXT_ALIGN: u16 = 16459;
const QICUT_CONTROL_COMPOSITION_FONT_WEIGHT_LABEL: u16 = 16460;
const QICUT_CONTROL_COMPOSITION_FONT_WEIGHT: u16 = 16461;
const QICUT_CONTROL_COMPOSITION_FONT_STYLE_LABEL: u16 = 16462;
const QICUT_CONTROL_COMPOSITION_FONT_STYLE: u16 = 16463;
const QICUT_CONTROL_COMPOSITION_LINE_HEIGHT_LABEL: u16 = 16464;
const QICUT_CONTROL_COMPOSITION_LINE_HEIGHT: u16 = 16465;
const QICUT_CONTROL_COMPOSITION_LETTER_SPACING_LABEL: u16 = 16466;
const QICUT_CONTROL_COMPOSITION_LETTER_SPACING: u16 = 16467;
const QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH_LABEL: u16 = 16468;
const QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH: u16 = 16469;
const QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR_LABEL: u16 = 16470;
const QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR: u16 = 16471;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X_LABEL: u16 = 16472;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X: u16 = 16473;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y_LABEL: u16 = 16474;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y: u16 = 16475;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR_LABEL: u16 = 16476;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR: u16 = 16477;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR_LABEL: u16 = 16478;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR: u16 = 16479;
const QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM_LABEL: u16 = 16480;
const QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM: u16 = 16481;
const QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR_LABEL: u16 = 16482;
const QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR: u16 = 16483;
const QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT_LABEL: u16 = 16484;
const QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT: u16 = 16485;
const QICUT_CONTROL_COMPOSITION_IMPORT_FONT: u16 = 16486;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX: u16 = 16487;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_ADD: u16 = 16488;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_REMOVE: u16 = 16489;
const QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_LABEL: u16 = 16490;
const QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING_LABEL: u16 = 16491;
const QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING: u16 = 16492;
const QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE_LABEL: u16 = 16493;
const QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE: u16 = 16494;
const QICUT_TEXT_SHADOW_LIMIT: usize = 8;

const QICUT_MENU_LAYER_TEXT: i32 = 1;
const QICUT_MENU_LAYER_RECTANGLE: i32 = 2;
const QICUT_MENU_LAYER_ELLIPSE: i32 = 3;
const QICUT_MENU_LAYER_ASSET: i32 = 4;
const QICUT_MENU_LAYER_EDIT_TEXT: i32 = 5;
const QICUT_MENU_LAYER_DELETE: i32 = 6;
const QICUT_MENU_LAYER_EDIT_TEXT_STYLE: i32 = 7;

static QICUT_TEXT_EDITOR_OPEN: AtomicBool = AtomicBool::new(false);
static QICUT_TEXT_STYLE_EDITOR_OPEN: AtomicBool = AtomicBool::new(false);
static QICUT_TEXT_EDITOR_TARGET: OnceLock<Mutex<Option<(String, u64, String)>>> = OnceLock::new();
static QICUT_TEXT_SHADOW_DRAFT: OnceLock<Mutex<Option<QiCutTextShadowDraft>>> = OnceLock::new();

#[derive(Clone)]
struct QiCutTextShadowDraft {
    shadows: Vec<qicut_project::QiCutTextShadow>,
    selected_index: Option<usize>,
}

enum QiCutCompositionLayerAction {
    Add(QiCutDesktopCompositionLayerKind),
    EditText,
    EditTextStyle,
    Delete,
}

pub(super) unsafe fn qicut_create_controls(hwnd: HWND) {
    let button_class = super::qicut_wide("BUTTON");
    for (id, label) in [
        (
            QICUT_CONTROL_COMPOSITION_CREATE,
            "Create Composition at Playhead",
        ),
        (QICUT_CONTROL_COMPOSITION_ADD_LAYER, "Add Layer..."),
        (QICUT_CONTROL_COMPOSITION_APPLY_TEXT, "Apply Text"),
        (QICUT_CONTROL_COMPOSITION_CANCEL_TEXT, "Cancel"),
        (QICUT_CONTROL_COMPOSITION_APPLY_STYLE, "Apply Text Style"),
        (QICUT_CONTROL_COMPOSITION_CANCEL_STYLE, "Cancel"),
        (
            QICUT_CONTROL_COMPOSITION_IMPORT_FONT,
            "Import Project Font...",
        ),
        (QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_ADD, "Add +"),
        (QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_REMOVE, "Remove"),
    ] {
        let caption = super::qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }

    let edit_class = super::qicut_wide("EDIT");
    let empty = super::qicut_wide("");
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD
                | WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_WANTRETURN as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let label_class = super::qicut_wide("STATIC");
    for (id, label) in [
        (QICUT_CONTROL_COMPOSITION_FONT_FAMILY_LABEL, "Font"),
        (QICUT_CONTROL_COMPOSITION_FONT_SIZE_LABEL, "Size (px)"),
        (QICUT_CONTROL_COMPOSITION_TEXT_COLOR_LABEL, "Color"),
        (QICUT_CONTROL_COMPOSITION_TEXT_ALIGN_LABEL, "Align"),
        (QICUT_CONTROL_COMPOSITION_FONT_WEIGHT_LABEL, "Weight"),
        (QICUT_CONTROL_COMPOSITION_FONT_STYLE_LABEL, "Style"),
        (QICUT_CONTROL_COMPOSITION_LINE_HEIGHT_LABEL, "Line (px)"),
        (
            QICUT_CONTROL_COMPOSITION_LETTER_SPACING_LABEL,
            "Spacing (px)",
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH_LABEL,
            "Edge (px)",
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR_LABEL,
            "Edge color",
        ),
        (QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X_LABEL, "Shadow X"),
        (QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y_LABEL, "Shadow Y"),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR_LABEL,
            "Shadow color",
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR_LABEL,
            "Blur (px)",
        ),
        (QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM_LABEL, "Text case"),
        (QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR_LABEL, "Text fill"),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT_LABEL,
            "Gradient: angle | color@offset; ... OR radial circle/ellipse | ...",
        ),
        (QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_LABEL, "Shadow layer"),
        (
            QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING_LABEL,
            "Para gap (px)",
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE_LABEL,
            "Text wrap",
        ),
    ] {
        let caption = super::qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                label_class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    for id in [
        QICUT_CONTROL_COMPOSITION_FONT_SIZE,
        QICUT_CONTROL_COMPOSITION_TEXT_COLOR,
        QICUT_CONTROL_COMPOSITION_FONT_WEIGHT,
        QICUT_CONTROL_COMPOSITION_LINE_HEIGHT,
        QICUT_CONTROL_COMPOSITION_LETTER_SPACING,
        QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH,
        QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR,
        QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR,
        QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT,
        QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING,
    ] {
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    unsafe {
        super::qicut_font_picker::qicut_create_font_picker(
            hwnd,
            QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
        )
    };
    unsafe {
        qicut_create_composition_dropdown(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_ALIGN,
            &["Left", "Center", "Right"],
        );
        qicut_create_composition_dropdown(
            hwnd,
            QICUT_CONTROL_COMPOSITION_FONT_STYLE,
            &["Normal", "Italic", "Oblique"],
        );
        qicut_create_composition_dropdown(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM,
            &["None", "Capitalize", "Uppercase", "Lowercase"],
        );
        qicut_create_composition_dropdown(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE,
            &["Normal", "No wrap", "Pre", "Pre wrap"],
        );
        qicut_create_composition_dropdown(hwnd, QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX, &[]);
    }
}

unsafe fn qicut_create_composition_dropdown(hwnd: HWND, control_id: u16, choices: &[&str]) {
    let combo_class = super::qicut_wide("COMBOBOX");
    let empty = super::qicut_wide("");
    unsafe {
        CreateWindowExW(
            0,
            combo_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_TABSTOP | CBS_DROPDOWNLIST as u32 | CBS_HASSTRINGS as u32,
            0,
            0,
            0,
            0,
            hwnd,
            control_id as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let combo = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    for (index, choice) in choices.iter().enumerate() {
        let choice = super::qicut_wide(choice);
        unsafe { SendMessageW(combo, CB_ADDSTRING, index, choice.as_ptr() as isize) };
    }
    unsafe { SendMessageW(combo, CB_SETCURSEL, 0, 0) };
}

pub(super) unsafe fn qicut_layout_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left =
        (client.right - super::qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let mode_available = timeline_top >= 548
        && !QICUT_STATE
            .get()
            .and_then(|state| state.lock().ok())
            .is_some_and(|state| {
                state.sequence_settings_open || state.review_panel_open || state.canvas_panel_open
            })
        && QICUT_STATE
            .get()
            .and_then(|state| state.lock().ok())
            .is_some_and(|state| state.inspector_mode == QiCutDesktopInspectorMode::LayerEffects);
    let composition_selected = qicut_editor::qicut_selected_clip_is_composition();
    let mut editing_text = QICUT_TEXT_EDITOR_OPEN.load(Ordering::Relaxed);
    let mut editing_style = QICUT_TEXT_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
    if (editing_text || editing_style)
        && qicut_text_editor_target().is_none_or(|(project_id, _, _)| {
            qicut_editor::qicut_active_project_id().as_deref() != Some(project_id.as_str())
        })
    {
        qicut_clear_text_editor_state();
        editing_text = false;
        editing_style = false;
    }
    let editing_any = editing_text || editing_style;
    let create_button = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_CREATE)) };
    let add_button = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_ADD_LAYER)) };
    let text_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT)) };
    let apply_button = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_APPLY_TEXT)) };
    let cancel_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_CANCEL_TEXT)) };
    let apply_style_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_APPLY_STYLE)) };
    let cancel_style_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_CANCEL_STYLE)) };
    let import_font_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_IMPORT_FONT)) };
    let family_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_FAMILY_LABEL)) };
    let size_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_SIZE_LABEL)) };
    let color_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_COLOR_LABEL)) };
    let align_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_ALIGN_LABEL)) };
    let weight_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_WEIGHT_LABEL)) };
    let style_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_STYLE_LABEL)) };
    let line_height_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_LINE_HEIGHT_LABEL)) };
    let letter_spacing_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_LETTER_SPACING_LABEL),
        )
    };
    let text_outline_width_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH_LABEL),
        )
    };
    let text_outline_color_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR_LABEL),
        )
    };
    let text_shadow_x_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X_LABEL),
        )
    };
    let text_shadow_y_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y_LABEL),
        )
    };
    let text_shadow_color_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR_LABEL),
        )
    };
    let text_shadow_blur_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR_LABEL),
        )
    };
    let text_shadow_layer_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_LABEL)) };
    let text_transform_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM_LABEL),
        )
    };
    let text_fill_color_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR_LABEL),
        )
    };
    let family_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_FAMILY)) };
    let size_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_SIZE)) };
    let color_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_COLOR)) };
    let align_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_ALIGN)) };
    let weight_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_WEIGHT)) };
    let style_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_STYLE)) };
    let line_height_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_LINE_HEIGHT)) };
    let letter_spacing_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_LETTER_SPACING)) };
    let text_outline_width_edit = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH),
        )
    };
    let text_outline_color_edit = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR),
        )
    };
    let text_shadow_x_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X)) };
    let text_shadow_y_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y)) };
    let text_shadow_color_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR)) };
    let text_shadow_blur_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR)) };
    let text_shadow_index_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX)) };
    let text_shadow_add_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_ADD)) };
    let text_shadow_remove_button = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_REMOVE),
        )
    };
    let text_transform_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM)) };
    let text_fill_color_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR)) };
    let text_gradient_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT_LABEL),
        )
    };
    let text_gradient_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT)) };
    let paragraph_spacing_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING_LABEL),
        )
    };
    let paragraph_spacing_edit =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING)) };
    let white_space_label = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE_LABEL),
        )
    };
    let white_space_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE)) };
    let button_width = ((available_width - 6) / 2).max(1);
    let text_edit_height = (timeline_top - 552).max(48);
    let action_button_top = timeline_top - 28;
    let style_row_height = 18;
    let style_column_gap = 10;
    let style_group_width = ((available_width - style_column_gap) / 2).max(1);
    let label_width = (style_group_width / 3).clamp(48, 60);
    let style_edit_width = (style_group_width - label_width).max(1);
    let style_top = 536;
    unsafe {
        MoveWindow(create_button, left + 16, 398, available_width, 24, 1);
        MoveWindow(add_button, left + 16, 486, available_width, 24, 1);
        MoveWindow(
            text_edit,
            left + 16,
            512,
            available_width,
            text_edit_height,
            1,
        );
        MoveWindow(
            apply_button,
            left + 16,
            action_button_top,
            button_width,
            24,
            1,
        );
        MoveWindow(
            cancel_button,
            left + 16 + button_width + 6,
            action_button_top,
            button_width,
            24,
            1,
        );
        for (row, columns) in [
            (0, [(family_label, family_edit), (size_label, size_edit)]),
            (1, [(weight_label, weight_edit), (style_label, style_combo)]),
            (2, [(color_label, color_edit), (align_label, align_combo)]),
            (
                3,
                [
                    (line_height_label, line_height_edit),
                    (letter_spacing_label, letter_spacing_edit),
                ],
            ),
            (
                4,
                [
                    (text_outline_width_label, text_outline_width_edit),
                    (text_outline_color_label, text_outline_color_edit),
                ],
            ),
            (
                6,
                [
                    (text_shadow_x_label, text_shadow_x_edit),
                    (text_shadow_y_label, text_shadow_y_edit),
                ],
            ),
            (
                8,
                [
                    (text_transform_label, text_transform_combo),
                    (text_fill_color_label, text_fill_color_edit),
                ],
            ),
        ] {
            let top = style_top + row * style_row_height;
            let left_column = left + 16;
            for (column, (label, control)) in columns.into_iter().take(2).enumerate() {
                let column_left =
                    left_column + column as i32 * (style_group_width + style_column_gap);
                MoveWindow(label, column_left, top + 1, label_width, 18, 1);
                MoveWindow(
                    control,
                    column_left + label_width,
                    top,
                    style_edit_width,
                    if control == family_edit { 150 } else { 18 },
                    1,
                );
            }
        }
        let shadow_picker_row_top = style_top + style_row_height * 5;
        MoveWindow(
            text_shadow_layer_label,
            left + 16,
            shadow_picker_row_top + 1,
            label_width,
            18,
            1,
        );
        MoveWindow(
            text_shadow_index_combo,
            left + 16 + label_width,
            shadow_picker_row_top,
            style_edit_width,
            18,
            1,
        );
        let shadow_action_left = left + 16 + style_group_width + style_column_gap;
        let shadow_action_width = ((style_group_width - 6) / 2).max(1);
        MoveWindow(
            text_shadow_add_button,
            shadow_action_left,
            shadow_picker_row_top,
            shadow_action_width,
            18,
            1,
        );
        MoveWindow(
            text_shadow_remove_button,
            shadow_action_left + shadow_action_width + 6,
            shadow_picker_row_top,
            shadow_action_width,
            18,
            1,
        );
        let white_space_row_top = style_top + style_row_height * 6;
        MoveWindow(
            white_space_label,
            left + 16,
            white_space_row_top + 1,
            label_width,
            18,
            1,
        );
        MoveWindow(
            white_space_combo,
            left + 16 + label_width,
            white_space_row_top,
            style_edit_width,
            18,
            1,
        );
        let shadow_color_row_top = style_top + style_row_height * 7;
        MoveWindow(
            text_shadow_color_label,
            left + 16,
            shadow_color_row_top + 1,
            label_width,
            18,
            1,
        );
        MoveWindow(
            text_shadow_color_edit,
            left + 16 + label_width,
            shadow_color_row_top,
            style_edit_width,
            18,
            1,
        );
        let shadow_blur_left = left + 16 + style_group_width + style_column_gap;
        MoveWindow(
            text_shadow_blur_label,
            shadow_blur_left,
            shadow_color_row_top + 1,
            label_width,
            18,
            1,
        );
        MoveWindow(
            text_shadow_blur_edit,
            shadow_blur_left + label_width,
            shadow_color_row_top,
            style_edit_width,
            18,
            1,
        );
        let text_gradient_help_top = style_top + style_row_height * 9;
        MoveWindow(
            text_gradient_label,
            left + 16,
            text_gradient_help_top + 1,
            available_width,
            18,
            1,
        );
        let text_gradient_row_top = style_top + style_row_height * 10;
        MoveWindow(
            text_gradient_edit,
            left + 16,
            text_gradient_row_top,
            available_width,
            18,
            1,
        );
        let paragraph_spacing_row_top = style_top + style_row_height * 11;
        MoveWindow(
            paragraph_spacing_label,
            left + 16,
            paragraph_spacing_row_top + 1,
            label_width,
            18,
            1,
        );
        MoveWindow(
            paragraph_spacing_edit,
            left + 16 + label_width,
            paragraph_spacing_row_top,
            style_edit_width,
            18,
            1,
        );
        MoveWindow(
            apply_style_button,
            left + 16,
            action_button_top,
            button_width,
            24,
            1,
        );
        MoveWindow(
            cancel_style_button,
            left + 16 + button_width + 6,
            action_button_top,
            button_width,
            24,
            1,
        );
        MoveWindow(
            import_font_button,
            left + 16,
            style_top - 24,
            available_width,
            20,
            1,
        );
        ShowWindow(
            create_button,
            if mode_available && !editing_any && qicut_editor::qicut_can_create_composition_clip() {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            add_button,
            if mode_available && timeline_top >= 600 && composition_selected && !editing_any {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            text_edit,
            if mode_available && timeline_top >= 600 && editing_text {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            apply_button,
            if mode_available && timeline_top >= 600 && editing_text {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            cancel_button,
            if mode_available && timeline_top >= 600 && editing_text {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        for control in [
            family_label,
            size_label,
            color_label,
            align_label,
            weight_label,
            style_label,
            line_height_label,
            letter_spacing_label,
            text_outline_width_label,
            text_outline_color_label,
            text_shadow_x_label,
            text_shadow_y_label,
            text_shadow_color_label,
            text_shadow_blur_label,
            text_shadow_layer_label,
            text_transform_label,
            text_fill_color_label,
            text_gradient_label,
            paragraph_spacing_label,
            white_space_label,
            family_edit,
            size_edit,
            color_edit,
            align_combo,
            weight_edit,
            style_combo,
            line_height_edit,
            letter_spacing_edit,
            text_outline_width_edit,
            text_outline_color_edit,
            text_shadow_x_edit,
            text_shadow_y_edit,
            text_shadow_color_edit,
            text_shadow_blur_edit,
            text_shadow_index_combo,
            text_transform_combo,
            text_fill_color_edit,
            text_gradient_edit,
            paragraph_spacing_edit,
            white_space_combo,
        ] {
            ShowWindow(
                control,
                if mode_available && timeline_top >= 790 && editing_style {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
        for (control, visible) in [
            (apply_style_button, editing_style),
            (cancel_style_button, editing_style),
            (import_font_button, editing_style),
            (text_shadow_add_button, editing_style),
            (text_shadow_remove_button, editing_style),
        ] {
            ShowWindow(
                control,
                if mode_available && timeline_top >= 772 && visible {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
    }
}

pub(super) unsafe fn qicut_sync_controls(hwnd: HWND) {
    if qicut_text_editor_open() {
        return;
    }
    let text_edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT)) };
    let text = qicut_editor::qicut_selected_composition_layer_text().unwrap_or_default();
    let text = super::qicut_wide(&text);
    unsafe { SetWindowTextW(text_edit, text.as_ptr()) };
}

pub(super) fn qicut_text_editor_open() -> bool {
    QICUT_TEXT_EDITOR_OPEN.load(Ordering::Relaxed)
        || QICUT_TEXT_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
}

fn qicut_text_editor_target() -> Option<(String, u64, String)> {
    QICUT_TEXT_EDITOR_TARGET.get()?.lock().ok()?.clone()
}

fn qicut_set_text_editor_target(target: (String, u64, String)) {
    if let Ok(mut value) = QICUT_TEXT_EDITOR_TARGET
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *value = Some(target);
    }
}

fn qicut_clear_text_editor_state() {
    QICUT_TEXT_EDITOR_OPEN.store(false, Ordering::Relaxed);
    QICUT_TEXT_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
    if let Some(target) = QICUT_TEXT_EDITOR_TARGET.get()
        && let Ok(mut value) = target.lock()
    {
        *value = None;
    }
    if let Some(draft) = QICUT_TEXT_SHADOW_DRAFT.get()
        && let Ok(mut value) = draft.lock()
    {
        *value = None;
    }
}

pub(super) unsafe fn qicut_handle_command(hwnd: HWND, command: u16) -> bool {
    let result = match command {
        QICUT_CONTROL_COMPOSITION_CREATE => {
            Some(qicut_editor::qicut_create_composition_clip_at_playhead())
        }
        QICUT_CONTROL_COMPOSITION_ADD_LAYER => {
            unsafe { qicut_show_layer_menu(hwnd) }.map(|action| match action {
                QiCutCompositionLayerAction::Add(kind) => {
                    qicut_editor::qicut_add_selected_composition_layer(kind)
                }
                QiCutCompositionLayerAction::EditText => unsafe { qicut_open_text_editor(hwnd) },
                QiCutCompositionLayerAction::EditTextStyle => unsafe {
                    qicut_open_text_style_editor(hwnd)
                },
                QiCutCompositionLayerAction::Delete => {
                    qicut_editor::qicut_delete_selected_composition_layer()
                }
            })
        }
        QICUT_CONTROL_COMPOSITION_APPLY_TEXT => {
            Some(unsafe { qicut_read_text(hwnd) }.and_then(|text| {
                let (project_id, expected_revision, layer_id) = qicut_text_editor_target()
                    .ok_or_else(|| "Text editor target is no longer available".to_owned())?;
                qicut_editor::qicut_set_composition_layer_text(
                    &project_id,
                    expected_revision,
                    &layer_id,
                    text,
                )?;
                qicut_close_text_editor(hwnd);
                Ok(())
            }))
        }
        QICUT_CONTROL_COMPOSITION_CANCEL_TEXT => {
            qicut_close_text_editor(hwnd);
            Some(Ok(()))
        }
        QICUT_CONTROL_COMPOSITION_APPLY_STYLE => {
            Some(unsafe { qicut_read_text_style(hwnd) }.and_then(|style| {
                let (project_id, expected_revision, layer_id) = qicut_text_editor_target()
                    .ok_or_else(|| "Text style editor target is no longer available".to_owned())?;
                let family = style.font_family.clone();
                qicut_editor::qicut_set_composition_layer_text_style(
                    &project_id,
                    expected_revision,
                    &layer_id,
                    style,
                )?;
                if let Err(error) = super::qicut_font_picker::qicut_record_recent_font(&family) {
                    super::qicut_set_status(format!("Text style was applied, but recent font history could not be saved: {error}"));
                }
                qicut_close_text_editor(hwnd);
                Ok(())
            }))
        }
        QICUT_CONTROL_COMPOSITION_CANCEL_STYLE => {
            qicut_close_text_editor(hwnd);
            Some(Ok(()))
        }
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_ADD => Some(unsafe { qicut_add_text_shadow(hwnd) }),
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_REMOVE => {
            Some(unsafe { qicut_remove_text_shadow(hwnd) })
        }
        QICUT_CONTROL_COMPOSITION_IMPORT_FONT => {
            let Some(source_path) = (unsafe {
                super::qicut_choose_file(hwnd, super::QiCutFileDialogPurpose::ImportProjectFont)
            }) else {
                return true;
            };
            Some((|| {
                let (project_id, expected_revision, layer_id) = qicut_text_editor_target()
                    .ok_or_else(|| "Text style editor target is no longer available".to_owned())?;
                let (family, revision) = qicut_editor::qicut_import_composition_font(
                    &project_id,
                    expected_revision,
                    &layer_id,
                    &source_path,
                )?;
                let source_document_path =
                    qicut_editor::qicut_selected_composition_source_document_path();
                super::qicut_font_picker::qicut_populate_font_picker(
                    hwnd,
                    QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
                    source_document_path.as_deref(),
                );
                let family_edit =
                    unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_FAMILY)) };
                let family = super::qicut_wide(&family);
                unsafe { SetWindowTextW(family_edit, family.as_ptr()) };
                qicut_set_text_editor_target((project_id, revision, layer_id));
                Ok(())
            })())
        }
        _ => return false,
    };
    if let Some(Err(error)) = result {
        super::qicut_set_status(format!("Composition workspace: {error}"));
    }
    unsafe {
        super::qicut_sync_text_animation_controls(hwnd);
        super::qicut_layout_text_animation_controls(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

pub(super) unsafe fn qicut_handle_notification(
    hwnd: HWND,
    command: u16,
    notification: u16,
) -> bool {
    if command == QICUT_CONTROL_COMPOSITION_FONT_FAMILY {
        if notification == CBN_SELCHANGE as u16 {
            if let Some(family) = super::qicut_font_picker::qicut_selected_font_picker_family(
                hwnd,
                QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
            ) {
                let _ = qicut_editor::qicut_preview_composition_font_family(hwnd, &family);
            }
            return true;
        }
        if notification == CBN_SELENDOK as u16 {
            let Some(family) = super::qicut_font_picker::qicut_selected_font_picker_family(
                hwnd,
                QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
            ) else {
                qicut_editor::qicut_cancel_font_preview(hwnd);
                if let Some(target) = qicut_editor::qicut_selected_composition_text_style() {
                    super::qicut_font_picker::qicut_select_font_picker_family(
                        hwnd,
                        QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
                        &target.style.font_family,
                    );
                }
                return true;
            };
            qicut_editor::qicut_cancel_font_preview(hwnd);
            let result = (|| {
                let mut target =
                    qicut_editor::qicut_selected_composition_text_style().ok_or_else(|| {
                        "Select a composition text layer before choosing a font".to_owned()
                    })?;
                if target.style.font_family.eq_ignore_ascii_case(&family) {
                    return Ok(());
                }
                target.style.font_family = family.clone();
                qicut_editor::qicut_set_composition_layer_text_style(
                    &target.project_id,
                    target.expected_revision,
                    &target.layer_id,
                    target.style,
                )?;
                if let Some(updated) = qicut_editor::qicut_selected_composition_text_style() {
                    qicut_set_text_editor_target((
                        updated.project_id,
                        updated.expected_revision,
                        updated.layer_id,
                    ));
                }
                if let Err(error) = super::qicut_font_picker::qicut_record_recent_font(&family) {
                    super::qicut_set_status(format!(
                        "Composition font was applied, but recent history could not be saved: {error}"
                    ));
                }
                qicut_editor::qicut_spawn_preview(hwnd)
            })();
            if let Err(error) = result {
                super::qicut_set_status(format!("Composition font: {error}"));
            }
            unsafe {
                super::qicut_sync_text_animation_controls(hwnd);
                super::qicut_layout_text_animation_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            return true;
        }
        if notification == CBN_SELENDCANCEL as u16 {
            qicut_editor::qicut_cancel_font_preview(hwnd);
            if let Some(target) = qicut_editor::qicut_selected_composition_text_style() {
                super::qicut_font_picker::qicut_select_font_picker_family(
                    hwnd,
                    QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
                    &target.style.font_family,
                );
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    if command != QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX
        || notification != CBN_SELCHANGE as u16
    {
        return false;
    }
    if let Err(error) = unsafe { qicut_select_text_shadow(hwnd) } {
        super::qicut_set_status(format!("Text shadow editor: {error}"));
    }
    unsafe {
        qicut_sync_text_shadow_controls(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

pub(super) unsafe fn qicut_open_text_editor(hwnd: HWND) -> Result<(), String> {
    let target = qicut_editor::qicut_selected_composition_text_edit_target()
        .ok_or_else(|| "Select a text layer before editing its content".to_owned())?;
    let text = qicut_editor::qicut_selected_composition_layer_text()
        .ok_or_else(|| "Select a text layer before editing its content".to_owned())?;
    let edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT)) };
    let text = super::qicut_wide(&text);
    unsafe { SetWindowTextW(edit, text.as_ptr()) };
    qicut_set_text_editor_target(target);
    QICUT_TEXT_EDITOR_OPEN.store(true, Ordering::Relaxed);
    QICUT_TEXT_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
    unsafe {
        super::qicut_layout_text_animation_controls(hwnd);
        SetFocus(edit);
    }
    Ok(())
}

unsafe fn qicut_open_text_style_editor(hwnd: HWND) -> Result<(), String> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    if qicut_timeline::qicut_timeline_top(client.bottom) < 790 {
        return Err(
            "Increase the available editor height above the timeline to at least 790 px before editing text style"
                .to_owned(),
        );
    }
    let target = qicut_editor::qicut_selected_composition_text_style()
        .ok_or_else(|| "Select a text layer before editing its style".to_owned())?;
    qicut_set_text_shadow_draft(target.style.text_shadows.clone())?;
    unsafe { qicut_refresh_text_shadow_picker(hwnd) }?;
    super::qicut_font_picker::qicut_populate_font_picker(
        hwnd,
        QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
        target.source_document_path.as_deref(),
    );
    for (control_id, value) in [
        (
            QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
            target.style.font_family.clone(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_FONT_SIZE,
            target.style.font_size_px.to_string(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_FONT_WEIGHT,
            target.style.font_weight.to_string(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_LINE_HEIGHT,
            target
                .style
                .line_height_px
                .map_or_else(String::new, |height| height.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_LETTER_SPACING,
            target
                .style
                .letter_spacing_px
                .map_or_else(String::new, |spacing| spacing.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING,
            target
                .style
                .paragraph_spacing_px
                .map_or_else(String::new, |spacing| spacing.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH,
            target
                .style
                .text_outline_width_px
                .map_or_else(String::new, |width| width.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR,
            target.style.text_outline_color.clone().unwrap_or_default(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_COLOR,
            target.style.color.clone(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR,
            target.style.text_fill_color.clone().unwrap_or_default(),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT,
            target
                .style
                .text_gradient_fill
                .as_ref()
                .map(qicut_format_composition_text_gradient)
                .unwrap_or_default(),
        ),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
        let value = super::qicut_wide(&value);
        unsafe { SetWindowTextW(control, value.as_ptr()) };
    }
    let alignment_index = match target.style.text_align {
        qicut_project::QiCutTextAlign::Left => 0,
        qicut_project::QiCutTextAlign::Center => 1,
        qicut_project::QiCutTextAlign::Right => 2,
    };
    let alignment_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_ALIGN)) };
    unsafe { SendMessageW(alignment_combo, CB_SETCURSEL, alignment_index, 0) };
    let style_index = match target.style.font_style {
        qicut_project::QiCutFontStyle::Normal => 0,
        qicut_project::QiCutFontStyle::Italic => 1,
        qicut_project::QiCutFontStyle::Oblique => 2,
    };
    let style_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_STYLE)) };
    unsafe { SendMessageW(style_combo, CB_SETCURSEL, style_index, 0) };
    let text_transform_index = match target.style.text_transform {
        qicut_project::QiCutTextTransform::None => 0,
        qicut_project::QiCutTextTransform::Capitalize => 1,
        qicut_project::QiCutTextTransform::Uppercase => 2,
        qicut_project::QiCutTextTransform::Lowercase => 3,
    };
    let text_transform_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM)) };
    unsafe { SendMessageW(text_transform_combo, CB_SETCURSEL, text_transform_index, 0) };
    let white_space_index = match target.style.white_space {
        qicut_project::QiCutTextWhiteSpace::Normal => 0,
        qicut_project::QiCutTextWhiteSpace::NoWrap => 1,
        qicut_project::QiCutTextWhiteSpace::Pre => 2,
        qicut_project::QiCutTextWhiteSpace::PreWrap => 3,
    };
    let white_space_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE)) };
    unsafe { SendMessageW(white_space_combo, CB_SETCURSEL, white_space_index, 0) };
    unsafe { qicut_sync_text_shadow_controls(hwnd) };
    qicut_set_text_editor_target((target.project_id, target.expected_revision, target.layer_id));
    QICUT_TEXT_EDITOR_OPEN.store(false, Ordering::Relaxed);
    QICUT_TEXT_STYLE_EDITOR_OPEN.store(true, Ordering::Relaxed);
    unsafe {
        super::qicut_layout_text_animation_controls(hwnd);
        SetFocus(GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_FONT_FAMILY),
        ));
    }
    Ok(())
}

fn qicut_close_text_editor(hwnd: HWND) {
    qicut_clear_text_editor_state();
    unsafe {
        SetFocus(hwnd);
        super::qicut_sync_text_animation_controls(hwnd);
        super::qicut_layout_text_animation_controls(hwnd);
    }
}

fn qicut_set_text_shadow_draft(shadows: Vec<qicut_project::QiCutTextShadow>) -> Result<(), String> {
    if shadows.len() > QICUT_TEXT_SHADOW_LIMIT {
        return Err("Text layers support at most eight shadow layers".to_owned());
    }
    let selected_index = (!shadows.is_empty()).then_some(0);
    let mut draft = QICUT_TEXT_SHADOW_DRAFT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?;
    *draft = Some(QiCutTextShadowDraft {
        shadows,
        selected_index,
    });
    Ok(())
}

fn qicut_text_shadow_draft() -> Result<QiCutTextShadowDraft, String> {
    QICUT_TEXT_SHADOW_DRAFT
        .get()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?
        .clone()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())
}

unsafe fn qicut_sync_text_shadow_controls(hwnd: HWND) {
    let draft = qicut_text_shadow_draft().ok();
    let selected = draft
        .as_ref()
        .and_then(|draft| draft.selected_index)
        .is_some_and(|index| {
            draft
                .as_ref()
                .is_some_and(|draft| index < draft.shadows.len())
        });
    for control_id in [
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR,
        QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR,
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
        unsafe { EnableWindow(control, if selected { 1 } else { 0 }) };
    }
    let add_button =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_ADD)) };
    let remove_button = unsafe {
        GetDlgItem(
            hwnd,
            i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_REMOVE),
        )
    };
    let can_add = draft
        .as_ref()
        .is_some_and(|draft| draft.shadows.len() < QICUT_TEXT_SHADOW_LIMIT);
    unsafe {
        EnableWindow(add_button, if can_add { 1 } else { 0 });
        EnableWindow(remove_button, if selected { 1 } else { 0 });
    }
}

unsafe fn qicut_write_text_shadow_fields(
    hwnd: HWND,
    shadow: Option<&qicut_project::QiCutTextShadow>,
) {
    for (control_id, value) in [
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X,
            shadow.map_or_else(String::new, |shadow| shadow.offset_x_px.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y,
            shadow.map_or_else(String::new, |shadow| shadow.offset_y_px.to_string()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR,
            shadow.map_or_else(String::new, |shadow| shadow.color.clone()),
        ),
        (
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR,
            shadow.map_or_else(String::new, |shadow| shadow.blur_radius_px.to_string()),
        ),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
        let value = super::qicut_wide(&value);
        unsafe { SetWindowTextW(control, value.as_ptr()) };
    }
}

unsafe fn qicut_refresh_text_shadow_picker(hwnd: HWND) -> Result<(), String> {
    let draft = qicut_text_shadow_draft()?;
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX)) };
    unsafe { SendMessageW(combo, CB_RESETCONTENT, 0, 0) };
    for (index, shadow) in draft.shadows.iter().enumerate() {
        let label = super::qicut_wide(&format!("Shadow {}: {}", index + 1, shadow.color));
        unsafe { SendMessageW(combo, CB_ADDSTRING, index, label.as_ptr() as isize) };
    }
    unsafe {
        SendMessageW(
            combo,
            CB_SETCURSEL,
            draft.selected_index.unwrap_or(usize::MAX),
            0,
        )
    };
    let selected_shadow = draft
        .selected_index
        .and_then(|index| draft.shadows.get(index));
    unsafe {
        qicut_write_text_shadow_fields(hwnd, selected_shadow);
        qicut_sync_text_shadow_controls(hwnd);
    }
    Ok(())
}

unsafe fn qicut_read_text_shadow_fields(
    hwnd: HWND,
) -> Result<Option<qicut_project::QiCutTextShadow>, String> {
    let shadow_x_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_X,
            32,
            "Shadow X",
        )
    }?;
    let shadow_y_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_Y,
            32,
            "Shadow Y",
        )
    }?;
    let shadow_color_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_COLOR,
            64,
            "Shadow color",
        )
    }?;
    let shadow_blur_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_BLUR,
            32,
            "Shadow blur",
        )
    }?;
    if shadow_x_text.trim().is_empty()
        && shadow_y_text.trim().is_empty()
        && shadow_color_text.trim().is_empty()
        && shadow_blur_text.trim().is_empty()
    {
        return Ok(None);
    }
    let offset_x_px = if shadow_x_text.trim().is_empty() {
        0.0
    } else {
        shadow_x_text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Shadow X and Y must be numbers from -64 to 64 pixels".to_owned())?
    };
    let offset_y_px = if shadow_y_text.trim().is_empty() {
        0.0
    } else {
        shadow_y_text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Shadow X and Y must be numbers from -64 to 64 pixels".to_owned())?
    };
    if !offset_x_px.is_finite()
        || !(-64.0..=64.0).contains(&offset_x_px)
        || !offset_y_px.is_finite()
        || !(-64.0..=64.0).contains(&offset_y_px)
    {
        return Err("Shadow X and Y must be from -64 to 64 pixels".to_owned());
    }
    let color = shadow_color_text.trim();
    if color.is_empty() {
        return Err("Enter a color for the text shadow".to_owned());
    }
    let blur_radius_px = if shadow_blur_text.trim().is_empty() {
        0.0
    } else {
        shadow_blur_text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Shadow blur must be a number from 0 to 64 pixels".to_owned())?
    };
    if !blur_radius_px.is_finite() || !(0.0..=64.0).contains(&blur_radius_px) {
        return Err("Shadow blur must be from 0 to 64 pixels".to_owned());
    }
    Ok(Some(qicut_project::QiCutTextShadow {
        offset_x_px,
        offset_y_px,
        blur_radius_px,
        color: color.to_owned(),
    }))
}

unsafe fn qicut_save_current_text_shadow(hwnd: HWND) -> Result<(), String> {
    let Some(index) = qicut_text_shadow_draft()?.selected_index else {
        return Ok(());
    };
    let shadow = unsafe { qicut_read_text_shadow_fields(hwnd) }?
        .ok_or_else(|| "Use Remove Shadow to delete the selected shadow layer".to_owned())?;
    let mut guard = QICUT_TEXT_SHADOW_DRAFT
        .get()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?;
    let draft = guard
        .as_mut()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?;
    let target = draft
        .shadows
        .get_mut(index)
        .ok_or_else(|| "Selected text shadow no longer exists".to_owned())?;
    *target = shadow;
    Ok(())
}

unsafe fn qicut_select_text_shadow(hwnd: HWND) -> Result<(), String> {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_SHADOW_INDEX)) };
    let selection = unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) };
    let selected_index = (selection >= 0).then_some(selection as usize);
    if let Err(error) = unsafe { qicut_save_current_text_shadow(hwnd) } {
        let old_index = qicut_text_shadow_draft()
            .ok()
            .and_then(|draft| draft.selected_index)
            .unwrap_or(usize::MAX);
        unsafe { SendMessageW(combo, CB_SETCURSEL, old_index, 0) };
        return Err(error);
    }
    let mut guard = QICUT_TEXT_SHADOW_DRAFT
        .get()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?;
    let draft = guard
        .as_mut()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?;
    if selected_index.is_some_and(|index| index >= draft.shadows.len()) {
        return Err("Selected text shadow no longer exists".to_owned());
    }
    draft.selected_index = selected_index;
    let shadow = selected_index
        .and_then(|index| draft.shadows.get(index))
        .cloned();
    drop(guard);
    unsafe {
        qicut_write_text_shadow_fields(hwnd, shadow.as_ref());
        qicut_sync_text_shadow_controls(hwnd);
    }
    Ok(())
}

unsafe fn qicut_add_text_shadow(hwnd: HWND) -> Result<(), String> {
    unsafe { qicut_save_current_text_shadow(hwnd) }?;
    let mut guard = QICUT_TEXT_SHADOW_DRAFT
        .get()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?;
    let draft = guard
        .as_mut()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?;
    if draft.shadows.len() >= QICUT_TEXT_SHADOW_LIMIT {
        return Err("Text layers support at most eight shadow layers".to_owned());
    }
    let index = draft.shadows.len();
    draft.shadows.push(qicut_project::QiCutTextShadow {
        offset_x_px: 0.0,
        offset_y_px: 2.0,
        blur_radius_px: 4.0,
        color: "#000000".to_owned(),
    });
    draft.selected_index = Some(index);
    drop(guard);
    unsafe { qicut_refresh_text_shadow_picker(hwnd) }
}

unsafe fn qicut_remove_text_shadow(hwnd: HWND) -> Result<(), String> {
    let mut guard = QICUT_TEXT_SHADOW_DRAFT
        .get()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?
        .lock()
        .map_err(|_| "Text shadow editor state is unavailable".to_owned())?;
    let draft = guard
        .as_mut()
        .ok_or_else(|| "Text shadow editor is not open".to_owned())?;
    let index = draft
        .selected_index
        .ok_or_else(|| "Select a shadow layer before removing it".to_owned())?;
    if index >= draft.shadows.len() {
        return Err("Selected text shadow no longer exists".to_owned());
    }
    draft.shadows.remove(index);
    draft.selected_index = if draft.shadows.is_empty() {
        None
    } else {
        Some(index.min(draft.shadows.len() - 1))
    };
    drop(guard);
    unsafe { qicut_refresh_text_shadow_picker(hwnd) }
}

unsafe fn qicut_collect_text_shadows(
    hwnd: HWND,
) -> Result<Vec<qicut_project::QiCutTextShadow>, String> {
    if qicut_text_shadow_draft()?.selected_index.is_some() {
        unsafe { qicut_save_current_text_shadow(hwnd) }?;
    }
    Ok(qicut_text_shadow_draft()?.shadows)
}

unsafe fn qicut_read_text(hwnd: HWND) -> Result<String, String> {
    let edit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT)) };
    let length = unsafe { GetWindowTextLengthW(edit) };
    if !(0..=16_384).contains(&length) {
        return Err("Composition text is limited to 16,384 UTF-16 code units".to_owned());
    }
    let mut buffer = vec![0_u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(edit, buffer.as_mut_ptr(), length + 1) };
    if copied < 0 {
        return Err("Could not read composition text".to_owned());
    }
    Ok(String::from_utf16_lossy(&buffer[..copied as usize]))
}

unsafe fn qicut_read_text_style(
    hwnd: HWND,
) -> Result<qicut_editor::QiCutDesktopCompositionTextStyle, String> {
    let font_family = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_FONT_FAMILY,
            256,
            "Font family",
        )
    }?;
    let font_size_text = unsafe {
        qicut_read_single_line(hwnd, QICUT_CONTROL_COMPOSITION_FONT_SIZE, 32, "Font size")
    }?;
    let font_size_px = font_size_text
        .trim()
        .parse::<f64>()
        .map_err(|_| "Font size must be a number in pixels (for example, 48 or 36.5)".to_owned())?;
    if !font_size_px.is_finite() || !(1.0..=16_384.0).contains(&font_size_px) {
        return Err("Font size must be between 1 and 16,384 pixels".to_owned());
    }
    let font_weight_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_FONT_WEIGHT,
            32,
            "Font weight",
        )
    }?;
    let font_weight = font_weight_text
        .trim()
        .parse::<f64>()
        .map_err(|_| "Font weight must be a number from 1 to 1000".to_owned())?;
    if !font_weight.is_finite() || !(1.0..=1000.0).contains(&font_weight) {
        return Err("Font weight must be a number from 1 to 1000".to_owned());
    }
    let line_height_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_LINE_HEIGHT,
            32,
            "Line height",
        )
    }?;
    let line_height_px = if line_height_text.trim().is_empty() {
        None
    } else {
        let line_height_px = line_height_text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Line height must be empty or a pixel value from 0 to 16384".to_owned())?;
        if !line_height_px.is_finite() || !(0.0..=16_384.0).contains(&line_height_px) {
            return Err("Line height must be from 0 to 16384 pixels".to_owned());
        }
        Some(line_height_px)
    };
    let letter_spacing_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_LETTER_SPACING,
            32,
            "Letter spacing",
        )
    }?;
    let letter_spacing_px = if letter_spacing_text.trim().is_empty() {
        None
    } else {
        let spacing = letter_spacing_text.trim().parse::<f64>().map_err(|_| {
            "Letter spacing must be empty or a pixel value from -64 to 64".to_owned()
        })?;
        if !spacing.is_finite() || !(-64.0..=64.0).contains(&spacing) {
            return Err("Letter spacing must be from -64 to 64 pixels".to_owned());
        }
        Some(spacing)
    };
    let paragraph_spacing_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_PARAGRAPH_SPACING,
            32,
            "Paragraph spacing",
        )
    }?;
    let paragraph_spacing_px = if paragraph_spacing_text.trim().is_empty() {
        None
    } else {
        let spacing = paragraph_spacing_text.trim().parse::<f64>().map_err(|_| {
            "Paragraph spacing must be empty or a pixel value from 0 to 16384".to_owned()
        })?;
        if !spacing.is_finite() || !(0.0..=16_384.0).contains(&spacing) {
            return Err("Paragraph spacing must be from 0 to 16384 pixels".to_owned());
        }
        Some(spacing)
    };
    let outline_width_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_WIDTH,
            32,
            "Text outline width",
        )
    }?;
    let text_outline_width_px = if outline_width_text.trim().is_empty() {
        None
    } else {
        let width = outline_width_text.trim().parse::<f64>().map_err(|_| {
            "Text outline width must be empty or a pixel value from 0 to 64".to_owned()
        })?;
        if !width.is_finite() || !(0.0..=64.0).contains(&width) {
            return Err("Text outline width must be from 0 to 64 pixels".to_owned());
        }
        Some(width)
    };
    let text_outline_color_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_OUTLINE_COLOR,
            64,
            "Text outline color",
        )
    }?;
    let text_outline_color = (!text_outline_color_text.trim().is_empty())
        .then(|| text_outline_color_text.trim().to_owned());
    let text_shadows = unsafe { qicut_collect_text_shadows(hwnd) }?;
    let color = unsafe {
        qicut_read_single_line(hwnd, QICUT_CONTROL_COMPOSITION_TEXT_COLOR, 64, "Text color")
    }?;
    let text_fill_color = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_FILL_COLOR,
            64,
            "Text fill color",
        )
    }?;
    let text_fill_color =
        (!text_fill_color.trim().is_empty()).then(|| text_fill_color.trim().to_owned());
    let gradient_text = unsafe {
        qicut_read_single_line(
            hwnd,
            QICUT_CONTROL_COMPOSITION_TEXT_GRADIENT,
            1024,
            "Text gradient",
        )
    }?;
    let text_gradient_fill = qicut_parse_composition_text_gradient(&gradient_text)?;
    if text_fill_color.is_some() && text_gradient_fill.is_some() {
        return Err("Use either a solid text fill or a gradient, not both".to_owned());
    }
    let alignment_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_ALIGN)) };
    let alignment = unsafe { SendMessageW(alignment_combo, CB_GETCURSEL, 0, 0) };
    let text_align = match alignment as i32 {
        0 => qicut_project::QiCutTextAlign::Left,
        1 => qicut_project::QiCutTextAlign::Center,
        2 => qicut_project::QiCutTextAlign::Right,
        _ => return Err("Choose left, center, or right text alignment".to_owned()),
    };
    let style_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_FONT_STYLE)) };
    let style = unsafe { SendMessageW(style_combo, CB_GETCURSEL, 0, 0) };
    let font_style = match style as i32 {
        0 => qicut_project::QiCutFontStyle::Normal,
        1 => qicut_project::QiCutFontStyle::Italic,
        2 => qicut_project::QiCutFontStyle::Oblique,
        _ => return Err("Choose normal, italic, or oblique font style".to_owned()),
    };
    let text_transform_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_TRANSFORM)) };
    let text_transform =
        match unsafe { SendMessageW(text_transform_combo, CB_GETCURSEL, 0, 0) } as i32 {
            0 => qicut_project::QiCutTextTransform::None,
            1 => qicut_project::QiCutTextTransform::Capitalize,
            2 => qicut_project::QiCutTextTransform::Uppercase,
            3 => qicut_project::QiCutTextTransform::Lowercase,
            _ => return Err("Choose a supported text case transformation".to_owned()),
        };
    let white_space_combo =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_COMPOSITION_TEXT_WHITE_SPACE)) };
    let white_space = match unsafe { SendMessageW(white_space_combo, CB_GETCURSEL, 0, 0) } as i32 {
        0 => qicut_project::QiCutTextWhiteSpace::Normal,
        1 => qicut_project::QiCutTextWhiteSpace::NoWrap,
        2 => qicut_project::QiCutTextWhiteSpace::Pre,
        3 => qicut_project::QiCutTextWhiteSpace::PreWrap,
        _ => return Err("Choose normal, no wrap, pre, or pre-wrap text layout".to_owned()),
    };
    Ok(qicut_editor::QiCutDesktopCompositionTextStyle {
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
        white_space,
        text_transform,
    })
}

unsafe fn qicut_read_single_line(
    hwnd: HWND,
    control_id: u16,
    max_units: i32,
    label: &str,
) -> Result<String, String> {
    let edit = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    let length = unsafe { GetWindowTextLengthW(edit) };
    if !(0..=max_units).contains(&length) {
        return Err(format!("{label} exceeds the {max_units}-character limit"));
    }
    let mut buffer = vec![0_u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(edit, buffer.as_mut_ptr(), length + 1) };
    if copied < 0 {
        return Err(format!("Could not read {label}"));
    }
    Ok(String::from_utf16_lossy(&buffer[..copied as usize]))
}

fn qicut_format_composition_text_gradient(
    gradient: &qicut_project::QiCutTextGradientFill,
) -> String {
    let stops = gradient
        .stops
        .iter()
        .map(|stop| format!("{}@{}", stop.color, stop.offset))
        .collect::<Vec<_>>()
        .join("; ");
    let shape = match gradient.radial_shape {
        qicut_project::QiCutTextGradientRadialShape::Circle => "circle",
        qicut_project::QiCutTextGradientRadialShape::Ellipse => "ellipse",
    };
    let direction = match gradient.kind {
        qicut_project::QiCutTextGradientKind::Linear => format!(
            "{}{}",
            if gradient.repeating {
                "repeating linear "
            } else {
                ""
            },
            gradient.angle_deg
        ),
        qicut_project::QiCutTextGradientKind::Radial => format!(
            "{}radial {shape}{}{}",
            if gradient.repeating { "repeating " } else { "" },
            gradient
                .radial_radius_x_percent
                .zip(gradient.radial_radius_y_percent)
                .map(|(radius_x, radius_y)| format!(" {radius_x}% {radius_y}%"))
                .unwrap_or_default(),
            if gradient.center_x_percent == 50.0 && gradient.center_y_percent == 50.0 {
                String::new()
            } else {
                format!(
                    " at {}% {}%",
                    gradient.center_x_percent, gradient.center_y_percent
                )
            }
        ),
        qicut_project::QiCutTextGradientKind::Conic => format!(
            "{}conic {}{}",
            if gradient.repeating { "repeating " } else { "" },
            gradient.angle_deg,
            if gradient.center_x_percent == 50.0 && gradient.center_y_percent == 50.0 {
                String::new()
            } else {
                format!(
                    " at {}% {}%",
                    gradient.center_x_percent, gradient.center_y_percent
                )
            }
        ),
    };
    let mut parts = vec![direction, stops];
    if gradient.size_width_percent != 100.0 || gradient.size_height_percent != 100.0 {
        parts.push(format!(
            "size={}% {}%",
            gradient.size_width_percent, gradient.size_height_percent
        ));
    }
    if gradient.position_x_percent != 0.0 || gradient.position_y_percent != 0.0 {
        parts.push(format!(
            "position={}% {}%",
            gradient.position_x_percent, gradient.position_y_percent
        ));
    }
    parts.join(" | ")
}

fn qicut_parse_composition_text_gradient(
    value: &str,
) -> Result<Option<qicut_project::QiCutTextGradientFill>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let mut sections = value.split('|').map(str::trim);
    let angle_text = sections.next().ok_or_else(|| {
        "Gradient format is angle | color@offset; color@offset (for example: 90 | #FF6B35@0; #7B61FF@1)".to_owned()
    })?;
    let stops_text = sections.next().ok_or_else(|| {
        "Gradient format is angle | color@offset; color@offset (for example: 90 | #FF6B35@0; #7B61FF@1)".to_owned()
    })?;
    let direction = angle_text.trim();
    let repeating_linear = direction.strip_prefix("repeating linear ");
    let repeating_radial = direction.strip_prefix("repeating radial ");
    let repeating_conic = direction.strip_prefix("repeating conic ");
    let linear_prelude = repeating_linear.or_else(|| direction.strip_prefix("linear "));
    let radial_prelude = repeating_radial
        .or_else(|| direction.strip_prefix("radial "))
        .map(qicut_parse_text_radial_prelude)
        .transpose()?;
    let conic_prelude = repeating_conic
        .or_else(|| direction.strip_prefix("conic "))
        .map(qicut_parse_text_conic_prelude)
        .transpose()?;
    let (
        kind,
        radial_shape,
        angle_deg,
        repeating,
        center_x_percent,
        center_y_percent,
        radial_radius_x_percent,
        radial_radius_y_percent,
    ) = if let Some(radial) = radial_prelude {
        (
            qicut_project::QiCutTextGradientKind::Radial,
            radial.shape,
            180.0,
            repeating_radial.is_some(),
            radial.center_x_percent,
            radial.center_y_percent,
            radial.radius_x_percent,
            radial.radius_y_percent,
        )
    } else if let Some((angle, center_x, center_y)) = conic_prelude {
        (
            qicut_project::QiCutTextGradientKind::Conic,
            qicut_project::QiCutTextGradientRadialShape::Ellipse,
            angle,
            repeating_conic.is_some(),
            center_x,
            center_y,
            None,
            None,
        )
    } else {
        let angle_text = linear_prelude.unwrap_or(direction);
        let angle_deg = angle_text
            .trim()
            .parse::<f64>()
            .map_err(|_| "Gradient angle must be a number from 0 to 360 degrees".to_owned())?;
        if !angle_deg.is_finite() || !(0.0..=360.0).contains(&angle_deg) {
            return Err("Gradient angle must be from 0 to 360 degrees".to_owned());
        }
        (
            qicut_project::QiCutTextGradientKind::Linear,
            qicut_project::QiCutTextGradientRadialShape::Ellipse,
            angle_deg,
            repeating_linear.is_some(),
            50.0,
            50.0,
            None,
            None,
        )
    };
    let entries = stops_text
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect::<Vec<_>>();
    if !(2..=16).contains(&entries.len()) {
        return Err("A text gradient needs 2 to 16 color@offset stops".to_owned());
    }
    let stops = entries
        .into_iter()
        .map(|entry| {
            let (color, offset_text) = entry
                .split_once('@')
                .ok_or_else(|| "Each text gradient stop must use color@offset syntax".to_owned())?;
            let color = color.trim();
            if color.is_empty() || color.len() > 32 {
                return Err("Gradient stop colors must contain 1 to 32 characters".to_owned());
            }
            let offset = offset_text
                .trim()
                .parse::<f64>()
                .map_err(|_| "Gradient stop offsets must be numbers from 0 to 1".to_owned())?;
            if !offset.is_finite() || !(0.0..=1.0).contains(&offset) {
                return Err("Gradient stop offsets must be from 0 to 1".to_owned());
            }
            Ok(qicut_project::QiCutTextGradientStop {
                offset,
                color: color.to_owned(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if stops.windows(2).any(|pair| pair[0].offset > pair[1].offset) {
        return Err("Gradient stop offsets must be in ascending order".to_owned());
    }
    if repeating
        && stops
            .last()
            .is_none_or(|last| last.offset <= stops[0].offset)
    {
        return Err("A repeating gradient needs a positive first-to-last stop interval".to_owned());
    }
    let mut gradient = qicut_project::QiCutTextGradientFill {
        kind,
        radial_shape,
        radial_radius_x_percent,
        radial_radius_y_percent,
        repeating,
        angle_deg,
        size_width_percent: 100.0,
        size_height_percent: 100.0,
        position_x_percent: 0.0,
        position_y_percent: 0.0,
        center_x_percent,
        center_y_percent,
        stops,
    };
    for section in sections {
        if let Some(size) = section.strip_prefix("size=") {
            let mut dimensions = size.split_whitespace();
            let width = dimensions
                .next()
                .ok_or_else(|| "Gradient size must use `size=WIDTH% HEIGHT%`".to_owned())?;
            let height = dimensions
                .next()
                .ok_or_else(|| "Gradient size must use `size=WIDTH% HEIGHT%`".to_owned())?;
            if dimensions.next().is_some() {
                return Err("Gradient size accepts exactly two percentages".to_owned());
            }
            gradient.size_width_percent = qicut_parse_text_gradient_percent(width)?;
            gradient.size_height_percent = qicut_parse_text_gradient_percent(height)?;
        } else if let Some(position) = section.strip_prefix("position=") {
            let mut coordinates = position.split_whitespace();
            let x = coordinates
                .next()
                .ok_or_else(|| "Gradient position must use `position=X% Y%`".to_owned())?;
            let y = coordinates
                .next()
                .ok_or_else(|| "Gradient position must use `position=X% Y%`".to_owned())?;
            if coordinates.next().is_some() {
                return Err("Gradient position accepts exactly two percentages".to_owned());
            }
            gradient.position_x_percent = qicut_parse_text_gradient_signed_percent(x)?;
            gradient.position_y_percent = qicut_parse_text_gradient_signed_percent(y)?;
        } else {
            return Err(
                "Gradient options use `size=WIDTH% HEIGHT%` or `position=X% Y%`".to_owned(),
            );
        }
    }
    Ok(Some(gradient))
}

struct QiCutCompositionRadialGradientStyle {
    shape: qicut_project::QiCutTextGradientRadialShape,
    center_x_percent: f64,
    center_y_percent: f64,
    radius_x_percent: Option<f64>,
    radius_y_percent: Option<f64>,
}

fn qicut_parse_text_radial_prelude(
    value: &str,
) -> Result<QiCutCompositionRadialGradientStyle, String> {
    let tokens = value.split_whitespace().collect::<Vec<_>>();
    let shape = match tokens
        .first()
        .map(|token| token.to_ascii_lowercase())
        .as_deref()
    {
        Some("circle") => qicut_project::QiCutTextGradientRadialShape::Circle,
        Some("ellipse") => qicut_project::QiCutTextGradientRadialShape::Ellipse,
        _ => return Err("Radial gradient shape must be circle or ellipse".to_owned()),
    };
    let at_index = tokens
        .iter()
        .position(|token| token.eq_ignore_ascii_case("at"));
    let size_tokens = &tokens[1..at_index.unwrap_or(tokens.len())];
    let (radius_x, radius_y) = match size_tokens {
        [] => (None, None),
        [radius_x, radius_y] if shape == qicut_project::QiCutTextGradientRadialShape::Ellipse => {
            let parse_radius = |value: &str| -> Result<f64, String> {
                let percent = value
                    .strip_suffix('%')
                    .ok_or_else(|| "Ellipse radii must use percentages".to_owned())?
                    .parse::<f64>()
                    .map_err(|_| "Ellipse radii must be finite percentages".to_owned())?;
                if percent.is_finite() && (0.01..=10_000.0).contains(&percent) {
                    Ok(percent)
                } else {
                    Err("Ellipse radii must be from 0.01% to 10000%".to_owned())
                }
            };
            (Some(parse_radius(radius_x)?), Some(parse_radius(radius_y)?))
        }
        _ => {
            return Err(
                "Radial gradients accept optional ellipse width/height percentages".to_owned(),
            );
        }
    };
    let (center_x, center_y) = if let Some(at_index) = at_index {
        let position = &tokens[at_index + 1..];
        let parse_position = |value: &str, horizontal: bool| -> Result<f64, String> {
            if value.eq_ignore_ascii_case("center") {
                return Ok(50.0);
            }
            let keyword = match (horizontal, value.to_ascii_lowercase().as_str()) {
                (true, "left") | (false, "top") => Some(0.0),
                (true, "right") | (false, "bottom") => Some(100.0),
                _ => None,
            };
            if let Some(keyword) = keyword {
                return Ok(keyword);
            }
            let percent = value
                .strip_suffix('%')
                .ok_or_else(|| {
                    "Radial center coordinates must use percentages or keywords".to_owned()
                })?
                .parse::<f64>()
                .map_err(|_| "Radial center coordinates must be finite percentages".to_owned())?;
            if percent.is_finite() && (-10_000.0..=10_000.0).contains(&percent) {
                Ok(percent)
            } else {
                Err("Radial center percentages must be from -10000% to 10000%".to_owned())
            }
        };
        match position {
            [vertical] if matches!(vertical.to_ascii_lowercase().as_str(), "top" | "bottom") => {
                (50.0, parse_position(vertical, false)?)
            }
            [horizontal] => (parse_position(horizontal, true)?, 50.0),
            [vertical, horizontal]
                if matches!(vertical.to_ascii_lowercase().as_str(), "top" | "bottom") =>
            {
                (
                    parse_position(horizontal, true)?,
                    parse_position(vertical, false)?,
                )
            }
            [vertical, horizontal]
                if matches!(horizontal.to_ascii_lowercase().as_str(), "left" | "right") =>
            {
                (
                    parse_position(horizontal, true)?,
                    parse_position(vertical, false)?,
                )
            }
            [horizontal, vertical] => (
                parse_position(horizontal, true)?,
                parse_position(vertical, false)?,
            ),
            _ => return Err("Radial center uses one or two positions after `at`".to_owned()),
        }
    } else {
        (50.0, 50.0)
    };
    Ok(QiCutCompositionRadialGradientStyle {
        shape,
        center_x_percent: center_x,
        center_y_percent: center_y,
        radius_x_percent: radius_x,
        radius_y_percent: radius_y,
    })
}

fn qicut_parse_text_conic_prelude(value: &str) -> Result<(f64, f64, f64), String> {
    let tokens = value.split_whitespace().collect::<Vec<_>>();
    let mut cursor = 0;
    let mut angle_deg = 0.0;
    if tokens
        .first()
        .is_some_and(|token| token.eq_ignore_ascii_case("from"))
    {
        cursor += 1;
        angle_deg = qicut_parse_text_gradient_angle(
            tokens
                .get(cursor)
                .ok_or_else(|| "Conic gradient `from` needs an angle".to_owned())?,
        )?;
        cursor += 1;
    } else if tokens
        .first()
        .is_some_and(|token| !token.eq_ignore_ascii_case("at"))
    {
        angle_deg = qicut_parse_text_gradient_angle(tokens[0])?;
        cursor = 1;
    }
    let mut center = (50.0, 50.0);
    if tokens
        .get(cursor)
        .is_some_and(|token| token.eq_ignore_ascii_case("at"))
    {
        cursor += 1;
        let positions = &tokens[cursor..];
        if !(1..=2).contains(&positions.len()) {
            return Err(
                "Conic center must use one or two percentages or position keywords".to_owned(),
            );
        }
        let parse_axis = |token: &str, horizontal: bool| {
            let keyword = token.to_ascii_lowercase();
            let keyword_percent = match keyword.as_str() {
                "left" if horizontal => Some(0.0),
                "right" if horizontal => Some(100.0),
                "top" if !horizontal => Some(0.0),
                "bottom" if !horizontal => Some(100.0),
                "center" => Some(50.0),
                _ => None,
            };
            if let Some(percent) = keyword_percent {
                return Ok(percent);
            }
            let percent = token
                .trim()
                .strip_suffix('%')
                .ok_or_else(|| {
                    "Conic center coordinates must use percentages or position keywords".to_owned()
                })?
                .trim()
                .parse::<f64>()
                .map_err(|_| "Conic center percentages must be finite numbers".to_owned())?;
            if !percent.is_finite() || !(-10_000.0..=10_000.0).contains(&percent) {
                return Err("Conic center percentages must be from -10000% to 10000%".to_owned());
            }
            Ok(percent)
        };
        center = match positions {
            [one] if matches!(one.to_ascii_lowercase().as_str(), "top" | "bottom") => {
                (50.0, parse_axis(one, false)?)
            }
            [one] => (parse_axis(one, true)?, 50.0),
            [first, second]
                if matches!(first.to_ascii_lowercase().as_str(), "top" | "bottom")
                    && !matches!(second.to_ascii_lowercase().as_str(), "top" | "bottom") =>
            {
                (parse_axis(second, true)?, parse_axis(first, false)?)
            }
            [first, second] if matches!(second.to_ascii_lowercase().as_str(), "left" | "right") => {
                (parse_axis(second, true)?, parse_axis(first, false)?)
            }
            [first, second] => (parse_axis(first, true)?, parse_axis(second, false)?),
            _ => unreachable!("one or two conic center positions were checked"),
        };
        cursor = tokens.len();
    }
    if cursor != tokens.len() {
        return Err("Conic gradient syntax is `conic ANGLE at X% Y%`".to_owned());
    }
    if !angle_deg.is_finite() || !(0.0..=360.0).contains(&angle_deg) {
        return Err("Conic gradient angle must be from 0 to 360 degrees".to_owned());
    }
    Ok((angle_deg, center.0, center.1))
}

fn qicut_parse_text_gradient_angle(value: &str) -> Result<f64, String> {
    let value = value.trim().to_ascii_lowercase();
    let (number, multiplier) = if let Some(value) = value.strip_suffix("deg") {
        (value, 1.0)
    } else if let Some(value) = value.strip_suffix("turn") {
        (value, 360.0)
    } else if let Some(value) = value.strip_suffix("grad") {
        (value, 0.9)
    } else if let Some(value) = value.strip_suffix("rad") {
        (value, 180.0 / std::f64::consts::PI)
    } else {
        (value.as_str(), 1.0)
    };
    number
        .trim()
        .parse::<f64>()
        .map(|number| number * multiplier)
        .map_err(|_| "Conic gradient angle must be a number from 0 to 360 degrees".to_owned())
}

fn qicut_parse_text_gradient_percent(value: &str) -> Result<f64, String> {
    let percent = value
        .trim()
        .strip_suffix('%')
        .ok_or_else(|| "Gradient dimensions must be percentages".to_owned())?
        .trim()
        .parse::<f64>()
        .map_err(|_| "Gradient dimensions must be finite percentages".to_owned())?;
    if !percent.is_finite() || !(0.01..=10_000.0).contains(&percent) {
        return Err("Gradient dimensions must be from 0.01% to 10000%".to_owned());
    }
    Ok(percent)
}

fn qicut_parse_text_gradient_signed_percent(value: &str) -> Result<f64, String> {
    let percent = value
        .trim()
        .strip_suffix('%')
        .ok_or_else(|| "Gradient positions must be percentages".to_owned())?
        .trim()
        .parse::<f64>()
        .map_err(|_| "Gradient positions must be finite percentages".to_owned())?;
    if !percent.is_finite() || !(-10_000.0..=10_000.0).contains(&percent) {
        return Err("Gradient positions must be from -10000% to 10000%".to_owned());
    }
    Ok(percent)
}

unsafe fn qicut_show_layer_menu(hwnd: HWND) -> Option<QiCutCompositionLayerAction> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return None;
    }
    for (id, label) in [
        (QICUT_MENU_LAYER_TEXT, "Text"),
        (QICUT_MENU_LAYER_RECTANGLE, "Rectangle"),
        (QICUT_MENU_LAYER_ELLIPSE, "Ellipse"),
        (QICUT_MENU_LAYER_ASSET, "Selected image/video asset"),
        (QICUT_MENU_LAYER_EDIT_TEXT, "Edit selected text..."),
        (
            QICUT_MENU_LAYER_EDIT_TEXT_STYLE,
            "Edit selected text style...",
        ),
        (QICUT_MENU_LAYER_DELETE, "Delete selected layer"),
    ] {
        let caption = super::qicut_wide(label);
        unsafe { AppendMenuW(menu, MF_STRING, id as usize, caption.as_ptr()) };
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) };
    let command = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    let action = match command {
        QICUT_MENU_LAYER_TEXT => {
            QiCutCompositionLayerAction::Add(QiCutDesktopCompositionLayerKind::Text)
        }
        QICUT_MENU_LAYER_RECTANGLE => {
            QiCutCompositionLayerAction::Add(QiCutDesktopCompositionLayerKind::Rectangle)
        }
        QICUT_MENU_LAYER_ELLIPSE => {
            QiCutCompositionLayerAction::Add(QiCutDesktopCompositionLayerKind::Ellipse)
        }
        QICUT_MENU_LAYER_ASSET => {
            QiCutCompositionLayerAction::Add(QiCutDesktopCompositionLayerKind::SelectedAsset)
        }
        QICUT_MENU_LAYER_EDIT_TEXT => QiCutCompositionLayerAction::EditText,
        QICUT_MENU_LAYER_EDIT_TEXT_STYLE => QiCutCompositionLayerAction::EditTextStyle,
        QICUT_MENU_LAYER_DELETE => QiCutCompositionLayerAction::Delete,
        _ => return None,
    };
    unsafe { SetFocus(hwnd) };
    Some(action)
}

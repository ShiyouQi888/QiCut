//! Native editor for a clip's retained custom CSS mask value.

use std::{
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::DRAWITEMSTRUCT,
        Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_ESCAPE},
        WindowsAndMessaging::{
            BS_OWNERDRAW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetClientRect, GetDlgItem,
            GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, LoadCursorW, MINMAXINFO, MoveWindow,
            PostMessageW, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT,
            WM_CTLCOLORSTATIC, WM_DRAWITEM, WM_GETMINMAXINFO, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE,
            WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::qicut_editor::{self, QiCutDesktopCustomMaskCssSnapshot};

const QICUT_CUSTOM_MASK_CSS_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 67, 117, 115, 116, 111, 109, 77, 97, 115, 107, 67, 115, 115, 68, 105,
    97, 108, 111, 103, 0,
];
const QICUT_CUSTOM_MASK_CSS_EDITOR: u16 = 4801;
const QICUT_CUSTOM_MASK_CSS_INFO: u16 = 4802;
const QICUT_CUSTOM_MASK_CSS_STATUS: u16 = 4803;
const QICUT_CUSTOM_MASK_CSS_SAVE: u16 = 4804;
const QICUT_CUSTOM_MASK_CSS_CLEAR: u16 = 4805;
const QICUT_CUSTOM_MASK_CSS_CANCEL: u16 = 2;
const QICUT_CUSTOM_MASK_CSS_ADD_IMAGE: u16 = 4807;
const QICUT_CUSTOM_MASK_CSS_TEXT_LIMIT: usize = 32_768;
const QICUT_CUSTOM_MASK_CSS_EM_SETLIMITTEXT: u32 = 0x00c5;

static QICUT_CUSTOM_MASK_CSS_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CUSTOM_MASK_CSS_CONTEXT: OnceLock<Mutex<Option<QiCutCustomMaskCssDialogState>>> =
    OnceLock::new();

struct QiCutCustomMaskCssDialogState {
    parent: isize,
    window: isize,
    snapshot: QiCutDesktopCustomMaskCssSnapshot,
}

pub(super) fn qicut_open(
    parent: HWND,
    snapshot: QiCutDesktopCustomMaskCssSnapshot,
) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(window) = qicut_custom_mask_css_context()
        .lock()
        .map_err(|_| "QiCut custom mask editor state is unavailable".to_owned())?
        .as_ref()
        .map(|state| state.window)
        .filter(|window| *window != 0)
    {
        unsafe { SetForegroundWindow(window as HWND) };
        return Ok(());
    }
    *qicut_custom_mask_css_context()
        .lock()
        .map_err(|_| "QiCut custom mask editor state is unavailable".to_owned())? =
        Some(QiCutCustomMaskCssDialogState {
            parent: parent as isize,
            window: 0,
            snapshot,
        });

    let title = qicut_wide("QiCut — Custom CSS Mask");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_CUSTOM_MASK_CSS_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            80,
            800,
            700,
            parent,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if window.is_null() {
        *qicut_custom_mask_css_context()
            .lock()
            .map_err(|_| "QiCut custom mask editor state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's custom mask editor".to_owned());
    }
    if let Ok(mut state) = qicut_custom_mask_css_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.window = window as isize;
    }
    super::qicut_native_dialog_theme::qicut_native_dialog_enable_dark_titlebar(window);
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
    }
    Ok(())
}

pub(super) fn qicut_dialog_window() -> Option<HWND> {
    qicut_custom_mask_css_context()
        .lock()
        .ok()?
        .as_ref()
        .map(|state| state.window as HWND)
        .filter(|window| !window.is_null())
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_CUSTOM_MASK_CSS_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_custom_mask_css_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: super::qicut_native_dialog_theme::qicut_native_dialog_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_CUSTOM_MASK_CSS_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&class) } == 0 {
                return Err("Windows could not register QiCut's custom mask editor".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_custom_mask_css_context() -> &'static Mutex<Option<QiCutCustomMaskCssDialogState>> {
    QICUT_CUSTOM_MASK_CSS_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_custom_mask_css_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_fill_editor(window);
                qicut_layout_controls(window);
                SetFocus(GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_EDITOR)));
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(lparam as *mut MINMAXINFO);
                limits.ptMinTrackSize.x = 720;
                limits.ptMinTrackSize.y = 560;
                0
            }
            WM_KEYDOWN if wparam as u32 == u32::from(VK_ESCAPE) => {
                qicut_close(window);
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                let notification = ((wparam >> 16) & 0xffff) as u16;
                match (control_id, notification) {
                    (QICUT_CUSTOM_MASK_CSS_SAVE, 0) => {
                        qicut_save(window);
                        0
                    }
                    (QICUT_CUSTOM_MASK_CSS_CLEAR, 0) => {
                        qicut_clear(window);
                        0
                    }
                    (QICUT_CUSTOM_MASK_CSS_ADD_IMAGE, 0) => {
                        qicut_add_selected_image_url(window);
                        0
                    }
                    (QICUT_CUSTOM_MASK_CSS_CANCEL, 0) => {
                        qicut_close(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                super::qicut_native_dialog_theme::qicut_native_dialog_control_color(message, wparam)
                    .unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
            }
            WM_DRAWITEM => {
                if super::qicut_native_dialog_theme::qicut_native_dialog_draw_button(
                    lparam as *const DRAWITEMSTRUCT,
                    QICUT_CUSTOM_MASK_CSS_SAVE,
                ) {
                    1
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_CLOSE => {
                qicut_close(window);
                0
            }
            WM_NCDESTROY => {
                qicut_release_window(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(null()) };
    let static_class = qicut_wide("STATIC");
    let editor_class = qicut_wide("EDIT");
    for (id, text) in [
        (
            QICUT_CUSTOM_MASK_CSS_INFO,
            "Select one image in Media first, then Add selected image. Local URL asset IDs follow CSS layer order.",
        ),
        (QICUT_CUSTOM_MASK_CSS_STATUS, ""),
    ] {
        let text = qicut_wide(text);
        unsafe {
            CreateWindowExW(
                0,
                static_class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    let editor = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            editor_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_WANTRETURN as u32
                | WS_VSCROLL,
            0,
            0,
            0,
            0,
            window,
            QICUT_CUSTOM_MASK_CSS_EDITOR as usize as *mut _,
            instance,
            null(),
        )
    };
    if !editor.is_null() {
        unsafe {
            SendMessageW(
                editor,
                QICUT_CUSTOM_MASK_CSS_EM_SETLIMITTEXT,
                QICUT_CUSTOM_MASK_CSS_TEXT_LIMIT,
                0,
            )
        };
    }
    let button_class = qicut_wide("BUTTON");
    for (id, text) in [
        (QICUT_CUSTOM_MASK_CSS_SAVE, "Save"),
        (QICUT_CUSTOM_MASK_CSS_CLEAR, "Clear mask"),
        (QICUT_CUSTOM_MASK_CSS_CANCEL, "Cancel"),
        (QICUT_CUSTOM_MASK_CSS_ADD_IMAGE, "Add selected image"),
    ] {
        let text = qicut_wide(text);
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            );
        }
    }
    let has_selected_image =
        qicut_snapshot().is_some_and(|snapshot| snapshot.selected_image_asset.is_some());
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_ADD_IMAGE)),
            i32::from(has_selected_image),
        )
    };
}

fn qicut_fill_editor(window: HWND) {
    let value = qicut_custom_mask_css_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.snapshot.value.clone()));
    let Some(value) = value else {
        return;
    };
    let text = value
        .map(|value| serde_json::to_string_pretty(&value))
        .unwrap_or_else(|| {
            Ok::<_, serde_json::Error>(
                "{\n  \"image\": \"linear-gradient(to right, black, transparent)\",\n  \"mode\": \"alpha\",\n  \"size\": \"100% 100%\",\n  \"position\": \"0% 0%\",\n  \"repeat\": \"no-repeat\"\n}".to_owned(),
            )
        });
    match text {
        Ok(text) => unsafe {
            let text = qicut_wide(&text);
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_EDITOR)),
                text.as_ptr(),
            );
        },
        Err(error) => qicut_set_status(
            window,
            &format!("Could not format the current mask: {error}"),
        ),
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let margin = 20;
    let editor_top = 66;
    let footer_top = (height - 88).max(editor_top + 80);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_INFO)),
            margin,
            16,
            width - margin * 2 - 190,
            40,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_ADD_IMAGE)),
            width - 190,
            18,
            170,
            30,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_EDITOR)),
            margin,
            editor_top,
            width - margin * 2,
            (footer_top - editor_top - 10).max(1),
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_STATUS)),
            margin,
            footer_top,
            width - margin * 2,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_SAVE)),
            width - 310,
            height - 48,
            92,
            30,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_CLEAR)),
            width - 210,
            height - 48,
            104,
            30,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_CANCEL)),
            width - 96,
            height - 48,
            76,
            30,
            1,
        );
    }
}

fn qicut_add_selected_image_url(window: HWND) {
    let Some(snapshot) = qicut_snapshot() else {
        qicut_set_status(
            window,
            "The clip selection is unavailable. Close and reopen this editor.",
        );
        return;
    };
    let Some((asset_id, display_name)) = snapshot.selected_image_asset else {
        qicut_set_status(
            window,
            "Select one registered image in the Media bin first.",
        );
        return;
    };
    let text = match qicut_read_editor(window) {
        Ok(text) => text,
        Err(error) => {
            qicut_set_status(window, &error);
            return;
        }
    };
    let mut value = match serde_json::from_str::<Option<qicut_project::QiCutCustomMaskCss>>(&text) {
        Ok(Some(value)) => value,
        Ok(None) => qicut_project::QiCutCustomMaskCss {
            image: String::new(),
            image_asset_ids: Vec::new(),
            composite: None,
            mode: None,
            size: None,
            position: None,
            repeat: None,
            origin: None,
            clip: None,
        },
        Err(error) => {
            qicut_set_status(
                window,
                &format!("Fix the current JSON before adding an image layer: {error}"),
            );
            return;
        }
    };
    let layers = qicut_css_mask_layers(&value.image);
    if layers.last().is_some_and(|layer| layer.trim().is_empty()) {
        qicut_set_status(
            window,
            "Remove the trailing CSS layer comma before adding an image.",
        );
        return;
    }
    if layers.len() >= 8 {
        qicut_set_status(
            window,
            "A CSS mask can contain at most eight total image layers.",
        );
        return;
    }
    let url_asset_count = layers
        .iter()
        .filter(|layer| qicut_css_mask_url_requires_asset(layer))
        .count();
    if url_asset_count != value.image_asset_ids.len() {
        qicut_set_status(
            window,
            "The current image_asset_ids do not match the URL layers. Fix their order before adding another image.",
        );
        return;
    }
    if value.image_asset_ids.len() >= 8 {
        qicut_set_status(
            window,
            "A CSS mask can register at most eight URL image layers.",
        );
        return;
    }
    let escaped_id = asset_id.replace('\\', "\\\\").replace('"', "\\\"");
    let url_layer = format!("url(\"qicut-asset://{escaped_id}\")");
    let separator_length = if value.image.trim().is_empty() { 0 } else { 2 };
    let next_image_length = value
        .image
        .len()
        .saturating_add(url_layer.len())
        .saturating_add(separator_length);
    if next_image_length > 8_192 {
        qicut_set_status(
            window,
            "The custom mask image declaration would exceed 8,192 bytes.",
        );
        return;
    }
    if !value.image.trim().is_empty() {
        value.image.push_str(", ");
    }
    value.image.push_str(&url_layer);
    value.image_asset_ids.push(asset_id);
    match serde_json::to_string_pretty(&value) {
        Ok(text) => unsafe {
            let text = qicut_wide(&text);
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_EDITOR)),
                text.as_ptr(),
            );
            qicut_set_status(
                window,
                &format!("Added {display_name} as the next URL image layer."),
            );
        },
        Err(error) => qicut_set_status(
            window,
            &format!("Could not format the updated mask: {error}"),
        ),
    }
}

fn qicut_css_mask_layers(value: &str) -> Vec<&str> {
    if value.trim().is_empty() {
        return Vec::new();
    }
    let mut layers = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    let mut segment_start = 0;
    for (index, character) in value.char_indices() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == delimiter {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                layers.push(&value[segment_start..index]);
                segment_start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    layers.push(&value[segment_start..]);
    layers
}

fn qicut_css_mask_url_requires_asset(layer: &str) -> bool {
    let layer = layer.trim();
    if !layer
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
        || !layer.ends_with(')')
    {
        return false;
    }
    let arguments = layer[4..layer.len() - 1].trim();
    let source = match arguments.as_bytes().first().copied() {
        Some(quote @ (b'\'' | b'"'))
            if arguments.as_bytes().last().copied() == Some(quote) && arguments.len() >= 2 =>
        {
            &arguments[1..arguments.len() - 1]
        }
        _ => arguments,
    };
    !source
        .get(..18)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:image/svg+xml"))
}

fn qicut_save(window: HWND) {
    let Some(snapshot) = qicut_snapshot() else {
        qicut_set_status(
            window,
            "The clip selection is unavailable. Close and reopen this editor.",
        );
        return;
    };
    let text = match qicut_read_editor(window) {
        Ok(text) => text,
        Err(error) => {
            qicut_set_status(window, &error);
            return;
        }
    };
    let value = match serde_json::from_str::<Option<qicut_project::QiCutCustomMaskCss>>(&text) {
        Ok(value) => value,
        Err(error) => {
            qicut_set_status(
                window,
                &format!("Enter a custom mask JSON object or null: {error}"),
            );
            return;
        }
    };
    match qicut_editor::qicut_set_selected_clip_custom_mask_css_at_revision(&snapshot, value) {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_clear(window: HWND) {
    let Some(snapshot) = qicut_snapshot() else {
        qicut_set_status(
            window,
            "The clip selection is unavailable. Close and reopen this editor.",
        );
        return;
    };
    match qicut_editor::qicut_set_selected_clip_custom_mask_css_at_revision(&snapshot, None) {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_snapshot() -> Option<QiCutDesktopCustomMaskCssSnapshot> {
    qicut_custom_mask_css_context()
        .lock()
        .ok()?
        .as_ref()
        .map(|state| QiCutDesktopCustomMaskCssSnapshot {
            project_id: state.snapshot.project_id.clone(),
            clip_id: state.snapshot.clip_id.clone(),
            revision: state.snapshot.revision,
            value: state.snapshot.value.clone(),
            selected_image_asset: state.snapshot.selected_image_asset.clone(),
        })
}

fn qicut_read_editor(window: HWND) -> Result<String, String> {
    let editor = unsafe { GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_EDITOR)) };
    let length = unsafe { GetWindowTextLengthW(editor) }.max(0) as usize;
    if length > QICUT_CUSTOM_MASK_CSS_TEXT_LIMIT {
        return Err("Custom mask JSON exceeds the 32,768 character editor limit".to_owned());
    }
    let mut text = vec![0_u16; length.saturating_add(1)];
    let copied = unsafe { GetWindowTextW(editor, text.as_mut_ptr(), text.len() as i32) };
    if copied < 0 {
        return Err("Windows could not read the custom mask JSON".to_owned());
    }
    Ok(String::from_utf16_lossy(&text[..copied as usize]))
}

fn qicut_set_status(window: HWND, text: &str) {
    let text = qicut_wide(text);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_CUSTOM_MASK_CSS_STATUS)),
            text.as_ptr(),
        )
    };
}

fn qicut_close(window: HWND) {
    unsafe { DestroyWindow(window) };
}

fn qicut_release_window(window: HWND) {
    let parent = if let Ok(mut state) = qicut_custom_mask_css_context().lock() {
        if state
            .as_ref()
            .is_some_and(|state| state.window == window as isize)
        {
            state.take().map(|state| state.parent)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(parent) = parent {
        let parent = parent as HWND;
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            PostMessageW(parent, super::QICUT_WM_REFRESH, 0, 0);
        }
    }
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

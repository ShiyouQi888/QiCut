//! Native, searchable browser for the QiCut Canvas style and camera-move library.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_preferences::QiCutCanvasMaterialStore;
use qicut_project::{QiCutCanvasMaterial, QiCutCanvasMaterialKind, qicut_canvas_material_catalog};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{BeginPaint, COLOR_BTNFACE, EndPaint, FillRect, HBRUSH, HDC, PAINTSTRUCT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_SETCURSEL, CBN_SELCHANGE,
            CBS_DROPDOWNLIST, CBS_HASSTRINGS, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GetClientRect, GetDlgItem,
            GetWindowTextW, KillTimer, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL,
            LBN_DBLCLK, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
            LoadCursorW, MoveWindow, RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_NCDESTROY,
            WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{qicut_editor, qicut_wide};

const QICUT_CANVAS_MATERIAL_WINDOW_CLASS: &[u16] = &[
    81, 105, 67, 117, 67, 97, 110, 118, 97, 115, 77, 97, 116, 101, 114, 105, 97, 108, 87, 105, 110,
    100, 111, 119, 0,
];
const QICUT_CANVAS_MATERIAL_IMAGE_CLASS: &[u16] = &[
    81, 105, 67, 117, 67, 97, 110, 118, 97, 115, 77, 97, 116, 101, 114, 105, 97, 108, 73, 109, 97,
    103, 101, 0,
];
const QICUT_CANVAS_MATERIAL_TYPE: u16 = 4830;
const QICUT_CANVAS_MATERIAL_SCOPE: u16 = 4831;
const QICUT_CANVAS_MATERIAL_GROUP: u16 = 4832;
const QICUT_CANVAS_MATERIAL_SEARCH: u16 = 4833;
const QICUT_CANVAS_MATERIAL_LIST: u16 = 4834;
const QICUT_CANVAS_MATERIAL_PREVIEW: u16 = 4835;
const QICUT_CANVAS_MATERIAL_STATUS: u16 = 4836;
const QICUT_CANVAS_MATERIAL_FAVORITE: u16 = 4837;
const QICUT_CANVAS_MATERIAL_APPLY: u16 = 4838;
const QICUT_CANVAS_MATERIAL_CLOSE: u16 = 4839;
const QICUT_CANVAS_MATERIAL_IMAGE: u16 = 4840;
const QICUT_CANVAS_MATERIAL_PREVIEW_TIMER: usize = 1;
const QICUT_CANVAS_MATERIAL_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_CANVAS_MATERIAL_LBN_SELCHANGE: u16 = LBN_SELCHANGE as u16;
const QICUT_CANVAS_MATERIAL_LBN_DBLCLK: u16 = LBN_DBLCLK as u16;
const QICUT_CANVAS_MATERIAL_EN_CHANGE: u16 = 0x0300;

static QICUT_CANVAS_MATERIAL_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CANVAS_MATERIAL_CONTEXT: OnceLock<Mutex<Option<QiCutCanvasMaterialDialogState>>> =
    OnceLock::new();

struct QiCutCanvasMaterialDialogState {
    parent: isize,
    window: isize,
    visible_indices: Vec<usize>,
    selected_index: Option<usize>,
    favorites_styles: Vec<String>,
    favorites_effects: Vec<String>,
    recent_styles: Vec<String>,
    recent_effects: Vec<String>,
    preview_material_id: Option<String>,
    preview_frames: Vec<qicut_editor::QiCutPreviewFrame>,
    preview_frame_index: usize,
    status: String,
}

pub(super) fn qicut_open(
    parent: HWND,
    initial_kind: Option<QiCutCanvasMaterialKind>,
) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_canvas_material_context()
        .lock()
        .map_err(|_| "QiCut Canvas material library is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    let preferences = QiCutCanvasMaterialStore::for_current_user().and_then(|store| {
        Ok((
            store.favorites(QiCutCanvasMaterialKind::Style)?,
            store.favorites(QiCutCanvasMaterialKind::Effect)?,
            store.recent(QiCutCanvasMaterialKind::Style)?,
            store.recent(QiCutCanvasMaterialKind::Effect)?,
        ))
    });
    let (preferences, initial_status) = match preferences {
        Ok(preferences) => (
            preferences,
            "Choose a style or camera move. Apply it to a generation node or add it as a note."
                .to_owned(),
        ),
        Err(error) => (
            (Vec::new(), Vec::new(), Vec::new(), Vec::new()),
            format!("Favorites and recents are unavailable: {error}"),
        ),
    };
    *qicut_canvas_material_context()
        .lock()
        .map_err(|_| "QiCut Canvas material library is unavailable".to_owned())? =
        Some(QiCutCanvasMaterialDialogState {
            parent: parent as isize,
            window: 0,
            visible_indices: Vec::new(),
            selected_index: None,
            favorites_styles: preferences.0,
            favorites_effects: preferences.1,
            recent_styles: preferences.2,
            recent_effects: preferences.3,
            preview_material_id: None,
            preview_frames: Vec::new(),
            preview_frame_index: 0,
            status: initial_status,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Canvas Material Library");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_CANVAS_MATERIAL_WINDOW_CLASS.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            160,
            120,
            1040,
            720,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_canvas_material_context()
            .lock()
            .map_err(|_| "QiCut Canvas material library is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut Canvas Material Library".to_owned());
    }
    if let Ok(mut context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        if let Some(kind) = initial_kind {
            let selected = match kind {
                QiCutCanvasMaterialKind::Style => 1,
                QiCutCanvasMaterialKind::Effect => 2,
            };
            SendMessageW(
                GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_TYPE)),
                CB_SETCURSEL,
                selected,
                0,
            );
            qicut_refresh(window, true);
        }
        EnableWindow(parent, 0);
        ShowWindow(window, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW);
        SetForegroundWindow(window);
    }
    Ok(())
}

fn qicut_canvas_material_context() -> &'static Mutex<Option<QiCutCanvasMaterialDialogState>> {
    QICUT_CANVAS_MATERIAL_CONTEXT.get_or_init(|| Mutex::new(None))
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_CANVAS_MATERIAL_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: windows_sys::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                    | windows_sys::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
                lpfnWndProc: Some(qicut_canvas_material_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe {
                    LoadCursorW(
                        null_mut(),
                        windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                    )
                },
                hbrBackground: (windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE + 1) as usize
                    as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_CANVAS_MATERIAL_WINDOW_CLASS.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut Canvas Material Library".to_owned());
            }
            let preview_class = WNDCLASSW {
                style: windows_sys::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                    | windows_sys::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
                lpfnWndProc: Some(qicut_canvas_material_image_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe {
                    LoadCursorW(
                        null_mut(),
                        windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                    )
                },
                hbrBackground: (windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE + 1) as usize
                    as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_CANVAS_MATERIAL_IMAGE_CLASS.as_ptr(),
            };
            if unsafe { RegisterClassW(&preview_class) } == 0 {
                return Err("Windows could not register QiCut Canvas material preview".to_owned());
            }
            Ok(())
        })
        .clone()
}

unsafe extern "system" fn qicut_canvas_material_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if let Ok(mut context) = qicut_canvas_material_context().lock()
                    && let Some(state) = context.as_mut()
                {
                    state.window = window as isize;
                }
                qicut_create_controls(window);
                SetTimer(window, QICUT_CANVAS_MATERIAL_PREVIEW_TIMER, 180, None);
                let status = qicut_canvas_material_context()
                    .lock()
                    .ok()
                    .and_then(|context| context.as_ref().map(|state| state.status.clone()))
                    .unwrap_or_else(|| "QiCut Canvas Material Library is ready.".to_owned());
                qicut_set_status(status);
                qicut_refresh(window, true);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                let notification = ((wparam >> 16) & 0xffff) as u16;
                match (control_id, notification) {
                    (QICUT_CANVAS_MATERIAL_TYPE, QICUT_CANVAS_MATERIAL_CBN_SELCHANGE) => {
                        qicut_refresh(window, true);
                        0
                    }
                    (QICUT_CANVAS_MATERIAL_SCOPE, QICUT_CANVAS_MATERIAL_CBN_SELCHANGE)
                    | (QICUT_CANVAS_MATERIAL_GROUP, QICUT_CANVAS_MATERIAL_CBN_SELCHANGE)
                    | (QICUT_CANVAS_MATERIAL_SEARCH, QICUT_CANVAS_MATERIAL_EN_CHANGE) => {
                        qicut_refresh(window, false);
                        0
                    }
                    (QICUT_CANVAS_MATERIAL_LIST, QICUT_CANVAS_MATERIAL_LBN_SELCHANGE) => {
                        qicut_select_current(window);
                        0
                    }
                    (QICUT_CANVAS_MATERIAL_LIST, QICUT_CANVAS_MATERIAL_LBN_DBLCLK)
                    | (QICUT_CANVAS_MATERIAL_APPLY, 0) => {
                        qicut_apply_selected(window);
                        0
                    }
                    (QICUT_CANVAS_MATERIAL_FAVORITE, 0) => {
                        qicut_toggle_favorite(window);
                        0
                    }
                    (QICUT_CANVAS_MATERIAL_CLOSE, 0) => {
                        qicut_close(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_TIMER if wparam == QICUT_CANVAS_MATERIAL_PREVIEW_TIMER => {
                qicut_advance_preview_frame(window);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_RETURN => {
                qicut_apply_selected(window);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
                qicut_close(window);
                0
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

unsafe extern "system" fn qicut_canvas_material_image_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => {
                qicut_paint_material_preview(window);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(null()) };
    for (id, labels, selected) in [
        (
            QICUT_CANVAS_MATERIAL_TYPE,
            ["All materials", "Styles", "Camera moves"].as_slice(),
            0,
        ),
        (
            QICUT_CANVAS_MATERIAL_SCOPE,
            ["All items", "Favorites", "Recently used"].as_slice(),
            0,
        ),
    ] {
        let control = unsafe {
            CreateWindowExW(
                0,
                qicut_wide("COMBOBOX").as_ptr(),
                qicut_wide("").as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                null(),
            )
        };
        for label in labels {
            let label = qicut_wide(label);
            unsafe { SendMessageW(control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
        }
        unsafe { SendMessageW(control, CB_SETCURSEL, selected, 0) };
    }
    let group = unsafe {
        CreateWindowExW(
            0,
            qicut_wide("COMBOBOX").as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_GROUP as usize as *mut _,
            instance,
            null(),
        )
    };
    let search = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            qicut_wide("EDIT").as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_SEARCH as usize as *mut _,
            instance,
            null(),
        )
    };
    let list = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            qicut_wide("LISTBOX").as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | (LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    let preview_image = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            QICUT_CANVAS_MATERIAL_IMAGE_CLASS.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_IMAGE as usize as *mut _,
            instance,
            null(),
        )
    };
    let preview = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            qicut_wide("EDIT").as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | WS_BORDER
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_READONLY as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_PREVIEW as usize as *mut _,
            instance,
            null(),
        )
    };
    if list.is_null()
        || search.is_null()
        || preview.is_null()
        || preview_image.is_null()
        || group.is_null()
    {
        qicut_set_status("Windows could not create all Canvas library controls".to_owned());
    }
    let status = unsafe {
        CreateWindowExW(
            0,
            qicut_wide("STATIC").as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_CANVAS_MATERIAL_STATUS as usize as *mut _,
            instance,
            null(),
        )
    };
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CANVAS_MATERIAL_FAVORITE, "Add to favorites"),
        (QICUT_CANVAS_MATERIAL_APPLY, "Apply to Canvas"),
        (QICUT_CANVAS_MATERIAL_CLOSE, "Close"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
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
    let _ = status;
    unsafe { qicut_layout_controls(window) };
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let margin = 16;
    let gap = 10;
    let cell = ((width - margin * 2 - gap * 3) / 4).max(110);
    for (index, id) in [
        QICUT_CANVAS_MATERIAL_TYPE,
        QICUT_CANVAS_MATERIAL_SCOPE,
        QICUT_CANVAS_MATERIAL_GROUP,
        QICUT_CANVAS_MATERIAL_SEARCH,
    ]
    .into_iter()
    .enumerate()
    {
        unsafe {
            MoveWindow(
                GetDlgItem(window, i32::from(id)),
                margin + index as i32 * (cell + gap),
                16,
                cell,
                280,
                1,
            );
        }
    }
    let content_top = 58;
    let footer_top = (height - 54).max(100);
    let list_width = ((width - margin * 2 - gap) * 58 / 100).max(260);
    let preview_left = margin + list_width + gap;
    let preview_width = (width - margin * 2 - list_width - gap).max(160);
    let content_height = (footer_top - content_top - 8).max(120);
    let image_height = (content_height * 61 / 100).clamp(180, 380);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_LIST)),
            margin,
            content_top,
            list_width,
            (footer_top - content_top - 8).max(120),
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_IMAGE)),
            preview_left,
            content_top,
            preview_width,
            image_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_PREVIEW)),
            preview_left,
            content_top + image_height + gap,
            preview_width,
            (content_height - image_height - gap).max(80),
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_STATUS)),
            margin,
            footer_top + 12,
            (width - 330).max(120),
            26,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_FAVORITE)),
            width - 300,
            footer_top + 6,
            110,
            32,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_APPLY)),
            width - 184,
            footer_top + 6,
            106,
            32,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_CLOSE)),
            width - 70,
            footer_top + 6,
            62,
            32,
            1,
        );
    }
}

unsafe fn qicut_refresh(window: HWND, refresh_groups: bool) {
    let type_filter = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_TYPE)),
            CB_GETCURSEL,
            0,
            0,
        )
    }
    .max(0) as usize;
    let scope_filter = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_SCOPE)),
            CB_GETCURSEL,
            0,
            0,
        )
    }
    .max(0) as usize;
    let group_control = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_GROUP)) };
    if refresh_groups {
        let mut groups = qicut_canvas_material_catalog()
            .iter()
            .filter(|item| qicut_material_matches_kind(item, type_filter))
            .map(|item| item.group)
            .collect::<Vec<_>>();
        groups.sort_unstable();
        groups.dedup();
        unsafe {
            SendMessageW(
                group_control,
                windows_sys::Win32::UI::WindowsAndMessaging::CB_RESETCONTENT,
                0,
                0,
            );
            let all = qicut_wide("All groups");
            SendMessageW(group_control, CB_ADDSTRING, 0, all.as_ptr() as LPARAM);
            for group in groups {
                let label = qicut_wide(group);
                SendMessageW(group_control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
            }
            SendMessageW(group_control, CB_SETCURSEL, 0, 0);
        }
    }
    let group_index = unsafe { SendMessageW(group_control, CB_GETCURSEL, 0, 0) };
    let group = if group_index <= 0 {
        String::new()
    } else {
        qicut_combo_text(group_control, 128)
    };
    let query = qicut_control_text(
        unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_SEARCH)) },
        128,
    )
    .trim()
    .to_lowercase();

    let context = qicut_canvas_material_context().lock();
    let (
        favorites_styles,
        favorites_effects,
        recent_styles,
        recent_effects,
        previously_selected_id,
    ) = if let Ok(context) = context
        && let Some(state) = context.as_ref()
    {
        let selected_id = state
            .selected_index
            .and_then(|selected| state.visible_indices.get(selected))
            .and_then(|catalog_index| qicut_canvas_material_catalog().get(*catalog_index))
            .map(|material| material.id.to_owned());
        (
            state.favorites_styles.clone(),
            state.favorites_effects.clone(),
            state.recent_styles.clone(),
            state.recent_effects.clone(),
            selected_id,
        )
    } else {
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), None)
    };
    let ordered_ids = match (type_filter, scope_filter) {
        (1, 2) => recent_styles.iter().map(String::as_str).collect::<Vec<_>>(),
        (2, 2) => recent_effects
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        (_, 2) => recent_styles
            .iter()
            .chain(recent_effects.iter())
            .map(String::as_str)
            .collect::<Vec<_>>(),
        (1, 1) => favorites_styles
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        (2, 1) => favorites_effects
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        (_, 1) => favorites_styles
            .iter()
            .chain(favorites_effects.iter())
            .map(String::as_str)
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let mut visible_indices = qicut_canvas_material_catalog()
        .iter()
        .enumerate()
        .filter(|(_, item)| qicut_material_matches_kind(item, type_filter))
        .filter(|(_, item)| group.is_empty() || item.group.eq_ignore_ascii_case(&group))
        .filter(|(_, item)| {
            query.is_empty()
                || [item.id, item.name_en, item.name_zh, item.group, item.prompt]
                    .into_iter()
                    .any(|value| value.to_lowercase().contains(&query))
        })
        .filter(|(_, item)| scope_filter == 0 || ordered_ids.contains(&item.id))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if scope_filter != 0 {
        visible_indices.sort_by_key(|index| {
            ordered_ids
                .iter()
                .position(|id| *id == qicut_canvas_material_catalog()[*index].id)
                .unwrap_or(usize::MAX)
        });
    }
    let selected_index = previously_selected_id
        .as_deref()
        .and_then(|selected_id| {
            visible_indices
                .iter()
                .position(|index| qicut_canvas_material_catalog()[*index].id == selected_id)
        })
        .or_else(|| (!visible_indices.is_empty()).then_some(0));
    if let Ok(mut context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.visible_indices = visible_indices.clone();
        state.selected_index = selected_index;
    }
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_LIST)) };
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for index in &visible_indices {
            let item = &qicut_canvas_material_catalog()[*index];
            let favorite = match item.kind {
                QiCutCanvasMaterialKind::Style => favorites_styles.iter().any(|id| id == item.id),
                QiCutCanvasMaterialKind::Effect => favorites_effects.iter().any(|id| id == item.id),
            };
            let marker = if favorite { "★" } else { "☆" };
            let label = qicut_wide(&format!(
                "{marker}  {} / {}    [{}]    #{}",
                item.name_en, item.name_zh, item.group, item.id
            ));
            SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        if let Some(selected_index) = selected_index {
            SendMessageW(list, LB_SETCURSEL, selected_index, 0);
        }
    }
    if let Some(index) = selected_index {
        qicut_show_material_preview(window, visible_indices[index]);
    } else {
        qicut_set_preview(window, "No materials match these filters.");
    }
}

fn qicut_material_matches_kind(item: &QiCutCanvasMaterial, filter: usize) -> bool {
    match filter {
        1 => item.kind == QiCutCanvasMaterialKind::Style,
        2 => item.kind == QiCutCanvasMaterialKind::Effect,
        _ => true,
    }
}

fn qicut_select_current(window: HWND) {
    let selected = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_LIST)),
            LB_GETCURSEL,
            0,
            0,
        )
    };
    let index = qicut_canvas_material_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            let selected = usize::try_from(selected).ok()?;
            state.visible_indices.get(selected).copied()
        });
    if let Some(index) = index {
        if let Ok(mut context) = qicut_canvas_material_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.selected_index = Some(
                state
                    .visible_indices
                    .iter()
                    .position(|visible| *visible == index)
                    .unwrap_or(0),
            );
        }
        qicut_show_material_preview(window, index);
    }
}

fn qicut_show_material_preview(window: HWND, catalog_index: usize) {
    let Some(material) = qicut_canvas_material_catalog().get(catalog_index) else {
        return;
    };
    let kind = match material.kind {
        QiCutCanvasMaterialKind::Style => "Prompt style",
        QiCutCanvasMaterialKind::Effect => "Camera move",
    };
    let look = material.look.unwrap_or("No color swatch");
    let preview = format!(
        "{kind}\r\n{} / {}\r\nGroup: {}\r\nID: {}\r\n\r\nPrompt words\r\n{}\r\n\r\nStyle colors\r\n{}\r\n\r\nApply writes the canonical ID to a selected compatible generation node. Without one, QiCut adds a linked prompt note.",
        material.name_en, material.name_zh, material.group, material.id, material.prompt, look
    );
    let needs_preview = qicut_canvas_material_context()
        .lock()
        .ok()
        .and_then(|context| {
            context
                .as_ref()
                .map(|state| state.preview_material_id.as_deref() != Some(material.id))
        })
        .unwrap_or(true);
    if needs_preview {
        qicut_set_preview(window, &preview);
        let preview_frames =
            super::qicut_canvas_material_preview_assets::qicut_canvas_material_preview_frames(
                material.kind,
                material.id,
            )
            .unwrap_or_default()
            .iter()
            .filter_map(|bytes| {
                super::qicut_library_preview::qicut_decode_library_image(bytes).ok()
            })
            .collect::<Vec<_>>();
        if let Ok(mut context) = qicut_canvas_material_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.preview_material_id = Some(material.id.to_owned());
            state.preview_frames = preview_frames;
            state.preview_frame_index = 0;
        }
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_IMAGE)),
                null(),
                1,
            );
        }
    }
    let favorite = qicut_is_favorite(material.kind, material.id);
    let label = if favorite {
        "Remove favorite"
    } else {
        "Add to favorites"
    };
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_FAVORITE)),
            qicut_wide(label).as_ptr(),
        );
    }
}

fn qicut_is_favorite(kind: QiCutCanvasMaterialKind, material_id: &str) -> bool {
    qicut_canvas_material_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            let favorites = match kind {
                QiCutCanvasMaterialKind::Style => &state.favorites_styles,
                QiCutCanvasMaterialKind::Effect => &state.favorites_effects,
            };
            Some(favorites.iter().any(|id| id == material_id))
        })
        .unwrap_or(false)
}

fn qicut_toggle_favorite(window: HWND) {
    let Some(material) = qicut_selected_material() else {
        qicut_set_status("Select a material before changing favorites".to_owned());
        return;
    };
    let result = QiCutCanvasMaterialStore::for_current_user()
        .and_then(|store| store.toggle_favorite(material.kind, material.id));
    match result {
        Ok(is_favorite) => {
            if let Ok(mut context) = qicut_canvas_material_context().lock()
                && let Some(state) = context.as_mut()
            {
                let destination = match material.kind {
                    QiCutCanvasMaterialKind::Style => &mut state.favorites_styles,
                    QiCutCanvasMaterialKind::Effect => &mut state.favorites_effects,
                };
                destination.retain(|id| id != material.id);
                if is_favorite {
                    destination.insert(0, material.id.to_owned());
                }
            }
            qicut_set_status(format!(
                "{} {}",
                if is_favorite { "Added" } else { "Removed" },
                material.name_en
            ));
            unsafe { qicut_refresh(window, false) };
        }
        Err(error) => qicut_set_status(format!("Could not update favorites: {error}")),
    }
}

fn qicut_apply_selected(window: HWND) {
    let Some(material) = qicut_selected_material() else {
        qicut_set_status("Select a material before applying it".to_owned());
        return;
    };
    match qicut_editor::qicut_canvas_apply_material(material.kind, material.id) {
        Ok(status) => {
            match QiCutCanvasMaterialStore::for_current_user()
                .and_then(|store| store.record_use(material.kind, material.id))
            {
                Ok(()) => {
                    if let Ok(mut context) = qicut_canvas_material_context().lock()
                        && let Some(state) = context.as_mut()
                    {
                        let destination = match material.kind {
                            QiCutCanvasMaterialKind::Style => &mut state.recent_styles,
                            QiCutCanvasMaterialKind::Effect => &mut state.recent_effects,
                        };
                        destination.retain(|id| id != material.id);
                        destination.insert(0, material.id.to_owned());
                        destination.truncate(24);
                    }
                    qicut_set_status(status);
                    unsafe { qicut_refresh(window, false) };
                }
                Err(error) => qicut_set_status(format!(
                    "Applied the material, but could not save it to recent items: {error}"
                )),
            }
        }
        Err(error) => qicut_set_status(error),
    }
}

fn qicut_selected_material() -> Option<&'static QiCutCanvasMaterial> {
    let selected = qicut_canvas_material_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            state
                .selected_index
                .and_then(|selected| state.visible_indices.get(selected).copied())
        })?;
    qicut_canvas_material_catalog().get(selected)
}

fn qicut_control_text(control: HWND, limit: usize) -> String {
    let mut buffer = vec![0_u16; limit.saturating_add(1)];
    let length = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0).min(limit)])
}

fn qicut_combo_text(control: HWND, limit: usize) -> String {
    let selected = unsafe { SendMessageW(control, CB_GETCURSEL, 0, 0) };
    if selected < 0 {
        return String::new();
    }
    let length = unsafe { SendMessageW(control, CB_GETLBTEXTLEN, selected as WPARAM, 0) };
    let Ok(length) = usize::try_from(length) else {
        return String::new();
    };
    if length > limit {
        return String::new();
    }
    let mut buffer = vec![0_u16; length + 1];
    let copied = unsafe {
        SendMessageW(
            control,
            CB_GETLBTEXT,
            selected as WPARAM,
            buffer.as_mut_ptr() as LPARAM,
        )
    };
    if copied < 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..(copied as usize).min(limit)])
}

fn qicut_set_preview(window: HWND, value: &str) {
    if let Ok(mut context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.preview_frames.clear();
        state.preview_material_id = None;
        state.preview_frame_index = 0;
    }
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_PREVIEW)),
            qicut_wide(value).as_ptr(),
        );
    }
}

fn qicut_advance_preview_frame(window: HWND) {
    let changed = if let Ok(mut context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_mut()
        && state.preview_frames.len() > 1
    {
        state.preview_frame_index = (state.preview_frame_index + 1) % state.preview_frames.len();
        true
    } else {
        false
    };
    if changed {
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_IMAGE)),
                null(),
                0,
            );
        }
    }
}

unsafe fn qicut_paint_material_preview(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc: HDC = unsafe { BeginPaint(window, &mut paint) };
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    unsafe { FillRect(hdc, &client, (COLOR_BTNFACE + 1) as usize as HBRUSH) };
    if let Ok(context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_ref()
        && let Some(frame) = state.preview_frames.get(state.preview_frame_index)
    {
        let target = RECT {
            left: client.left + 4,
            top: client.top + 4,
            right: client.right - 4,
            bottom: client.bottom - 4,
        };
        unsafe { super::qicut_paint::qicut_draw_frame(hdc, frame, &target) };
    }
    unsafe { EndPaint(window, &paint) };
}

fn qicut_set_status(value: String) {
    let window = if let Ok(mut context) = qicut_canvas_material_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.status = value.clone();
        state.window as HWND
    } else {
        null_mut()
    };
    if !window.is_null() {
        let control = unsafe { GetDlgItem(window, i32::from(QICUT_CANVAS_MATERIAL_STATUS)) };
        unsafe { SetWindowTextW(control, qicut_wide(&value).as_ptr()) };
    }
}

unsafe fn qicut_close(window: HWND) {
    let parent = qicut_canvas_material_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.parent as HWND));
    unsafe { DestroyWindow(window) };
    if let Some(parent) = parent {
        unsafe { KillTimer(window, QICUT_CANVAS_MATERIAL_PREVIEW_TIMER) };
        unsafe { EnableWindow(parent, 1) };
        unsafe { SetForegroundWindow(parent) };
    }
}

fn qicut_release_window(window: HWND) {
    if let Ok(mut context) = qicut_canvas_material_context().lock()
        && context
            .as_ref()
            .is_some_and(|state| state.window == window as isize)
    {
        *context = None;
    }
}

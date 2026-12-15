//! Native browser for verified OpenFilm community media.

use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_community::{
    QiCutCommunityFilterItem, QiCutCommunityMediaItem, QiCutCommunityPageItem,
    QiCutCommunityTextStyleItem, qicut_search_community_media,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST,
            CBS_HASSTRINGS, CreateWindowExW, DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL,
            ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GetClientRect, GetDlgItem,
            GetWindowTextLengthW, GetWindowTextW, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT,
            LBN_DBLCLK, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
            LoadCursorW, MINMAXINFO, MoveWindow, PostMessageW, RegisterClassW, SendMessageW,
            SetForegroundWindow, SetWindowTextW, ShowWindow, WM_APP, WM_CLOSE, WM_COMMAND,
            WM_CREATE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_BORDER,
            WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
            WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{qicut_editor, qicut_wide};

const QICUT_COMMUNITY_WINDOW_CLASS: &[u16] = &[
    81, 105, 67, 117, 67, 111, 109, 109, 117, 110, 105, 116, 121, 76, 105, 98, 114, 97, 114, 121,
    87, 105, 110, 100, 111, 119, 0,
];
const QICUT_COMMUNITY_CATEGORY: u16 = 4900;
const QICUT_COMMUNITY_SEARCH: u16 = 4901;
const QICUT_COMMUNITY_SEARCH_BUTTON: u16 = 4902;
const QICUT_COMMUNITY_REFRESH_BUTTON: u16 = 4903;
const QICUT_COMMUNITY_RESULTS: u16 = 4904;
const QICUT_COMMUNITY_DETAILS: u16 = 4905;
const QICUT_COMMUNITY_STATUS: u16 = 4906;
const QICUT_COMMUNITY_TAKE: u16 = 4907;
const QICUT_COMMUNITY_CLOSE: u16 = 4908;
const QICUT_COMMUNITY_PREVIOUS_PAGE: u16 = 4909;
const QICUT_COMMUNITY_NEXT_PAGE: u16 = 4910;
const QICUT_COMMUNITY_APPLY_FILTER: u16 = 4911;
const QICUT_COMMUNITY_LOAD_FINISHED: u32 = WM_APP + 96;
const QICUT_COMMUNITY_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_COMMUNITY_LBN_SELCHANGE: u16 = LBN_SELCHANGE as u16;
const QICUT_COMMUNITY_LBN_DBLCLK: u16 = LBN_DBLCLK as u16;
const QICUT_COMMUNITY_PAGE_SIZE: usize = 50;
const QICUT_COMMUNITY_EM_LIMITTEXT: u32 = 0x00c5;

static QICUT_COMMUNITY_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_COMMUNITY_CONTEXT: OnceLock<Mutex<Option<QiCutCommunityDialogState>>> =
    OnceLock::new();

struct QiCutCommunityDialogState {
    parent: isize,
    window: isize,
    entries: Vec<QiCutCommunityDialogEntry>,
    selected_index: Option<usize>,
    offset: usize,
    total_matches: usize,
    load_generation: usize,
    loading: bool,
    pending_result: Option<Result<QiCutCommunitySearchResult, String>>,
    status: String,
}

struct QiCutCommunitySearchResult {
    entries: Vec<QiCutCommunityDialogEntry>,
    offset: usize,
    total_matches: usize,
    stale: bool,
    refresh_error: Option<String>,
}

#[derive(Clone)]
enum QiCutCommunityDialogEntry {
    Media(QiCutCommunityMediaItem),
    Filter(QiCutCommunityFilterItem),
    TextStyle(QiCutCommunityTextStyleItem),
    Page(QiCutCommunityPageItem),
}

enum QiCutCommunitySelectedAction {
    Filter(String),
    Media(String),
    TextStyle(String),
    Page(String),
    Template(String),
    StickerIdle(String),
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_community_context()
        .lock()
        .map_err(|_| "OpenFilm Community Library is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    *qicut_community_context()
        .lock()
        .map_err(|_| "OpenFilm Community Library is unavailable".to_owned())? =
        Some(QiCutCommunityDialogState {
            parent: parent as isize,
            window: 0,
            entries: Vec::new(),
            selected_index: None,
            offset: 0,
            total_matches: 0,
            load_generation: 0,
            loading: false,
            pending_result: None,
            status: "Search verified OpenFilm community media. Selected files are checked and added to the active sequence.".to_owned(),
        });

    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let title = qicut_wide("QiCut — OpenFilm Community Library");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_COMMUNITY_WINDOW_CLASS.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            150,
            100,
            1120,
            760,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if window.is_null() {
        *qicut_community_context()
            .lock()
            .map_err(|_| "OpenFilm Community Library is unavailable".to_owned())? = None;
        return Err("Windows could not open the OpenFilm Community Library".to_owned());
    }
    if let Ok(mut context) = qicut_community_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW);
        SetForegroundWindow(window);
    }
    Ok(())
}

fn qicut_community_context() -> &'static Mutex<Option<QiCutCommunityDialogState>> {
    QICUT_COMMUNITY_CONTEXT.get_or_init(|| Mutex::new(None))
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_COMMUNITY_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class = WNDCLASSW {
                style: windows_sys::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                    | windows_sys::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
                lpfnWndProc: Some(qicut_community_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: std::ptr::null_mut(),
                hCursor: unsafe {
                    LoadCursorW(
                        std::ptr::null_mut(),
                        windows_sys::Win32::UI::WindowsAndMessaging::IDC_ARROW,
                    )
                },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: std::ptr::null(),
                lpszClassName: QICUT_COMMUNITY_WINDOW_CLASS.as_ptr(),
            };
            if unsafe { RegisterClassW(&class) } == 0 {
                return Err("Windows could not register QiCut Community Library".to_owned());
            }
            Ok(())
        })
        .clone()
}

unsafe extern "system" fn qicut_community_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if let Ok(mut context) = qicut_community_context().lock()
                    && let Some(state) = context.as_mut()
                {
                    state.window = window as isize;
                }
                qicut_create_controls(window);
                qicut_layout_controls(window);
                qicut_start_search(window, 0, false);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_GETMINMAXINFO => {
                if lparam != 0 {
                    let limits = &mut *(lparam as *mut MINMAXINFO);
                    limits.ptMinTrackSize.x = 900;
                    limits.ptMinTrackSize.y = 600;
                }
                0
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                let notification = ((wparam >> 16) & 0xffff) as u16;
                match (control_id, notification) {
                    (QICUT_COMMUNITY_CATEGORY, QICUT_COMMUNITY_CBN_SELCHANGE) => {
                        qicut_start_search(window, 0, false);
                        0
                    }
                    (QICUT_COMMUNITY_SEARCH_BUTTON, 0) => {
                        qicut_start_search(window, 0, false);
                        0
                    }
                    (QICUT_COMMUNITY_REFRESH_BUTTON, 0) => {
                        qicut_start_search(window, qicut_current_offset(window), true);
                        0
                    }
                    (QICUT_COMMUNITY_PREVIOUS_PAGE, 0) => {
                        qicut_move_page(window, false);
                        0
                    }
                    (QICUT_COMMUNITY_NEXT_PAGE, 0) => {
                        qicut_move_page(window, true);
                        0
                    }
                    (QICUT_COMMUNITY_RESULTS, QICUT_COMMUNITY_LBN_SELCHANGE) => {
                        qicut_select_current(window);
                        0
                    }
                    (QICUT_COMMUNITY_RESULTS, QICUT_COMMUNITY_LBN_DBLCLK) => {
                        if qicut_selected_is_page(window) {
                            qicut_apply_selected_page(window);
                        } else if qicut_selected_is_filter(window) {
                            qicut_apply_selected_filter_or_sticker_idle(window);
                        } else if qicut_selected_is_text_style(window) {
                            qicut_apply_selected_text_style(window);
                        } else {
                            qicut_take_selected(window);
                        }
                        0
                    }
                    (QICUT_COMMUNITY_TAKE, 0) => {
                        qicut_take_selected(window);
                        0
                    }
                    (QICUT_COMMUNITY_APPLY_FILTER, 0) => {
                        qicut_apply_selected_filter_or_sticker_idle(window);
                        0
                    }
                    (QICUT_COMMUNITY_CLOSE, 0) => {
                        qicut_close(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            QICUT_COMMUNITY_LOAD_FINISHED => {
                qicut_finish_search(window, wparam);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_RETURN => {
                if qicut_selected_is_page(window) {
                    qicut_apply_selected_page(window);
                } else if qicut_selected_is_filter(window) {
                    qicut_apply_selected_filter_or_sticker_idle(window);
                } else if qicut_selected_is_text_style(window) {
                    qicut_apply_selected_text_style(window);
                } else {
                    qicut_take_selected(window);
                }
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

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let category = unsafe {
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
            QICUT_COMMUNITY_CATEGORY as usize as *mut _,
            instance,
            std::ptr::null(),
        )
    };
    for label in [
        "Music",
        "Sound effects",
        "Video, image and audio",
        "Stickers",
        "Community filters",
        "Text styles",
        "Community effects",
        "Community transitions",
        "Community templates",
    ] {
        let label = qicut_wide(label);
        unsafe { SendMessageW(category, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    unsafe { SendMessageW(category, CB_SETCURSEL, 0, 0) };
    for (id, label, style) in [
        (QICUT_COMMUNITY_SEARCH, "", ES_AUTOHSCROLL as u32),
        (QICUT_COMMUNITY_SEARCH_BUTTON, "Search", 0),
        (QICUT_COMMUNITY_REFRESH_BUTTON, "Refresh", 0),
        (QICUT_COMMUNITY_TAKE, "Download and Add to Timeline", 0),
        (QICUT_COMMUNITY_PREVIOUS_PAGE, "Previous 50", 0),
        (QICUT_COMMUNITY_NEXT_PAGE, "Next 50", 0),
        (QICUT_COMMUNITY_APPLY_FILTER, "Apply Community Filter", 0),
        (QICUT_COMMUNITY_CLOSE, "Close", 0),
    ] {
        let class = if id == QICUT_COMMUNITY_SEARCH {
            qicut_wide("EDIT")
        } else {
            qicut_wide("BUTTON")
        };
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                if id == QICUT_COMMUNITY_SEARCH {
                    WS_EX_CLIENTEDGE
                } else {
                    0
                },
                class.as_ptr(),
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                std::ptr::null(),
            );
        }
    }
    unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_SEARCH)),
            QICUT_COMMUNITY_EM_LIMITTEXT,
            256,
            0,
        );
    }
    for (id, class, style) in [
        (
            QICUT_COMMUNITY_RESULTS,
            "LISTBOX",
            WS_VSCROLL | (LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        ),
        (
            QICUT_COMMUNITY_DETAILS,
            "EDIT",
            WS_VSCROLL
                | WS_BORDER
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_READONLY as u32,
        ),
    ] {
        let class = qicut_wide(class);
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                class.as_ptr(),
                qicut_wide("").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                window,
                id as usize as *mut _,
                instance,
                std::ptr::null(),
            );
        }
    }
    let status_class = qicut_wide("STATIC");
    unsafe {
        CreateWindowExW(
            0,
            status_class.as_ptr(),
            qicut_wide("Loading community catalog…").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_COMMUNITY_STATUS as usize as *mut _,
            instance,
            std::ptr::null(),
        );
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(window, &mut rect) } == 0 {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let margin = 14;
    let top = 14;
    let control_height = 28;
    let category_width = 180;
    let search_button_width = 82;
    let refresh_button_width = 84;
    let category_right = margin + category_width;
    let search_x = category_right + 10;
    let refresh_x = width - margin - refresh_button_width;
    let search_button_x = refresh_x - 8 - search_button_width;
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_CATEGORY)),
            margin,
            top,
            category_width,
            control_height + 220,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_SEARCH)),
            search_x,
            top,
            (search_button_x - search_x - 8).max(120),
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_SEARCH_BUTTON)),
            search_button_x,
            top,
            search_button_width,
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_REFRESH_BUTTON)),
            refresh_x,
            top,
            refresh_button_width,
            control_height,
            1,
        );
    }
    let content_top = top + control_height + 12;
    let footer_top = height - 52;
    let content_height = (footer_top - content_top - 10).max(120);
    let list_width = ((width - margin * 2 - 12) * 58) / 100;
    let detail_x = margin + list_width + 12;
    let detail_width = (width - detail_x - margin).max(200);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_RESULTS)),
            margin,
            content_top,
            list_width,
            content_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_DETAILS)),
            detail_x,
            content_top,
            detail_width,
            content_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_STATUS)),
            margin,
            footer_top,
            (width - margin * 2 - 686).max(100),
            30,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_APPLY_FILTER)),
            width - margin - 674,
            footer_top - 3,
            198,
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_TAKE)),
            width - margin - 468,
            footer_top - 3,
            198,
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_PREVIOUS_PAGE)),
            width - margin - 264,
            footer_top - 3,
            92,
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_NEXT_PAGE)),
            width - margin - 166,
            footer_top - 3,
            92,
            control_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_CLOSE)),
            width - margin - 72,
            footer_top - 3,
            72,
            control_height,
            1,
        );
    }
}

fn qicut_start_search(window: HWND, offset: usize, refresh: bool) {
    let query = qicut_read_text(window, QICUT_COMMUNITY_SEARCH);
    if query.chars().count() > 256 {
        qicut_set_status(window, "Search text must be 256 characters or fewer");
        return;
    }
    let category_control = unsafe { GetDlgItem(window, i32::from(QICUT_COMMUNITY_CATEGORY)) };
    let category_index = unsafe { SendMessageW(category_control, CB_GETCURSEL, 0, 0) };
    let category = match category_index {
        1 => "sound",
        2 => "media",
        3 => "sticker",
        4 => "filter",
        5 => "text",
        6 => "effect",
        7 => "transition",
        8 => "template",
        _ => "music",
    }
    .to_owned();
    let action_label = match category.as_str() {
        "text" => "Apply Text Style",
        "effect" | "transition" | "template" => "Apply at Playhead",
        "sticker" => "Apply Sticker Idle Animation",
        "filter" => "Apply Community Filter",
        _ => "Download and Add to Timeline",
    };
    let secondary_action_label = if category == "sticker" {
        "Apply Sticker Idle Animation"
    } else {
        "Apply Community Filter"
    };
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_TAKE)),
            qicut_wide(action_label).as_ptr(),
        );
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_APPLY_FILTER)),
            qicut_wide(secondary_action_label).as_ptr(),
        );
    }
    let generation = {
        let Ok(mut context) = qicut_community_context().lock() else {
            qicut_set_status(window, "Community Library state is unavailable");
            return;
        };
        let Some(state) = context
            .as_mut()
            .filter(|state| state.window == window as isize)
        else {
            return;
        };
        state.load_generation = state.load_generation.wrapping_add(1).max(1);
        state.loading = true;
        state.offset = offset.min(100_000);
        state.pending_result = None;
        state.status = if refresh {
            "Refreshing the verified community catalog…".to_owned()
        } else {
            "Searching the verified community catalog…".to_owned()
        };
        state.selected_index = None;
        state.load_generation
    };
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_SEARCH_BUTTON)),
            0,
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_REFRESH_BUTTON)),
            0,
        );
        EnableWindow(GetDlgItem(window, i32::from(QICUT_COMMUNITY_TAKE)), 0);
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_APPLY_FILTER)),
            0,
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_PREVIOUS_PAGE)),
            0,
        );
        EnableWindow(GetDlgItem(window, i32::from(QICUT_COMMUNITY_NEXT_PAGE)), 0);
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_RESULTS)),
            LB_RESETCONTENT,
            0,
            0,
        );
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_DETAILS)),
            qicut_wide("").as_ptr(),
        );
    }
    qicut_set_status(
        window,
        if refresh {
            "Refreshing the verified community catalog…"
        } else {
            "Searching the verified community catalog…"
        },
    );
    let window_token = window as isize;
    thread::spawn(move || {
        let result = qicut_search_community_media(
            &query,
            Some(&category),
            offset.min(100_000),
            QICUT_COMMUNITY_PAGE_SIZE,
            refresh,
        )
        .and_then(qicut_decode_search_result);
        if let Ok(mut context) = qicut_community_context().lock()
            && let Some(state) = context
                .as_mut()
                .filter(|state| state.window == window_token && state.load_generation == generation)
        {
            state.pending_result = Some(result);
            let _ = unsafe {
                PostMessageW(
                    window_token as HWND,
                    QICUT_COMMUNITY_LOAD_FINISHED,
                    generation,
                    0,
                )
            };
        }
    });
}

fn qicut_decode_search_result(
    value: serde_json::Value,
) -> Result<QiCutCommunitySearchResult, String> {
    let offset = value
        .get("offset")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| "Community catalog response has no valid page offset".to_owned())?;
    let total_matches = value
        .get("total_matches")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| "Community catalog response has no valid match count".to_owned())?;
    let stale = value
        .get("catalog_stale")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let refresh_error = value
        .get("refresh_error")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let category = value
        .get("category")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let items = value
        .get("items")
        .cloned()
        .ok_or_else(|| "Community catalog response has no items".to_owned())?;
    let entries = if matches!(category, "effect" | "transition" | "template") {
        serde_json::from_value::<Vec<QiCutCommunityPageItem>>(items)
            .map_err(|_| {
                "Community catalog returned invalid effect or transition metadata".to_owned()
            })?
            .into_iter()
            .map(QiCutCommunityDialogEntry::Page)
            .collect::<Vec<_>>()
    } else if category == "filter" {
        serde_json::from_value::<Vec<QiCutCommunityFilterItem>>(items)
            .map_err(|_| "Community catalog returned invalid filter metadata".to_owned())?
            .into_iter()
            .map(QiCutCommunityDialogEntry::Filter)
            .collect::<Vec<_>>()
    } else if category == "text" {
        serde_json::from_value::<Vec<QiCutCommunityTextStyleItem>>(items)
            .map_err(|_| "Community catalog returned invalid text-style metadata".to_owned())?
            .into_iter()
            .map(QiCutCommunityDialogEntry::TextStyle)
            .collect::<Vec<_>>()
    } else {
        serde_json::from_value::<Vec<QiCutCommunityMediaItem>>(items)
            .map_err(|_| "Community catalog returned invalid media metadata".to_owned())?
            .into_iter()
            .map(QiCutCommunityDialogEntry::Media)
            .collect::<Vec<_>>()
    };
    if entries.len() > QICUT_COMMUNITY_PAGE_SIZE {
        return Err("Community catalog exceeded QiCut's 50-item page limit".to_owned());
    }
    Ok(QiCutCommunitySearchResult {
        entries,
        offset,
        total_matches,
        stale,
        refresh_error,
    })
}

fn qicut_current_offset(window: HWND) -> usize {
    qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context
                .as_ref()
                .filter(|state| state.window == window as isize)
                .map(|state| state.offset)
        })
        .unwrap_or_default()
}

fn qicut_move_page(window: HWND, next: bool) {
    let target_offset = qicut_community_context().lock().ok().and_then(|context| {
        context.as_ref().and_then(|state| {
            if state.window != window as isize || state.loading {
                return None;
            }
            let offset = if next {
                state.offset.saturating_add(QICUT_COMMUNITY_PAGE_SIZE)
            } else {
                state.offset.saturating_sub(QICUT_COMMUNITY_PAGE_SIZE)
            };
            (offset != state.offset && offset <= 100_000 && offset < state.total_matches)
                .then_some(offset)
        })
    });
    if let Some(offset) = target_offset {
        qicut_start_search(window, offset, false);
    }
}

fn qicut_update_page_buttons(window: HWND) {
    let (offset, total_matches, loading) = qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context
                .as_ref()
                .filter(|state| state.window == window as isize)
                .map(|state| (state.offset, state.total_matches, state.loading))
        })
        .unwrap_or_default();
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_PREVIOUS_PAGE)),
            i32::from(!loading && offset > 0),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_NEXT_PAGE)),
            i32::from(
                !loading
                    && offset < 100_000
                    && offset.saturating_add(QICUT_COMMUNITY_PAGE_SIZE) < total_matches,
            ),
        );
    }
}

fn qicut_finish_search(window: HWND, generation: usize) {
    let result = {
        let Ok(mut context) = qicut_community_context().lock() else {
            return;
        };
        let Some(state) = context
            .as_mut()
            .filter(|state| state.window == window as isize && state.load_generation == generation)
        else {
            return;
        };
        state.loading = false;
        state.pending_result.take()
    };
    let Some(result) = result else {
        return;
    };
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_SEARCH_BUTTON)),
            1,
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_REFRESH_BUTTON)),
            1,
        );
    }
    match result {
        Ok(result) => {
            let count = result.entries.len();
            let status = if result.stale {
                format!(
                    "Showing {}–{} of {} matches from the last verified catalog; it is stale. {}",
                    if count == 0 { 0 } else { result.offset + 1 },
                    result.offset + count,
                    result.total_matches,
                    result.refresh_error.as_deref().unwrap_or("Refresh failed.")
                )
            } else {
                format!(
                    "Showing {}–{} of {} verified community matches.",
                    if count == 0 { 0 } else { result.offset + 1 },
                    result.offset + count,
                    result.total_matches
                )
            };
            if let Ok(mut context) = qicut_community_context().lock()
                && let Some(state) = context
                    .as_mut()
                    .filter(|state| state.window == window as isize)
            {
                state.entries = result.entries;
                state.offset = result.offset;
                state.total_matches = result.total_matches;
                state.selected_index = None;
                state.status = status.clone();
            }
            qicut_populate_results(window);
            qicut_update_page_buttons(window);
            if count > 0 {
                unsafe {
                    SetWindowTextW(
                        GetDlgItem(window, i32::from(QICUT_COMMUNITY_DETAILS)),
                        qicut_wide("Select a community item to review its creator, license, duration and verified asset ID.").as_ptr(),
                    );
                }
            }
            qicut_set_status(window, &status);
        }
        Err(error) => {
            if let Ok(mut context) = qicut_community_context().lock()
                && let Some(state) = context
                    .as_mut()
                    .filter(|state| state.window == window as isize)
            {
                state.entries.clear();
                state.total_matches = 0;
                state.offset = 0;
                state.selected_index = None;
                state.status = format!("Community search failed: {error}");
            }
            qicut_populate_results(window);
            qicut_update_page_buttons(window);
            qicut_set_status(window, &format!("Community search failed: {error}"));
        }
    }
}

fn qicut_populate_results(window: HWND) {
    let entries = qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context
                .as_ref()
                .filter(|state| state.window == window as isize)
                .map(|state| state.entries.clone())
        })
        .unwrap_or_default();
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_COMMUNITY_RESULTS)) };
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    for entry in &entries {
        let label = match entry {
            QiCutCommunityDialogEntry::Media(item) => {
                let media = item.media_type.as_deref().unwrap_or(item.category.as_str());
                let duration = if item.duration_ms > 0 {
                    format!(" · {:.1}s", item.duration_ms as f64 / 1000.0)
                } else {
                    String::new()
                };
                format!(
                    "{} · {media} · {}{duration}",
                    qicut_entry_title(entry),
                    item.by
                )
            }
            QiCutCommunityDialogEntry::Filter(item) => {
                format!(
                    "{} · Community filter · {}",
                    qicut_entry_title(entry),
                    item.by
                )
            }
            QiCutCommunityDialogEntry::TextStyle(item) => {
                format!(
                    "{} · Community text style · {}",
                    qicut_entry_title(entry),
                    item.by
                )
            }
            QiCutCommunityDialogEntry::Page(item) => {
                format!(
                    "{} · Community {} · {} · {:.1}s",
                    qicut_entry_title(entry),
                    item.category,
                    item.by,
                    item.duration_ms as f64 / 1000.0
                )
            }
        };
        let label = qicut_wide(&label);
        unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    if entries.is_empty() {
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_COMMUNITY_DETAILS)),
                qicut_wide("No items match this search. Try another category or query.").as_ptr(),
            );
            EnableWindow(GetDlgItem(window, i32::from(QICUT_COMMUNITY_TAKE)), 0);
            EnableWindow(
                GetDlgItem(window, i32::from(QICUT_COMMUNITY_APPLY_FILTER)),
                0,
            );
        }
    }
}

fn qicut_select_current(window: HWND) {
    let index = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_RESULTS)),
            LB_GETCURSEL,
            0,
            0,
        )
    };
    let selected = usize::try_from(index).ok().and_then(|index| {
        qicut_community_context()
            .lock()
            .ok()
            .and_then(|context| {
                context
                    .as_ref()
                    .filter(|state| state.window == window as isize)
                    .and_then(|state| state.entries.get(index).cloned())
            })
            .map(|entry| (index, entry))
    });
    let Some((index, entry)) = selected else {
        return;
    };
    if let Ok(mut context) = qicut_community_context().lock()
        && let Some(state) = context
            .as_mut()
            .filter(|state| state.window == window as isize)
    {
        state.selected_index = Some(index);
    }
    let (details, can_take, can_apply_filter) = match &entry {
        QiCutCommunityDialogEntry::Media(item) => {
            let duration = if item.duration_ms > 0 {
                format!("{:.3} seconds", item.duration_ms as f64 / 1000.0)
            } else {
                "Still image".to_owned()
            };
            let media_type = item.media_type.as_deref().unwrap_or(item.category.as_str());
            let license = item.license.as_deref().unwrap_or("No license declared");
            let pack_name = qicut_pack_name(&item.group_name);
            let idle_animation = item
                .idle_animation
                .as_deref()
                .map_or_else(|| "None".to_owned(), str::to_owned);
            (
                format!(
                    "{}\r\n\r\nType: {media_type}\r\nDuration: {duration}\r\nCreator: {}\r\nPack: {pack_name}\r\nLicense: {license}\r\nIdle motion: {idle_animation}\r\n\r\n{}\r\n\r\nVerified item ID:\r\n{}\r\n\r\nThe media file is checked against the community catalog's byte count and SHA-256 before QiCut imports it. For a sticker idle motion, select the matching imported image clip and use Apply Sticker Idle Animation.",
                    qicut_entry_title(&entry),
                    item.by,
                    item.about,
                    item.id
                ),
                qicut_entry_is_importable(&entry),
                item.category == "sticker" && item.idle_animation.is_some(),
            )
        }
        QiCutCommunityDialogEntry::Filter(item) => {
            let license = item.license.as_deref().unwrap_or("No license declared");
            let grade = serde_json::to_string_pretty(&item.grade)
                .unwrap_or_else(|_| "Filter grade metadata is unavailable".to_owned());
            (
                format!(
                    "{}\r\n\r\nType: OpenFilm numeric picture filter\r\nCreator: {}\r\nPack: {}\r\nLicense: {license}\r\n\r\n{}\r\n\r\nExact versioned filter ID:\r\n{}\r\n\r\nNative grade snapshot:\r\n{grade}\r\n\r\nQiCut refreshes and validates this exact filter version before applying it to the selected clip.",
                    qicut_entry_title(&entry),
                    item.by,
                    qicut_pack_name(&item.group_name),
                    item.about,
                    item.id
                ),
                false,
                true,
            )
        }
        QiCutCommunityDialogEntry::TextStyle(item) => {
            let license = item.license.as_deref().unwrap_or("No license declared");
            let vars = serde_json::to_string_pretty(&item.vars)
                .unwrap_or_else(|_| "Text-style variables are unavailable".to_owned());
            (
                format!(
                    "{}\r\n\r\nType: OpenFilm community text style\r\nCreator: {}\r\nPack: {}\r\nLicense: {license}\r\n\r\n{}\r\n\r\nExact versioned text-style ID:\r\n{}\r\n\r\nValidated style variables:\r\n{vars}\r\n\r\nApply Text Style targets the selected native text layer inside the selected composition. QiCut rejects unsupported variables without changing the layer.",
                    qicut_entry_title(&entry),
                    item.by,
                    qicut_pack_name(&item.group_name),
                    item.about,
                    item.text_style_id
                ),
                true,
                false,
            )
        }
        QiCutCommunityDialogEntry::Page(item) => {
            let license = item.license.as_deref().unwrap_or("No license declared");
            let page_type = if item.category == "template" {
                format!(
                    "OpenFilm community template\r\nPackage files: {}\r\nDeclared picture slots: {}",
                    item.package_file_count,
                    item.slots.unwrap_or_default()
                )
            } else {
                format!("OpenFilm community {}", item.category)
            };
            let action_help = if item.category == "template" {
                "QiCut verifies the package files and converts supported static HTML, CSS and images into a native multi-track group. Apply at Playhead inserts the group above an unlocked video or overlay track. Unsupported page behavior is reported before the timeline changes."
            } else {
                "QiCut verifies the package files, converts supported static HTML and CSS into native composition layers, then places the result at the playhead on an unlocked overlay track. Effects begin at the playhead; transitions are centered there. Unsupported page behavior is reported before the timeline changes."
            };
            (
                format!(
                    "{}\r\n\r\nType: {page_type}\r\nDuration: {:.3} seconds\r\nCreator: {}\r\nPack: {}\r\nLicense: {license}\r\n\r\n{}\r\n\r\nExact versioned page ID:\r\n{}\r\n\r\n{action_help}",
                    qicut_entry_title(&entry),
                    item.duration_ms as f64 / 1000.0,
                    item.by,
                    qicut_pack_name(&item.group_name),
                    item.about,
                    item.id
                ),
                item.native_application_supported,
                false,
            )
        }
    };
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_DETAILS)),
            qicut_wide(&details).as_ptr(),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_TAKE)),
            i32::from(can_take),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_APPLY_FILTER)),
            i32::from(can_apply_filter),
        );
    }
}

fn qicut_pack_name(names: &std::collections::BTreeMap<String, String>) -> &str {
    names
        .get("zh-CN")
        .or_else(|| names.get("en"))
        .or_else(|| names.values().next())
        .map(String::as_str)
        .unwrap_or("Unpacked item")
}

fn qicut_entry_title(entry: &QiCutCommunityDialogEntry) -> String {
    let (names, fallback) = match entry {
        QiCutCommunityDialogEntry::Media(item) => (&item.name, &item.id),
        QiCutCommunityDialogEntry::Filter(item) => (&item.name, &item.id),
        QiCutCommunityDialogEntry::TextStyle(item) => (&item.name, &item.id),
        QiCutCommunityDialogEntry::Page(item) => (&item.name, &item.id),
    };
    names
        .get("zh-CN")
        .or_else(|| names.get("en"))
        .or_else(|| names.values().next())
        .cloned()
        .unwrap_or_else(|| fallback.clone())
}

fn qicut_entry_is_importable(entry: &QiCutCommunityDialogEntry) -> bool {
    match entry {
        QiCutCommunityDialogEntry::Media(item) => {
            match (item.category.as_str(), item.media_type.as_deref()) {
                ("music" | "sound", _) => item.downloadable,
                ("media", Some("audio" | "video" | "image")) => item.downloadable,
                ("sticker", Some("image")) => item.downloadable,
                _ => false,
            }
        }
        QiCutCommunityDialogEntry::Filter(_) => false,
        QiCutCommunityDialogEntry::TextStyle(_) => false,
        QiCutCommunityDialogEntry::Page(_) => false,
    }
}

fn qicut_selected_is_page(window: HWND) -> bool {
    qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context.as_ref().and_then(|state| {
                (state.window == window as isize)
                    .then(|| {
                        state
                            .selected_index
                            .and_then(|index| state.entries.get(index))
                    })
                    .flatten()
                    .map(|entry| matches!(entry, QiCutCommunityDialogEntry::Page(_)))
            })
        })
        .unwrap_or(false)
}

fn qicut_selected_is_text_style(window: HWND) -> bool {
    qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context.as_ref().and_then(|state| {
                (state.window == window as isize)
                    .then(|| {
                        state
                            .selected_index
                            .and_then(|index| state.entries.get(index))
                    })
                    .flatten()
                    .map(|entry| matches!(entry, QiCutCommunityDialogEntry::TextStyle(_)))
            })
        })
        .unwrap_or(false)
}

fn qicut_selected_is_filter(window: HWND) -> bool {
    qicut_community_context()
        .lock()
        .ok()
        .and_then(|context| {
            context.as_ref().and_then(|state| {
                (state.window == window as isize)
                    .then(|| {
                        state
                            .selected_index
                            .and_then(|index| state.entries.get(index))
                    })
                    .flatten()
                    .map(|entry| matches!(entry, QiCutCommunityDialogEntry::Filter(_)))
            })
        })
        .unwrap_or(false)
}

fn qicut_take_selected(window: HWND) {
    let selected = qicut_community_context().lock().ok().and_then(|context| {
        context.as_ref().and_then(|state| {
            (state.window == window as isize)
                .then(|| {
                    state
                        .selected_index
                        .and_then(|index| state.entries.get(index))
                })
                .flatten()
                .and_then(|entry| match entry {
                    QiCutCommunityDialogEntry::Media(item) if qicut_entry_is_importable(entry) => {
                        Some((
                            state.parent as HWND,
                            QiCutCommunitySelectedAction::Media(item.community_asset_id.clone()),
                        ))
                    }
                    QiCutCommunityDialogEntry::TextStyle(item) => Some((
                        state.parent as HWND,
                        QiCutCommunitySelectedAction::TextStyle(item.text_style_id.clone()),
                    )),
                    QiCutCommunityDialogEntry::Media(_) | QiCutCommunityDialogEntry::Filter(_) => {
                        None
                    }
                    QiCutCommunityDialogEntry::Page(item) if item.category == "template" => Some((
                        state.parent as HWND,
                        QiCutCommunitySelectedAction::Template(item.community_asset_id.clone()),
                    )),
                    QiCutCommunityDialogEntry::Page(item) => Some((
                        state.parent as HWND,
                        QiCutCommunitySelectedAction::Page(item.community_asset_id.clone()),
                    )),
                })
        })
    });
    let Some((parent, action)) = selected else {
        qicut_set_status(
            window,
            "Select community media, a text style, an effect, a transition, or a template first",
        );
        return;
    };
    let result = match action {
        QiCutCommunitySelectedAction::Filter(filter_id) => {
            qicut_editor::qicut_spawn_community_filter_apply(parent, filter_id)
        }
        QiCutCommunitySelectedAction::Media(community_asset_id) => {
            qicut_editor::qicut_spawn_community_library_media(parent, community_asset_id)
        }
        QiCutCommunitySelectedAction::TextStyle(text_style_id) => {
            qicut_editor::qicut_spawn_community_text_style_apply(parent, text_style_id)
        }
        QiCutCommunitySelectedAction::Page(community_asset_id) => {
            qicut_editor::qicut_spawn_community_page_apply(parent, community_asset_id)
        }
        QiCutCommunitySelectedAction::Template(community_asset_id) => {
            qicut_editor::qicut_spawn_community_template_apply(parent, community_asset_id)
        }
        QiCutCommunitySelectedAction::StickerIdle(community_asset_id) => {
            qicut_editor::qicut_spawn_community_sticker_idle_apply(parent, community_asset_id)
        }
    };
    match result {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_apply_selected_filter_or_sticker_idle(window: HWND) {
    let selected = qicut_community_context().lock().ok().and_then(|context| {
        context.as_ref().and_then(|state| {
            (state.window == window as isize)
                .then(|| {
                    state
                        .selected_index
                        .and_then(|index| state.entries.get(index))
                })
                .flatten()
                .and_then(|entry| match entry {
                    QiCutCommunityDialogEntry::Filter(item) => Some((
                        state.parent as HWND,
                        QiCutCommunitySelectedAction::Filter(item.filter_id.clone()),
                    )),
                    QiCutCommunityDialogEntry::Media(item)
                        if item.category == "sticker" && item.idle_animation.is_some() =>
                    {
                        Some((
                            state.parent as HWND,
                            QiCutCommunitySelectedAction::StickerIdle(
                                item.community_asset_id.clone(),
                            ),
                        ))
                    }
                    QiCutCommunityDialogEntry::Media(_)
                    | QiCutCommunityDialogEntry::TextStyle(_)
                    | QiCutCommunityDialogEntry::Page(_) => None,
                })
        })
    });
    let Some((parent, action)) = selected else {
        qicut_set_status(
            window,
            "Select a community filter or sticker with a declared idle motion",
        );
        return;
    };
    let result = match action {
        QiCutCommunitySelectedAction::Filter(filter_id) => {
            qicut_editor::qicut_spawn_community_filter_apply(parent, filter_id)
        }
        QiCutCommunitySelectedAction::StickerIdle(community_asset_id) => {
            qicut_editor::qicut_spawn_community_sticker_idle_apply(parent, community_asset_id)
        }
        _ => Err("The selected community action is not available here".to_owned()),
    };
    match result {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_apply_selected_text_style(window: HWND) {
    let selected = qicut_community_context().lock().ok().and_then(|context| {
        context.as_ref().and_then(|state| {
            (state.window == window as isize)
                .then(|| {
                    state
                        .selected_index
                        .and_then(|index| state.entries.get(index))
                })
                .flatten()
                .and_then(|entry| match entry {
                    QiCutCommunityDialogEntry::TextStyle(item) => {
                        Some((state.parent as HWND, item.text_style_id.clone()))
                    }
                    QiCutCommunityDialogEntry::Media(_) | QiCutCommunityDialogEntry::Filter(_) => {
                        None
                    }
                    QiCutCommunityDialogEntry::Page(_) => None,
                })
        })
    });
    let Some((parent, text_style_id)) = selected else {
        qicut_set_status(window, "Select a community text style first");
        return;
    };
    match qicut_editor::qicut_spawn_community_text_style_apply(parent, text_style_id) {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_apply_selected_page(window: HWND) {
    let selected = qicut_community_context().lock().ok().and_then(|context| {
        context.as_ref().and_then(|state| {
            (state.window == window as isize)
                .then(|| {
                    state
                        .selected_index
                        .and_then(|index| state.entries.get(index))
                })
                .flatten()
                .and_then(|entry| match entry {
                    QiCutCommunityDialogEntry::Page(item) => Some((
                        state.parent as HWND,
                        item.community_asset_id.clone(),
                        item.category.clone(),
                    )),
                    QiCutCommunityDialogEntry::Media(_)
                    | QiCutCommunityDialogEntry::Filter(_)
                    | QiCutCommunityDialogEntry::TextStyle(_) => None,
                })
        })
    });
    let Some((parent, community_asset_id, category)) = selected else {
        qicut_set_status(
            window,
            "Select a community effect, transition, or template first",
        );
        return;
    };
    let result = if category == "template" {
        qicut_editor::qicut_spawn_community_template_apply(parent, community_asset_id)
    } else {
        qicut_editor::qicut_spawn_community_page_apply(parent, community_asset_id)
    };
    match result {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_set_status(window, &error),
    }
}

fn qicut_read_text(window: HWND, control_id: u16) -> String {
    let control = unsafe { GetDlgItem(window, i32::from(control_id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0; length.saturating_add(1)];
    if length > 0 {
        unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    }
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

fn qicut_set_status(window: HWND, status: &str) {
    let wide = qicut_wide(status);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_COMMUNITY_STATUS)),
            wide.as_ptr(),
        );
    }
}

fn qicut_close(window: HWND) {
    let parent = qicut_community_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            if context
                .as_ref()
                .is_some_and(|state| state.window == window as isize)
            {
                context.take().map(|state| state.parent as HWND)
            } else {
                None
            }
        });
    unsafe {
        DestroyWindow(window);
        if let Some(parent) = parent {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
        }
    }
}

fn qicut_release_window(window: HWND) {
    if let Ok(mut context) = qicut_community_context().lock()
        && context
            .as_ref()
            .is_some_and(|state| state.window == window as isize)
    {
        *context = None;
    }
}

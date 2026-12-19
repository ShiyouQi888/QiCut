//! Native QiCut stock-media search and import window.

use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_services::QiCutServiceStore;
use qicut_stock_media::{
    QiCutRemoteMediaItem, QiCutRemoteMediaProvider, QiCutRemoteMediaSearch, QiCutRemoteMediaType,
    qicut_search_remote_media,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE,
            CBS_DROPDOWNLIST, CBS_HASSTRINGS, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GetClientRect, GetDlgItem,
            GetWindowTextLengthW, GetWindowTextW, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT,
            LBN_DBLCLK, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
            LoadCursorW, MINMAXINFO, MoveWindow, PostMessageW, RegisterClassW, SendMessageW,
            SetForegroundWindow, SetWindowTextW, ShowWindow, WM_APP, WM_CLOSE, WM_COMMAND,
            WM_CREATE, WM_GETMINMAXINFO, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD,
            WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            WS_VSCROLL,
        },
    },
};

use super::{qicut_editor, qicut_wide};

const QICUT_STOCK_WINDOW_CLASS: &[u16] = &[
    81, 105, 67, 117, 67, 117, 116, 83, 116, 111, 99, 107, 77, 101, 100, 105, 97, 87, 105, 110,
    100, 111, 119, 0,
];
const QICUT_STOCK_PROVIDER: u16 = 6100;
const QICUT_STOCK_MEDIA_TYPE: u16 = 6101;
const QICUT_STOCK_SERVICE: u16 = 6102;
const QICUT_STOCK_QUERY: u16 = 6103;
const QICUT_STOCK_FILTER: u16 = 6104;
const QICUT_STOCK_SEARCH: u16 = 6105;
const QICUT_STOCK_RESULTS: u16 = 6106;
const QICUT_STOCK_DETAILS: u16 = 6107;
const QICUT_STOCK_STATUS: u16 = 6108;
const QICUT_STOCK_TAKE: u16 = 6109;
const QICUT_STOCK_CLOSE: u16 = 6110;
const QICUT_STOCK_PROVIDER_LABEL: u16 = 6120;
const QICUT_STOCK_MEDIA_TYPE_LABEL: u16 = 6121;
const QICUT_STOCK_SERVICE_LABEL: u16 = 6122;
const QICUT_STOCK_QUERY_LABEL: u16 = 6123;
const QICUT_STOCK_FILTER_LABEL: u16 = 6124;
const QICUT_STOCK_SEARCH_FINISHED: u32 = WM_APP + 121;
const QICUT_STOCK_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_STOCK_LBN_SELCHANGE: u16 = LBN_SELCHANGE as u16;
const QICUT_STOCK_LBN_DBLCLK: u16 = LBN_DBLCLK as u16;
const QICUT_STOCK_EM_LIMITTEXT: u32 = 0x00c5;

static QICUT_STOCK_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_STOCK_CONTEXT: OnceLock<Mutex<Option<QiCutStockDialogState>>> = OnceLock::new();

struct QiCutStockDialogState {
    parent: isize,
    window: isize,
    services: Vec<QiCutStockServiceOption>,
    eligible_service_ids: Vec<String>,
    search: Option<QiCutRemoteMediaSearch>,
    selected_index: Option<usize>,
    search_service_id: Option<String>,
    generation: usize,
    loading: bool,
    pending_result: Option<Result<QiCutRemoteMediaSearch, String>>,
    status: String,
}

#[derive(Clone)]
struct QiCutStockServiceOption {
    id: String,
    name: String,
    base_url: String,
    has_key: bool,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_stock_context()
        .lock()
        .map_err(|_| "QiCut Stock Media is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let (services, initial_status) = match QiCutServiceStore::for_current_user()
        .and_then(|store| store.list())
    {
        Ok(services) => (
            services
                .into_iter()
                .map(|service| QiCutStockServiceOption {
                    id: service.id,
                    name: service.name,
                    base_url: service.base_url,
                    has_key: service.has_key,
                })
                .collect(),
            "Choose a provider and search for stock media. Imported files are added to the project Media bin with source and license details.".to_owned(),
        ),
        Err(error) => (
            Vec::new(),
            format!("Could not read configured services: {error}. Open Settings → Services to configure a provider."),
        ),
    };
    *qicut_stock_context()
        .lock()
        .map_err(|_| "QiCut Stock Media is unavailable".to_owned())? =
        Some(QiCutStockDialogState {
            parent: parent as isize,
            window: 0,
            services,
            eligible_service_ids: Vec::new(),
            search: None,
            selected_index: None,
            search_service_id: None,
            generation: 0,
            loading: false,
            pending_result: None,
            status: initial_status,
        });

    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let title = qicut_wide("QiCut — Stock Media");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_STOCK_WINDOW_CLASS.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            170,
            110,
            1080,
            740,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if window.is_null() {
        *qicut_stock_context()
            .lock()
            .map_err(|_| "QiCut Stock Media is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut Stock Media".to_owned());
    }
    if let Ok(mut context) = qicut_stock_context().lock()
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

fn qicut_stock_context() -> &'static Mutex<Option<QiCutStockDialogState>> {
    QICUT_STOCK_CONTEXT.get_or_init(|| Mutex::new(None))
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_STOCK_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class = WNDCLASSW {
                style: windows_sys::Win32::UI::WindowsAndMessaging::CS_HREDRAW
                    | windows_sys::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
                lpfnWndProc: Some(qicut_stock_window_proc),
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
                lpszClassName: QICUT_STOCK_WINDOW_CLASS.as_ptr(),
            };
            if unsafe { RegisterClassW(&class) } == 0 {
                return Err("Windows could not register QiCut Stock Media".to_owned());
            }
            Ok(())
        })
        .clone()
}

unsafe extern "system" fn qicut_stock_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if let Ok(mut context) = qicut_stock_context().lock()
                    && let Some(state) = context.as_mut()
                {
                    state.window = window as isize;
                }
                qicut_create_controls(window);
                qicut_populate_controls(window);
                qicut_layout_controls(window);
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
                    (QICUT_STOCK_PROVIDER, QICUT_STOCK_CBN_SELCHANGE) => {
                        qicut_provider_changed(window);
                        0
                    }
                    (QICUT_STOCK_MEDIA_TYPE, QICUT_STOCK_CBN_SELCHANGE) => {
                        qicut_filter_changed(window);
                        0
                    }
                    (QICUT_STOCK_SERVICE, QICUT_STOCK_CBN_SELCHANGE)
                    | (QICUT_STOCK_FILTER, QICUT_STOCK_CBN_SELCHANGE) => {
                        qicut_clear_results(
                            window,
                            "Search again to load results for these settings.",
                        );
                        0
                    }
                    (QICUT_STOCK_SEARCH, 0) => {
                        qicut_start_search(window);
                        0
                    }
                    (QICUT_STOCK_RESULTS, QICUT_STOCK_LBN_SELCHANGE) => {
                        qicut_select_current(window);
                        0
                    }
                    (QICUT_STOCK_RESULTS, QICUT_STOCK_LBN_DBLCLK) | (QICUT_STOCK_TAKE, 0) => {
                        qicut_take_selected(window);
                        0
                    }
                    (QICUT_STOCK_CLOSE, 0) => {
                        qicut_close(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            QICUT_STOCK_SEARCH_FINISHED => {
                qicut_finish_search(window, wparam);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_RETURN => {
                if qicut_selected_item().is_some() {
                    qicut_take_selected(window);
                } else {
                    qicut_start_search(window);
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
    for (label, id) in [
        ("Provider", QICUT_STOCK_PROVIDER_LABEL),
        ("Media type", QICUT_STOCK_MEDIA_TYPE_LABEL),
        ("Configured service", QICUT_STOCK_SERVICE_LABEL),
        ("Search phrase", QICUT_STOCK_QUERY_LABEL),
        ("Provider filter", QICUT_STOCK_FILTER_LABEL),
    ] {
        let text = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                qicut_wide("STATIC").as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE,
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
    for (id, class, style) in [
        (
            QICUT_STOCK_PROVIDER,
            "COMBOBOX",
            (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL,
        ),
        (
            QICUT_STOCK_MEDIA_TYPE,
            "COMBOBOX",
            (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL,
        ),
        (
            QICUT_STOCK_SERVICE,
            "COMBOBOX",
            (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL,
        ),
        (QICUT_STOCK_QUERY, "EDIT", ES_AUTOHSCROLL as u32),
        (
            QICUT_STOCK_FILTER,
            "COMBOBOX",
            (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32 | WS_VSCROLL,
        ),
        (QICUT_STOCK_SEARCH, "BUTTON", 0),
        (
            QICUT_STOCK_RESULTS,
            "LISTBOX",
            (LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32 | WS_VSCROLL,
        ),
        (
            QICUT_STOCK_DETAILS,
            "EDIT",
            (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32 | WS_VSCROLL,
        ),
        (QICUT_STOCK_STATUS, "STATIC", 0),
        (QICUT_STOCK_TAKE, "BUTTON", 0),
        (QICUT_STOCK_CLOSE, "BUTTON", 0),
    ] {
        let label = match id {
            QICUT_STOCK_SEARCH => "Search",
            QICUT_STOCK_RESULTS => "",
            QICUT_STOCK_DETAILS => "",
            QICUT_STOCK_STATUS => "",
            QICUT_STOCK_TAKE => "Add to Media Bin",
            QICUT_STOCK_CLOSE => "Close",
            _ => "",
        };
        let class = qicut_wide(class);
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                if matches!(
                    id,
                    QICUT_STOCK_QUERY | QICUT_STOCK_RESULTS | QICUT_STOCK_DETAILS
                ) {
                    WS_EX_CLIENTEDGE
                } else {
                    0
                },
                class.as_ptr(),
                label.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | if id == QICUT_STOCK_STATUS {
                        0
                    } else {
                        WS_TABSTOP
                    }
                    | style,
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
            GetDlgItem(window, i32::from(QICUT_STOCK_QUERY)),
            QICUT_STOCK_EM_LIMITTEXT,
            256,
            0,
        );
        EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_TAKE)), 0);
    }
}

unsafe fn qicut_populate_controls(window: HWND) {
    for (id, values) in [
        (QICUT_STOCK_PROVIDER, vec!["Pexels", "Pixabay", "Openverse"]),
        (QICUT_STOCK_MEDIA_TYPE, vec!["Photos", "Videos"]),
    ] {
        let control = unsafe { GetDlgItem(window, i32::from(id)) };
        for value in values {
            let value = qicut_wide(value);
            unsafe { SendMessageW(control, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
        }
        unsafe { SendMessageW(control, CB_SETCURSEL, 0, 0) };
    }
    qicut_refresh_services(window);
    qicut_refresh_filters(window);
    let status = qicut_stock_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.status.clone()))
        .unwrap_or_else(|| "Choose a provider and search for stock media.".to_owned());
    qicut_set_status(window, &status);
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(window, &mut rect) } == 0 {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let margin = 16;
    let label_y = 12;
    let control_y = 34;
    let control_h = 28;
    let gap = 10;
    let provider_w = 160;
    let type_w = 130;
    let service_x = margin + provider_w + gap + type_w + gap;
    let filter_w = 220;
    let service_w = (width - margin * 2 - provider_w - type_w - filter_w - gap * 3).max(180);
    for (id, x, w) in [
        (QICUT_STOCK_PROVIDER, margin, provider_w),
        (QICUT_STOCK_MEDIA_TYPE, margin + provider_w + gap, type_w),
        (QICUT_STOCK_SERVICE, service_x, service_w),
    ] {
        unsafe {
            MoveWindow(
                GetDlgItem(window, i32::from(id)),
                x,
                control_y,
                w,
                control_h + 180,
                1,
            );
        }
    }
    for (id, x, w) in [
        (QICUT_STOCK_PROVIDER_LABEL, margin, provider_w),
        (
            QICUT_STOCK_MEDIA_TYPE_LABEL,
            margin + provider_w + gap,
            type_w,
        ),
        (QICUT_STOCK_SERVICE_LABEL, service_x, service_w),
    ] {
        unsafe {
            MoveWindow(GetDlgItem(window, i32::from(id)), x, label_y, w, 18, 1);
        }
    }
    let second_label_y = 75;
    let second_control_y = 97;
    let search_w = 100;
    let query_w = (width - margin * 2 - search_w - filter_w - gap * 2).max(200);
    let filter2_x = margin + query_w + gap;
    let search_x = width - margin - search_w;
    for (id, x, w) in [
        (QICUT_STOCK_QUERY, margin, query_w),
        (QICUT_STOCK_SEARCH, search_x, search_w),
    ] {
        unsafe {
            MoveWindow(
                GetDlgItem(window, i32::from(id)),
                x,
                second_control_y,
                w,
                control_h,
                1,
            );
        }
    }
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_FILTER)),
            filter2_x,
            second_control_y,
            filter_w,
            control_h + 160,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_QUERY_LABEL)),
            margin,
            second_label_y,
            query_w,
            18,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_FILTER_LABEL)),
            filter2_x,
            second_label_y,
            filter_w,
            18,
            1,
        );
    }
    let content_top = 141;
    let footer_top = height - 50;
    let content_height = (footer_top - content_top - 8).max(140);
    let list_width = ((width - margin * 2 - 12) * 56) / 100;
    let detail_x = margin + list_width + 12;
    let detail_width = (width - detail_x - margin).max(200);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_RESULTS)),
            margin,
            content_top,
            list_width,
            content_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_DETAILS)),
            detail_x,
            content_top,
            detail_width,
            content_height,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_STATUS)),
            margin,
            footer_top,
            (width - margin * 2 - 270).max(120),
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_TAKE)),
            width - margin - 248,
            footer_top - 2,
            154,
            control_h,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_STOCK_CLOSE)),
            width - margin - 84,
            footer_top - 2,
            84,
            control_h,
            1,
        );
    }
}

fn qicut_provider_index(window: HWND) -> usize {
    qicut_combo_index(window, QICUT_STOCK_PROVIDER)
        .unwrap_or(0)
        .min(2)
}

fn qicut_media_type_index(window: HWND) -> usize {
    qicut_combo_index(window, QICUT_STOCK_MEDIA_TYPE)
        .unwrap_or(0)
        .min(1)
}

fn qicut_provider_for_index(index: usize) -> QiCutRemoteMediaProvider {
    match index {
        1 => QiCutRemoteMediaProvider::Pixabay,
        2 => QiCutRemoteMediaProvider::Openverse,
        _ => QiCutRemoteMediaProvider::Pexels,
    }
}

fn qicut_media_type_for_index(index: usize) -> QiCutRemoteMediaType {
    if index == 1 {
        QiCutRemoteMediaType::Video
    } else {
        QiCutRemoteMediaType::Photo
    }
}

fn qicut_fixed_origin(provider: QiCutRemoteMediaProvider) -> &'static str {
    match provider {
        QiCutRemoteMediaProvider::Pexels => "https://api.pexels.com",
        QiCutRemoteMediaProvider::Pixabay => "https://pixabay.com",
        QiCutRemoteMediaProvider::Openverse => "https://api.openverse.org",
    }
}

fn qicut_combo_index(window: HWND, id: u16) -> Option<usize> {
    let selected = unsafe { SendMessageW(GetDlgItem(window, i32::from(id)), CB_GETCURSEL, 0, 0) };
    (selected >= 0).then_some(selected as usize)
}

fn qicut_refresh_services(window: HWND) {
    let provider = qicut_provider_for_index(qicut_provider_index(window));
    let origin = qicut_fixed_origin(provider);
    let (services, eligible_ids) = qicut_stock_context()
        .lock()
        .ok()
        .and_then(|context| {
            context.as_ref().map(|state| {
                let services = state
                    .services
                    .iter()
                    .filter(|service| {
                        (service.base_url.eq_ignore_ascii_case(origin)
                            || service.base_url.eq_ignore_ascii_case(&format!("{origin}/")))
                            && (matches!(provider, QiCutRemoteMediaProvider::Openverse)
                                || service.has_key)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let ids = services.iter().map(|service| service.id.clone()).collect();
                (services, ids)
            })
        })
        .unwrap_or_default();
    let combo = unsafe { GetDlgItem(window, i32::from(QICUT_STOCK_SERVICE)) };
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        for service in &services {
            let label = qicut_wide(&format!(
                "{} · {}",
                qicut_single_line(&service.name, 80),
                qicut_single_line(&service.id, 64)
            ));
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        if !services.is_empty() {
            SendMessageW(combo, CB_SETCURSEL, 0, 0);
        }
        EnableWindow(combo, if services.is_empty() { 0 } else { 1 });
    }
    if let Ok(mut context) = qicut_stock_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.eligible_service_ids = eligible_ids;
        state.search_service_id = None;
        state.search = None;
        state.selected_index = None;
    }
    let status = if services.is_empty() {
        format!(
            "No eligible {} service. Configure its fixed HTTPS origin in Settings → Services{}.",
            provider.name(),
            if matches!(provider, QiCutRemoteMediaProvider::Openverse) {
                ""
            } else {
                " and add its API key"
            }
        )
    } else {
        "Select a service and search for stock media.".to_owned()
    };
    qicut_fill_status(window, &status);
    qicut_clear_list(window);
}

fn qicut_refresh_filters(window: HWND) {
    let provider = qicut_provider_for_index(qicut_provider_index(window));
    let media_type = qicut_media_type_for_index(qicut_media_type_index(window));
    let labels = match (provider, media_type) {
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video) => {
            vec!["Any orientation", "Landscape", "Portrait", "Square"]
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo) => {
            vec!["Any image type", "Photo", "Illustration", "All"]
        }
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video) => {
            vec!["Any video type", "Film", "Animation", "All"]
        }
        _ => vec!["No filter"],
    };
    let combo = unsafe { GetDlgItem(window, i32::from(QICUT_STOCK_FILTER)) };
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        for label in labels {
            let label = qicut_wide(label);
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        SendMessageW(combo, CB_SETCURSEL, 0, 0);
        EnableWindow(
            combo,
            if matches!(provider, QiCutRemoteMediaProvider::Openverse) {
                0
            } else {
                1
            },
        );
    }
}

fn qicut_provider_changed(window: HWND) {
    qicut_refresh_services(window);
    qicut_refresh_filters(window);
    qicut_clear_results(window, "Search to load results for this provider.");
}

fn qicut_filter_changed(window: HWND) {
    qicut_refresh_filters(window);
    qicut_clear_results(window, "Search to load results for these settings.");
}

fn qicut_selected_service_id(window: HWND) -> Option<String> {
    let index = qicut_combo_index(window, QICUT_STOCK_SERVICE)?;
    qicut_stock_context()
        .lock()
        .ok()?
        .as_ref()?
        .eligible_service_ids
        .get(index)
        .cloned()
}

fn qicut_provider_filter(window: HWND) -> Option<String> {
    let index = qicut_combo_index(window, QICUT_STOCK_FILTER).unwrap_or(0);
    if index == 0 {
        return None;
    }
    let provider = qicut_provider_for_index(qicut_provider_index(window));
    let media_type = qicut_media_type_for_index(qicut_media_type_index(window));
    let value = match (provider, media_type, index) {
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video, 1) => "landscape",
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video, 2) => "portrait",
        (QiCutRemoteMediaProvider::Pexels, QiCutRemoteMediaType::Video, 3) => "square",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo, 1) => "photo",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo, 2) => "illustration",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Photo, 3) => "all",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video, 1) => "film",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video, 2) => "animation",
        (QiCutRemoteMediaProvider::Pixabay, QiCutRemoteMediaType::Video, 3) => "all",
        _ => return None,
    };
    Some(value.to_owned())
}

fn qicut_start_search(window: HWND) {
    let query = qicut_read_text(window, QICUT_STOCK_QUERY).trim().to_owned();
    if query.is_empty() {
        qicut_fill_status(window, "Enter a search phrase first.");
        return;
    }
    let Some(service_id) = qicut_selected_service_id(window) else {
        qicut_fill_status(
            window,
            "Configure an eligible provider in Settings → Services first.",
        );
        return;
    };
    let provider = qicut_provider_for_index(qicut_provider_index(window));
    let media_type = qicut_media_type_for_index(qicut_media_type_index(window));
    if matches!(provider, QiCutRemoteMediaProvider::Openverse)
        && matches!(media_type, QiCutRemoteMediaType::Video)
    {
        qicut_fill_status(window, "Openverse currently provides image search only.");
        return;
    }
    let provider_filter = qicut_provider_filter(window);
    let generation = {
        let Ok(mut context) = qicut_stock_context().lock() else {
            qicut_fill_status(window, "QiCut Stock Media is unavailable.");
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        state.generation = state.generation.wrapping_add(1).max(1);
        state.loading = true;
        state.search = None;
        state.search_service_id = None;
        state.selected_index = None;
        state.pending_result = None;
        state.status = "Searching configured stock provider…".to_owned();
        state.generation
    };
    qicut_clear_list(window);
    qicut_fill_status(window, "Searching configured stock provider…");
    unsafe { EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_SEARCH)), 0) };
    let window_token = window as isize;
    thread::spawn(move || {
        let result = QiCutServiceStore::for_current_user()
            .map_err(|error| error.to_string())
            .and_then(|services| {
                qicut_search_remote_media(
                    &services,
                    &service_id,
                    provider,
                    media_type,
                    &query,
                    provider_filter.as_deref(),
                    40,
                )
            });
        let target = window_token as HWND;
        let Ok(mut context) = qicut_stock_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        if state.window != window_token || state.generation != generation {
            return;
        }
        state.pending_result = Some(result);
        unsafe {
            PostMessageW(target, QICUT_STOCK_SEARCH_FINISHED, generation, 0);
        }
    });
}

fn qicut_finish_search(window: HWND, generation: usize) {
    let result = {
        let Ok(mut context) = qicut_stock_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        if state.window != window as isize || state.generation != generation {
            return;
        }
        state.loading = false;
        state.pending_result.take()
    };
    unsafe { EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_SEARCH)), 1) };
    match result {
        Some(Ok(search)) => {
            let service_id = qicut_selected_service_id(window);
            let lines = search
                .results
                .iter()
                .map(qicut_result_label)
                .collect::<Vec<_>>();
            let count = search.count;
            let truncated = search.query_truncated;
            if let Ok(mut context) = qicut_stock_context().lock()
                && let Some(state) = context.as_mut()
                && state.window == window as isize
                && state.generation == generation
            {
                state.search = Some(search);
                state.search_service_id = service_id;
                state.selected_index = None;
            }
            let list = unsafe { GetDlgItem(window, i32::from(QICUT_STOCK_RESULTS)) };
            unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
            for line in lines {
                let line = qicut_wide(&line);
                unsafe { SendMessageW(list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM) };
            }
            let status = if truncated {
                format!(
                    "Found {count} results. Provider shortened the search phrase; import will reuse its normalized query."
                )
            } else {
                format!("Found {count} results. Select one to review its source and license.")
            };
            qicut_fill_status(window, &status);
        }
        Some(Err(error)) => qicut_fill_status(window, &format!("Stock search failed: {error}")),
        None => qicut_fill_status(window, "Stock search ended without a result."),
    }
}

fn qicut_result_label(item: &QiCutRemoteMediaItem) -> String {
    let creator = qicut_single_line(&item.creator, 100);
    let description = item
        .description
        .as_deref()
        .map(|value| qicut_single_line(value, 140))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "No description".to_owned());
    format!(
        "{} × {} · {} · {}",
        item.width, item.height, creator, description
    )
}

fn qicut_single_line(value: &str, limit: usize) -> String {
    let mut line = value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > limit {
        line = line
            .chars()
            .take(limit.saturating_sub(1))
            .collect::<String>();
        line.push('…');
    }
    line
}

fn qicut_select_current(window: HWND) {
    let selected = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_STOCK_RESULTS)),
            LB_GETCURSEL,
            0,
            0,
        )
    };
    if selected < 0 {
        return;
    }
    let item = {
        let Ok(mut context) = qicut_stock_context().lock() else {
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        let Some(item) = state
            .search
            .as_ref()
            .and_then(|search| search.results.get(selected as usize))
            .cloned()
        else {
            return;
        };
        state.selected_index = Some(selected as usize);
        item
    };
    qicut_show_details(window, &item);
    unsafe { EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_TAKE)), 1) };
}

fn qicut_selected_item() -> Option<(String, QiCutRemoteMediaItem, String, Option<String>)> {
    let context = qicut_stock_context().lock().ok()?;
    let state = context.as_ref()?;
    let service_id = state.search_service_id.clone()?;
    let search = state.search.as_ref()?;
    let index = state.selected_index?;
    let item = search.results.get(index)?.clone();
    Some((
        service_id,
        item,
        search.query.clone(),
        search.provider_filter.clone(),
    ))
}

fn qicut_take_selected(window: HWND) {
    let Some((service_id, item, query, provider_filter)) = qicut_selected_item() else {
        qicut_fill_status(window, "Select a stock result before importing it.");
        return;
    };
    match qicut_editor::qicut_spawn_remote_stock_media_take(
        window,
        service_id,
        item,
        query,
        provider_filter,
    ) {
        Ok(()) => qicut_close(window),
        Err(error) => qicut_fill_status(window, &error),
    }
}

fn qicut_show_details(window: HWND, item: &QiCutRemoteMediaItem) {
    let mut details = vec![
        format!("Provider: {}", item.provider.name()),
        format!(
            "Media: {}",
            match item.media_type {
                QiCutRemoteMediaType::Photo => "Photo",
                QiCutRemoteMediaType::Video => "Video",
            }
        ),
        format!("Creator: {}", qicut_single_line(&item.creator, 300)),
        format!("Dimensions: {} × {}", item.width, item.height),
    ];
    if let Some(duration) = item.duration_seconds {
        details.push(format!("Duration: {duration:.2} seconds"));
    }
    if let Some(description) = item
        .description
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        details.push(format!(
            "Description: {}",
            qicut_single_line(description, 800)
        ));
    }
    if let Some(license) = item.license.as_deref() {
        details.push(format!("License: {}", qicut_single_line(license, 300)));
    }
    if let Some(url) = item.license_url.as_deref() {
        details.push(format!("License page: {}", qicut_single_line(url, 500)));
    }
    if let Some(attribution) = item.attribution.as_deref() {
        details.push(format!(
            "Attribution: {}",
            qicut_single_line(attribution, 500)
        ));
    }
    details.push(format!(
        "Source page: {}",
        qicut_single_line(&item.page_url, 700)
    ));
    let text = qicut_wide(&details.join("\r\n\r\n"));
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_STOCK_DETAILS)),
            text.as_ptr(),
        );
    }
}

fn qicut_clear_results(window: HWND, status: &str) {
    if let Ok(mut context) = qicut_stock_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.search = None;
        state.search_service_id = None;
        state.selected_index = None;
        state.generation = state.generation.wrapping_add(1).max(1);
        state.loading = false;
        state.pending_result = None;
    }
    qicut_clear_list(window);
    qicut_fill_status(window, status);
    unsafe {
        EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_SEARCH)), 1);
        EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_TAKE)), 0);
    }
}

fn qicut_clear_list(window: HWND) {
    unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_STOCK_RESULTS)),
            LB_RESETCONTENT,
            0,
            0,
        );
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_STOCK_DETAILS)),
            qicut_wide("Select a result to review its details.").as_ptr(),
        );
        EnableWindow(GetDlgItem(window, i32::from(QICUT_STOCK_TAKE)), 0);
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

fn qicut_fill_status(window: HWND, status: &str) {
    let wide = qicut_wide(status);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_STOCK_STATUS)),
            wide.as_ptr(),
        );
    }
    if let Ok(mut context) = qicut_stock_context().lock()
        && let Some(state) = context.as_mut()
        && state.window == window as isize
    {
        state.status = status.to_owned();
    }
}

fn qicut_set_status(window: HWND, status: &str) {
    let wide = qicut_wide(status);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_STOCK_STATUS)),
            wide.as_ptr(),
        );
    }
}

fn qicut_close(window: HWND) {
    let parent = qicut_stock_context().lock().ok().and_then(|mut context| {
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
    if let Ok(mut context) = qicut_stock_context().lock()
        && context
            .as_ref()
            .is_some_and(|state| state.window == window as isize)
    {
        *context = None;
    }
}

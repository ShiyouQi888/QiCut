//! Native editor for QiCut's user-scoped, DPAPI-protected AI and media services.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use qicut_services::{QiCutServiceConfigInput, QiCutServiceStore, QiCutServiceSummary};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::EnableWindow,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD,
        GetClientRect, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, IDYES,
        LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL, LBN_SELCHANGE, LoadCursorW,
        MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW, MoveWindow, PostMessageW, RegisterClassW,
        SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, WM_CLOSE,
        WM_COMMAND, WM_CREATE, WM_DESTROY, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE,
        WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    },
};
use zeroize::{Zeroize, Zeroizing};

const QICUT_PROVIDER_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 80, 114, 111, 118, 105, 100, 101, 114, 83, 101, 116, 116, 105, 110, 103,
    115, 0,
];
const QICUT_PROVIDER_LIST: u16 = 5301;
const QICUT_PROVIDER_NAME: u16 = 5302;
const QICUT_PROVIDER_URL: u16 = 5303;
const QICUT_PROVIDER_AUTH: u16 = 5304;
const QICUT_PROVIDER_NOTE: u16 = 5305;
const QICUT_PROVIDER_KEY: u16 = 5306;
const QICUT_PROVIDER_NEW: u16 = 5307;
const QICUT_PROVIDER_SAVE: u16 = 5308;
const QICUT_PROVIDER_REMOVE: u16 = 5309;
const QICUT_PROVIDER_CLEAR_KEY: u16 = 5310;
const QICUT_PROVIDER_CLOSE: u16 = 5311;
pub(super) const QICUT_PROVIDER_REFRESH_MESSAGE: u32 = 0x8000 + 83;
const QICUT_PROVIDER_LABEL_NAME: u16 = 5312;
const QICUT_PROVIDER_LABEL_URL: u16 = 5313;
const QICUT_PROVIDER_LABEL_AUTH: u16 = 5314;
const QICUT_PROVIDER_LABEL_NOTE: u16 = 5315;
const QICUT_PROVIDER_LABEL_KEY: u16 = 5316;

static QICUT_PROVIDER_CLASS: OnceLock<()> = OnceLock::new();
static QICUT_PROVIDER_HANDLE: OnceLock<Mutex<isize>> = OnceLock::new();
static QICUT_PROVIDER_WINDOWS: OnceLock<Mutex<HashMap<isize, QiCutProviderSettingsState>>> =
    OnceLock::new();

struct QiCutProviderSettingsState {
    owner: isize,
    store: QiCutServiceStore,
    services: Vec<QiCutServiceSummary>,
    selected_id: Option<String>,
}

pub(super) unsafe fn qicut_open(owner: HWND) {
    unsafe {
        if let Some(existing) = QICUT_PROVIDER_HANDLE
            .get_or_init(|| Mutex::new(0))
            .lock()
            .ok()
            .map(|handle| *handle)
            .filter(|handle| !(*handle as HWND).is_null())
        {
            ShowWindow(existing as HWND, SW_SHOW);
            SetForegroundWindow(existing as HWND);
            return;
        }

        let store = match QiCutServiceStore::for_current_user() {
            Ok(store) => store,
            Err(error) => {
                qicut_provider_message(owner, &error.to_string(), "QiCut Services");
                return;
            }
        };
        let _ = QICUT_PROVIDER_CLASS.get_or_init(|| {
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(qicut_provider_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(std::ptr::null()),
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: QICUT_PROVIDER_CLASS_NAME.as_ptr(),
            };
            RegisterClassW(&class);
        });
        let title = qicut_wide("QiCut AI and Media Services");
        let window = CreateWindowExW(
            0,
            QICUT_PROVIDER_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            180,
            140,
            760,
            560,
            owner,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window.is_null() {
            qicut_provider_message(
                owner,
                "QiCut could not open the service settings window.",
                "QiCut Services",
            );
            return;
        }
        let state = QiCutProviderSettingsState {
            owner: owner as isize,
            store,
            services: Vec::new(),
            selected_id: None,
        };
        QICUT_PROVIDER_WINDOWS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(window as isize, state);
        *QICUT_PROVIDER_HANDLE
            .get_or_init(|| Mutex::new(0))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = window as isize;
        qicut_provider_refresh(window, None);
    }
}

unsafe extern "system" fn qicut_provider_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_provider_create_controls(hwnd);
                0
            }
            WM_SIZE => {
                qicut_provider_layout(hwnd);
                0
            }
            WM_COMMAND => {
                let control = (wparam & 0xffff) as u16;
                let notification = (wparam >> 16) as u16;
                if control == QICUT_PROVIDER_LIST && notification == LBN_SELCHANGE as u16 {
                    qicut_provider_select(hwnd);
                    return 0;
                }
                match control {
                    QICUT_PROVIDER_NEW => qicut_provider_new(hwnd),
                    QICUT_PROVIDER_SAVE => qicut_provider_save(hwnd),
                    QICUT_PROVIDER_REMOVE => qicut_provider_remove(hwnd),
                    QICUT_PROVIDER_CLEAR_KEY => qicut_provider_clear_key(hwnd),
                    QICUT_PROVIDER_CLOSE => {
                        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
                    }
                    _ => return DefWindowProcW(hwnd, message, wparam, lparam),
                }
                0
            }
            WM_CLOSE => {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                if let Some(mut handle) = QICUT_PROVIDER_HANDLE
                    .get()
                    .and_then(|handle| handle.lock().ok())
                    && *handle == hwnd as isize
                {
                    *handle = 0;
                }
                if let Some(state) = QICUT_PROVIDER_WINDOWS
                    .get()
                    .and_then(|windows| windows.lock().ok())
                    .and_then(|mut windows| windows.remove(&(hwnd as isize)))
                {
                    PostMessageW(state.owner as HWND, QICUT_PROVIDER_REFRESH_MESSAGE, 0, 0);
                }
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_provider_create_controls(hwnd: HWND) {
    unsafe {
        qicut_provider_create_control(
            hwnd,
            "LISTBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | 0x0001,
            QICUT_PROVIDER_LIST,
            false,
        );
        for (id, label, style) in [
            (QICUT_PROVIDER_NAME, "", ES_AUTOHSCROLL as u32),
            (QICUT_PROVIDER_URL, "", ES_AUTOHSCROLL as u32),
            (QICUT_PROVIDER_AUTH, "", ES_AUTOHSCROLL as u32),
            (
                QICUT_PROVIDER_NOTE,
                "",
                ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | WS_VSCROLL,
            ),
            (
                QICUT_PROVIDER_KEY,
                "",
                ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            ),
        ] {
            qicut_provider_create_control(
                hwnd,
                "EDIT",
                label,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                id,
                true,
            );
        }
        for (id, label) in [
            (QICUT_PROVIDER_NEW, "New"),
            (QICUT_PROVIDER_SAVE, "Save"),
            (QICUT_PROVIDER_REMOVE, "Remove"),
            (QICUT_PROVIDER_CLEAR_KEY, "Clear saved key"),
            (QICUT_PROVIDER_CLOSE, "Close"),
        ] {
            qicut_provider_create_control(
                hwnd,
                "BUTTON",
                label,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                id,
                false,
            );
        }
        for (id, label) in [
            (QICUT_PROVIDER_LABEL_NAME, "Service name"),
            (QICUT_PROVIDER_LABEL_URL, "Base URL"),
            (
                QICUT_PROVIDER_LABEL_AUTH,
                "Authorization header template ({key} is replaced securely)",
            ),
            (QICUT_PROVIDER_LABEL_NOTE, "Notes (no secret values)"),
            (
                QICUT_PROVIDER_LABEL_KEY,
                "API key (leave blank to keep the saved key)",
            ),
        ] {
            qicut_provider_create_control(hwnd, "STATIC", label, WS_CHILD | WS_VISIBLE, id, false);
        }
    }
}

unsafe fn qicut_provider_create_control(
    parent: HWND,
    class_name: &str,
    label: &str,
    style: u32,
    id: u16,
    client_edge: bool,
) -> HWND {
    let class_name = qicut_wide(class_name);
    let label = qicut_wide(label);
    unsafe {
        CreateWindowExW(
            if client_edge { WS_EX_CLIENTEDGE } else { 0 },
            class_name.as_ptr(),
            label.as_ptr(),
            style,
            0,
            0,
            0,
            0,
            parent,
            id as usize as *mut _,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    }
}

unsafe fn qicut_provider_layout(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let width = (client.right - client.left).max(640);
    let height = (client.bottom - client.top).max(500);
    let left_width = 230;
    let form_x = left_width + 28;
    let form_width = (width - form_x - 24).max(320);
    let label_height = 20;
    let edit_height = 26;
    let mut y = 18;
    unsafe {
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_LIST)),
            16,
            18,
            left_width,
            height - 86,
            1,
        );
        for (label_id, control_id, field_height) in [
            (QICUT_PROVIDER_LABEL_NAME, QICUT_PROVIDER_NAME, edit_height),
            (QICUT_PROVIDER_LABEL_URL, QICUT_PROVIDER_URL, edit_height),
            (QICUT_PROVIDER_LABEL_AUTH, QICUT_PROVIDER_AUTH, edit_height),
            (QICUT_PROVIDER_LABEL_NOTE, QICUT_PROVIDER_NOTE, 94),
            (QICUT_PROVIDER_LABEL_KEY, QICUT_PROVIDER_KEY, edit_height),
        ] {
            MoveWindow(
                GetDlgItem(hwnd, i32::from(label_id)),
                form_x,
                y,
                form_width,
                label_height,
                1,
            );
            MoveWindow(
                GetDlgItem(hwnd, i32::from(control_id)),
                form_x,
                y + label_height,
                form_width,
                field_height,
                1,
            );
            y += label_height + field_height + 12;
        }
        let button_y = height - 52;
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_NEW)),
            16,
            height - 52,
            66,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_REMOVE)),
            90,
            height - 52,
            78,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_SAVE)),
            form_x,
            button_y,
            78,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_CLEAR_KEY)),
            form_x + 90,
            button_y,
            130,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_CLOSE)),
            width - 98,
            button_y,
            74,
            28,
            1,
        );
    }
}

unsafe fn qicut_provider_refresh(hwnd: HWND, select_id: Option<&str>) {
    let services = match QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.store.list())
        }) {
        Some(Ok(services)) => services,
        Some(Err(error)) => {
            unsafe { qicut_provider_message(hwnd, &error.to_string(), "QiCut Services") };
            return;
        }
        None => return,
    };
    let list = unsafe { GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_LIST)) };
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for service in &services {
            let key_state = if service.has_key {
                "key saved"
            } else {
                "no key"
            };
            let label = qicut_wide(&format!("{} ({key_state})", service.name));
            SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize);
        }
    }
    let selected_index =
        select_id.and_then(|id| services.iter().position(|service| service.id == id));
    if let Some(mut windows) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.services = services;
        state.selected_id = selected_index
            .and_then(|index| state.services.get(index).map(|service| service.id.clone()));
    }
    if let Some(index) = selected_index {
        unsafe { SendMessageW(list, LB_SETCURSEL, index, 0) };
        unsafe { qicut_provider_select(hwnd) };
    } else {
        unsafe { qicut_provider_new(hwnd) };
    }
}

unsafe fn qicut_provider_select(hwnd: HWND) {
    let index = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_LIST)),
            LB_GETCURSEL,
            0,
            0,
        )
    };
    if index < 0 {
        return;
    }
    let service = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .and_then(|state| state.services.get(index as usize).cloned())
        });
    let Some(service) = service else { return };
    if let Some(mut windows) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.selected_id = Some(service.id.clone());
    }
    for (id, value) in [
        (QICUT_PROVIDER_NAME, service.name),
        (QICUT_PROVIDER_URL, service.base_url),
        (QICUT_PROVIDER_AUTH, service.auth_header),
        (QICUT_PROVIDER_NOTE, service.note),
        (QICUT_PROVIDER_KEY, String::new()),
    ] {
        unsafe { SetWindowTextW(GetDlgItem(hwnd, i32::from(id)), qicut_wide(&value).as_ptr()) };
    }
    unsafe {
        EnableWindow(GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_REMOVE)), 1);
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_CLEAR_KEY)),
            i32::from(service.has_key),
        );
    }
}

unsafe fn qicut_provider_new(hwnd: HWND) {
    if let Some(mut windows) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.selected_id = None;
    }
    for id in [
        QICUT_PROVIDER_NAME,
        QICUT_PROVIDER_URL,
        QICUT_PROVIDER_AUTH,
        QICUT_PROVIDER_NOTE,
        QICUT_PROVIDER_KEY,
    ] {
        unsafe { SetWindowTextW(GetDlgItem(hwnd, i32::from(id)), qicut_wide("").as_ptr()) };
    }
    unsafe {
        EnableWindow(GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_REMOVE)), 0);
        EnableWindow(GetDlgItem(hwnd, i32::from(QICUT_PROVIDER_CLEAR_KEY)), 0);
    }
}

unsafe fn qicut_provider_save(hwnd: HWND) {
    let Some((store, id)) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| (state.store.clone(), state.selected_id.clone()))
        })
    else {
        return;
    };
    let key = unsafe { qicut_provider_secret(hwnd, QICUT_PROVIDER_KEY) };
    let auth_header = unsafe { qicut_provider_text(hwnd, QICUT_PROVIDER_AUTH) };
    let input = QiCutServiceConfigInput {
        id,
        name: unsafe { qicut_provider_text(hwnd, QICUT_PROVIDER_NAME) },
        base_url: unsafe { qicut_provider_text(hwnd, QICUT_PROVIDER_URL) },
        auth_header: (!auth_header.trim().is_empty()).then_some(auth_header),
        note: unsafe { qicut_provider_text(hwnd, QICUT_PROVIDER_NOTE) },
        key: if key.is_empty() { None } else { Some(key) },
        clear_key: false,
    };
    match store.put(input) {
        Ok(service) => {
            unsafe { qicut_provider_refresh(hwnd, Some(&service.id)) };
            unsafe { qicut_provider_refresh_owner(hwnd) };
        }
        Err(error) => unsafe { qicut_provider_message(hwnd, &error.to_string(), "QiCut Services") },
    }
}

unsafe fn qicut_provider_remove(hwnd: HWND) {
    let Some((store, id)) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).and_then(|state| {
                state
                    .selected_id
                    .clone()
                    .map(|id| (state.store.clone(), id))
            })
        })
    else {
        return;
    };
    let prompt = qicut_wide("Remove this QiCut service and its saved key?");
    let title = qicut_wide("Remove QiCut Service");
    if unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } != IDYES
    {
        return;
    }
    match store.remove(&id) {
        Ok(()) => {
            unsafe { qicut_provider_refresh(hwnd, None) };
            unsafe { qicut_provider_refresh_owner(hwnd) };
        }
        Err(error) => unsafe { qicut_provider_message(hwnd, &error.to_string(), "QiCut Services") },
    }
}

unsafe fn qicut_provider_clear_key(hwnd: HWND) {
    let Some((store, id)) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).and_then(|state| {
                state
                    .selected_id
                    .clone()
                    .map(|id| (state.store.clone(), id))
            })
        })
    else {
        return;
    };
    match store.remove_key(&id) {
        Ok(_) => {
            unsafe { qicut_provider_refresh(hwnd, Some(&id)) };
            unsafe { qicut_provider_refresh_owner(hwnd) };
        }
        Err(error) => unsafe { qicut_provider_message(hwnd, &error.to_string(), "QiCut Services") },
    }
}

unsafe fn qicut_provider_refresh_owner(hwnd: HWND) {
    if let Some(owner) = QICUT_PROVIDER_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| windows.get(&(hwnd as isize)).map(|state| state.owner))
    {
        unsafe { PostMessageW(owner as HWND, QICUT_PROVIDER_REFRESH_MESSAGE, 0, 0) };
    }
}

unsafe fn qicut_provider_text(hwnd: HWND, id: u16) -> String {
    let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let copied = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..(copied.max(0) as usize).min(buffer.len())])
}

unsafe fn qicut_provider_secret(hwnd: HWND, id: u16) -> Zeroizing<String> {
    let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = Zeroizing::new(vec![0_u16; length.saturating_add(1)]);
    let copied = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    let value = Zeroizing::new(String::from_utf16_lossy(
        &buffer[..(copied.max(0) as usize).min(buffer.len())],
    ));
    buffer.zeroize();
    value
}

unsafe fn qicut_provider_message(hwnd: HWND, message: &str, title: &str) {
    let message = qicut_wide(message);
    let title = qicut_wide(title);
    unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING,
        )
    };
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

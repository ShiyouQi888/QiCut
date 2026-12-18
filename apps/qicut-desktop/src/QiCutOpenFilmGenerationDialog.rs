//! Native, live-spec-driven OpenFilm generation and recovery workspace.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_project::{QiCutAsset, QiCutAssetKind};
use qicut_services::{QiCutServiceStore, QiCutServiceSummary};
use serde_json::{Map, Value, json};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{SetScrollPos, SetScrollRange},
        Input::KeyboardAndMouse::EnableWindow as EnableControl,
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT,
            CB_SETCURSEL, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CW_USEDEFAULT, CreateWindowExW,
            DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
            ES_WANTRETURN, GetClientRect, GetDlgItem, GetWindowTextLengthW, GetWindowTextW,
            IDC_ARROW, IDYES, LB_ADDSTRING, LB_GETCURSEL, LB_GETSEL, LoadCursorW,
            MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW, MoveWindow,
            PostMessageW, RegisterClassW, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP,
            SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT, SW_HIDE, SW_SHOW, SendMessageW,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_MOUSEWHEEL,
            WM_SIZE, WM_VSCROLL, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

#[path = "QiCutOpenFilmGenerationActions.rs"]
mod qicut_openfilm_actions;
#[path = "QiCutOpenFilmGenerationForm.rs"]
mod qicut_openfilm_form;

const QICUT_OPENFILM_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 79, 112, 101, 110, 70, 105, 108, 109, 71, 101, 110, 101, 114, 97, 116,
    105, 111, 110, 68, 105, 97, 108, 111, 103, 0,
];
const QICUT_OPENFILM_SERVICE: u16 = 5601;
const QICUT_OPENFILM_VERB: u16 = 5602;
const QICUT_OPENFILM_MODEL: u16 = 5603;
const QICUT_OPENFILM_DISCOVER: u16 = 5604;
const QICUT_OPENFILM_RUN: u16 = 5605;
const QICUT_OPENFILM_STATUS: u16 = 5606;
const QICUT_OPENFILM_TAKE: u16 = 5607;
const QICUT_OPENFILM_PLACE_AFTER_TAKE: u16 = 5608;
const QICUT_OPENFILM_INFO: u16 = 5609;
const QICUT_OPENFILM_STATUS_TEXT: u16 = 5610;
const QICUT_OPENFILM_CLOSE: u16 = 5611;
const QICUT_OPENFILM_OPERATION_ID_LABEL: u16 = 5615;
const QICUT_OPENFILM_OPERATION_ID: u16 = 5616;
const QICUT_OPENFILM_PLACE_NOW: u16 = 5617;
const QICUT_OPENFILM_DYNAMIC_BASE: u16 = 5700;
const QICUT_OPENFILM_MAX_DYNAMIC_ROWS: usize = 64;
const QICUT_OPENFILM_FORM_TOP: i32 = 154;
const QICUT_OPENFILM_BOTTOM_RESERVE: i32 = 96;
const QICUT_OPENFILM_SCROLL_STEP: i32 = 24;
const QICUT_OPENFILM_WORKER_READY: u32 = 0x8000 + 91;
const QICUT_OPENFILM_PROVIDER_ORIGIN: &str = "https://openfilm.dev";

static QICUT_OPENFILM_CLASS: OnceLock<()> = OnceLock::new();
static QICUT_OPENFILM_HANDLE: OnceLock<Mutex<isize>> = OnceLock::new();
static QICUT_OPENFILM_WINDOWS: OnceLock<Mutex<HashMap<isize, QiCutOpenFilmWindowState>>> =
    OnceLock::new();
static QICUT_OPENFILM_NEXT_OPERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
struct QiCutOpenFilmServiceChoice {
    id: String,
    name: String,
    has_key: bool,
}

#[derive(Clone)]
struct QiCutOpenFilmModelChoice {
    id: String,
    name: String,
}

#[derive(Clone)]
enum QiCutOpenFilmWorkerKind {
    Models { verb: String },
    Form { verb: String, model_id: String },
    Run { operation_id: String },
    Status { operation_id: String },
    Take { operation_id: String },
    Place { operation_id: String },
}

struct QiCutOpenFilmWorkerCompletion {
    kind: QiCutOpenFilmWorkerKind,
    result: Result<Value, String>,
}

type QiCutOpenFilmWorkerSlot = Arc<Mutex<Option<(u64, QiCutOpenFilmWorkerCompletion)>>>;
type QiCutOpenFilmFormRequest = (u64, PathBuf, String, Option<String>, String, Option<String>);

#[derive(Clone, PartialEq, Eq)]
enum QiCutOpenFilmFormRowKind {
    Argument,
    Asset,
}

#[derive(Clone)]
struct QiCutOpenFilmFormRow {
    label_id: u16,
    control_id: u16,
    top: i32,
    height: i32,
    kind: QiCutOpenFilmFormRowKind,
    descriptor: Value,
    asset_indices: Vec<usize>,
}

struct QiCutOpenFilmWindowState {
    owner: isize,
    manifest_path: PathBuf,
    project_id: String,
    services: Vec<QiCutOpenFilmServiceChoice>,
    models: Vec<QiCutOpenFilmModelChoice>,
    verb: String,
    service_id: Option<String>,
    model_id: Option<String>,
    form: Option<Value>,
    assets: Vec<QiCutAsset>,
    rows: Vec<QiCutOpenFilmFormRow>,
    operation_id: Option<String>,
    operation_ready: bool,
    imported: bool,
    placing_after_take: bool,
    placement_completed: bool,
    pending: bool,
    pending_paid_operation: bool,
    active_token: u64,
    next_token: u64,
    worker_slot: QiCutOpenFilmWorkerSlot,
    scroll_offset: i32,
    total_form_height: i32,
    status: String,
}

pub(super) unsafe fn qicut_open(owner: HWND) {
    unsafe {
        if let Some(existing) = QICUT_OPENFILM_HANDLE
            .get_or_init(|| Mutex::new(0))
            .lock()
            .ok()
            .map(|handle| *handle)
            .filter(|handle| !(*handle as HWND).is_null())
        {
            ShowWindow(existing as HWND, SW_SHOW);
            windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(existing as HWND);
            return;
        }
        let (manifest_path, project_id) = match super::qicut_editor::qicut_agent_project_context() {
            Ok(context) => context,
            Err(error) => {
                qicut_openfilm_message(owner, &error, "QiCut OpenFilm");
                return;
            }
        };
        let services = match QiCutServiceStore::for_current_user().and_then(|store| store.list()) {
            Ok(services) => services
                .into_iter()
                .filter(|service| {
                    service
                        .base_url
                        .trim_end_matches('/')
                        .eq_ignore_ascii_case(QICUT_OPENFILM_PROVIDER_ORIGIN)
                })
                .map(qicut_openfilm_service_choice)
                .collect::<Vec<_>>(),
            Err(error) => {
                qicut_openfilm_message(owner, &error.to_string(), "QiCut OpenFilm");
                return;
            }
        };
        if services.is_empty() {
            qicut_openfilm_message(
                owner,
                "Add a QiCut service whose URL is exactly https://openfilm.dev in Window → AI workspace → Manage services, then open this native generation form again.",
                "QiCut OpenFilm",
            );
            return;
        }
        let _ = QICUT_OPENFILM_CLASS.get_or_init(|| {
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(qicut_openfilm_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(std::ptr::null()),
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: QICUT_OPENFILM_CLASS_NAME.as_ptr(),
            };
            RegisterClassW(&class);
        });
        let title = super::qicut_wide("QiCut · OpenFilm Generation");
        let window = CreateWindowExW(
            0,
            QICUT_OPENFILM_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_VSCROLL,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            980,
            840,
            owner,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window.is_null() {
            qicut_openfilm_message(
                owner,
                "Windows could not create the OpenFilm generation window.",
                "QiCut OpenFilm",
            );
            return;
        }
        let state = QiCutOpenFilmWindowState {
            owner: owner as isize,
            manifest_path,
            project_id,
            service_id: services.first().map(|service| service.id.clone()),
            services,
            models: Vec::new(),
            verb: "image".to_owned(),
            model_id: None,
            form: None,
            assets: Vec::new(),
            rows: Vec::new(),
            operation_id: None,
            operation_ready: false,
            imported: false,
            placing_after_take: false,
            placement_completed: false,
            pending: false,
            pending_paid_operation: false,
            active_token: 0,
            next_token: 1,
            worker_slot: Arc::new(Mutex::new(None)),
            scroll_offset: 0,
            total_form_height: 0,
            status: "Choose a media kind and discover the live OpenFilm catalog.".to_owned(),
        };
        QICUT_OPENFILM_WINDOWS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(window as isize, state);
        *QICUT_OPENFILM_HANDLE
            .get_or_init(|| Mutex::new(0))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = window as isize;
        qicut_openfilm_sync_service_combo(window);
        qicut_openfilm_sync_verb_combo(window);
        qicut_openfilm_layout(window);
        qicut_openfilm_refresh_models(window);
    }
}

unsafe extern "system" fn qicut_openfilm_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_openfilm_create_controls(hwnd);
                0
            }
            WM_SIZE => {
                qicut_openfilm_layout(hwnd);
                0
            }
            WM_VSCROLL => {
                qicut_openfilm_scroll(hwnd, wparam);
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam >> 16) as u16 as i16) as i32;
                qicut_openfilm_scroll_by(hwnd, -delta / 120 * 72);
                0
            }
            WM_COMMAND => {
                let control = (wparam & 0xffff) as u16;
                let notification = (wparam >> 16) as u16;
                match (control, notification) {
                    (QICUT_OPENFILM_SERVICE, 1) | (QICUT_OPENFILM_VERB, 1) => {
                        qicut_openfilm_refresh_models(hwnd);
                    }
                    (QICUT_OPENFILM_MODEL, 1) => qicut_openfilm_load_form(hwnd),
                    (QICUT_OPENFILM_DISCOVER, _) => qicut_openfilm_refresh_models(hwnd),
                    (QICUT_OPENFILM_RUN, _) => qicut_openfilm_actions::qicut_openfilm_submit(hwnd),
                    (QICUT_OPENFILM_STATUS, _) => {
                        qicut_openfilm_actions::qicut_openfilm_refresh_status(hwnd)
                    }
                    (QICUT_OPENFILM_TAKE, _) => qicut_openfilm_actions::qicut_openfilm_take(hwnd),
                    (QICUT_OPENFILM_PLACE_NOW, _) => {
                        qicut_openfilm_actions::qicut_openfilm_place_imported(hwnd, "")
                    }
                    (QICUT_OPENFILM_CLOSE, _) => {
                        SendMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    _ => return DefWindowProcW(hwnd, message, wparam, lparam),
                }
                0
            }
            QICUT_OPENFILM_WORKER_READY => {
                qicut_openfilm_apply_worker_completion(hwnd, wparam as u64);
                0
            }
            WM_CLOSE => {
                let pending_paid = qicut_openfilm_paid_operation_pending(hwnd);
                if pending_paid {
                    qicut_openfilm_message(
                        hwnd,
                        "An approved OpenFilm submission is still being recorded. Keep this window open until QiCut returns its durable operation ID.",
                        "QiCut OpenFilm",
                    );
                    0
                } else {
                    DestroyWindow(hwnd);
                    0
                }
            }
            WM_DESTROY => {
                if let Some(mut handle) = QICUT_OPENFILM_HANDLE
                    .get()
                    .and_then(|handle| handle.lock().ok())
                    && *handle == hwnd as isize
                {
                    *handle = 0;
                }
                if let Some(state) = QICUT_OPENFILM_WINDOWS
                    .get()
                    .and_then(|windows| windows.lock().ok())
                    .and_then(|mut windows| windows.remove(&(hwnd as isize)))
                    && state.imported
                {
                    PostMessageW(state.owner as HWND, super::QICUT_WM_REFRESH, 0, 0);
                }
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_openfilm_create_controls(hwnd: HWND) {
    unsafe {
        for (id, label) in [
            (QICUT_OPENFILM_SERVICE, ""),
            (QICUT_OPENFILM_VERB, ""),
            (QICUT_OPENFILM_MODEL, ""),
        ] {
            qicut_openfilm_create_control(
                hwnd,
                "COMBOBOX",
                label,
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | CBS_DROPDOWNLIST as u32
                    | CBS_HASSTRINGS as u32,
                id,
                false,
            );
        }
        for (id, label) in [
            (QICUT_OPENFILM_DISCOVER, "Discover models"),
            (QICUT_OPENFILM_RUN, "Generate · may cost credits"),
            (QICUT_OPENFILM_STATUS, "Check status"),
            (QICUT_OPENFILM_TAKE, "Import completed result"),
            (QICUT_OPENFILM_CLOSE, "Close"),
            (QICUT_OPENFILM_PLACE_NOW, "Place outputs at playhead"),
        ] {
            qicut_openfilm_create_control(
                hwnd,
                "BUTTON",
                label,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                id,
                false,
            );
        }
        qicut_openfilm_create_control(
            hwnd,
            "BUTTON",
            "Place imported outputs at the current playhead",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            QICUT_OPENFILM_PLACE_AFTER_TAKE,
            false,
        );
        for (id, label) in [
            (5612, "Service"),
            (5613, "Verb"),
            (5614, "Live model"),
            (
                QICUT_OPENFILM_OPERATION_ID_LABEL,
                "Operation ID · paste one to recover",
            ),
            (
                QICUT_OPENFILM_INFO,
                "The selected model's live request form will appear below.",
            ),
            (QICUT_OPENFILM_STATUS_TEXT, ""),
        ] {
            qicut_openfilm_create_control(hwnd, "STATIC", label, WS_CHILD | WS_VISIBLE, id, false);
        }
        qicut_openfilm_create_control(
            hwnd,
            "EDIT",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            QICUT_OPENFILM_OPERATION_ID,
            true,
        );
        EnableControl(GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_RUN)), 0);
        EnableControl(GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_STATUS)), 0);
        EnableControl(GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_TAKE)), 0);
    }
}

unsafe fn qicut_openfilm_create_control(
    parent: HWND,
    class_name: &str,
    label: &str,
    style: u32,
    id: u16,
    client_edge: bool,
) -> HWND {
    let class_name = super::qicut_wide(class_name);
    let label = super::qicut_wide(label);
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

fn qicut_openfilm_service_choice(service: QiCutServiceSummary) -> QiCutOpenFilmServiceChoice {
    QiCutOpenFilmServiceChoice {
        id: service.id,
        name: service.name,
        has_key: service.has_key,
    }
}

unsafe fn qicut_openfilm_sync_service_combo(hwnd: HWND) {
    unsafe {
        let Ok(mut windows) = QICUT_OPENFILM_WINDOWS.get_or_init(Default::default).lock() else {
            return;
        };
        let Some(state) = windows.get_mut(&(hwnd as isize)) else {
            return;
        };
        let combo = GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_SERVICE));
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        let mut selected = 0;
        for (index, service) in state.services.iter().enumerate() {
            if state.service_id.as_deref() == Some(service.id.as_str()) {
                selected = index;
            }
            let key_state = if service.has_key {
                "key saved"
            } else {
                "no key"
            };
            let label = super::qicut_wide(&format!("{} · {}", service.name, key_state));
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        SendMessageW(combo, CB_SETCURSEL, selected, 0);
    }
}

unsafe fn qicut_openfilm_sync_verb_combo(hwnd: HWND) {
    const QICUT_VERBS: &[&str] = &[
        "tts",
        "voice",
        "sfx",
        "music",
        "asr",
        "image-search",
        "image",
        "video",
    ];
    unsafe {
        let combo = GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_VERB));
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        for verb in QICUT_VERBS {
            let label = super::qicut_wide(verb);
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        let selected = QICUT_OPENFILM_WINDOWS
            .get_or_init(Default::default)
            .lock()
            .ok()
            .and_then(|windows| {
                windows
                    .get(&(hwnd as isize))
                    .map(|state| state.verb.clone())
            })
            .and_then(|verb| QICUT_VERBS.iter().position(|candidate| *candidate == verb))
            .unwrap_or(6);
        SendMessageW(combo, CB_SETCURSEL, selected, 0);
    }
}

unsafe fn qicut_openfilm_layout(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (width, height) = (client.right.max(0), client.bottom.max(0));
    let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
    else {
        return;
    };
    let Some(state) = windows.get_mut(&(hwnd as isize)) else {
        return;
    };
    let form_viewport = (height - QICUT_OPENFILM_FORM_TOP - QICUT_OPENFILM_BOTTOM_RESERVE).max(80);
    let max_scroll = (state.total_form_height - form_viewport).max(0);
    state.scroll_offset = state.scroll_offset.clamp(0, max_scroll);
    unsafe {
        let _ = SetScrollRange(
            hwnd,
            SB_VERT,
            0,
            (max_scroll + QICUT_OPENFILM_SCROLL_STEP - 1) / QICUT_OPENFILM_SCROLL_STEP,
            1,
        );
        SetScrollPos(
            hwnd,
            SB_VERT,
            state.scroll_offset / QICUT_OPENFILM_SCROLL_STEP,
            1,
        );
        for (id, x, y, w, h) in [
            (5612, 14, 18, 72, 24),
            (QICUT_OPENFILM_SERVICE, 86, 14, (width - 280).max(220), 28),
            (QICUT_OPENFILM_DISCOVER, (width - 178).max(12), 14, 156, 30),
            (5613, 14, 57, 54, 24),
            (QICUT_OPENFILM_VERB, 70, 53, 160, 28),
            (5614, 252, 57, 74, 24),
            (QICUT_OPENFILM_MODEL, 330, 53, (width - 346).max(260), 28),
            (QICUT_OPENFILM_OPERATION_ID_LABEL, 14, 91, 258, 22),
            (QICUT_OPENFILM_OPERATION_ID, 276, 88, width - 290, 28),
            (QICUT_OPENFILM_INFO, 14, 122, width - 28, 24),
            (QICUT_OPENFILM_STATUS_TEXT, 14, height - 83, width - 28, 32),
            (QICUT_OPENFILM_RUN, 14, height - 44, 150, 30),
            (QICUT_OPENFILM_STATUS, 172, height - 44, 110, 30),
            (QICUT_OPENFILM_TAKE, 290, height - 44, 150, 30),
            (QICUT_OPENFILM_PLACE_AFTER_TAKE, 448, height - 44, 190, 30),
            (QICUT_OPENFILM_PLACE_NOW, 646, height - 44, 170, 30),
            (
                QICUT_OPENFILM_CLOSE,
                (width - 86).max(14),
                height - 44,
                72,
                30,
            ),
        ] {
            MoveWindow(GetDlgItem(hwnd, i32::from(id)), x, y, w.max(1), h.max(1), 1);
        }
        for row in &state.rows {
            let y = QICUT_OPENFILM_FORM_TOP + row.top - state.scroll_offset;
            let visible = y + row.height >= QICUT_OPENFILM_FORM_TOP
                && y < height - QICUT_OPENFILM_BOTTOM_RESERVE;
            let control_y = y + 39;
            let control_height = row.height - 42;
            for (id, x, top, h) in [
                (row.label_id, 16, y, 36),
                (row.control_id, 16, control_y, control_height.max(24)),
            ] {
                let control = GetDlgItem(hwnd, i32::from(id));
                MoveWindow(control, x, top, width - 32, h, 1);
                ShowWindow(control, if visible { SW_SHOW } else { SW_HIDE });
            }
            EnableControl(
                GetDlgItem(hwnd, i32::from(row.control_id)),
                if state.pending { 0 } else { 1 },
            );
        }
        for control_id in [
            QICUT_OPENFILM_SERVICE,
            QICUT_OPENFILM_VERB,
            QICUT_OPENFILM_MODEL,
            QICUT_OPENFILM_DISCOVER,
            QICUT_OPENFILM_OPERATION_ID,
            QICUT_OPENFILM_PLACE_AFTER_TAKE,
        ] {
            EnableControl(
                GetDlgItem(hwnd, i32::from(control_id)),
                if state.pending { 0 } else { 1 },
            );
        }
        EnableControl(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_RUN)),
            if !state.pending
                && state.form.is_some()
                && qicut_openfilm_selected_service_has_key(state)
            {
                1
            } else {
                0
            },
        );
        EnableControl(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_STATUS)),
            if !state.pending { 1 } else { 0 },
        );
        EnableControl(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_TAKE)),
            if !state.pending
                && state.operation_id.is_some()
                && state.operation_ready
                && !state.imported
            {
                1
            } else {
                0
            },
        );
        EnableControl(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_PLACE_NOW)),
            if !state.pending
                && state.imported
                && !state.placing_after_take
                && !state.placement_completed
            {
                1
            } else {
                0
            },
        );
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_STATUS_TEXT)),
            super::qicut_wide(&state.status).as_ptr(),
        );
    }
}

fn qicut_openfilm_selected_service_has_key(state: &QiCutOpenFilmWindowState) -> bool {
    state.service_id.as_deref().is_some_and(|id| {
        state
            .services
            .iter()
            .any(|service| service.id == id && service.has_key)
    })
}

unsafe fn qicut_openfilm_scroll(hwnd: HWND, wparam: WPARAM) {
    let command = (wparam & 0xffff) as u16;
    let thumb = ((wparam >> 16) & 0xffff) as i32;
    let mut windows = match QICUT_OPENFILM_WINDOWS.get_or_init(Default::default).lock() {
        Ok(windows) => windows,
        Err(_) => return,
    };
    let Some(state) = windows.get_mut(&(hwnd as isize)) else {
        return;
    };
    let step = match i32::from(command) {
        SB_LINEUP => -QICUT_OPENFILM_SCROLL_STEP,
        SB_LINEDOWN => QICUT_OPENFILM_SCROLL_STEP,
        SB_PAGEUP => -240,
        SB_PAGEDOWN => 240,
        value if value == SB_THUMBPOSITION || value == SB_THUMBTRACK => {
            state.scroll_offset = thumb * QICUT_OPENFILM_SCROLL_STEP;
            0
        }
        _ => return,
    };
    state.scroll_offset = (state.scroll_offset + step).max(0);
    drop(windows);
    unsafe { qicut_openfilm_layout(hwnd) };
}

unsafe fn qicut_openfilm_scroll_by(hwnd: HWND, delta: i32) {
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.scroll_offset = (state.scroll_offset + delta).max(0);
    }
    unsafe { qicut_openfilm_layout(hwnd) };
}

unsafe fn qicut_openfilm_refresh_models(hwnd: HWND) {
    let Some((token, manifest, project_id, service_id, verb)) =
        (unsafe { qicut_openfilm_begin_request(hwnd, false) })
    else {
        return;
    };
    let Some(service_id) = service_id else {
        unsafe { qicut_openfilm_set_status(hwnd, "Choose a configured OpenFilm service first.") };
        return;
    };
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.models.clear();
        state.model_id = None;
        state.form = None;
    }
    unsafe {
        qicut_openfilm_sync_model_combo(hwnd);
        qicut_openfilm_form::qicut_openfilm_rebuild_form(hwnd);
    }
    let arguments = json!({"project_id": project_id, "service_id": service_id});
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            manifest,
            "media.openfilm_models",
            arguments,
            QiCutOpenFilmWorkerKind::Models { verb },
        );
    }
}

unsafe fn qicut_openfilm_load_form(hwnd: HWND) {
    let Some((token, manifest, project_id, service_id, verb, model_id)) =
        (unsafe { qicut_openfilm_begin_form_request(hwnd) })
    else {
        return;
    };
    let Some(service_id) = service_id else {
        unsafe { qicut_openfilm_set_status(hwnd, "Choose a configured OpenFilm service first.") };
        return;
    };
    let Some(model_id) = model_id else {
        unsafe {
            qicut_openfilm_set_status(hwnd, "Discover the live model list and choose a model.")
        };
        return;
    };
    let arguments = json!({
        "project_id": project_id,
        "service_id": service_id,
        "verb": verb,
        "model_id": model_id
    });
    unsafe {
        qicut_openfilm_spawn_tool(
            hwnd,
            token,
            manifest,
            "media.openfilm_model_form",
            arguments,
            QiCutOpenFilmWorkerKind::Form { verb, model_id },
        );
    }
}

unsafe fn qicut_openfilm_begin_request(
    hwnd: HWND,
    paid_operation: bool,
) -> Option<(u64, PathBuf, String, Option<String>, String)> {
    let service_index = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_SERVICE)),
            CB_GETCURSEL,
            0,
            0,
        ) as usize
    };
    let verb_index = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_VERB)),
            CB_GETCURSEL,
            0,
            0,
        ) as usize
    };
    let mut windows = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()?;
    let state = windows.get_mut(&(hwnd as isize))?;
    if state.pending {
        state.status = "QiCut is waiting for the current OpenFilm request.".to_owned();
        drop(windows);
        unsafe { qicut_openfilm_layout(hwnd) };
        return None;
    }
    let service_id = state
        .services
        .get(service_index)
        .map(|service| service.id.clone());
    let verb = [
        "tts",
        "voice",
        "sfx",
        "music",
        "asr",
        "image-search",
        "image",
        "video",
    ]
    .get(verb_index)
    .copied()
    .unwrap_or("image")
    .to_owned();
    if service_id.is_none() {
        state.status = "Choose a configured OpenFilm service first.".to_owned();
        drop(windows);
        unsafe { qicut_openfilm_layout(hwnd) };
        return None;
    }
    state.service_id = service_id.clone();
    state.verb = verb.clone();
    state.pending = true;
    state.pending_paid_operation = paid_operation;
    state.next_token = state.next_token.saturating_add(1);
    state.active_token = state.next_token;
    state.status = "Contacting the fixed OpenFilm service…".to_owned();
    let result = (
        state.active_token,
        state.manifest_path.clone(),
        state.project_id.clone(),
        service_id,
        verb,
    );
    drop(windows);
    unsafe { qicut_openfilm_layout(hwnd) };
    Some(result)
}

unsafe fn qicut_openfilm_begin_form_request(hwnd: HWND) -> Option<QiCutOpenFilmFormRequest> {
    let index = usize::try_from(unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_MODEL)),
            CB_GETCURSEL,
            0,
            0,
        )
    })
    .ok()?;
    let model_id = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()?
        .get(&(hwnd as isize))?
        .models
        .get(index)?
        .id
        .clone();
    let (token, manifest, project_id, service_id, verb) =
        unsafe { qicut_openfilm_begin_request(hwnd, false) }?;
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.model_id = Some(model_id.clone());
        state.form = None;
    }
    unsafe { qicut_openfilm_form::qicut_openfilm_rebuild_form(hwnd) };
    Some((
        token,
        manifest,
        project_id,
        service_id,
        verb,
        Some(model_id),
    ))
}

unsafe fn qicut_openfilm_spawn_tool(
    hwnd: HWND,
    token: u64,
    manifest_path: PathBuf,
    tool_name: &'static str,
    arguments: Value,
    kind: QiCutOpenFilmWorkerKind,
) {
    let slot = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| Arc::clone(&state.worker_slot))
        });
    let Some(slot) = slot else {
        return;
    };
    let hwnd_value = hwnd as isize;
    thread::spawn(move || {
        let result = super::qicut_agent_workspace::qicut_openfilm_tool_call(
            &manifest_path,
            tool_name,
            &arguments,
        );
        if let Ok(mut slot) = slot.lock() {
            *slot = Some((token, QiCutOpenFilmWorkerCompletion { kind, result }));
        }
        unsafe {
            PostMessageW(
                hwnd_value as HWND,
                QICUT_OPENFILM_WORKER_READY,
                token as WPARAM,
                0,
            );
        }
    });
}

unsafe fn qicut_openfilm_apply_worker_completion(hwnd: HWND, token: u64) {
    let completion = {
        let Some(mut windows) = QICUT_OPENFILM_WINDOWS
            .get_or_init(Default::default)
            .lock()
            .ok()
        else {
            return;
        };
        let Some(state) = windows.get_mut(&(hwnd as isize)) else {
            return;
        };
        if state.active_token != token {
            return;
        }
        let Some((result_token, completion)) = state
            .worker_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
        else {
            return;
        };
        if result_token != token {
            return;
        }
        state.pending = false;
        state.pending_paid_operation = false;
        Some(completion)
    };
    let Some(completion) = completion else {
        return;
    };
    match completion.result {
        Err(error) => {
            if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                .get_or_init(Default::default)
                .lock()
                .ok()
                && let Some(state) = windows.get_mut(&(hwnd as isize))
            {
                if matches!(completion.kind, QiCutOpenFilmWorkerKind::Place { .. }) {
                    state.placing_after_take = false;
                }
                state.status = format!("OpenFilm request failed: {error}");
            }
        }
        Ok(data) => match completion.kind {
            QiCutOpenFilmWorkerKind::Models { verb } => {
                let catalog_kind = if verb == "voice" { "tts" } else { &verb };
                let models = data
                    .get("models")
                    .and_then(|models| models.get(catalog_kind))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|model| {
                        let id = model.get("id")?.as_str()?;
                        if id.is_empty() || id.len() > 512 {
                            return None;
                        }
                        Some(QiCutOpenFilmModelChoice {
                            id: id.to_owned(),
                            name: model
                                .get("name")
                                .and_then(Value::as_str)
                                .filter(|name| !name.is_empty() && name.len() <= 256)
                                .unwrap_or(id)
                                .to_owned(),
                        })
                    })
                    .collect::<Vec<_>>();
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.models = models;
                    state.model_id = state.models.first().map(|model| model.id.clone());
                    state.form = None;
                    state.status = if state.models.is_empty() {
                        format!(
                            "OpenFilm currently offers no `{catalog_kind}` models for this service."
                        )
                    } else {
                        format!(
                            "Loaded {} live `{catalog_kind}` model(s). Select a model to inspect its request form.",
                            state.models.len()
                        )
                    };
                }
                unsafe { qicut_openfilm_sync_model_combo(hwnd) };
                unsafe { qicut_openfilm_form::qicut_openfilm_rebuild_form(hwnd) };
                unsafe { qicut_openfilm_layout(hwnd) };
                if qicut_openfilm_has_models(hwnd) {
                    unsafe { qicut_openfilm_load_form(hwnd) };
                }
            }
            QiCutOpenFilmWorkerKind::Form { verb, model_id } => {
                let form = data.get("form").cloned().filter(Value::is_object);
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.verb = verb.clone();
                    state.model_id = Some(model_id.clone());
                    state.form = form.clone();
                    state.status = if form.is_some() {
                        format!("Live form loaded for {verb} · {model_id}.")
                    } else {
                        "OpenFilm returned an invalid model form.".to_owned()
                    };
                }
                unsafe { qicut_openfilm_form::qicut_openfilm_rebuild_form(hwnd) };
            }
            QiCutOpenFilmWorkerKind::Run { operation_id } => {
                let status = data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("submitted");
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.operation_id = Some(operation_id.clone());
                    state.operation_ready = status.eq_ignore_ascii_case("completed");
                    state.imported = false;
                    state.placement_completed = false;
                    state.status = format!(
                        "OpenFilm run {status}. Operation ID: {operation_id}. Use Check status to recover this exact run."
                    );
                }
                unsafe {
                    SetWindowTextW(
                        GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_OPERATION_ID)),
                        super::qicut_wide(&operation_id).as_ptr(),
                    )
                };
                unsafe { qicut_openfilm_layout(hwnd) };
            }
            QiCutOpenFilmWorkerKind::Status { operation_id } => {
                let status = data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let ready = status.eq_ignore_ascii_case("completed");
                let imported = status.eq_ignore_ascii_case("imported");
                let placed = data
                    .get("timeline_placement_completed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.operation_id = Some(operation_id.clone());
                    state.operation_ready = ready;
                    state.imported = imported;
                    state.placement_completed = placed;
                    state.status = if ready {
                        format!(
                            "OpenFilm run completed. Import the outputs for operation {operation_id}."
                        )
                    } else {
                        format!(
                            "OpenFilm run status: {status}. Check status again later; the same operation ID will be reused."
                        )
                    };
                }
                unsafe {
                    SetWindowTextW(
                        GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_OPERATION_ID)),
                        super::qicut_wide(&operation_id).as_ptr(),
                    )
                };
                unsafe { qicut_openfilm_layout(hwnd) };
            }
            QiCutOpenFilmWorkerKind::Take { operation_id } => {
                let summary = qicut_openfilm_output_summary(&data);
                let place_after_take = unsafe {
                    SendMessageW(
                        GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_PLACE_AFTER_TAKE)),
                        BM_GETCHECK,
                        0,
                        0,
                    ) == 1
                };
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.operation_id = Some(operation_id.clone());
                    state.operation_ready = true;
                    state.imported = true;
                    state.placing_after_take = place_after_take;
                    state.placement_completed = false;
                    state.status =
                        format!("Imported OpenFilm result(s) for {operation_id}: {summary}");
                }
                if place_after_take {
                    unsafe {
                        qicut_openfilm_actions::qicut_openfilm_place_imported(hwnd, &operation_id)
                    };
                } else {
                    unsafe { qicut_openfilm_notify_owner(hwnd) };
                    unsafe { qicut_openfilm_layout(hwnd) };
                }
            }
            QiCutOpenFilmWorkerKind::Place { operation_id } => {
                let status = data
                    .get("timeline_placement_completed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.placing_after_take = false;
                    state.placement_completed = status;
                    state.status = if status {
                        format!("Imported outputs were placed on the timeline for {operation_id}.")
                    } else {
                        format!(
                            "Outputs were imported. Timeline placement is still pending for {operation_id}; retry Place after refreshing status."
                        )
                    };
                }
                unsafe { qicut_openfilm_notify_owner(hwnd) };
                unsafe { qicut_openfilm_layout(hwnd) };
            }
        },
    }
    unsafe { qicut_openfilm_layout(hwnd) };
}

fn qicut_openfilm_output_summary(data: &Value) -> String {
    let outputs = data.get("outputs").and_then(Value::as_array);
    let Some(outputs) = outputs else {
        return "no output details were returned".to_owned();
    };
    if outputs.is_empty() {
        return "completed with no files".to_owned();
    }
    outputs
        .iter()
        .take(8)
        .filter_map(|output| {
            output
                .get("asset_id")
                .and_then(Value::as_str)
                .or_else(|| output.get("path").and_then(Value::as_str))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

unsafe fn qicut_openfilm_sync_model_combo(hwnd: HWND) {
    let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
    else {
        return;
    };
    let Some(state) = windows.get_mut(&(hwnd as isize)) else {
        return;
    };
    unsafe {
        let combo = GetDlgItem(hwnd, i32::from(QICUT_OPENFILM_MODEL));
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        for model in &state.models {
            let label = super::qicut_wide(&format!("{} · {}", model.name, model.id));
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
        if !state.models.is_empty() {
            let selected = state
                .model_id
                .as_deref()
                .and_then(|model_id| state.models.iter().position(|model| model.id == model_id))
                .unwrap_or(0);
            state.model_id = state.models.get(selected).map(|model| model.id.clone());
            SendMessageW(combo, CB_SETCURSEL, selected, 0);
        }
    }
}

fn qicut_openfilm_paid_operation_pending(hwnd: HWND) -> bool {
    QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.pending_paid_operation)
        })
        .unwrap_or(false)
}

fn qicut_openfilm_has_models(hwnd: HWND) -> bool {
    QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| !state.models.is_empty())
        })
        .unwrap_or(false)
}

unsafe fn qicut_openfilm_set_status(hwnd: HWND, status: &str) {
    if let Some(mut windows) = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.status = status.to_owned();
    }
    unsafe { qicut_openfilm_layout(hwnd) };
}

unsafe fn qicut_openfilm_confirmation(hwnd: HWND, message: &str) -> i32 {
    unsafe {
        MessageBoxW(
            hwnd,
            super::qicut_wide(message).as_ptr(),
            super::qicut_wide("QiCut · OpenFilm cost approval").as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    }
}

unsafe fn qicut_openfilm_message(hwnd: HWND, message: &str, title: &str) {
    unsafe {
        MessageBoxW(
            hwnd,
            super::qicut_wide(message).as_ptr(),
            super::qicut_wide(title).as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe fn qicut_openfilm_notify_owner(hwnd: HWND) {
    let owner = QICUT_OPENFILM_WINDOWS
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.owner as HWND)
        });
    if let Some(owner) = owner.filter(|owner| !owner.is_null()) {
        unsafe { PostMessageW(owner, super::QICUT_WM_REFRESH, 0, 0) };
    }
}

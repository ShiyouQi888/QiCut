//! QiCut's native AI workspace window and the human approval surface for MCP edits.

#[path = "QiCutAgentACP.rs"]
mod qicut_agent_acp;
#[path = "QiCutAgentAttachments.rs"]
mod qicut_agent_attachments;
#[path = "QiCutAgentRuntime.rs"]
mod qicut_agent_runtime;
#[path = "QiCutAgentSessionStore.rs"]
mod qicut_agent_session_store;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    System::{
        DataExchange::IsClipboardFormatAvailable,
        Ole::{CF_DIB, CF_DIBV5},
    },
    UI::{
        Controls::{EM_SCROLLCARET, EM_SETSEL},
        Input::KeyboardAndMouse::EnableWindow,
        Shell::{DefSubclassProc, SUBCLASSPROC, SetWindowSubclass},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBS_AUTOHSCROLL,
            CBS_DROPDOWN, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CW_USEDEFAULT, CreateWindowExW,
            DefWindowProcW, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, ES_WANTRETURN,
            GetClientRect, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, IDYES,
            LoadCursorW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW,
            MoveWindow, PostMessageW, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DROPFILES,
            WM_PASTE, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::qicut_editor;

pub(super) struct QiCutCanvasProviderService {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) has_key: bool,
}

pub(super) fn qicut_canvas_provider_services() -> Result<Vec<QiCutCanvasProviderService>, String> {
    qicut_agent_runtime::qicut_agent_services().map(|services| {
        services
            .into_iter()
            .map(|service| QiCutCanvasProviderService {
                id: service.id,
                name: service.name,
                has_key: service.has_key,
            })
            .collect()
    })
}

pub(super) fn qicut_canvas_generation_call(
    manifest_path: &Path,
    tool_name: &str,
    arguments: &Value,
) -> Result<(), String> {
    qicut_agent_runtime::qicut_agent_run_canvas_tool(manifest_path, tool_name, arguments)
}

pub(super) fn qicut_openfilm_tool_call(
    manifest_path: &Path,
    tool_name: &str,
    arguments: &Value,
) -> Result<Value, String> {
    qicut_agent_runtime::qicut_agent_run_openfilm_tool(manifest_path, tool_name, arguments)
}

#[derive(Clone)]
pub(super) struct QiCutCaptionTranslationService {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) has_key: bool,
}

pub(super) fn qicut_caption_translation_services()
-> Result<Vec<QiCutCaptionTranslationService>, String> {
    Ok(qicut_agent_runtime::qicut_agent_services()?
        .into_iter()
        .filter(|service| !service.id.starts_with("qicut-acp:"))
        .map(|service| QiCutCaptionTranslationService {
            id: service.id,
            name: service.name,
            has_key: service.has_key,
        })
        .collect())
}

pub(super) fn qicut_caption_translation_call(
    manifest_path: &Path,
    tool_name: &str,
    arguments: &Value,
) -> Result<Value, String> {
    qicut_agent_runtime::qicut_agent_run_caption_translation_tool(
        manifest_path,
        tool_name,
        arguments,
    )
}

const QICUT_AGENT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 65, 103, 101, 110, 116, 87, 111, 114, 107, 115, 112, 97, 99, 101, 0,
];
const QICUT_AGENT_CONTROL_SERVICE: u16 = 5201;
const QICUT_AGENT_CONTROL_MODEL: u16 = 5202;
const QICUT_AGENT_CONTROL_TRANSCRIPT: u16 = 5203;
const QICUT_AGENT_CONTROL_PROMPT: u16 = 5204;
const QICUT_AGENT_CONTROL_SEND: u16 = 5205;
const QICUT_AGENT_CONTROL_CLEAR: u16 = 5206;
const QICUT_AGENT_CONTROL_SESSION: u16 = 5207;
const QICUT_AGENT_CONTROL_NEW_SESSION: u16 = 5208;
const QICUT_AGENT_CONTROL_DELETE_SESSION: u16 = 5209;
const QICUT_AGENT_CONTROL_CANCEL: u16 = 5210;
const QICUT_AGENT_CONTROL_RUN_LOG: u16 = 5211;
const QICUT_AGENT_CONTROL_MANAGE_SERVICES: u16 = 5212;
const QICUT_AGENT_CONTROL_ATTACH_FILES: u16 = 5213;
const QICUT_AGENT_CONTROL_CLEAR_ATTACHMENTS: u16 = 5214;
const QICUT_AGENT_CONTROL_ATTACHMENT_STATUS: u16 = 5215;
const QICUT_AGENT_CONTROL_PASTE_IMAGE: u16 = 5216;
const QICUT_AGENT_CONTROL_DISCOVER_MODELS: u16 = 5217;
const QICUT_AGENT_PROMPT_SUBCLASS_ID: usize = 1;
const QICUT_AGENT_CBN_SELCHANGE: u16 = 1;
const QICUT_AGENT_WM_APPROVAL: u32 = 0x8000 + 62;
const QICUT_AGENT_WM_COMPLETE: u32 = 0x8000 + 63;
const QICUT_AGENT_WM_STREAM: u32 = 0x8000 + 64;
const QICUT_AGENT_WM_ATTACHMENT_READY: u32 = 0x8000 + 65;
const QICUT_AGENT_WM_MODELS_READY: u32 = 0x8000 + 66;
const QICUT_AGENT_TRANSCRIPT_LIMIT: usize = 120_000;
const QICUT_AGENT_APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);
const QICUT_AGENT_MAX_DRAFT_IMAGES: usize = 20;
const QICUT_AGENT_MAX_DRAFT_TEXT_DOCUMENTS: usize = 12;
const QICUT_AGENT_MAX_DRAFT_TEXT_BYTES: usize = 1 << 20;
const QICUT_AGENT_MAX_ATTACHMENT_PATHS: usize = 32;
const QICUT_AGENT_MAX_DRAFT_IMAGE_CONTEXT_BYTES: usize = 8 << 20;
const QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_BYTES: usize = 64 << 20;
const QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_PIXELS: u64 = 200_000_000;

static QICUT_AGENT_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static QICUT_AGENT_WINDOWS: OnceLock<Mutex<HashMap<isize, QiCutAgentWindowState>>> =
    OnceLock::new();
static QICUT_AGENT_WINDOW_HANDLE: OnceLock<Mutex<isize>> = OnceLock::new();
static QICUT_AGENT_NEXT_ATTACHMENT_TOKEN: AtomicU64 = AtomicU64::new(1);

struct QiCutAgentPreparedAttachments {
    images: Vec<qicut_agent_runtime::QiCutAgentImageAttachment>,
    documents: Vec<qicut_agent_runtime::QiCutAgentTextAttachment>,
}

type QiCutAgentAttachmentResult = Result<QiCutAgentPreparedAttachments, String>;
type QiCutAgentAttachmentResultSlot = Arc<Mutex<Vec<(u64, QiCutAgentAttachmentResult)>>>;
type QiCutAgentModelDiscoveryResult = (String, Result<(Vec<String>, bool), String>);
type QiCutAgentModelDiscoveryResultSlot = Arc<Mutex<Option<QiCutAgentModelDiscoveryResult>>>;

struct QiCutAgentApproval {
    tool_name: String,
    arguments: Value,
    response: SyncSender<bool>,
}

struct QiCutAgentWindowState {
    services: Vec<qicut_agent_runtime::QiCutAgentService>,
    manifest_path: Option<PathBuf>,
    project_id: Option<String>,
    session_store: Option<qicut_agent_session_store::QiCutAgentSessionStore>,
    sessions: Vec<qicut_agent_session_store::QiCutAgentSession>,
    active_session_id: Option<String>,
    session_title: String,
    agent_sessions: Vec<qicut_agent_session_store::QiCutAgentExternalSession>,
    messages: Vec<Value>,
    transcript: String,
    pending: bool,
    pending_prompt: Option<String>,
    pending_run: Option<Arc<Mutex<qicut_agent_session_store::QiCutAgentRunRecord>>>,
    attachments: Vec<qicut_agent_runtime::QiCutAgentImageAttachment>,
    text_attachments: Vec<qicut_agent_runtime::QiCutAgentTextAttachment>,
    pending_attachment_token: Option<u64>,
    attachment_results: QiCutAgentAttachmentResultSlot,
    pending_model_service_id: Option<String>,
    model_results: QiCutAgentModelDiscoveryResultSlot,
    streaming_text_started: bool,
    stream_chunks: Arc<Mutex<Vec<String>>>,
    shared_result: Arc<Mutex<Option<Result<qicut_agent_runtime::QiCutAgentTurn, String>>>>,
    approval: Arc<Mutex<Option<QiCutAgentApproval>>>,
    cancelled: Arc<AtomicBool>,
    mcp_process_slot: qicut_agent_runtime::QiCutAgentMcpProcessSlot,
}

struct QiCutAgentProjectSessions {
    store: qicut_agent_session_store::QiCutAgentSessionStore,
    sessions: Vec<qicut_agent_session_store::QiCutAgentSession>,
    active_session_id: String,
    title: String,
    agent_sessions: Vec<qicut_agent_session_store::QiCutAgentExternalSession>,
    messages: Vec<Value>,
}

pub(super) unsafe fn qicut_open(hwnd: HWND) {
    unsafe {
        if let Some(existing) = QICUT_AGENT_WINDOW_HANDLE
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

        let _ = QICUT_AGENT_CLASS_REGISTERED.get_or_init(|| {
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(qicut_agent_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(std::ptr::null()),
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: QICUT_AGENT_CLASS_NAME.as_ptr(),
            };
            RegisterClassW(&class);
        });
        let instance = GetModuleHandleW(std::ptr::null());
        let title = qicut_wide("QiCut AI Workspace");
        let window = CreateWindowExW(
            0,
            QICUT_AGENT_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            820,
            700,
            hwnd,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            let message = qicut_wide("QiCut could not create the native AI workspace window.");
            let heading = qicut_wide("QiCut AI Workspace");
            MessageBoxW(hwnd, message.as_ptr(), heading.as_ptr(), MB_ICONWARNING);
            return;
        }
        *QICUT_AGENT_WINDOW_HANDLE
            .get_or_init(|| Mutex::new(0))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = window as isize;
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
    }
}

unsafe extern "system" fn qicut_agent_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_agent_initialize_window(hwnd);
                0
            }
            WM_SIZE => {
                qicut_agent_layout(hwnd);
                0
            }
            WM_COMMAND => {
                let command = (wparam & 0xffff) as u16;
                let notification = (wparam >> 16) as u16;
                if notification == 0 && command == QICUT_AGENT_CONTROL_SEND {
                    qicut_agent_send(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_ATTACH_FILES {
                    qicut_agent_attach_files(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_PASTE_IMAGE {
                    qicut_agent_attach_clipboard_image(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_CLEAR_ATTACHMENTS {
                    qicut_agent_clear_attachments(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_CLEAR {
                    qicut_agent_clear(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_RUN_LOG {
                    qicut_agent_show_run_log(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_MANAGE_SERVICES {
                    super::qicut_service_settings::qicut_open(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_DISCOVER_MODELS {
                    qicut_agent_discover_models(hwnd);
                    return 0;
                }
                if notification == QICUT_AGENT_CBN_SELCHANGE
                    && command == QICUT_AGENT_CONTROL_SESSION
                {
                    qicut_agent_select_session(hwnd);
                    return 0;
                }
                if notification == QICUT_AGENT_CBN_SELCHANGE
                    && command == QICUT_AGENT_CONTROL_SERVICE
                {
                    qicut_agent_service_changed(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_NEW_SESSION {
                    qicut_agent_new_session(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_DELETE_SESSION {
                    qicut_agent_delete_session(hwnd);
                    return 0;
                }
                if notification == 0 && command == QICUT_AGENT_CONTROL_CANCEL {
                    qicut_agent_cancel(hwnd);
                    EnableWindow(GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CANCEL)), 0);
                    qicut_agent_append_message(hwnd, "QiCut AI cancellation requested.");
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            QICUT_AGENT_WM_APPROVAL => {
                qicut_agent_confirm_operation(hwnd);
                0
            }
            QICUT_AGENT_WM_COMPLETE => {
                qicut_agent_complete_turn(hwnd);
                0
            }
            QICUT_AGENT_WM_STREAM => {
                qicut_agent_flush_stream(hwnd);
                0
            }
            QICUT_AGENT_WM_ATTACHMENT_READY => {
                qicut_agent_complete_attachment(hwnd);
                0
            }
            QICUT_AGENT_WM_MODELS_READY => {
                qicut_agent_complete_model_discovery(hwnd);
                0
            }
            WM_DROPFILES => {
                let paths = qicut_agent_attachments::qicut_agent_take_dropped_files(
                    wparam as windows_sys::Win32::UI::Shell::HDROP,
                );
                qicut_agent_queue_attachment_paths(hwnd, paths);
                0
            }
            super::qicut_service_settings::QICUT_PROVIDER_REFRESH_MESSAGE => {
                qicut_agent_refresh_services(hwnd);
                0
            }
            WM_CLOSE => {
                qicut_agent_cancel(hwnd);
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_DESTROY => {
                qicut_agent_cancel(hwnd);
                if let Some(mut handle) = QICUT_AGENT_WINDOW_HANDLE
                    .get()
                    .and_then(|handle| handle.lock().ok())
                    && *handle == hwnd as isize
                {
                    *handle = 0;
                }
                if let Some(mut windows) = QICUT_AGENT_WINDOWS
                    .get()
                    .and_then(|windows| windows.lock().ok())
                {
                    windows.remove(&(hwnd as isize));
                }
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

unsafe extern "system" fn qicut_agent_prompt_subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    owner_data: usize,
) -> LRESULT {
    if message == WM_PASTE {
        let has_image = unsafe { IsClipboardFormatAvailable(u32::from(CF_DIBV5)) } != 0
            || unsafe { IsClipboardFormatAvailable(u32::from(CF_DIB)) } != 0;
        if has_image {
            unsafe { qicut_agent_attach_clipboard_image(owner_data as HWND) };
            return 0;
        }
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

unsafe fn qicut_agent_initialize_window(hwnd: HWND) {
    let (services, service_error) = match qicut_agent_runtime::qicut_agent_services() {
        Ok(services) => (services, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let (
        manifest_path,
        project_id,
        session_store,
        sessions,
        active_session_id,
        session_title,
        agent_sessions,
        messages,
        session_error,
    ) = match qicut_editor::qicut_agent_project_context() {
        Ok((manifest_path, project_id)) => match qicut_agent_load_project_sessions(&project_id) {
            Ok(loaded) => (
                Some(manifest_path),
                Some(project_id),
                Some(loaded.store),
                loaded.sessions,
                Some(loaded.active_session_id),
                loaded.title,
                loaded.agent_sessions,
                loaded.messages,
                None,
            ),
            Err(error) => (
                Some(manifest_path),
                Some(project_id),
                None,
                Vec::new(),
                None,
                "New session".to_owned(),
                Vec::new(),
                Vec::new(),
                Some(error),
            ),
        },
        Err(error) => (
            None,
            None,
            None,
            Vec::new(),
            None,
            "New session".to_owned(),
            Vec::new(),
            Vec::new(),
            Some(error),
        ),
    };
    let mut transcript = String::from(
        "QiCut AI workspace is connected to the live MCP tool catalog. Select a configured chat service, enter its model ID, and describe an edit or animation.\r\n\r\n",
    );
    if manifest_path.is_none() {
        transcript.push_str("Open or save a QiCut project before requesting project changes.\r\n");
    }
    if let Some(error) = session_error {
        transcript.push_str(&format!("Could not load QiCut AI sessions: {error}\r\n"));
    }
    if let Some(error) = service_error {
        transcript.push_str(&format!(
            "Could not read QiCut AI service settings: {error}\r\n"
        ));
    } else if services.is_empty() {
        transcript.push_str(
            "No QiCut AI services are configured. Add one with `qicut service add`, then reopen this workspace.\r\n",
        );
    }
    transcript.push_str(&qicut_agent_session_transcript(&messages));
    let state = QiCutAgentWindowState {
        services,
        manifest_path,
        project_id,
        session_store,
        sessions,
        active_session_id,
        session_title,
        agent_sessions,
        messages,
        transcript,
        pending: false,
        pending_prompt: None,
        pending_run: None,
        attachments: Vec::new(),
        text_attachments: Vec::new(),
        pending_attachment_token: None,
        attachment_results: Arc::new(Mutex::new(Vec::new())),
        pending_model_service_id: None,
        model_results: Arc::new(Mutex::new(None)),
        streaming_text_started: false,
        stream_chunks: Arc::new(Mutex::new(Vec::new())),
        shared_result: Arc::new(Mutex::new(None)),
        approval: Arc::new(Mutex::new(None)),
        cancelled: Arc::new(AtomicBool::new(false)),
        mcp_process_slot: qicut_agent_runtime::qicut_agent_mcp_process_slot(),
    };
    let _ = QICUT_AGENT_WINDOWS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map(|mut windows| windows.insert(hwnd as isize, state));

    unsafe {
        qicut_agent_create_controls(hwnd);
        let prompt = GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_PROMPT));
        let prompt_subclass: SUBCLASSPROC = Some(qicut_agent_prompt_subclass_proc);
        SetWindowSubclass(
            prompt,
            prompt_subclass,
            QICUT_AGENT_PROMPT_SUBCLASS_ID,
            hwnd as usize,
        );
        qicut_agent_attachments::qicut_agent_enable_file_drop(hwnd);
        qicut_agent_fill_service_combo(hwnd);
        qicut_agent_service_changed(hwnd);
        qicut_agent_fill_session_combo(hwnd);
        qicut_agent_set_pending(hwnd, false);
        qicut_agent_layout(hwnd);
        qicut_agent_sync_attachments(hwnd);
        qicut_agent_sync_transcript(hwnd);
    }
}

fn qicut_agent_load_project_sessions(
    project_id: &str,
) -> Result<QiCutAgentProjectSessions, String> {
    let store = qicut_agent_session_store::QiCutAgentSessionStore::for_current_user(project_id)?;
    store.recover_interrupted_runs()?;
    let mut snapshot = store.load()?;
    if snapshot.sessions.is_empty() {
        let (_, created) = store.create_session("New session")?;
        snapshot = created;
    }
    let active_session_id = snapshot
        .active_session_id
        .clone()
        .filter(|id| snapshot.sessions.iter().any(|session| &session.id == id))
        .or_else(|| snapshot.sessions.first().map(|session| session.id.clone()))
        .ok_or_else(|| "QiCut could not establish an active AI session".to_owned())?;
    if snapshot.active_session_id.as_deref() != Some(&active_session_id) {
        store.set_active_session(&active_session_id)?;
    }
    let active = snapshot
        .sessions
        .iter()
        .find(|session| session.id == active_session_id)
        .ok_or_else(|| "The active QiCut AI session disappeared while loading".to_owned())?;
    let session_title = active.title.clone();
    let agent_sessions = active.agent_sessions.clone();
    let messages = active.messages.clone();
    Ok(QiCutAgentProjectSessions {
        store,
        sessions: snapshot.sessions,
        active_session_id,
        title: session_title,
        agent_sessions,
        messages,
    })
}

unsafe fn qicut_agent_create_controls(hwnd: HWND) {
    unsafe {
        qicut_agent_create_control(
            hwnd,
            "COMBOBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            QICUT_AGENT_CONTROL_SERVICE,
        );
        qicut_agent_create_control(
            hwnd,
            "COMBOBOX",
            "gpt-4o-mini",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | (CBS_DROPDOWN | CBS_HASSTRINGS | CBS_AUTOHSCROLL) as u32,
            QICUT_AGENT_CONTROL_MODEL,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Models",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_DISCOVER_MODELS,
        );
        qicut_agent_create_control(
            hwnd,
            "COMBOBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            QICUT_AGENT_CONTROL_SESSION,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "New session",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_NEW_SESSION,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Delete",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_DELETE_SESSION,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Manage services",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_MANAGE_SERVICES,
        );
        qicut_agent_create_control(
            hwnd,
            "EDIT",
            "",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
            QICUT_AGENT_CONTROL_TRANSCRIPT,
        );
        qicut_agent_create_control(
            hwnd,
            "EDIT",
            "",
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            QICUT_AGENT_CONTROL_PROMPT,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Attach files…",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_ATTACH_FILES,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Paste image",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_PASTE_IMAGE,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Clear attachments",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_CLEAR_ATTACHMENTS,
        );
        qicut_agent_create_control(
            hwnd,
            "STATIC",
            "Attach images or text files; drop a folder to add bounded text context. The model may quote attached text in saved replies or MCP calls.",
            WS_CHILD | WS_VISIBLE,
            QICUT_AGENT_CONTROL_ATTACHMENT_STATUS,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Send to QiCut AI",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_SEND,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Clear session",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_CLEAR,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Cancel",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_CANCEL,
        );
        qicut_agent_create_control(
            hwnd,
            "BUTTON",
            "Run log",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            QICUT_AGENT_CONTROL_RUN_LOG,
        );
    }
}

unsafe fn qicut_agent_create_control(
    parent: HWND,
    class: &str,
    label: &str,
    style: u32,
    id: u16,
) -> HWND {
    let is_edit = class == "EDIT";
    let class = qicut_wide(class);
    let label = qicut_wide(label);
    unsafe {
        CreateWindowExW(
            if is_edit { WS_EX_CLIENTEDGE } else { 0 },
            class.as_ptr(),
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

unsafe fn qicut_agent_fill_service_combo(hwnd: HWND) {
    let Some(services) = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.services.clone())
        })
    else {
        return;
    };
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)) };
    unsafe { SendMessageW(combo, 0x014b, 0, 0) };
    for (index, service) in services.iter().enumerate() {
        let suffix = if service.id.starts_with("qicut-acp:") {
            "local ACP agent"
        } else if service.has_key {
            "key ready"
        } else {
            "no key"
        };
        let label = qicut_wide(&format!("{} ({suffix})", service.name));
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as isize);
            if index == 0 {
                SendMessageW(combo, CB_SETCURSEL, 0, 0);
            }
        }
    }
}

unsafe fn qicut_agent_service_changed(hwnd: HWND) {
    let selection = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let is_acp = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))?
                .services
                .get(usize::try_from(selection).ok()?)
                .map(|service| service.id.starts_with("qicut-acp:"))
        })
        .unwrap_or(false);
    let current_model = unsafe { qicut_agent_read_text(hwnd, QICUT_AGENT_CONTROL_MODEL) };
    let model = if is_acp {
        Some("agent default")
    } else if current_model.trim().eq_ignore_ascii_case("agent default") {
        Some("gpt-4o-mini")
    } else {
        None
    };
    if let Some(model) = model {
        let model = qicut_wide(model);
        unsafe {
            SetWindowTextW(
                GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_MODEL)),
                model.as_ptr(),
            )
        };
    }
}

unsafe fn qicut_agent_refresh_services(hwnd: HWND) {
    let services = match qicut_agent_runtime::qicut_agent_services() {
        Ok(services) => services,
        Err(error) => {
            unsafe {
                qicut_agent_append_message(
                    hwnd,
                    &format!("QiCut services could not be refreshed: {error}"),
                )
            };
            return;
        }
    };
    let Some(mut windows) = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
    else {
        return;
    };
    let Some(state) = windows.get_mut(&(hwnd as isize)) else {
        return;
    };
    state.services = services;
    drop(windows);
    unsafe { qicut_agent_fill_service_combo(hwnd) };
    unsafe { qicut_agent_service_changed(hwnd) };
    unsafe { qicut_agent_append_message(hwnd, "QiCut service list refreshed.") };
}

unsafe fn qicut_agent_discover_models(hwnd: HWND) {
    let selection = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let service = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            state
                .services
                .get(usize::try_from(selection).ok()?)
                .cloned()
        });
    let Some(service) = service else {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Choose a configured QiCut service before discovering its models.",
            )
        };
        return;
    };
    if !service.has_key && !service.id.starts_with("qicut-acp:") {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Save a credential for the selected QiCut service before discovering models.",
            )
        };
        return;
    }
    let result_slot = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            if state.pending || state.pending_model_service_id.is_some() {
                return None;
            }
            state.pending_model_service_id = Some(service.id.clone());
            state.cancelled.store(false, Ordering::Relaxed);
            Some((
                Arc::clone(&state.model_results),
                state.manifest_path.clone(),
                Arc::clone(&state.mcp_process_slot),
                Arc::clone(&state.cancelled),
            ))
        });
    let Some((result_slot, manifest_path, process_slot, cancelled)) = result_slot else {
        return;
    };
    unsafe {
        qicut_agent_layout(hwnd);
        qicut_agent_append_message(
            hwnd,
            &format!("Discovering model IDs from {}…", service.name),
        );
    }
    let window_id = hwnd as isize;
    thread::spawn(move || {
        let result = match manifest_path {
            Some(manifest_path) => qicut_agent_runtime::qicut_agent_service_models(
                &service.id,
                &manifest_path,
                process_slot,
                &cancelled,
            ),
            None => Err("No QiCut project is open".to_owned()),
        };
        if let Ok(mut slot) = result_slot.lock() {
            *slot = Some((service.id, result));
        }
        unsafe {
            PostMessageW(window_id as HWND, QICUT_AGENT_WM_MODELS_READY, 0, 0);
        }
    });
}

unsafe fn qicut_agent_complete_model_discovery(hwnd: HWND) {
    let completion = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            state
                .model_results
                .lock()
                .ok()
                .and_then(|mut result| result.take())
        });
    let Some((service_id, result)) = completion else {
        if let Some(mut windows) = QICUT_AGENT_WINDOWS
            .get()
            .and_then(|windows| windows.lock().ok())
            && let Some(state) = windows.get_mut(&(hwnd as isize))
        {
            state.pending_model_service_id = None;
        }
        unsafe { qicut_agent_layout(hwnd) };
        return;
    };

    let selected_service_id = unsafe {
        let selection = SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)),
            CB_GETCURSEL,
            0,
            0,
        );
        QICUT_AGENT_WINDOWS
            .get()
            .and_then(|windows| windows.lock().ok())
            .and_then(|windows| {
                windows
                    .get(&(hwnd as isize))?
                    .services
                    .get(usize::try_from(selection).ok()?)
                    .map(|service| service.id.clone())
            })
    };
    let pending_service_id = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            windows
                .get_mut(&(hwnd as isize))
                .and_then(|state| state.pending_model_service_id.take())
        });
    unsafe { qicut_agent_layout(hwnd) };
    if pending_service_id.as_deref() != Some(service_id.as_str())
        || selected_service_id.as_deref() != Some(service_id.as_str())
    {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Discarded a model catalog because the selected QiCut service changed.",
            )
        };
        return;
    }

    match result {
        Ok((models, truncated)) => {
            let previous_model = unsafe { qicut_agent_read_text(hwnd, QICUT_AGENT_CONTROL_MODEL) };
            let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_MODEL)) };
            unsafe { SendMessageW(combo, CB_RESETCONTENT, 0, 0) };
            for model in &models {
                let label = qicut_wide(model);
                unsafe { SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as isize) };
            }
            let model = if service_id.starts_with("qicut-acp:") && previous_model.trim().is_empty()
            {
                models
                    .first()
                    .map(String::as_str)
                    .unwrap_or("agent default")
            } else {
                previous_model.trim()
            };
            let previous_model = qicut_wide(model);
            unsafe { SetWindowTextW(combo, previous_model.as_ptr()) };
            let suffix = if truncated {
                " The service returned more than QiCut's 500-model display limit."
            } else {
                ""
            };
            unsafe {
                qicut_agent_append_message(
                    hwnd,
                    &format!(
                        "Loaded {} model IDs from the selected service. Choose one from the model field or keep typing a custom ID.{suffix}",
                        models.len()
                    ),
                )
            };
        }
        Err(error) => unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!("Model discovery failed for the selected service: {error}"),
            )
        },
    }
}

unsafe fn qicut_agent_fill_session_combo(hwnd: HWND) {
    let state = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    state.sessions.clone(),
                    state.active_session_id.clone(),
                    state.pending,
                )
            })
        });
    let Some((sessions, active_session_id, pending)) = state else {
        return;
    };
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SESSION)) };
    unsafe {
        SendMessageW(combo, 0x014b, 0, 0);
        for (index, session) in sessions.iter().enumerate() {
            let label = qicut_wide(&session.title);
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as isize);
            if active_session_id.as_deref() == Some(session.id.as_str()) {
                SendMessageW(combo, CB_SETCURSEL, index, 0);
            }
        }
        EnableWindow(combo, i32::from(!pending && !sessions.is_empty()));
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_NEW_SESSION)),
            i32::from(!pending),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_DELETE_SESSION)),
            i32::from(!pending && !sessions.is_empty()),
        );
    }
}

unsafe fn qicut_agent_layout(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let width = (client.right - client.left).max(620);
    let height = (client.bottom - client.top).max(500);
    let margin = 12;
    let model_button_width = 86;
    let top_gap = 8;
    let service_width = (width - margin * 2 - model_button_width - top_gap * 2) / 2;
    let model_x = margin + service_width + top_gap;
    let model_button_x = width - margin - model_button_width;
    let model_width = (model_button_x - top_gap - model_x).max(120);
    let transcript_y = 84;
    let transcript_height = (height - 288).max(150);
    let prompt_y = transcript_y + transcript_height + 42;
    let prompt_height = (height - prompt_y - 52).max(72);
    unsafe {
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)),
            margin,
            12,
            service_width,
            280,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_MODEL)),
            model_x,
            12,
            model_width,
            280,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_DISCOVER_MODELS)),
            model_button_x,
            12,
            model_button_width,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SESSION)),
            margin,
            48,
            width - margin * 4 - 288,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_MANAGE_SERVICES)),
            width - margin - 82 - 10 - 82 - 10 - 114,
            48,
            114,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_NEW_SESSION)),
            width - margin - 82 - 10 - 82,
            48,
            82,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_DELETE_SESSION)),
            width - margin - 82,
            48,
            82,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_TRANSCRIPT)),
            margin,
            transcript_y,
            width - margin * 2,
            transcript_height,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_PROMPT)),
            margin,
            prompt_y,
            width - margin * 2,
            prompt_height,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_ATTACH_FILES)),
            margin,
            prompt_y - 30,
            112,
            24,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CLEAR_ATTACHMENTS)),
            margin + 232,
            prompt_y - 30,
            104,
            24,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_PASTE_IMAGE)),
            margin + 120,
            prompt_y - 30,
            104,
            24,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_ATTACHMENT_STATUS)),
            margin + 348,
            prompt_y - 28,
            (width - margin * 2 - 348).max(0),
            20,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SEND)),
            width - 274,
            height - 38,
            150,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CANCEL)),
            width - 108,
            height - 38,
            84,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CLEAR)),
            margin,
            height - 38,
            124,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_RUN_LOG)),
            margin + 132,
            height - 38,
            92,
            28,
            1,
        );
        let (pending, model_discovery_pending) = QICUT_AGENT_WINDOWS
            .get()
            .and_then(|windows| windows.lock().ok())
            .and_then(|windows| {
                windows
                    .get(&(hwnd as isize))
                    .map(|state| (state.pending, state.pending_model_service_id.is_some()))
            })
            .unwrap_or((false, false));
        for control in [
            QICUT_AGENT_CONTROL_SERVICE,
            QICUT_AGENT_CONTROL_MODEL,
            QICUT_AGENT_CONTROL_DISCOVER_MODELS,
            QICUT_AGENT_CONTROL_MANAGE_SERVICES,
        ] {
            EnableWindow(
                GetDlgItem(hwnd, i32::from(control)),
                i32::from(!pending && !model_discovery_pending),
            );
        }
    }
}

unsafe fn qicut_agent_select_session(hwnd: HWND) {
    let selected_index = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SESSION)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let selection = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            if state.pending {
                return None;
            }
            let index = usize::try_from(selected_index).ok()?;
            Some((
                state.session_store.clone()?,
                state.sessions.get(index)?.id.clone(),
            ))
        });
    let Some((store, session_id)) = selection else {
        return;
    };
    let result = store
        .set_active_session(&session_id)
        .and_then(|()| store.load());
    match result {
        Ok(snapshot) => {
            let session = snapshot
                .sessions
                .iter()
                .find(|session| session.id == session_id);
            if let Some(session) = session {
                let session_title = session.title.clone();
                let agent_sessions = session.agent_sessions.clone();
                let messages = session.messages.clone();
                if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.sessions = snapshot.sessions;
                    state.active_session_id = Some(session_id);
                    state.session_title = session_title;
                    state.agent_sessions = agent_sessions;
                    state.messages = messages;
                    state.transcript = qicut_agent_session_transcript(&state.messages);
                    qicut_agent_clear_attachment_draft(state);
                }
            }
            unsafe {
                qicut_agent_fill_session_combo(hwnd);
                qicut_agent_sync_attachments(hwnd);
                qicut_agent_sync_transcript(hwnd);
            }
        }
        Err(error) => unsafe {
            qicut_agent_append_message(hwnd, &format!("Could not open QiCut AI session: {error}"));
        },
    }
}

unsafe fn qicut_agent_new_session(hwnd: HWND) {
    let store = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| windows.get(&(hwnd as isize))?.session_store.clone());
    let Some(store) = store else {
        unsafe {
            qicut_agent_append_message(hwnd, "Open a QiCut project before creating a session.");
        }
        return;
    };
    match store.create_session("New session") {
        Ok((session, snapshot)) => {
            if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                && let Ok(mut windows) = windows.lock()
                && let Some(state) = windows.get_mut(&(hwnd as isize))
            {
                state.sessions = snapshot.sessions;
                state.active_session_id = Some(session.id);
                state.session_title = session.title;
                state.agent_sessions.clear();
                state.messages.clear();
                state.transcript =
                    "New QiCut AI session. Describe an edit or animation.\r\n\r\n".to_owned();
                qicut_agent_clear_attachment_draft(state);
            }
            unsafe {
                qicut_agent_fill_session_combo(hwnd);
                qicut_agent_sync_attachments(hwnd);
                qicut_agent_sync_transcript(hwnd);
            }
        }
        Err(error) => unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!("Could not create QiCut AI session: {error}"),
            );
        },
    }
}

unsafe fn qicut_agent_delete_session(hwnd: HWND) {
    let selection = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            Some((
                state.session_store.clone()?,
                state.active_session_id.clone()?,
                state.session_title.clone(),
            ))
        });
    let Some((store, session_id, title)) = selection else {
        return;
    };
    let message = qicut_wide(&format!(
        "Delete the QiCut AI session \"{}\" and its saved conversation?",
        qicut_agent_truncate(&title, 120)
    ));
    let caption = qicut_wide("Delete QiCut AI Session");
    if unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } != IDYES
    {
        return;
    }
    match store.delete_session(&session_id) {
        Ok(mut snapshot) => {
            if snapshot.sessions.is_empty() {
                match store.create_session("New session") {
                    Ok((_, created)) => snapshot = created,
                    Err(error) => {
                        unsafe {
                            qicut_agent_append_message(
                                hwnd,
                                &format!(
                                    "The session was deleted, but a replacement could not be created: {error}"
                                ),
                            );
                        }
                        return;
                    }
                }
            }
            let Some(active_id) = snapshot.active_session_id.clone() else {
                return;
            };
            if let Some(session) = snapshot
                .sessions
                .iter()
                .find(|session| session.id == active_id)
            {
                let session_title = session.title.clone();
                let agent_sessions = session.agent_sessions.clone();
                let messages = session.messages.clone();
                if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.sessions = snapshot.sessions;
                    state.active_session_id = Some(active_id);
                    state.session_title = session_title;
                    state.agent_sessions = agent_sessions;
                    state.messages = messages;
                    state.transcript = qicut_agent_session_transcript(&state.messages);
                    qicut_agent_clear_attachment_draft(state);
                }
            }
            unsafe {
                qicut_agent_fill_session_combo(hwnd);
                qicut_agent_sync_attachments(hwnd);
                qicut_agent_sync_transcript(hwnd);
            }
        }
        Err(error) => unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!("Could not delete QiCut AI session: {error}"),
            );
        },
    }
}

unsafe fn qicut_agent_refresh_project_context(hwnd: HWND) -> Result<(), String> {
    let (manifest_path, project_id) = qicut_editor::qicut_agent_project_context()?;
    let current_project_id = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .and_then(|state| state.project_id.clone())
        });
    if current_project_id.as_deref() == Some(project_id.as_str()) {
        if let Some(windows) = QICUT_AGENT_WINDOWS.get()
            && let Ok(mut windows) = windows.lock()
            && let Some(state) = windows.get_mut(&(hwnd as isize))
        {
            state.manifest_path = Some(manifest_path);
        }
        return Ok(());
    }
    let loaded = qicut_agent_load_project_sessions(&project_id)?;
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.manifest_path = Some(manifest_path);
        state.project_id = Some(project_id);
        state.session_store = Some(loaded.store);
        state.sessions = loaded.sessions;
        state.active_session_id = Some(loaded.active_session_id);
        state.session_title = loaded.title;
        state.agent_sessions = loaded.agent_sessions;
        state.messages = loaded.messages;
        state.transcript = qicut_agent_session_transcript(&state.messages);
        qicut_agent_clear_attachment_draft(state);
    }
    unsafe {
        qicut_agent_fill_session_combo(hwnd);
        qicut_agent_sync_attachments(hwnd);
        qicut_agent_sync_transcript(hwnd);
    }
    Ok(())
}

unsafe fn qicut_agent_attach_files(hwnd: HWND) {
    let Some(paths) = (unsafe { qicut_agent_attachments::qicut_agent_choose_files(hwnd) }) else {
        return;
    };
    unsafe { qicut_agent_queue_attachment_paths(hwnd, paths) };
}

fn qicut_agent_path_is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            )
        })
}

unsafe fn qicut_agent_queue_attachment_paths(hwnd: HWND, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if paths.len() > QICUT_AGENT_MAX_ATTACHMENT_PATHS {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Select at most 32 files for one QiCut AI attachment batch.",
            )
        };
        return;
    }
    let image_path_count = paths
        .iter()
        .filter(|path| !path.is_dir() && qicut_agent_path_is_image(path))
        .count();
    let document_path_count = paths.len().saturating_sub(image_path_count);
    let state = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    state.pending,
                    state.pending_attachment_token.is_some(),
                    state.attachments.len(),
                    state.text_attachments.len(),
                    state
                        .attachments
                        .iter()
                        .map(|attachment| attachment.encoded_bytes)
                        .sum::<usize>(),
                    state
                        .attachments
                        .iter()
                        .map(|attachment| attachment.source_bytes)
                        .sum::<usize>(),
                    state
                        .attachments
                        .iter()
                        .map(|attachment| attachment.source_pixels)
                        .sum::<u64>(),
                    state
                        .text_attachments
                        .iter()
                        .map(|attachment| attachment.source_bytes)
                        .sum::<usize>(),
                )
            })
        });
    let Some((
        pending,
        attachment_pending,
        image_count,
        document_count,
        existing_image_bytes,
        existing_image_source_bytes,
        existing_image_source_pixels,
        existing_document_bytes,
    )) = state
    else {
        return;
    };
    if pending || attachment_pending {
        return;
    }
    if image_count.saturating_add(image_path_count) > QICUT_AGENT_MAX_DRAFT_IMAGES {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "This batch would exceed the 20-image QiCut AI request limit.",
            )
        };
        return;
    }
    if document_count.saturating_add(document_path_count) > QICUT_AGENT_MAX_DRAFT_TEXT_DOCUMENTS {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "This batch would exceed the 12-text-file QiCut AI request limit.",
            )
        };
        return;
    }
    let token = QICUT_AGENT_NEXT_ATTACHMENT_TOKEN.fetch_add(1, Ordering::Relaxed);
    let result_slot = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            if state.pending || state.pending_attachment_token.is_some() {
                return None;
            }
            state.pending_attachment_token = Some(token);
            Some(Arc::clone(&state.attachment_results))
        });
    let Some(result_slot) = result_slot else {
        return;
    };
    unsafe { qicut_agent_sync_attachments(hwnd) };

    unsafe {
        qicut_agent_start_attachment_worker(hwnd, token, result_slot, move || {
            let mut total_image_bytes = existing_image_bytes;
            let mut total_image_source_bytes = existing_image_source_bytes;
            let mut total_image_source_pixels = existing_image_source_pixels;
            let mut total_document_bytes = existing_document_bytes;
            let mut images = Vec::with_capacity(image_path_count);
            let mut documents = Vec::with_capacity(document_path_count);
            for path in paths {
                if path.is_dir() {
                    let document =
                        qicut_agent_attachments::qicut_agent_prepare_folder_context(&path)?;
                    total_document_bytes =
                        total_document_bytes.saturating_add(document.source_bytes);
                    if total_document_bytes > QICUT_AGENT_MAX_DRAFT_TEXT_BYTES {
                        return Err(
                            "Attached text files exceeded the 1 MiB per-request context limit"
                                .to_owned(),
                        );
                    }
                    documents.push(document);
                } else if qicut_agent_path_is_image(&path) {
                    let image = qicut_agent_runtime::qicut_agent_prepare_image_attachment(&path)?;
                    total_image_bytes = total_image_bytes.saturating_add(image.encoded_bytes);
                    total_image_source_bytes =
                        total_image_source_bytes.saturating_add(image.source_bytes);
                    total_image_source_pixels =
                        total_image_source_pixels.saturating_add(image.source_pixels);
                    if total_image_bytes > QICUT_AGENT_MAX_DRAFT_IMAGE_CONTEXT_BYTES {
                        return Err(
                            "Attached images exceeded the 8 MiB per-request context limit"
                                .to_owned(),
                        );
                    }
                    if total_image_source_bytes > QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_BYTES {
                        return Err(
                            "Selected images exceeded the 64 MiB per-request source limit"
                                .to_owned(),
                        );
                    }
                    if total_image_source_pixels > QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_PIXELS {
                        return Err(
                            "Selected images exceeded the 200-megapixel per-request processing limit"
                                .to_owned(),
                        );
                    }
                    images.push(image);
                } else {
                    let document = qicut_agent_runtime::qicut_agent_prepare_text_attachment(&path)?;
                    total_document_bytes =
                        total_document_bytes.saturating_add(document.source_bytes);
                    if total_document_bytes > QICUT_AGENT_MAX_DRAFT_TEXT_BYTES {
                        return Err(
                            "Attached text files exceeded the 1 MiB per-request context limit"
                                .to_owned(),
                        );
                    }
                    documents.push(document);
                }
            }
            Ok(QiCutAgentPreparedAttachments { images, documents })
        });
    }
}
unsafe fn qicut_agent_attach_clipboard_image(hwnd: HWND) {
    let attachment_state = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    state.pending,
                    state.pending_attachment_token.is_some(),
                    state.attachments.len(),
                    state
                        .attachments
                        .iter()
                        .map(|image| image.encoded_bytes)
                        .sum::<usize>(),
                    state
                        .attachments
                        .iter()
                        .map(|image| image.source_bytes)
                        .sum::<usize>(),
                    state
                        .attachments
                        .iter()
                        .map(|image| image.source_pixels)
                        .sum::<u64>(),
                )
            })
        });
    let Some((pending, attachment_pending, count, bytes_used, source_bytes, source_pixels)) =
        attachment_state
    else {
        return;
    };
    if pending || attachment_pending {
        return;
    }
    if count >= QICUT_AGENT_MAX_DRAFT_IMAGES {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "This QiCut AI request already has the maximum of 20 attached images.",
            )
        };
        return;
    }
    let bytes = match unsafe { qicut_agent_attachments::qicut_agent_read_clipboard_image(hwnd) } {
        Ok(bytes) => bytes,
        Err(error) => {
            unsafe { qicut_agent_append_message(hwnd, &error) };
            return;
        }
    };
    let token = QICUT_AGENT_NEXT_ATTACHMENT_TOKEN.fetch_add(1, Ordering::Relaxed);
    let result_slot = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            if state.pending || state.pending_attachment_token.is_some() {
                return None;
            }
            state.pending_attachment_token = Some(token);
            Some(Arc::clone(&state.attachment_results))
        });
    let Some(result_slot) = result_slot else {
        return;
    };
    unsafe { qicut_agent_sync_attachments(hwnd) };
    unsafe {
        qicut_agent_start_attachment_worker(hwnd, token, result_slot, move || {
            let image = qicut_agent_runtime::qicut_agent_prepare_clipboard_image(bytes)?;
            if bytes_used.saturating_add(image.encoded_bytes)
                > QICUT_AGENT_MAX_DRAFT_IMAGE_CONTEXT_BYTES
            {
                return Err(
                    "Attached images exceeded the 8 MiB per-request context limit".to_owned(),
                );
            }
            if source_bytes.saturating_add(image.source_bytes)
                > QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_BYTES
            {
                return Err(
                    "Attached images exceeded the 64 MiB per-request source limit".to_owned(),
                );
            }
            if source_pixels.saturating_add(image.source_pixels)
                > QICUT_AGENT_MAX_DRAFT_IMAGE_SOURCE_PIXELS
            {
                return Err(
                    "Attached images exceeded the 200-megapixel per-request processing limit"
                        .to_owned(),
                );
            }
            Ok(QiCutAgentPreparedAttachments {
                images: vec![image],
                documents: Vec::new(),
            })
        });
    }
}

unsafe fn qicut_agent_start_attachment_worker<F>(
    hwnd: HWND,
    token: u64,
    result_slot: QiCutAgentAttachmentResultSlot,
    prepare: F,
) where
    F: FnOnce() -> QiCutAgentAttachmentResult + Send + 'static,
{
    let window_id = hwnd as isize;
    let worker = thread::Builder::new()
        .name("qicut-agent-attachment".to_owned())
        .spawn(move || {
            let result = prepare();
            if let Ok(mut results) = result_slot.lock() {
                results.push((token, result));
            }
            unsafe {
                PostMessageW(window_id as HWND, QICUT_AGENT_WM_ATTACHMENT_READY, 0, 0);
            }
        });
    if let Err(error) = worker {
        if let Some(windows) = QICUT_AGENT_WINDOWS.get()
            && let Ok(mut windows) = windows.lock()
            && let Some(state) = windows.get_mut(&(hwnd as isize))
            && state.pending_attachment_token == Some(token)
        {
            state.pending_attachment_token = None;
        }
        unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!("QiCut could not prepare the attachment: {error}"),
            );
            qicut_agent_sync_attachments(hwnd);
        }
    }
}

unsafe fn qicut_agent_complete_attachment(hwnd: HWND) {
    let pending = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    state.pending_attachment_token,
                    Arc::clone(&state.attachment_results),
                )
            })
        });
    let Some((pending_token, result_slot)) = pending else {
        return;
    };
    let result = result_slot.lock().ok().and_then(|mut results| {
        results.retain(|(token, _)| Some(*token) == pending_token);
        let token = pending_token?;
        let index = results
            .iter()
            .position(|(candidate, _)| *candidate == token)?;
        Some(results.swap_remove(index).1)
    });
    let Some(result) = result else {
        unsafe { qicut_agent_sync_attachments(hwnd) };
        return;
    };
    let mut message = None;
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
        && state.pending_attachment_token == pending_token
    {
        state.pending_attachment_token = None;
        match result {
            Ok(prepared)
                if state
                    .attachments
                    .len()
                    .saturating_add(prepared.images.len())
                    <= QICUT_AGENT_MAX_DRAFT_IMAGES
                    && state
                        .text_attachments
                        .len()
                        .saturating_add(prepared.documents.len())
                        <= QICUT_AGENT_MAX_DRAFT_TEXT_DOCUMENTS
                    && state
                        .text_attachments
                        .iter()
                        .map(|document| document.source_bytes)
                        .sum::<usize>()
                        .saturating_add(
                            prepared
                                .documents
                                .iter()
                                .map(|document| document.source_bytes)
                                .sum::<usize>(),
                        )
                        <= QICUT_AGENT_MAX_DRAFT_TEXT_BYTES =>
            {
                state.attachments.extend(prepared.images);
                state.text_attachments.extend(prepared.documents);
            }
            Ok(_) => {
                message = Some("The QiCut AI attachment limit was reached.".to_owned());
            }
            Err(error) => message = Some(error),
        }
    }
    if let Some(message) = message {
        unsafe { qicut_agent_append_message(hwnd, &message) };
    }
    unsafe { qicut_agent_sync_attachments(hwnd) };
}

unsafe fn qicut_agent_clear_attachments(hwnd: HWND) {
    let cleared = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            if state.pending {
                return Some(false);
            }
            state.attachments.clear();
            state.text_attachments.clear();
            state.pending_attachment_token = None;
            if let Ok(mut results) = state.attachment_results.lock() {
                results.clear();
            }
            Some(true)
        })
        .unwrap_or(false);
    if !cleared {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Wait for the current AI request before clearing attachments.",
            )
        };
        return;
    }
    unsafe { qicut_agent_sync_attachments(hwnd) };
}

unsafe fn qicut_agent_sync_attachments(hwnd: HWND) {
    let attachment_state = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    state
                        .attachments
                        .iter()
                        .map(|attachment| attachment.file_name.clone())
                        .collect::<Vec<_>>(),
                    state
                        .text_attachments
                        .iter()
                        .map(|attachment| attachment.file_name.clone())
                        .collect::<Vec<_>>(),
                    state.pending_attachment_token.is_some(),
                    state.pending,
                )
            })
        });
    let Some((image_names, document_names, attachment_pending, turn_pending)) = attachment_state
    else {
        return;
    };
    let all_names = image_names
        .iter()
        .chain(document_names.iter())
        .cloned()
        .collect::<Vec<_>>();
    let status = if attachment_pending {
        "Preparing attachment in the background…".to_owned()
    } else if all_names.is_empty() {
        "Attach or paste images and text files, or drop a folder for bounded text context; max 20 images and 12 text files."
            .to_owned()
    } else {
        format!(
            "{}/{} images · {}/{} text files: {} (temporary model context)",
            image_names.len(),
            QICUT_AGENT_MAX_DRAFT_IMAGES,
            document_names.len(),
            QICUT_AGENT_MAX_DRAFT_TEXT_DOCUMENTS,
            all_names.join(", ")
        )
    };
    let status = qicut_wide(&qicut_agent_truncate(&status, 220));
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_ATTACHMENT_STATUS)),
            status.as_ptr(),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_ATTACH_FILES)),
            i32::from(
                !turn_pending
                    && !attachment_pending
                    && (image_names.len() < QICUT_AGENT_MAX_DRAFT_IMAGES
                        || document_names.len() < QICUT_AGENT_MAX_DRAFT_TEXT_DOCUMENTS),
            ),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_PASTE_IMAGE)),
            i32::from(
                !turn_pending
                    && !attachment_pending
                    && image_names.len() < QICUT_AGENT_MAX_DRAFT_IMAGES,
            ),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CLEAR_ATTACHMENTS)),
            i32::from(
                !turn_pending
                    && (attachment_pending
                        || !image_names.is_empty()
                        || !document_names.is_empty()),
            ),
        );
    }
}
fn qicut_agent_attachment_summary(
    images: &[qicut_agent_runtime::QiCutAgentImageAttachment],
    documents: &[qicut_agent_runtime::QiCutAgentTextAttachment],
) -> String {
    let names = images
        .iter()
        .map(|image| image.file_name.as_str())
        .chain(documents.iter().map(|document| document.file_name.as_str()))
        .collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("\r\n[Attached files: {}]", names.join(", "))
    }
}
fn qicut_agent_clear_attachment_draft(state: &mut QiCutAgentWindowState) {
    state.attachments.clear();
    state.text_attachments.clear();
    state.pending_attachment_token = None;
    if let Ok(mut results) = state.attachment_results.lock() {
        results.clear();
    }
}

unsafe fn qicut_agent_send(hwnd: HWND) {
    let already_pending = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| windows.get(&(hwnd as isize)).map(|state| state.pending))
        .unwrap_or(false);
    if already_pending {
        return;
    }
    let attachment_pending = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.pending_attachment_token.is_some())
        })
        .unwrap_or(false);
    if attachment_pending {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Wait for the selected attachments to finish preparing before sending the request.",
            )
        };
        return;
    }
    if let Err(error) = unsafe { qicut_agent_refresh_project_context(hwnd) } {
        unsafe { qicut_agent_append_message(hwnd, &error) };
        return;
    }
    let control_model = unsafe { qicut_agent_read_text(hwnd, QICUT_AGENT_CONTROL_MODEL) };
    let prompt = unsafe { qicut_agent_read_text(hwnd, QICUT_AGENT_CONTROL_PROMPT) };
    if prompt.trim().is_empty() {
        unsafe { qicut_agent_append_message(hwnd, "Enter a request before sending.") };
        return;
    }
    let selected_service = unsafe {
        SendMessageW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SERVICE)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    let Some((
        service,
        manifest_path,
        session_store,
        session_id,
        agent_sessions,
        messages,
        shared_result,
        approval,
        cancelled,
        mcp_process_slot,
        stream_chunks,
        images,
        documents,
    )) = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            if state.pending {
                return None;
            }
            let service = state
                .services
                .get(usize::try_from(selected_service).ok()?)?
                .clone();
            let manifest_path = state.manifest_path.clone()?;
            let active_session_id = state.active_session_id.as_ref()?;
            let session_store = state.session_store.clone()?;
            if !state
                .sessions
                .iter()
                .any(|session| &session.id == active_session_id)
            {
                return None;
            }
            state.pending = true;
            state.pending_prompt = Some(prompt.trim().to_owned());
            state.streaming_text_started = false;
            if let Ok(mut chunks) = state.stream_chunks.lock() {
                chunks.clear();
            }
            state.cancelled.store(false, Ordering::Relaxed);
            if let Ok(mut process) = state.mcp_process_slot.lock() {
                *process = None;
            }
            let attachment_summary =
                qicut_agent_attachment_summary(&state.attachments, &state.text_attachments);
            let backend_status = if service.id.starts_with("qicut-acp:") {
                "QiCut is starting the selected local ACP agent…"
            } else {
                "QiCut is preparing an MCP request…"
            };
            state.transcript.push_str(&format!(
                "You: {}{}\r\n\r\n{backend_status}\r\n\r\n",
                prompt.trim(),
                attachment_summary
            ));
            Some((
                service,
                manifest_path,
                session_store,
                active_session_id.clone(),
                state.agent_sessions.clone(),
                state.messages.clone(),
                Arc::clone(&state.shared_result),
                Arc::clone(&state.approval),
                Arc::clone(&state.cancelled),
                Arc::clone(&state.mcp_process_slot),
                Arc::clone(&state.stream_chunks),
                state.attachments.clone(),
                state.text_attachments.clone(),
            ))
        })
    else {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Choose a configured service and open a QiCut project before sending a request.",
            );
        }
        return;
    };
    let model = if service.id.starts_with("qicut-acp:") {
        let requested = control_model.trim();
        if requested.is_empty() {
            "agent default".to_owned()
        } else {
            requested.to_owned()
        }
    } else {
        let requested = control_model.trim();
        if requested.is_empty() {
            qicut_agent_set_pending(hwnd, false);
            unsafe {
                qicut_agent_append_message(hwnd, "Enter the model ID configured for this service.")
            };
            return;
        }
        requested.to_owned()
    };
    if !service.has_key && !service.id.starts_with("qicut-acp:") {
        qicut_agent_set_pending(hwnd, false);
        unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!(
                    "Service {} has no saved API key. Add one in QiCut Settings.",
                    service.name
                ),
            )
        };
        return;
    }

    let prompt = prompt.trim().to_owned();
    let run = match qicut_agent_session_store::QiCutAgentRunRecord::new(
        &session_id,
        &service.id,
        &service.name,
        &model,
        &prompt,
    ) {
        Ok(run) => run,
        Err(error) => {
            qicut_agent_set_pending(hwnd, false);
            unsafe { qicut_agent_append_message(hwnd, &error) };
            return;
        }
    };
    let snapshot = match session_store.save_run(run.clone()) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            qicut_agent_set_pending(hwnd, false);
            unsafe {
                qicut_agent_append_message(
                    hwnd,
                    &format!("QiCut could not start a durable AI/MCP run record: {error}"),
                )
            };
            return;
        }
    };
    let run_log = Arc::new(Mutex::new(run.clone()));
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.sessions = snapshot.sessions;
        state.pending_run = Some(Arc::clone(&run_log));
    }

    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_PROMPT)),
            qicut_wide("").as_ptr(),
        );
        qicut_agent_set_pending(hwnd, true);
        qicut_agent_sync_attachments(hwnd);
        qicut_agent_sync_transcript(hwnd);
    }

    let window_id = hwnd as isize;
    let activity_store = session_store.clone();
    let worker_run_log = Arc::clone(&run_log);
    let thread_result = thread::Builder::new()
        .name("qicut-ai-agent".to_owned())
        .spawn(move || {
            let approval_for_worker = Arc::clone(&approval);
            let cancelled_for_approval = Arc::clone(&cancelled);
            let cancelled_for_turn = Arc::clone(&cancelled);
            let stream_chunks_for_worker = Arc::clone(&stream_chunks);
            let run_log_for_activity = Arc::clone(&worker_run_log);
            let store_for_activity = activity_store.clone();
            let result = qicut_agent_runtime::qicut_agent_turn(
                qicut_agent_runtime::QiCutAgentTurnRequest {
                    manifest_path: &manifest_path,
                    service_id: &service.id,
                    model: &model,
                    conversation: messages,
                    prompt: &prompt,
                    images,
                    documents,
                    mcp_process_slot: Arc::clone(&mcp_process_slot),
                    agent_sessions,
                },
                move |tool_name, arguments| {
                    if cancelled_for_approval.load(Ordering::Relaxed) {
                        return false;
                    }
                    let (sender, receiver) = sync_channel(1);
                    let approval = QiCutAgentApproval {
                        tool_name: tool_name.to_owned(),
                        arguments: arguments.clone(),
                        response: sender,
                    };
                    if let Ok(mut slot) = approval_for_worker.lock() {
                        *slot = Some(approval);
                    } else {
                        return false;
                    }
                    let posted =
                        unsafe { PostMessageW(window_id as HWND, QICUT_AGENT_WM_APPROVAL, 0, 0) };
                    if posted == 0 {
                        if let Ok(mut slot) = approval_for_worker.lock() {
                            slot.take();
                        }
                        return false;
                    }
                    let started = Instant::now();
                    loop {
                        if cancelled_for_approval.load(Ordering::Relaxed)
                            || started.elapsed() >= QICUT_AGENT_APPROVAL_TIMEOUT
                        {
                            return false;
                        }
                        match receiver.recv_timeout(Duration::from_millis(100)) {
                            Ok(answer) => return answer,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
                        }
                    }
                },
                move |delta| {
                    if let Ok(mut chunks) = stream_chunks_for_worker.lock() {
                        chunks.push(delta.to_owned());
                    }
                    unsafe {
                        PostMessageW(window_id as HWND, QICUT_AGENT_WM_STREAM, 0, 0);
                    }
                },
                move |activity| {
                    if let Ok(mut run) = run_log_for_activity.lock() {
                        let mut event = qicut_agent_session_store::QiCutAgentRunEvent::new(
                            activity.call_id,
                            activity.tool_name,
                            qicut_agent_session_store::qicut_agent_safe_arguments_json(
                                &activity.arguments,
                            ),
                            activity.approval,
                            activity.status,
                            activity.result,
                        );
                        if let Some(existing) = run
                            .events
                            .iter_mut()
                            .find(|existing| existing.call_id == event.call_id)
                        {
                            event.occurred_at_unix_ms = existing.occurred_at_unix_ms;
                            if event.approval == "pending"
                                && matches!(
                                    existing.approval.as_str(),
                                    "approved" | "denied" | "read_only" | "cancelled"
                                )
                            {
                                event.approval.clone_from(&existing.approval);
                            }
                            *existing = event;
                        } else {
                            if run.events.len() >= 32 {
                                run.events.remove(0);
                            }
                            run.events.push(event);
                        }
                        if let Ok(snapshot) = store_for_activity.save_run(run.clone())
                            && let Some(windows) = QICUT_AGENT_WINDOWS.get()
                            && let Ok(mut windows) = windows.lock()
                            && let Some(state) = windows.get_mut(&window_id)
                        {
                            state.sessions = snapshot.sessions;
                        }
                    }
                },
                move || cancelled_for_turn.load(Ordering::Relaxed),
            );
            if let Ok(mut slot) = shared_result.lock() {
                *slot = Some(result);
            }
            unsafe {
                PostMessageW(window_id as HWND, QICUT_AGENT_WM_COMPLETE, 0, 0);
            }
        });
    if let Err(error) = thread_result {
        if let Ok(mut run) = run_log.lock() {
            run.status = "failed".to_owned();
            run.finished_at_unix_ms = Some(qicut_agent_session_store::qicut_agent_now_ms());
            run.error = Some(format!("Could not start the QiCut AI worker: {error}"));
            let _ = session_store.save_run(run.clone());
        }
        qicut_agent_set_pending(hwnd, false);
        unsafe {
            qicut_agent_append_message(
                hwnd,
                &format!("Could not start the QiCut AI worker: {error}"),
            )
        };
    }
}

unsafe fn qicut_agent_confirm_operation(hwnd: HWND) {
    let approval = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| Arc::clone(&state.approval))
        })
        .and_then(|slot| slot.lock().ok().and_then(|mut slot| slot.take()));
    let Some(approval) = approval else {
        return;
    };
    let arguments =
        serde_json::to_string_pretty(&approval.arguments).unwrap_or_else(|_| "{}".to_owned());
    let (message_text, title_text) = if approval.tool_name.starts_with("ACP permission ·") {
        (
            format!(
                "The selected local ACP agent requests permission:\n\n{}\n\nRequest details:\n{}\n\nAllow this request once?",
                approval.tool_name,
                qicut_agent_truncate(&arguments, 8_000)
            ),
            "Approve Local ACP Agent Request",
        )
    } else {
        (
            format!(
                "QiCut AI wants to call this project MCP tool:\n\n{}\n\nArguments:\n{}\n\nAllow this operation?",
                approval.tool_name,
                qicut_agent_truncate(&arguments, 8_000)
            ),
            "Approve QiCut AI Operation",
        )
    };
    let message = qicut_wide(&message_text);
    let title = qicut_wide(title_text);
    let answer = unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } == IDYES;
    let _ = approval.response.send(answer);
}

unsafe fn qicut_agent_show_run_log(hwnd: HWND) {
    let runs = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            let session_id = state.active_session_id.as_deref()?;
            state
                .sessions
                .iter()
                .find(|session| session.id == session_id)
                .map(|session| session.runs.clone())
        });
    let Some(runs) = runs else {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Open a QiCut project session to inspect its AI run log.",
            )
        };
        return;
    };
    if runs.is_empty() {
        unsafe { qicut_agent_append_message(hwnd, "This QiCut AI session has no saved runs yet.") };
        return;
    }
    let mut report = String::from("QiCut AI and local agent run history (latest 3)\n\n");
    for run in runs.iter().take(3) {
        report.push_str(&format!(
            "{} · {} / {}\nPrompt: {}\n",
            run.status,
            qicut_agent_truncate(&run.service_name, 120),
            qicut_agent_truncate(&run.model, 200),
            qicut_agent_truncate(&run.prompt, 600)
        ));
        if let Some(reply) = run.reply.as_deref() {
            report.push_str(&format!("Reply: {}\n", qicut_agent_truncate(reply, 800)));
        }
        if let Some(error) = run.error.as_deref() {
            report.push_str(&format!("Error: {}\n", qicut_agent_truncate(error, 600)));
        }
        for event in run.events.iter().rev().take(4).rev() {
            report.push_str(&format!(
                "  Operation {} · approval={} · status={}\n  args: {}\n  result: {}\n",
                qicut_agent_truncate(&event.tool_name, 180),
                event.approval,
                event.status,
                qicut_agent_truncate(&event.arguments_json, 320),
                qicut_agent_truncate(&event.result, 320)
            ));
        }
        report.push('\n');
    }
    let title = qicut_wide("QiCut AI Run Log");
    let message = qicut_wide(&qicut_agent_truncate(&report, 12_000));
    unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe fn qicut_agent_complete_turn(hwnd: HWND) {
    let shared = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| Arc::clone(&state.shared_result))
        });
    let Some(result) =
        shared.and_then(|shared| shared.lock().ok().and_then(|mut result| result.take()))
    else {
        return;
    };
    let run_context = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|mut windows| {
            let state = windows.get_mut(&(hwnd as isize))?;
            Some((state.pending_run.take()?, state.session_store.clone()?))
        });
    let run_save_error = run_context.and_then(|(run_log, store)| {
        let mut run = run_log.lock().ok()?;
        run.finished_at_unix_ms = Some(qicut_agent_session_store::qicut_agent_now_ms());
        match &result {
            Ok(turn) => {
                run.status = "succeeded".to_owned();
                run.reply = turn
                    .messages
                    .iter()
                    .rev()
                    .find(|message| {
                        message.get("role").and_then(Value::as_str) == Some("assistant")
                    })
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                run.error = None;
            }
            Err(error) => {
                run.status = if error.to_ascii_lowercase().contains("cancel") {
                    "cancelled"
                } else {
                    "failed"
                }
                .to_owned();
                run.error = Some(error.clone());
                run.reply = None;
            }
        }
        match store.save_run(run.clone()) {
            Ok(snapshot) => {
                if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.sessions = snapshot.sessions;
                    state.active_session_id = snapshot.active_session_id;
                }
                None
            }
            Err(error) => Some(format!("QiCut AI run log could not be finalized: {error}")),
        }
    });
    let persistence = if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.pending = false;
        state.streaming_text_started = false;
        let prompt = state.pending_prompt.take().unwrap_or_default();
        match result {
            Ok(turn) => {
                state.agent_sessions = turn.agent_sessions.clone();
                state.messages = turn.messages;
                qicut_agent_clear_attachment_draft(state);
                if state.session_title == "New session" {
                    state.session_title = qicut_agent_session_title(&prompt);
                }
                state.transcript = qicut_agent_session_transcript(&state.messages);
                if !turn.tool_summary.is_empty() {
                    state.transcript.push_str(&turn.tool_summary);
                    state.transcript.push_str("\r\n\r\n");
                }
                state
                    .session_store
                    .clone()
                    .zip(state.active_session_id.clone())
                    .map(|(store, session_id)| {
                        (
                            store,
                            session_id,
                            state.session_title.clone(),
                            state.messages.clone(),
                            state.agent_sessions.clone(),
                        )
                    })
            }
            Err(error) => {
                state.transcript.push_str("QiCut AI error: ");
                state.transcript.push_str(&error);
                state.transcript.push_str("\r\n\r\n");
                None
            }
        }
    } else {
        None
    };
    let session_save_error =
        persistence.and_then(|(store, session_id, title, messages, agent_sessions)| {
            match store.save_session(&session_id, &title, &messages, agent_sessions) {
                Ok(snapshot) => {
                    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                        && let Ok(mut windows) = windows.lock()
                        && let Some(state) = windows.get_mut(&(hwnd as isize))
                    {
                        state.sessions = snapshot.sessions;
                        state.active_session_id = snapshot.active_session_id;
                    }
                    None
                }
                Err(error) => Some(format!("QiCut AI response could not be saved: {error}")),
            }
        });
    if let Some(error) = run_save_error {
        unsafe { qicut_agent_append_message(hwnd, &error) };
    }
    if let Some(error) = session_save_error {
        unsafe { qicut_agent_append_message(hwnd, &error) };
    }
    qicut_agent_set_pending(hwnd, false);
    unsafe { qicut_agent_sync_attachments(hwnd) };
    unsafe { qicut_agent_sync_transcript(hwnd) };
}

unsafe fn qicut_agent_clear(hwnd: HWND) {
    let selection = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            let state = windows.get(&(hwnd as isize))?;
            Some((
                state.pending,
                state.session_store.clone(),
                state.active_session_id.clone(),
                state.session_title.clone(),
            ))
        });
    let Some((pending, store, active_id, title)) = selection else {
        return;
    };
    if pending {
        unsafe {
            qicut_agent_append_message(
                hwnd,
                "Wait for the current request before clearing the session.",
            )
        };
        return;
    }
    if let (Some(store), Some(active_id)) = (store, active_id) {
        match store.save_session(&active_id, &title, &[], Vec::new()) {
            Ok(snapshot) => {
                if let Some(windows) = QICUT_AGENT_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                    && let Some(state) = windows.get_mut(&(hwnd as isize))
                {
                    state.messages.clear();
                    state.agent_sessions.clear();
                    state.sessions = snapshot.sessions;
                    state.transcript =
                        "QiCut AI session cleared. The next request starts a new conversation.\r\n\r\n"
                            .to_owned();
                    qicut_agent_clear_attachment_draft(state);
                }
            }
            Err(error) => {
                unsafe {
                    qicut_agent_append_message(
                        hwnd,
                        &format!("Could not clear the saved QiCut AI session: {error}"),
                    );
                }
                return;
            }
        }
    } else if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.messages.clear();
        state.transcript.clear();
        state.transcript.push_str(
            "QiCut AI session cleared. The next request starts a new conversation.\r\n\r\n",
        );
        qicut_agent_clear_attachment_draft(state);
    }
    unsafe { qicut_agent_fill_session_combo(hwnd) };
    unsafe { qicut_agent_sync_attachments(hwnd) };
    unsafe { qicut_agent_sync_transcript(hwnd) };
}

unsafe fn qicut_agent_cancel(hwnd: HWND) {
    if let Some((cancelled, mcp_process_slot)) = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows.get(&(hwnd as isize)).map(|state| {
                (
                    Arc::clone(&state.cancelled),
                    Arc::clone(&state.mcp_process_slot),
                )
            })
        })
    {
        cancelled.store(true, Ordering::Relaxed);
        qicut_agent_runtime::qicut_agent_cancel_mcp_process(&mcp_process_slot);
    }
}

fn qicut_agent_set_pending(hwnd: HWND, pending: bool) {
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        state.pending = pending;
        if !pending {
            state.pending_prompt = None;
            state.pending_run = None;
        }
    }
    unsafe {
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_SEND)),
            i32::from(!pending),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CLEAR)),
            i32::from(!pending),
        );
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CANCEL)),
            i32::from(pending),
        );
        let model_discovery_pending = QICUT_AGENT_WINDOWS
            .get()
            .and_then(|windows| windows.lock().ok())
            .and_then(|windows| {
                windows
                    .get(&(hwnd as isize))
                    .map(|state| state.pending_model_service_id.is_some())
            })
            .unwrap_or(false);
        EnableWindow(
            GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_CANCEL)),
            i32::from(pending || model_discovery_pending),
        );
        for control in [
            QICUT_AGENT_CONTROL_SERVICE,
            QICUT_AGENT_CONTROL_MODEL,
            QICUT_AGENT_CONTROL_DISCOVER_MODELS,
            QICUT_AGENT_CONTROL_MANAGE_SERVICES,
        ] {
            EnableWindow(
                GetDlgItem(hwnd, i32::from(control)),
                i32::from(!pending && !model_discovery_pending),
            );
        }
        for control in [
            QICUT_AGENT_CONTROL_SESSION,
            QICUT_AGENT_CONTROL_NEW_SESSION,
            QICUT_AGENT_CONTROL_DELETE_SESSION,
            QICUT_AGENT_CONTROL_PROMPT,
        ] {
            EnableWindow(GetDlgItem(hwnd, i32::from(control)), i32::from(!pending));
        }
        qicut_agent_fill_session_combo(hwnd);
    }
    unsafe { qicut_agent_sync_attachments(hwnd) };
}

unsafe fn qicut_agent_append_message(hwnd: HWND, message: &str) {
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
    {
        if !state.transcript.is_empty() && !state.transcript.ends_with("\r\n\r\n") {
            state.transcript.push_str("\r\n\r\n");
        }
        state.transcript.push_str(message);
        state.transcript.push_str("\r\n\r\n");
        state.transcript = qicut_agent_trim_text(&state.transcript);
    }
    unsafe { qicut_agent_sync_transcript(hwnd) };
}

unsafe fn qicut_agent_flush_stream(hwnd: HWND) {
    let chunks = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| Arc::clone(&state.stream_chunks))
        })
        .and_then(|chunks| {
            chunks
                .lock()
                .ok()
                .map(|mut chunks| std::mem::take(&mut *chunks))
        });
    let Some(chunks) = chunks else {
        return;
    };
    if chunks.is_empty() {
        return;
    }
    let text = chunks.concat();
    if let Some(windows) = QICUT_AGENT_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
        && let Some(state) = windows.get_mut(&(hwnd as isize))
        && state.pending
    {
        if !state.streaming_text_started {
            state.transcript = qicut_agent_session_transcript(&state.messages);
            if let Some(prompt) = state.pending_prompt.as_deref() {
                state.transcript.push_str("You: ");
                state.transcript.push_str(prompt);
                state.transcript.push_str(&qicut_agent_attachment_summary(
                    &state.attachments,
                    &state.text_attachments,
                ));
                state.transcript.push_str("\r\n\r\nQiCut: ");
            }
            state.streaming_text_started = true;
        }
        state.transcript.push_str(&text);
        state.transcript = qicut_agent_trim_text(&state.transcript);
    }
    unsafe { qicut_agent_sync_transcript(hwnd) };
}

unsafe fn qicut_agent_sync_transcript(hwnd: HWND) {
    let transcript = QICUT_AGENT_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .and_then(|windows| {
            windows
                .get(&(hwnd as isize))
                .map(|state| state.transcript.clone())
        });
    if let Some(transcript) = transcript {
        let text = qicut_wide(&transcript);
        let control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_AGENT_CONTROL_TRANSCRIPT)) };
        unsafe {
            SetWindowTextW(control, text.as_ptr());
            SendMessageW(control, EM_SETSEL, usize::MAX, usize::MAX as isize);
            SendMessageW(control, EM_SCROLLCARET, 0, 0);
        }
    }
}

unsafe fn qicut_agent_read_text(hwnd: HWND, control_id: u16) -> String {
    let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let copied = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    buffer.truncate(copied.max(0) as usize);
    String::from_utf16_lossy(&buffer)
}

fn qicut_agent_trim_text(text: &str) -> String {
    if text.len() <= QICUT_AGENT_TRANSCRIPT_LIMIT {
        return text.to_owned();
    }
    let mut start = text.len() - QICUT_AGENT_TRANSCRIPT_LIMIT;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

fn qicut_agent_session_transcript(messages: &[Value]) -> String {
    let mut transcript = String::new();
    for message in messages {
        let role = message.get("role").and_then(Value::as_str);
        let label = match role {
            Some("user") => "You",
            Some("assistant") => "QiCut",
            _ => continue,
        };
        let Some(content) = message.get("content").and_then(Value::as_str) else {
            continue;
        };
        let content = content.trim();
        if content.is_empty() {
            continue;
        }
        transcript.push_str(label);
        transcript.push_str(": ");
        transcript.push_str(content);
        transcript.push_str("\r\n\r\n");
    }
    qicut_agent_trim_text(&transcript)
}

fn qicut_agent_session_title(prompt: &str) -> String {
    let title = prompt
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    let title = title.trim();
    if title.is_empty() {
        return "New session".to_owned();
    }
    let mut characters = title.chars();
    let truncated = characters.by_ref().take(56).collect::<String>();
    if characters.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

fn qicut_agent_truncate(text: &str, limit: usize) -> String {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == text.len() {
        text.to_owned()
    } else {
        format!("{}…", &text[..end])
    }
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

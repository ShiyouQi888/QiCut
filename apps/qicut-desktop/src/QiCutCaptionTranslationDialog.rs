//! Native provider-backed translation dialog for QiCut caption tracks.

use std::{
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
    thread,
};

use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::DRAWITEMSTRUCT,
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            BS_OWNERDRAW, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE,
            CBS_AUTOHSCROLL, CBS_DROPDOWN, CBS_DROPDOWNLIST, CBS_HASSTRINGS, CS_HREDRAW,
            CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, GetClientRect, GetDlgItem,
            GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, LoadCursorW, MoveWindow, PostMessageW,
            RegisterClassW, SW_HIDE, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowTextW,
            ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
            WM_CTLCOLORSTATIC, WM_DRAWITEM, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD,
            WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            WS_VSCROLL,
        },
    },
};

use super::{qicut_agent_workspace, qicut_caption_browser, qicut_editor};

const QICUT_CAPTION_TRANSLATION_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 67, 97, 112, 116, 105, 111, 110, 84, 114, 97, 110, 115, 108, 97, 116,
    105, 111, 110, 68, 105, 97, 108, 111, 103, 0,
];
const QICUT_CAPTION_TRANSLATION_FINISHED: u32 = 0x8000 + 84;
const QICUT_CAPTION_TRANSLATION_CBN_SELCHANGE: u16 = CBN_SELCHANGE as u16;
const QICUT_CAPTION_TRANSLATION_TARGET: u16 = 4601;
const QICUT_CAPTION_TRANSLATION_SERVICE: u16 = 4602;
const QICUT_CAPTION_TRANSLATION_PROVIDER: u16 = 4603;
const QICUT_CAPTION_TRANSLATION_MODEL: u16 = 4604;
const QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE: u16 = 4605;
const QICUT_CAPTION_TRANSLATION_TRACK_NAME: u16 = 4606;
const QICUT_CAPTION_TRANSLATION_INSTRUCTIONS: u16 = 4607;
const QICUT_CAPTION_TRANSLATION_STATUS: u16 = 4608;
const QICUT_CAPTION_TRANSLATION_PATH: u16 = 4609;
const QICUT_CAPTION_TRANSLATION_RUN: u16 = 4610;
const QICUT_CAPTION_TRANSLATION_CLOSE: u16 = 4611;
const QICUT_CAPTION_TRANSLATION_TARGET_LABEL: u16 = 4621;
const QICUT_CAPTION_TRANSLATION_SERVICE_LABEL: u16 = 4622;
const QICUT_CAPTION_TRANSLATION_PROVIDER_LABEL: u16 = 4623;
const QICUT_CAPTION_TRANSLATION_MODEL_LABEL: u16 = 4624;
const QICUT_CAPTION_TRANSLATION_SOURCE_LABEL: u16 = 4625;
const QICUT_CAPTION_TRANSLATION_NAME_LABEL: u16 = 4626;
const QICUT_CAPTION_TRANSLATION_INSTRUCTIONS_LABEL: u16 = 4627;
const QICUT_CAPTION_TRANSLATION_INFO: u16 = 4628;
const QICUT_CAPTION_TRANSLATION_PATH_LABEL: u16 = 4629;

const QICUT_CAPTION_TRANSLATION_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("zh", "简体中文"),
    ("zh-TW", "繁體中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("ar", "العربية"),
    ("hi", "हिन्दी"),
    ("id", "Bahasa Indonesia"),
    ("vi", "Tiếng Việt"),
    ("th", "ไทย"),
    ("it", "Italiano"),
];

static QICUT_CAPTION_TRANSLATION_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CAPTION_TRANSLATION_CONTEXT: OnceLock<Mutex<Option<QiCutCaptionTranslationState>>> =
    OnceLock::new();

#[derive(Clone)]
struct QiCutCaptionTranslationProvider {
    id: String,
    name: String,
    models: Vec<String>,
}

struct QiCutCaptionTranslationState {
    parent: isize,
    window: isize,
    source: qicut_editor::QiCutCaptionTranscriptSnapshot,
    services: Vec<qicut_agent_workspace::QiCutCaptionTranslationService>,
    providers: Vec<QiCutCaptionTranslationProvider>,
    busy: bool,
}

struct QiCutCaptionTranslationFinished {
    result: Result<String, String>,
}

pub(super) fn qicut_open(
    parent: HWND,
    source: qicut_editor::QiCutCaptionTranscriptSnapshot,
    services: Vec<qicut_agent_workspace::QiCutCaptionTranslationService>,
    catalog: Value,
) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_caption_translation_context()
        .lock()
        .map_err(|_| "QiCut caption translation state is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }
    let providers = qicut_caption_translation_providers(&catalog)?;
    *qicut_caption_translation_context()
        .lock()
        .map_err(|_| "QiCut caption translation state is unavailable".to_owned())? =
        Some(QiCutCaptionTranslationState {
            parent: parent as isize,
            window: 0,
            source,
            services,
            providers,
            busy: false,
        });

    let title = qicut_wide("QiCut — Translate Captions");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_CAPTION_TRANSLATION_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            640,
            650,
            parent,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if window.is_null() {
        *qicut_caption_translation_context()
            .lock()
            .map_err(|_| "QiCut caption translation state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's caption translation dialog".to_owned());
    }
    if let Ok(mut state) = qicut_caption_translation_context().lock()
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

fn qicut_register_class() -> Result<(), String> {
    QICUT_CAPTION_TRANSLATION_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_caption_translation_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: super::qicut_native_dialog_theme::qicut_native_dialog_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_CAPTION_TRANSLATION_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&class) } == 0 {
                return Err(
                    "Windows could not register QiCut's caption translation dialog".to_owned(),
                );
            }
            Ok(())
        })
        .clone()
}

fn qicut_caption_translation_context() -> &'static Mutex<Option<QiCutCaptionTranslationState>> {
    QICUT_CAPTION_TRANSLATION_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_caption_translation_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_layout_controls(window);
                qicut_sync_model_choices(window);
                qicut_set_busy(window, false);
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
                    (
                        QICUT_CAPTION_TRANSLATION_PROVIDER,
                        QICUT_CAPTION_TRANSLATION_CBN_SELCHANGE,
                    ) => {
                        qicut_sync_model_choices(window);
                        0
                    }
                    (QICUT_CAPTION_TRANSLATION_RUN, 0) => {
                        qicut_start(window);
                        0
                    }
                    (QICUT_CAPTION_TRANSLATION_CLOSE, 0) => {
                        if !qicut_is_busy() {
                            qicut_close(window);
                        }
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                super::qicut_native_dialog_theme::qicut_native_dialog_control_color(message, wparam)
                    .unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
            }
            WM_DRAWITEM => {
                if super::qicut_native_dialog_theme::qicut_native_dialog_draw_button(
                    lparam as *const DRAWITEMSTRUCT,
                    QICUT_CAPTION_TRANSLATION_RUN,
                ) {
                    1
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            QICUT_CAPTION_TRANSLATION_FINISHED => {
                qicut_finish(window, lparam);
                0
            }
            WM_CLOSE => {
                if !qicut_is_busy() {
                    qicut_close(window);
                }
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
    let edit_class = qicut_wide("EDIT");
    let combo_class = qicut_wide("COMBOBOX");
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CAPTION_TRANSLATION_INFO, ""),
        (QICUT_CAPTION_TRANSLATION_TARGET_LABEL, "Translate to"),
        (QICUT_CAPTION_TRANSLATION_SERVICE_LABEL, "Service"),
        (QICUT_CAPTION_TRANSLATION_PROVIDER_LABEL, "Provider"),
        (QICUT_CAPTION_TRANSLATION_MODEL_LABEL, "Model"),
        (QICUT_CAPTION_TRANSLATION_PATH_LABEL, "Endpoint path"),
        (QICUT_CAPTION_TRANSLATION_SOURCE_LABEL, "Source language"),
        (QICUT_CAPTION_TRANSLATION_NAME_LABEL, "New track name"),
        (QICUT_CAPTION_TRANSLATION_INSTRUCTIONS_LABEL, "Instructions"),
        (QICUT_CAPTION_TRANSLATION_STATUS, ""),
    ] {
        let text = qicut_wide(label);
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
    for (id, style) in [
        (
            QICUT_CAPTION_TRANSLATION_TARGET,
            CBS_DROPDOWNLIST | CBS_HASSTRINGS,
        ),
        (
            QICUT_CAPTION_TRANSLATION_SERVICE,
            CBS_DROPDOWNLIST | CBS_HASSTRINGS,
        ),
        (
            QICUT_CAPTION_TRANSLATION_PROVIDER,
            CBS_DROPDOWNLIST | CBS_HASSTRINGS,
        ),
        (
            QICUT_CAPTION_TRANSLATION_MODEL,
            CBS_DROPDOWN | CBS_AUTOHSCROLL | CBS_HASSTRINGS,
        ),
    ] {
        let combo = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                combo_class.as_ptr(),
                qicut_wide("").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style as u32,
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
        if combo.is_null() {
            qicut_write_status(window, "Windows could not create the translation options");
        }
    }
    for (id, multiline) in [
        (QICUT_CAPTION_TRANSLATION_PATH, false),
        (QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE, false),
        (QICUT_CAPTION_TRANSLATION_TRACK_NAME, false),
        (QICUT_CAPTION_TRANSLATION_INSTRUCTIONS, true),
    ] {
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | if multiline {
                ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | WS_VSCROLL
            } else {
                ES_AUTOHSCROLL as u32
            };
        let control = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                qicut_wide("").as_ptr(),
                style,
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
        if control.is_null() {
            qicut_write_status(window, "Windows could not create a translation text field");
        }
    }
    for (id, label) in [
        (QICUT_CAPTION_TRANSLATION_RUN, "Translate track"),
        (QICUT_CAPTION_TRANSLATION_CLOSE, "Close"),
    ] {
        let text = qicut_wide(label);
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
    qicut_fill_options(window);
}

fn qicut_fill_options(window: HWND) {
    let Ok(state) = qicut_caption_translation_context().lock() else {
        return;
    };
    let Some(state) = state.as_ref() else {
        return;
    };
    let information = qicut_wide(
        "The source track stays unchanged. QiCut adds the translated cues as a new track.",
    );
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_INFO)),
            information.as_ptr(),
        )
    };
    let target = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_TARGET)) };
    for (code, name) in QICUT_CAPTION_TRANSLATION_LANGUAGES {
        let label = qicut_wide(&format!("{name} ({code})"));
        unsafe { SendMessageW(target, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    let source_code = state
        .source
        .track
        .caption_language
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let target_code = if source_code.starts_with("zh") {
        "en"
    } else {
        "zh"
    };
    if let Some(index) = QICUT_CAPTION_TRANSLATION_LANGUAGES
        .iter()
        .position(|(code, _)| *code == target_code)
    {
        unsafe { SendMessageW(target, CB_SETCURSEL, index, 0) };
    }

    let service = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_SERVICE)) };
    if state.services.is_empty() {
        let label = qicut_wide("No saved HTTP services");
        unsafe { SendMessageW(service, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
        unsafe { SendMessageW(service, CB_SETCURSEL, 0, 0) };
    } else {
        for entry in &state.services {
            let credential = if entry.has_key {
                " · credential saved"
            } else {
                " · no key"
            };
            let label = qicut_wide(&format!("{} · {}{credential}", entry.name, entry.id));
            unsafe { SendMessageW(service, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
        }
        unsafe { SendMessageW(service, CB_SETCURSEL, 0, 0) };
    }

    let provider = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_PROVIDER)) };
    for entry in &state.providers {
        let label = qicut_wide(&entry.name);
        unsafe { SendMessageW(provider, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    if let Some(index) = state
        .providers
        .iter()
        .position(|entry| entry.id == "openai_compatible")
    {
        unsafe { SendMessageW(provider, CB_SETCURSEL, index, 0) };
    } else if !state.providers.is_empty() {
        unsafe { SendMessageW(provider, CB_SETCURSEL, 0, 0) };
    }

    if let Some(language) = state.source.track.caption_language.as_deref() {
        let language = qicut_wide(language);
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE)),
                language.as_ptr(),
            )
        };
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let label_width = 132;
    let left = 22;
    let control_left = left + label_width;
    let control_width = (width - control_left - 22).max(1);
    for (id, y, h) in [
        (QICUT_CAPTION_TRANSLATION_TARGET_LABEL, 52, 26),
        (QICUT_CAPTION_TRANSLATION_SERVICE_LABEL, 98, 26),
        (QICUT_CAPTION_TRANSLATION_PROVIDER_LABEL, 144, 26),
        (QICUT_CAPTION_TRANSLATION_MODEL_LABEL, 190, 26),
        (QICUT_CAPTION_TRANSLATION_PATH_LABEL, 236, 26),
        (QICUT_CAPTION_TRANSLATION_SOURCE_LABEL, 282, 26),
        (QICUT_CAPTION_TRANSLATION_NAME_LABEL, 328, 26),
        (QICUT_CAPTION_TRANSLATION_INSTRUCTIONS_LABEL, 374, 26),
    ] {
        unsafe {
            MoveWindow(
                GetDlgItem(window, i32::from(id)),
                left,
                y,
                label_width - 8,
                h,
                1,
            )
        };
    }
    for (id, y) in [
        (QICUT_CAPTION_TRANSLATION_TARGET, 48),
        (QICUT_CAPTION_TRANSLATION_SERVICE, 94),
        (QICUT_CAPTION_TRANSLATION_PROVIDER, 140),
        (QICUT_CAPTION_TRANSLATION_MODEL, 186),
        (QICUT_CAPTION_TRANSLATION_PATH, 232),
        (QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE, 278),
        (QICUT_CAPTION_TRANSLATION_TRACK_NAME, 324),
    ] {
        unsafe {
            MoveWindow(
                GetDlgItem(window, i32::from(id)),
                control_left,
                y,
                control_width,
                30,
                1,
            )
        };
    }
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_INFO)),
            left,
            12,
            width - left * 2,
            34,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_INSTRUCTIONS)),
            control_left,
            370,
            control_width,
            96,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_STATUS)),
            left,
            474,
            width - left * 2,
            (height - 544).max(30),
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_RUN)),
            width - 248,
            height - 48,
            138,
            30,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_CLOSE)),
            width - 96,
            height - 48,
            74,
            30,
            1,
        );
    }
}

fn qicut_sync_model_choices(window: HWND) {
    let (provider_index, providers) = {
        let Some(state) = qicut_caption_translation_context()
            .lock()
            .ok()
            .and_then(|state| state.as_ref().map(|state| state.providers.clone()))
        else {
            return;
        };
        let provider = unsafe {
            SendMessageW(
                GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_PROVIDER)),
                CB_GETCURSEL,
                0,
                0,
            )
        };
        (provider, state)
    };
    let Some(provider) = usize::try_from(provider_index)
        .ok()
        .and_then(|index| providers.get(index))
    else {
        return;
    };
    let path_visibility = if provider.id == "openai_compatible" {
        SW_SHOW
    } else {
        SW_HIDE
    };
    unsafe {
        ShowWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_PATH_LABEL)),
            path_visibility,
        );
        ShowWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_PATH)),
            path_visibility,
        );
    }
    let model = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_MODEL)) };
    unsafe { SendMessageW(model, CB_RESETCONTENT, 0, 0) };
    for option in &provider.models {
        let label = qicut_wide(option);
        unsafe { SendMessageW(model, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    if !provider.models.is_empty() {
        unsafe { SendMessageW(model, CB_SETCURSEL, 0, 0) };
    } else {
        let empty = qicut_wide("");
        unsafe { SetWindowTextW(model, empty.as_ptr()) };
    }
    let has_service = qicut_caption_translation_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| !state.services.is_empty()))
        .unwrap_or(false);
    let status = if !has_service {
        "No service is configured. Add an HTTP service from File → AI and Media Services."
    } else if provider.id == "openai_compatible" {
        "Enter a compatible model ID. Endpoint path is optional; blank uses /v1/chat/completions."
    } else {
        "The fixed native route only accepts one of the listed models and its matching service."
    };
    qicut_write_status(window, status);
}

fn qicut_start(window: HWND) {
    let (source, service, provider, target_language) = {
        let Ok(state) = qicut_caption_translation_context().lock() else {
            return;
        };
        let Some(state) = state.as_ref() else {
            return;
        };
        if state.busy {
            return;
        }
        let service_index = unsafe {
            SendMessageW(
                GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_SERVICE)),
                CB_GETCURSEL,
                0,
                0,
            )
        };
        let provider_index = unsafe {
            SendMessageW(
                GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_PROVIDER)),
                CB_GETCURSEL,
                0,
                0,
            )
        };
        let target_index = unsafe {
            SendMessageW(
                GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_TARGET)),
                CB_GETCURSEL,
                0,
                0,
            )
        };
        let Some(service) = usize::try_from(service_index)
            .ok()
            .and_then(|index| state.services.get(index))
        else {
            qicut_write_status(window, "Choose a configured QiCut service");
            return;
        };
        let Some(provider) = usize::try_from(provider_index)
            .ok()
            .and_then(|index| state.providers.get(index))
        else {
            qicut_write_status(window, "Choose a translation provider");
            return;
        };
        let Some((target_code, _)) = usize::try_from(target_index)
            .ok()
            .and_then(|index| QICUT_CAPTION_TRANSLATION_LANGUAGES.get(index))
        else {
            qicut_write_status(window, "Choose a target language");
            return;
        };
        (
            state.source.clone(),
            service.clone(),
            provider.id.clone(),
            (*target_code).to_owned(),
        )
    };
    let model = qicut_read_text(window, QICUT_CAPTION_TRANSLATION_MODEL);
    if model.trim().is_empty() {
        qicut_write_status(window, "Enter or choose a model ID");
        return;
    }
    let source_language = qicut_read_text(window, QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE);
    let track_name = qicut_read_text(window, QICUT_CAPTION_TRANSLATION_TRACK_NAME);
    let instructions = qicut_read_text(window, QICUT_CAPTION_TRANSLATION_INSTRUCTIONS);
    let path = if provider == "openai_compatible" {
        qicut_read_text(window, QICUT_CAPTION_TRANSLATION_PATH)
    } else {
        String::new()
    };
    if path.chars().count() > 8192 {
        qicut_write_status(window, "Endpoint path is limited to 8192 characters");
        return;
    }
    if path.chars().any(char::is_control) {
        qicut_write_status(window, "Endpoint path cannot contain control characters");
        return;
    }
    let (operation_id, output_track_id) = match qicut_operation_ids() {
        Ok(ids) => ids,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    let mut arguments = json!({
        "project_id": source.project_id,
        "expected_revision": source.revision,
        "operation_id": operation_id,
        "sequence_id": source.sequence_id,
        "track_id": source.track_id,
        "output_track_id": output_track_id,
        "service_id": service.id,
        "provider": provider,
        "model": model.trim(),
        "target_language": target_language,
    });
    if !source_language.trim().is_empty() {
        arguments["source_language"] = json!(source_language.trim());
    }
    if !track_name.trim().is_empty() {
        arguments["output_track_name"] = json!(track_name.trim());
    }
    if !instructions.trim().is_empty() {
        arguments["instructions"] = json!(instructions.trim());
    }
    if !path.trim().is_empty() {
        arguments["path"] = json!(path.trim());
    }
    if let Ok(mut state) = qicut_caption_translation_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.busy = true;
    }
    qicut_set_busy(window, true);
    qicut_write_status(
        window,
        format!(
            "Translating {} cue(s)… QiCut will add a new track after the service responds.",
            source.track.captions.len()
        ),
    );
    let window_handle = window as isize;
    let manifest_path = source.manifest_path.clone();
    let spawned = thread::Builder::new()
        .name("qicut-caption-translation".to_owned())
        .spawn(move || {
            let result = qicut_agent_workspace::qicut_caption_translation_call(
                &manifest_path,
                "caption.translate",
                &arguments,
            )
            .and_then(|response| {
                response
                    .get("translated_track_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| "QiCut MCP did not return the translated track ID".to_owned())
            });
            let completion = Box::new(QiCutCaptionTranslationFinished { result });
            let pointer = Box::into_raw(completion);
            if unsafe {
                PostMessageW(
                    window_handle as HWND,
                    QICUT_CAPTION_TRANSLATION_FINISHED,
                    0,
                    pointer as isize,
                )
            } == 0
            {
                unsafe { drop(Box::from_raw(pointer)) };
            }
        });
    if let Err(error) = spawned {
        if let Ok(mut state) = qicut_caption_translation_context().lock()
            && let Some(state) = state.as_mut()
        {
            state.busy = false;
        }
        qicut_set_busy(window, false);
        qicut_write_status(
            window,
            format!("Could not start caption translation: {error}"),
        );
    }
}

fn qicut_finish(window: HWND, lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let completion = unsafe { Box::from_raw(lparam as *mut QiCutCaptionTranslationFinished) };
    let (parent, source) = {
        let Ok(state) = qicut_caption_translation_context().lock() else {
            qicut_write_status(window, "QiCut caption translation state is unavailable");
            return;
        };
        let Some(state) = state.as_ref() else {
            qicut_write_status(window, "QiCut caption translation dialog is closed");
            return;
        };
        (state.parent as HWND, state.source.clone())
    };
    match completion.result {
        Ok(track_id) => {
            match qicut_caption_browser::qicut_translation_committed(parent, &source, &track_id) {
                Ok(()) => {
                    if let Ok(mut state) = qicut_caption_translation_context().lock()
                        && let Some(state) = state.as_mut()
                    {
                        state.busy = false;
                    }
                    qicut_close(window);
                }
                Err(error) => {
                    if let Ok(mut state) = qicut_caption_translation_context().lock()
                        && let Some(state) = state.as_mut()
                    {
                        state.busy = false;
                    }
                    qicut_set_busy(window, false);
                    qicut_write_status(
                        window,
                        format!(
                            "The translation was submitted, but QiCut could not switch tracks: {error}"
                        ),
                    );
                }
            }
        }
        Err(error) => {
            if let Ok(mut state) = qicut_caption_translation_context().lock()
                && let Some(state) = state.as_mut()
            {
                state.busy = false;
            }
            qicut_set_busy(window, false);
            qicut_write_status(window, error);
        }
    }
}

fn qicut_caption_translation_providers(
    catalog: &Value,
) -> Result<Vec<QiCutCaptionTranslationProvider>, String> {
    let entries = catalog
        .get("catalog")
        .and_then(|catalog| catalog.get("providers"))
        .and_then(Value::as_array)
        .ok_or_else(|| "QiCut MCP returned an invalid translation provider catalog".to_owned())?;
    let providers = entries
        .iter()
        .filter_map(|entry| {
            let id = entry.get("id")?.as_str()?;
            let name = entry.get("name")?.as_str()?;
            if !matches!(id, "openai" | "google" | "openai_compatible") {
                return None;
            }
            let models = entry
                .get("models")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|model| model.get("id")?.as_str().map(str::to_owned))
                .collect();
            Some(QiCutCaptionTranslationProvider {
                id: id.to_owned(),
                name: name.to_owned(),
                models,
            })
        })
        .collect::<Vec<_>>();
    if providers.is_empty() {
        return Err("QiCut MCP returned no supported caption translation providers".to_owned());
    }
    Ok(providers)
}

fn qicut_operation_ids() -> Result<(String, String), String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("Could not create a caption translation operation ID: {error}"))?;
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok((
        format!("desktop_caption_translate_{hex}"),
        format!("caption_translation_{hex}"),
    ))
}

fn qicut_set_busy(window: HWND, busy: bool) {
    let has_services = qicut_caption_translation_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| !state.services.is_empty()))
        .unwrap_or(false);
    for id in [
        QICUT_CAPTION_TRANSLATION_TARGET,
        QICUT_CAPTION_TRANSLATION_SERVICE,
        QICUT_CAPTION_TRANSLATION_PROVIDER,
        QICUT_CAPTION_TRANSLATION_MODEL,
        QICUT_CAPTION_TRANSLATION_PATH,
        QICUT_CAPTION_TRANSLATION_SOURCE_LANGUAGE,
        QICUT_CAPTION_TRANSLATION_TRACK_NAME,
        QICUT_CAPTION_TRANSLATION_INSTRUCTIONS,
        QICUT_CAPTION_TRANSLATION_RUN,
        QICUT_CAPTION_TRANSLATION_CLOSE,
    ] {
        unsafe { EnableWindow(GetDlgItem(window, i32::from(id)), i32::from(!busy)) };
    }
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_RUN)),
            i32::from(!busy && has_services),
        )
    };
}

fn qicut_is_busy() -> bool {
    qicut_caption_translation_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.busy))
        .unwrap_or(false)
}

fn qicut_read_text(window: HWND, id: u16) -> String {
    let control = unsafe { GetDlgItem(window, i32::from(id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let read = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) }.max(0);
    String::from_utf16_lossy(&buffer[..read as usize])
}

fn qicut_write_status(window: HWND, message: impl AsRef<str>) {
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_TRANSLATION_STATUS)) };
    unsafe { SetWindowTextW(status, qicut_wide(message.as_ref()).as_ptr()) };
}

fn qicut_close(window: HWND) {
    unsafe { DestroyWindow(window) };
}

fn qicut_release_window(window: HWND) {
    let parent = {
        let Ok(mut state) = qicut_caption_translation_context().lock() else {
            return;
        };
        let Some(context) = state.as_ref() else {
            return;
        };
        if context.window != window as isize {
            return;
        }
        let parent = context.parent as HWND;
        *state = None;
        parent
    };
    qicut_caption_browser::qicut_translation_dialog_closed(parent);
    unsafe {
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
    }
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

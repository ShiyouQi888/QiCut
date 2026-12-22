//! Native project-version history window for QiCut.

use std::{
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_core::{
    QiCutProjectStore, QiCutProjectVersionBranchCatalog, QiCutProjectVersionFileChangeKind,
    QiCutProjectVersionFileKind, QiCutProjectVersionGcPreview, QiCutProjectVersionInfo,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        Gdi::{
            BeginPaint, CreateFontIndirectW, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS,
            DT_SINGLELINE, DT_VCENTER, DrawTextW, EndPaint, FillRect, FrameRect, GetStockObject,
            HDC, HFONT, LOGFONTW, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode, SetTextColor,
            TRANSPARENT,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::{
            BS_OWNERDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
            GetDlgCtrlID, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, KillTimer,
            LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOTIFY,
            LoadCursorW, MB_ICONWARNING, MB_YESNO, MessageBoxW, MoveWindow, PostMessageW,
            RegisterClassW, SW_SHOW, SendMessageW, SetTimer, SetWindowTextW, ShowWindow, WM_APP,
            WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
            WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_NCDESTROY,
            WM_PAINT, WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{qicut_editor, qicut_wide};

const QICUT_PROJECT_VERSION_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 80, 114, 111, 106, 101, 99, 116, 86, 101, 114, 115, 105, 111, 110, 72,
    105, 115, 116, 111, 114, 121, 87, 105, 110, 100, 111, 119, 0,
];
const QICUT_PROJECT_VERSION_PROJECT_LABEL: u16 = 4820;
const QICUT_PROJECT_VERSION_NAME_EDIT: u16 = 4821;
const QICUT_PROJECT_VERSION_SAVE: u16 = 4822;
const QICUT_PROJECT_VERSION_LIST: u16 = 4823;
const QICUT_PROJECT_VERSION_DETAILS: u16 = 4824;
const QICUT_PROJECT_VERSION_STATUS: u16 = 4825;
const QICUT_PROJECT_VERSION_INCLUDE_DELETED: u16 = 4826;
const QICUT_PROJECT_VERSION_REFRESH: u16 = 4827;
const QICUT_PROJECT_VERSION_RESTORE: u16 = 4828;
const QICUT_PROJECT_VERSION_DELETE_RECOVER: u16 = 4829;
const QICUT_PROJECT_VERSION_CLOSE: u16 = 4830;
const QICUT_PROJECT_VERSION_COMPARE: u16 = 4831;
const QICUT_PROJECT_VERSION_PURGE: u16 = 4832;
const QICUT_PROJECT_VERSION_BRANCH_CREATE: u16 = 4833;
const QICUT_PROJECT_VERSION_BRANCH_LIST: u16 = 4834;
const QICUT_PROJECT_VERSION_BRANCH_SWITCH: u16 = 4835;
const QICUT_PROJECT_VERSION_TIMER: usize = 1;
const QICUT_PROJECT_VERSION_COMPARE_FINISHED_MESSAGE: u32 = WM_APP + 0x241;
const QICUT_PROJECT_VERSION_GC_PREVIEW_MESSAGE: u32 = WM_APP + 0x242;
const QICUT_PROJECT_VERSION_GC_FINISHED_MESSAGE: u32 = WM_APP + 0x243;
const QICUT_PROJECT_VERSION_LIST_CHANGED: u16 = LBN_SELCHANGE as u16;

static QICUT_PROJECT_VERSION_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_PROJECT_VERSION_CONTEXT: OnceLock<Mutex<Option<QiCutProjectVersionDialogState>>> =
    OnceLock::new();
static QICUT_PROJECT_VERSION_BRUSHES: OnceLock<QiCutProjectVersionBrushes> = OnceLock::new();
static QICUT_PROJECT_VERSION_FONT: OnceLock<isize> = OnceLock::new();

struct QiCutProjectVersionBrushes {
    panel: isize,
    field: isize,
    border: isize,
    accent: isize,
    accent_pressed: isize,
    disabled: isize,
}

struct QiCutProjectVersionDialogState {
    parent: isize,
    window: isize,
    store: QiCutProjectStore,
    project_id: String,
    project_name: String,
    project_revision: u64,
    versions: Vec<QiCutProjectVersionInfo>,
    branches: QiCutProjectVersionBranchCatalog,
    selected_version_id: Option<String>,
    selected_branch_id: String,
    include_deleted: bool,
    operation_running: bool,
    comparison_running: bool,
    comparison_result: Option<Result<String, String>>,
    gc_running: bool,
    gc_preview_result: Option<Result<QiCutProjectVersionGcPreview, String>>,
    gc_result: Option<Result<String, String>>,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err(
            "Wait for the current project operation to finish before opening project history"
                .to_owned(),
        );
    }
    let (store, project) = qicut_editor::qicut_project_store_context()?;
    qicut_register_window_class()?;
    if let Some(state) = qicut_project_version_context()
        .lock()
        .map_err(|_| "QiCut project history is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(state.window as HWND)
        };
        return Ok(());
    }
    let versions = store
        .list_project_versions(false)
        .map_err(|error| error.to_string())?;
    let branches = store
        .list_project_version_branches()
        .map_err(|error| error.to_string())?;
    *qicut_project_version_context()
        .lock()
        .map_err(|_| "QiCut project history is unavailable".to_owned())? =
        Some(QiCutProjectVersionDialogState {
            parent: parent as isize,
            window: 0,
            store,
            project_id: project.project_id.clone(),
            project_name: project.name.clone(),
            project_revision: project.revision,
            versions,
            selected_branch_id: branches.active_branch_id.clone(),
            branches,
            selected_version_id: None,
            include_deleted: false,
            operation_running: false,
            comparison_running: false,
            comparison_result: None,
            gc_running: false,
            gc_preview_result: None,
            gc_result: None,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Project Version History");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_PROJECT_VERSION_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            0,
            0,
            980,
            620,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_project_version_context()
            .lock()
            .map_err(|_| "QiCut project history is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut project history".to_owned());
    }
    if let Ok(mut context) = qicut_project_version_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        qicut_enable_dark_title_bar(window);
        ShowWindow(window, SW_SHOW);
        windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(window);
    }
    Ok(())
}

fn qicut_register_window_class() -> Result<(), String> {
    QICUT_PROJECT_VERSION_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: 0x0002 | 0x0001,
                lpfnWndProc: Some(qicut_project_version_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: qicut_project_version_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_PROJECT_VERSION_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut project history".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_project_version_context() -> &'static Mutex<Option<QiCutProjectVersionDialogState>> {
    QICUT_PROJECT_VERSION_CONTEXT.get_or_init(|| Mutex::new(None))
}

fn qicut_project_version_brushes() -> &'static QiCutProjectVersionBrushes {
    QICUT_PROJECT_VERSION_BRUSHES.get_or_init(|| unsafe {
        QiCutProjectVersionBrushes {
            panel: CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL) as isize,
            field: CreateSolidBrush(super::qicut_workspace_layout::QICUT_PANEL_ALT) as isize,
            border: CreateSolidBrush(super::qicut_workspace_layout::QICUT_BORDER) as isize,
            accent: CreateSolidBrush(super::qicut_workspace_layout::QICUT_ACCENT) as isize,
            accent_pressed: CreateSolidBrush(super::qicut_workspace_layout::QICUT_ACCENT_PRESSED)
                as isize,
            disabled: CreateSolidBrush(super::qicut_workspace_layout::QICUT_TEXT_MUTED) as isize,
        }
    })
}

fn qicut_project_version_panel_brush() -> windows_sys::Win32::Graphics::Gdi::HBRUSH {
    qicut_project_version_brushes().panel as _
}

fn qicut_project_version_field_brush() -> windows_sys::Win32::Graphics::Gdi::HBRUSH {
    qicut_project_version_brushes().field as _
}

fn qicut_project_version_font() -> HFONT {
    *QICUT_PROJECT_VERSION_FONT.get_or_init(|| {
        let mut font = LOGFONTW {
            lfHeight: super::qicut_workspace_layout::QICUT_WORKSPACE_FONT_HEIGHT,
            lfWeight: 400,
            ..LOGFONTW::default()
        };
        font.lfFaceName[..8].copy_from_slice(&[83, 101, 103, 111, 101, 32, 85, 73]);
        unsafe { CreateFontIndirectW(&font) as isize }
    }) as HFONT
}

unsafe fn qicut_enable_dark_title_bar(window: HWND) {
    let enabled = 1i32;
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&enabled as *const i32).cast(),
            std::mem::size_of_val(&enabled) as u32,
        );
    }
}

unsafe extern "system" fn qicut_project_version_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                if let Ok(mut context) = qicut_project_version_context().lock()
                    && let Some(state) = context.as_mut()
                {
                    state.window = window as isize;
                }
                qicut_create_controls(window);
                qicut_render_versions(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_ERASEBKGND => {
                let dc = wparam as HDC;
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                FillRect(dc, &client, qicut_project_version_panel_brush());
                1
            }
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                let id = GetDlgCtrlID(lparam as HWND) as u16;
                SetTextColor(
                    dc,
                    if id == QICUT_PROJECT_VERSION_STATUS {
                        super::qicut_workspace_layout::QICUT_TEXT
                    } else {
                        super::qicut_workspace_layout::QICUT_TEXT_MUTED
                    },
                );
                SetBkMode(dc, TRANSPARENT as i32);
                qicut_project_version_panel_brush() as LRESULT
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wparam as HDC;
                SetTextColor(dc, super::qicut_workspace_layout::QICUT_TEXT);
                SetBkColor(dc, super::qicut_workspace_layout::QICUT_PANEL_ALT);
                qicut_project_version_field_brush() as LRESULT
            }
            WM_CTLCOLORBTN => {
                let dc = wparam as HDC;
                SetTextColor(dc, super::qicut_workspace_layout::QICUT_TEXT);
                SetBkColor(dc, super::qicut_workspace_layout::QICUT_PANEL_ALT);
                qicut_project_version_field_brush() as LRESULT
            }
            WM_DRAWITEM => {
                if qicut_draw_action_button(lparam as *const DRAWITEMSTRUCT) {
                    1
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_COMMAND => qicut_handle_command(window, wparam),
            message if message == QICUT_PROJECT_VERSION_COMPARE_FINISHED_MESSAGE => {
                qicut_show_comparison_result(window);
                0
            }
            message if message == QICUT_PROJECT_VERSION_GC_PREVIEW_MESSAGE => {
                qicut_show_version_gc_preview(window);
                0
            }
            message if message == QICUT_PROJECT_VERSION_GC_FINISHED_MESSAGE => {
                qicut_show_version_gc_result(window);
                0
            }
            WM_TIMER if wparam == QICUT_PROJECT_VERSION_TIMER => {
                qicut_poll_operation(window);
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
            WM_DESTROY => {
                KillTimer(window, QICUT_PROJECT_VERSION_TIMER);
                0
            }
            WM_NCDESTROY => {
                qicut_release_window(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                BeginPaint(window, &mut paint);
                EndPaint(window, &paint);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_controls(window: HWND) {
    let instance = unsafe { GetModuleHandleW(null()) };
    let static_class = qicut_wide("STATIC");
    let edit_class = qicut_wide("EDIT");
    let list_class = qicut_wide("LISTBOX");
    let combo_class = qicut_wide("COMBOBOX");
    let button_class = qicut_wide("BUTTON");
    let label = unsafe {
        CreateWindowExW(
            0,
            static_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_PROJECT_LABEL as usize as *mut _,
            instance,
            null(),
        )
    };
    let edit = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0080,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_NAME_EDIT as usize as *mut _,
            instance,
            null(),
        )
    };
    let list = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            list_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | LBS_HASSTRINGS as u32
                | LBS_NOTIFY as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    let branches = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            combo_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0003,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_BRANCH_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    let details = unsafe {
        CreateWindowExW(
            0,
            static_class.as_ptr(),
            qicut_wide("Select a saved version to see its details.").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_DETAILS as usize as *mut _,
            instance,
            null(),
        )
    };
    let status = unsafe {
        CreateWindowExW(
            0,
            static_class.as_ptr(),
            qicut_wide("Ready").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_PROJECT_VERSION_STATUS as usize as *mut _,
            instance,
            null(),
        )
    };
    if label.is_null()
        || edit.is_null()
        || list.is_null()
        || branches.is_null()
        || details.is_null()
        || status.is_null()
    {
        qicut_set_status(
            window,
            "Windows could not create all project history controls",
        );
    }
    for (id, text) in [
        (QICUT_PROJECT_VERSION_SAVE, "Save current version"),
        (QICUT_PROJECT_VERSION_INCLUDE_DELETED, "Show deleted"),
        (QICUT_PROJECT_VERSION_REFRESH, "Refresh"),
        (QICUT_PROJECT_VERSION_BRANCH_CREATE, "Branch from selected"),
        (QICUT_PROJECT_VERSION_BRANCH_SWITCH, "Switch branch"),
        (QICUT_PROJECT_VERSION_COMPARE, "Compare to prior"),
        (QICUT_PROJECT_VERSION_RESTORE, "Restore selected"),
        (QICUT_PROJECT_VERSION_DELETE_RECOVER, "Delete selected"),
        (QICUT_PROJECT_VERSION_PURGE, "Purge deleted…"),
        (QICUT_PROJECT_VERSION_CLOSE, "Close"),
    ] {
        let text = qicut_wide(text);
        let control = unsafe {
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
            )
        };
        if control.is_null() {
            qicut_set_status(window, "Windows could not create a project history action");
        }
    }
    let font = qicut_project_version_font();
    if !font.is_null() {
        for id in [
            QICUT_PROJECT_VERSION_PROJECT_LABEL,
            QICUT_PROJECT_VERSION_NAME_EDIT,
            QICUT_PROJECT_VERSION_SAVE,
            QICUT_PROJECT_VERSION_LIST,
            QICUT_PROJECT_VERSION_BRANCH_LIST,
            QICUT_PROJECT_VERSION_DETAILS,
            QICUT_PROJECT_VERSION_STATUS,
            QICUT_PROJECT_VERSION_INCLUDE_DELETED,
            QICUT_PROJECT_VERSION_REFRESH,
            QICUT_PROJECT_VERSION_COMPARE,
            QICUT_PROJECT_VERSION_RESTORE,
            QICUT_PROJECT_VERSION_DELETE_RECOVER,
            QICUT_PROJECT_VERSION_PURGE,
            QICUT_PROJECT_VERSION_BRANCH_CREATE,
            QICUT_PROJECT_VERSION_BRANCH_SWITCH,
            QICUT_PROJECT_VERSION_CLOSE,
        ] {
            let control = unsafe { GetDlgItem(window, i32::from(id)) };
            if !control.is_null() {
                unsafe { SendMessageW(control, WM_SETFONT, font as WPARAM, 1) };
            }
        }
    }
    if let Ok(mut context) = qicut_project_version_context().lock()
        && let Some(state) = context.as_mut()
    {
        let suggested_name = format!(
            "{} — revision {}",
            state.project_name, state.project_revision
        );
        let edit = unsafe { GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_NAME_EDIT)) };
        let suggested_name = qicut_wide(&suggested_name);
        unsafe { SetWindowTextW(edit, suggested_name.as_ptr()) };
        qicut_set_status(
            window,
            "Saved versions preserve the complete project and its media.",
        );
        qicut_update_project_label(window, state);
    }
    unsafe { qicut_layout_controls(window) };
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    let margin = 20;
    let inner_width = (width - margin * 2).max(260);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PROJECT_LABEL)),
            margin,
            16,
            inner_width,
            26,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_NAME_EDIT)),
            margin,
            54,
            (inner_width - 154).max(100),
            34,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_SAVE)),
            margin + inner_width - 146,
            54,
            146,
            34,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_LIST)),
            margin,
            102,
            (inner_width - 268).max(160),
            34,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_CREATE)),
            margin + inner_width - 260,
            102,
            154,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_SWITCH)),
            margin + inner_width - 98,
            102,
            98,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_LIST)),
            margin,
            144,
            inner_width,
            (height - 294).max(120),
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_DETAILS)),
            margin,
            height - 140,
            inner_width,
            26,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_STATUS)),
            margin,
            height - 108,
            inner_width,
            24,
            1,
        );
        let footer_y = height - 60;
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_INCLUDE_DELETED)),
            margin,
            footer_y,
            130,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_REFRESH)),
            margin + 138,
            footer_y,
            82,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_COMPARE)),
            margin + 228,
            footer_y,
            132,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_RESTORE)),
            width - 560,
            footer_y,
            124,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_DELETE_RECOVER)),
            width - 428,
            footer_y,
            130,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
            width - 292,
            footer_y,
            132,
            36,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_CLOSE)),
            width - 126,
            footer_y,
            106,
            36,
            1,
        );
    }
}

unsafe fn qicut_render_versions(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_LIST)) };
    if list.is_null() {
        return;
    }
    let Ok(mut context) = qicut_project_version_context().lock() else {
        return;
    };
    let Some(state) = context.as_mut() else {
        return;
    };
    let branch_list = unsafe { GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_LIST)) };
    unsafe { SendMessageW(branch_list, 0x014B, 0, 0) };
    let selected_branch_index = state
        .branches
        .branches
        .iter()
        .position(|branch| branch.branch_id == state.selected_branch_id)
        .or_else(|| {
            state
                .branches
                .branches
                .iter()
                .position(|branch| branch.branch_id == state.branches.active_branch_id)
        });
    for branch in &state.branches.branches {
        let active = if branch.branch_id == state.branches.active_branch_id {
            " · active"
        } else {
            ""
        };
        let label = qicut_wide(&format!("{}{}", branch.name, active));
        unsafe { SendMessageW(branch_list, 0x0143, 0, label.as_ptr() as LPARAM) };
    }
    if let Some(index) = selected_branch_index {
        state.selected_branch_id = state.branches.branches[index].branch_id.clone();
        unsafe { SendMessageW(branch_list, 0x014E, index, 0) };
    }
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    for version in &state.versions {
        let deleted = if version.deleted_at_unix_ms.is_some() {
            " · Deleted"
        } else {
            ""
        };
        let label = qicut_wide(&format!(
            "Revision {}  ·  {}  ·  {} file(s)  ·  {}{}",
            version.project_revision,
            version.name,
            version.file_count,
            qicut_format_bytes(version.media_bytes),
            deleted
        ));
        unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    let selected_index = state.selected_version_id.as_ref().and_then(|selected| {
        state
            .versions
            .iter()
            .position(|version| &version.version_id == selected)
    });
    if let Some(index) = selected_index {
        unsafe { SendMessageW(list, 0x0186, index, 0) };
    } else {
        state.selected_version_id = None;
    }
    let toggle_text = if state.include_deleted {
        "Hide deleted"
    } else {
        "Show deleted"
    };
    let toggle_text = qicut_wide(toggle_text);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_INCLUDE_DELETED)),
            toggle_text.as_ptr(),
        );
    }
    qicut_update_project_label(window, state);
    drop(context);
    unsafe { qicut_update_selection(window) };
}

fn qicut_update_project_label(window: HWND, state: &QiCutProjectVersionDialogState) {
    let label = qicut_wide(&format!(
        "{}  ·  Project {}  ·  current revision {}",
        state.project_name, state.project_id, state.project_revision
    ));
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PROJECT_LABEL)),
            label.as_ptr(),
        );
    }
}

unsafe fn qicut_update_selection(window: HWND) {
    let index = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_LIST)),
            LB_GETCURSEL,
            0,
            0,
        )
    };
    let selected = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            usize::try_from(index)
                .ok()
                .and_then(|index| state.versions.get(index).cloned())
        });
    if let Ok(mut context) = qicut_project_version_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.selected_version_id = selected.as_ref().map(|version| version.version_id.clone());
    }
    let can_compare = qicut_project_version_has_prior_active(&selected);
    let can_create_branch = selected.as_ref().is_some_and(|version| {
        version.deleted_at_unix_ms.is_none()
            && qicut_project_version_context()
                .lock()
                .ok()
                .and_then(|context| {
                    context
                        .as_ref()
                        .map(|state| state.branches.branches.len() < 128)
                })
                .unwrap_or(false)
    });
    let can_switch_branch = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|context| {
            context
                .as_ref()
                .map(|state| state.selected_branch_id != state.branches.active_branch_id)
        })
        .unwrap_or(false);
    let (details, action_label, can_restore, can_change_state) = if let Some(version) = selected {
        let state_label = if version.deleted_at_unix_ms.is_some() {
            "Deleted · recoverable"
        } else {
            "Active"
        };
        (
            format!(
                "{}  ·  Captured revision {}  ·  {} file(s), {}  ·  {}  ·  {}",
                version.name,
                version.project_revision,
                version.file_count,
                qicut_format_bytes(version.media_bytes),
                state_label,
                version.version_id
            ),
            if version.deleted_at_unix_ms.is_some() {
                "Recover selected"
            } else {
                "Delete selected"
            },
            version.deleted_at_unix_ms.is_none(),
            true,
        )
    } else {
        (
            "Select a saved version to see its details.".to_owned(),
            "Delete selected",
            false,
            false,
        )
    };
    let details = qicut_wide(&details);
    let action_label = qicut_wide(action_label);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_DETAILS)),
            details.as_ptr(),
        );
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_DELETE_RECOVER)),
            action_label.as_ptr(),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_RESTORE)),
            i32::from(can_restore),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_DELETE_RECOVER)),
            i32::from(can_change_state),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_COMPARE)),
            i32::from(can_compare),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_CREATE)),
            i32::from(can_create_branch),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_SWITCH)),
            i32::from(can_switch_branch),
        );
    }
}

fn qicut_project_version_has_prior_active(selected: &Option<QiCutProjectVersionInfo>) -> bool {
    let Some(selected) = selected else {
        return false;
    };
    if selected.deleted_at_unix_ms.is_some() {
        return false;
    }
    qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|context| {
            let state = context.as_ref()?;
            let index = state
                .versions
                .iter()
                .position(|version| version.version_id == selected.version_id)?;
            Some(
                state.versions[index + 1..]
                    .iter()
                    .any(|version| version.deleted_at_unix_ms.is_none()),
            )
        })
        .unwrap_or(false)
}

fn qicut_start_version_comparison(window: HWND) {
    let comparison = {
        let Ok(mut context) = qicut_project_version_context().lock() else {
            qicut_set_status(window, "QiCut project history is unavailable");
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        if state.comparison_running {
            return;
        }
        let Some(selected_id) = state.selected_version_id.as_ref() else {
            qicut_set_status(window, "Select a project version first");
            return;
        };
        let Some(selected_index) = state
            .versions
            .iter()
            .position(|version| &version.version_id == selected_id)
        else {
            qicut_set_status(window, "The selected project version is no longer listed");
            return;
        };
        let selected = &state.versions[selected_index];
        if selected.deleted_at_unix_ms.is_some() {
            qicut_set_status(window, "Recover the selected version before comparing it");
            return;
        }
        let Some(older) = state.versions[selected_index + 1..]
            .iter()
            .find(|version| version.deleted_at_unix_ms.is_none())
        else {
            qicut_set_status(window, "No older active version is available to compare");
            return;
        };
        state.comparison_running = true;
        state.comparison_result = None;
        Some((
            state.store.clone(),
            older.version_id.clone(),
            selected.version_id.clone(),
        ))
    };
    let Some((store, from_version_id, to_version_id)) = comparison else {
        return;
    };
    qicut_set_status(
        window,
        "Verifying saved snapshots and comparing project files…",
    );
    let window_token = window as usize;
    let worker = thread::Builder::new()
        .name("qicut-project-version-compare".to_owned())
        .spawn(move || {
            let result = store
                .compare_project_versions(&from_version_id, &to_version_id, 0, 32)
                .map(|diff| {
                    let mut lines = vec![
                        format!("Older: {}", diff.from_version.name),
                        format!("Newer: {}", diff.to_version.name),
                        format!(
                            "Files: +{} added · −{} removed · {} modified · {} unchanged",
                            diff.summary.added_files,
                            diff.summary.removed_files,
                            diff.summary.modified_files,
                            diff.summary.unchanged_files
                        ),
                        format!(
                            "Managed file bytes: {} → {}",
                            qicut_format_bytes(diff.summary.file_bytes_before),
                            qicut_format_bytes(diff.summary.file_bytes_after)
                        ),
                    ];
                    for change in diff.changes {
                        let action = match change.change {
                            QiCutProjectVersionFileChangeKind::Added => "Added",
                            QiCutProjectVersionFileChangeKind::Removed => "Removed",
                            QiCutProjectVersionFileChangeKind::Modified => "Changed",
                        };
                        let kind = match change.kind {
                            QiCutProjectVersionFileKind::ProjectManifest => "Project",
                            QiCutProjectVersionFileKind::Media => "Media",
                            QiCutProjectVersionFileKind::Lut => "LUT",
                            QiCutProjectVersionFileKind::Font => "Font",
                        };
                        lines.push(format!("{action} {kind}: {}", change.name));
                    }
                    if diff.has_more {
                        lines.push(
                            "More changed files are available through project.version_compare."
                                .to_owned(),
                        );
                    }
                    lines.join("\r\n")
                })
                .map_err(|error| error.to_string());
            let posted = if let Ok(mut context) = qicut_project_version_context().lock()
                && let Some(state) = context.as_mut()
                && state.window == window_token as isize
            {
                state.comparison_result = Some(result);
                state.comparison_running = false;
                true
            } else {
                false
            };
            if posted {
                unsafe {
                    PostMessageW(
                        window_token as HWND,
                        QICUT_PROJECT_VERSION_COMPARE_FINISHED_MESSAGE,
                        0,
                        0,
                    );
                }
            }
        });
    if let Err(error) = worker {
        if let Ok(mut context) = qicut_project_version_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.comparison_running = false;
        }
        qicut_set_status(
            window,
            &format!("Could not start project comparison: {error}"),
        );
    }
}

fn qicut_show_comparison_result(window: HWND) {
    let result = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            context
                .as_mut()
                .and_then(|state| state.comparison_result.take())
        });
    match result {
        Some(Ok(details)) => {
            let title = qicut_wide("QiCut — Project Version Comparison");
            let details = qicut_wide(&details);
            unsafe { MessageBoxW(window, details.as_ptr(), title.as_ptr(), 0) };
            qicut_set_status(window, "Project version comparison complete.");
        }
        Some(Err(error)) => {
            qicut_set_status(
                window,
                &format!("Could not compare project versions: {error}"),
            );
        }
        None => {}
    }
}

fn qicut_start_version_gc_preview(window: HWND) {
    let store = {
        let Ok(mut context) = qicut_project_version_context().lock() else {
            qicut_set_status(window, "QiCut project history is unavailable");
            return;
        };
        let Some(state) = context.as_mut() else {
            return;
        };
        if state.gc_running {
            return;
        }
        state.gc_running = true;
        state.gc_preview_result = None;
        state.store.clone()
    };
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
            0,
        );
    }
    qicut_set_status(
        window,
        "Scanning recoverable versions and unshared storage…",
    );
    let window_token = window as usize;
    let worker = thread::Builder::new()
        .name("qicut-project-version-gc-preview".to_owned())
        .spawn(move || {
            let result = store
                .preview_project_version_gc(None, 0, 64)
                .map_err(|error| error.to_string());
            let posted = if let Ok(mut context) = qicut_project_version_context().lock()
                && let Some(state) = context.as_mut()
                && state.window == window_token as isize
            {
                state.gc_preview_result = Some(result);
                state.gc_running = false;
                true
            } else {
                false
            };
            if posted {
                unsafe {
                    PostMessageW(
                        window_token as HWND,
                        QICUT_PROJECT_VERSION_GC_PREVIEW_MESSAGE,
                        0,
                        0,
                    );
                }
            }
        });
    if let Err(error) = worker {
        if let Ok(mut context) = qicut_project_version_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.gc_running = false;
        }
        unsafe {
            EnableWindow(
                GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                1,
            );
        }
        qicut_set_status(
            window,
            &format!("Could not start version storage scan: {error}"),
        );
    }
}

fn qicut_show_version_gc_preview(window: HWND) {
    let result = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|mut context| {
            context
                .as_mut()
                .and_then(|state| state.gc_preview_result.take())
        });
    let preview = match result {
        Some(Ok(preview)) => preview,
        Some(Err(error)) => {
            unsafe {
                EnableWindow(
                    GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                    1,
                );
            }
            qicut_set_status(
                window,
                &format!("Could not preview version storage cleanup: {error}"),
            );
            return;
        }
        None => return,
    };
    if preview.version_count == 0 && preview.file_count == 0 {
        unsafe {
            EnableWindow(
                GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                1,
            );
        }
        qicut_set_status(
            window,
            "No deleted versions or orphaned version files need cleanup.",
        );
        return;
    }

    let mut lines = vec![format!(
        "Permanently purge {} deleted version(s) and remove {} unshared file(s), reclaiming up to {}.",
        preview.version_count,
        preview.file_count,
        qicut_format_bytes(preview.reclaimable_bytes)
    )];
    if preview.version_count == 0 {
        lines[0] = format!(
            "Remove {} unreferenced QiCut version file(s), reclaiming up to {}.",
            preview.file_count,
            qicut_format_bytes(preview.reclaimable_bytes)
        );
    }
    lines.push(String::new());
    lines.push("First files in the cleanup plan:".to_owned());
    for file in preview.files.iter().take(12) {
        lines.push(format!(
            "{}  ·  {}",
            file.relative_path,
            qicut_format_bytes(file.size_bytes)
        ));
    }
    if preview.file_count > preview.files.len() {
        lines.push(format!(
            "This dialog shows {} of {} planned files; MCP preview can list the remaining paths in pages.",
            preview.files.len(),
            preview.file_count
        ));
    }
    lines.push(String::new());
    lines.push("This cannot be undone. Continue?".to_owned());
    let title = qicut_wide("QiCut — Permanently Purge Project Versions");
    let details = qicut_wide(&lines.join("\r\n"));
    let approved = unsafe {
        MessageBoxW(
            window,
            details.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        ) == 6
    };
    if approved {
        qicut_start_version_gc_apply(window, preview);
    } else {
        unsafe {
            EnableWindow(
                GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                1,
            );
        }
        qicut_set_status(window, "No versions or files were removed.");
    }
}

fn qicut_start_version_gc_apply(window: HWND, preview: QiCutProjectVersionGcPreview) {
    let store = {
        let Ok(mut context) = qicut_project_version_context().lock() else {
            unsafe {
                EnableWindow(
                    GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                    1,
                );
            }
            qicut_set_status(window, "QiCut project history is unavailable");
            return;
        };
        let Some(state) = context.as_mut() else {
            unsafe {
                EnableWindow(
                    GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                    1,
                );
            }
            return;
        };
        if state.gc_running {
            return;
        }
        state.gc_running = true;
        state.gc_result = None;
        state.store.clone()
    };
    qicut_set_status(
        window,
        "Permanently purging the approved version storage plan…",
    );
    let window_token = window as usize;
    let worker = thread::Builder::new()
        .name("qicut-project-version-gc".to_owned())
        .spawn(move || {
            let result = store
                .garbage_collect_project_versions(&preview.plan_id, &preview.version_ids, true)
                .map(|report| {
                    let mut lines = vec![format!(
                        "Purged {} deleted version(s), removed {} file(s), and reclaimed {}.",
                        report.purged_version_ids.len(),
                        report.files_removed,
                        qicut_format_bytes(report.bytes_reclaimed)
                    )];
                    if !report.cleanup_complete {
                        lines.push(
                            "Some unreferenced files remain; preview cleanup again to retry:"
                                .to_owned(),
                        );
                        lines.extend(report.cleanup_errors.into_iter().take(8));
                    }
                    lines.join("\r\n")
                })
                .map_err(|error| error.to_string());
            let posted = if let Ok(mut context) = qicut_project_version_context().lock()
                && let Some(state) = context.as_mut()
                && state.window == window_token as isize
            {
                state.gc_result = Some(result);
                state.gc_running = false;
                true
            } else {
                false
            };
            if posted {
                unsafe {
                    PostMessageW(
                        window_token as HWND,
                        QICUT_PROJECT_VERSION_GC_FINISHED_MESSAGE,
                        0,
                        0,
                    );
                }
            }
        });
    if let Err(error) = worker {
        if let Ok(mut context) = qicut_project_version_context().lock()
            && let Some(state) = context.as_mut()
        {
            state.gc_running = false;
        }
        unsafe {
            EnableWindow(
                GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
                1,
            );
        }
        qicut_set_status(window, &format!("Could not start version cleanup: {error}"));
    }
}

fn qicut_show_version_gc_result(window: HWND) {
    let result = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|mut context| context.as_mut().and_then(|state| state.gc_result.take()));
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_PURGE)),
            1,
        );
    }
    match result {
        Some(Ok(summary)) => {
            unsafe { qicut_reload_versions(window) };
            qicut_set_status(window, &summary.replace("\r\n", " · "));
            if summary.contains("Some unreferenced files remain") {
                let title = qicut_wide("QiCut — Version Cleanup Needs Another Pass");
                let summary = qicut_wide(&summary);
                unsafe { MessageBoxW(window, summary.as_ptr(), title.as_ptr(), 0) };
            }
        }
        Some(Err(error)) => qicut_set_status(window, &format!("Version cleanup failed: {error}")),
        None => {}
    }
}

unsafe fn qicut_reload_versions(window: HWND) {
    let (store, project_id, include_deleted) = {
        let Ok(context) = qicut_project_version_context().lock() else {
            qicut_set_status(window, "QiCut project history is unavailable");
            return;
        };
        let Some(state) = context.as_ref() else {
            return;
        };
        (
            state.store.clone(),
            state.project_id.clone(),
            state.include_deleted,
        )
    };
    let branches = match store.list_project_version_branches() {
        Ok(branches) => branches,
        Err(error) => {
            qicut_set_status(window, &format!("Could not read project branches: {error}"));
            return;
        }
    };
    match store.snapshot() {
        Ok(project) => {
            let listed = store.list_project_versions(include_deleted);
            match listed {
                Ok(versions) => {
                    if let Ok(mut context) = qicut_project_version_context().lock()
                        && let Some(state) = context.as_mut()
                    {
                        state.project_name = project.name;
                        state.project_revision = project.revision;
                        state.versions = versions;
                        state.branches = branches;
                        if !state
                            .branches
                            .branches
                            .iter()
                            .any(|branch| branch.branch_id == state.selected_branch_id)
                        {
                            state.selected_branch_id = state.branches.active_branch_id.clone();
                        }
                        if !state.versions.iter().any(|version| {
                            Some(&version.version_id) == state.selected_version_id.as_ref()
                        }) {
                            state.selected_version_id = None;
                        }
                    }
                    unsafe { qicut_render_versions(window) };
                    let count = qicut_project_version_context()
                        .lock()
                        .ok()
                        .and_then(|context| context.as_ref().map(|state| state.versions.len()))
                        .unwrap_or(0);
                    qicut_set_status(
                        window,
                        &format!(
                            "{count} project version(s) listed; media remains verified on restore."
                        ),
                    );
                }
                Err(error) => {
                    qicut_set_status(window, &format!("Could not read project versions: {error}"))
                }
            }
        }
        Err(error) => qicut_set_status(
            window,
            &format!("Could not refresh project {project_id}: {error}"),
        ),
    }
}

unsafe fn qicut_handle_command(window: HWND, wparam: WPARAM) -> LRESULT {
    let id = (wparam & 0xffff) as u16;
    let notification = ((wparam >> 16) & 0xffff) as u16;
    match (id, notification) {
        (QICUT_PROJECT_VERSION_LIST, QICUT_PROJECT_VERSION_LIST_CHANGED) => {
            unsafe { qicut_update_selection(window) };
            0
        }
        (QICUT_PROJECT_VERSION_BRANCH_LIST, 1) => {
            let selected = unsafe {
                SendMessageW(
                    GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_BRANCH_LIST)),
                    0x0147,
                    0,
                    0,
                )
            };
            if let Ok(mut context) = qicut_project_version_context().lock()
                && let Some(state) = context.as_mut()
                && let Ok(index) = usize::try_from(selected)
                && let Some(branch) = state.branches.branches.get(index)
            {
                state.selected_branch_id = branch.branch_id.clone();
            }
            unsafe { qicut_update_selection(window) };
            0
        }
        (QICUT_PROJECT_VERSION_SAVE, 0) => {
            let edit = unsafe { GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_NAME_EDIT)) };
            let length = unsafe { GetWindowTextLengthW(edit) }.max(0) as usize;
            if length == 0 || length > 128 {
                qicut_set_status(window, "Enter a version name between 1 and 128 characters");
                return 0;
            }
            let mut name = vec![0u16; length + 1];
            unsafe { GetWindowTextW(edit, name.as_mut_ptr(), name.len() as i32) };
            let name = String::from_utf16_lossy(&name[..length]);
            match qicut_editor::qicut_spawn_project_version_save(window, name) {
                Ok(()) => unsafe { qicut_set_operation_running(window, true) },
                Err(error) => qicut_set_status(window, &error),
            }
            0
        }
        (QICUT_PROJECT_VERSION_BRANCH_CREATE, 0) => {
            let selected = qicut_project_version_context()
                .lock()
                .ok()
                .and_then(|context| {
                    let state = context.as_ref()?;
                    let version_id = state.selected_version_id.as_ref()?;
                    state
                        .versions
                        .iter()
                        .find(|version| {
                            &version.version_id == version_id
                                && version.deleted_at_unix_ms.is_none()
                        })
                        .map(|version| version.version_id.clone())
                });
            let Some(base_version_id) = selected else {
                qicut_set_status(window, "Select an active saved version to branch from");
                return 0;
            };
            let edit = unsafe { GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_NAME_EDIT)) };
            let length = unsafe { GetWindowTextLengthW(edit) }.max(0) as usize;
            if length == 0 || length > 128 {
                qicut_set_status(window, "Enter a branch name between 1 and 128 characters");
                return 0;
            }
            let mut name = vec![0u16; length + 1];
            unsafe { GetWindowTextW(edit, name.as_mut_ptr(), name.len() as i32) };
            let name = String::from_utf16_lossy(&name[..length]);
            match qicut_editor::qicut_spawn_project_version_branch_create(
                window,
                name,
                base_version_id,
            ) {
                Ok(()) => unsafe { qicut_set_operation_running(window, true) },
                Err(error) => qicut_set_status(window, &error),
            }
            0
        }
        (QICUT_PROJECT_VERSION_BRANCH_SWITCH, 0) => {
            let selected = qicut_project_version_context()
                .lock()
                .ok()
                .and_then(|context| {
                    let state = context.as_ref()?;
                    let branch = state
                        .branches
                        .branches
                        .iter()
                        .find(|branch| branch.branch_id == state.selected_branch_id)?;
                    Some((
                        branch.branch_id.clone(),
                        branch.name.clone(),
                        branch.head_version_id.clone(),
                        state.branches.active_branch_id == branch.branch_id,
                    ))
                });
            let Some((branch_id, branch_name, head_version_id, is_active)) = selected else {
                qicut_set_status(window, "Select a project version branch first");
                return 0;
            };
            if is_active {
                qicut_set_status(window, "This branch is already active");
                return 0;
            }
            let description = head_version_id
                .map(|version_id| format!("saved project version {version_id}"))
                .unwrap_or_else(|| "an empty branch with no saved head".to_owned());
            let prompt = qicut_wide(&format!(
                "Switch to ‘{branch_name}’ at {description}? This replaces the current project and can be undone."
            ));
            let title = qicut_wide("QiCut — Switch Project Version Branch");
            if unsafe {
                MessageBoxW(
                    window,
                    prompt.as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONWARNING,
                )
            } == 6
            {
                match qicut_editor::qicut_spawn_project_version_branch_switch(window, branch_id) {
                    Ok(()) => unsafe { qicut_set_operation_running(window, true) },
                    Err(error) => qicut_set_status(window, &error),
                }
            }
            0
        }
        (QICUT_PROJECT_VERSION_RESTORE, 0) => {
            let selected = qicut_project_version_context()
                .lock()
                .ok()
                .and_then(|context| {
                    let state = context.as_ref()?;
                    state
                        .selected_version_id
                        .as_ref()
                        .and_then(|selected| {
                            state
                                .versions
                                .iter()
                                .find(|version| &version.version_id == selected)
                        })
                        .cloned()
                });
            let Some(version) = selected else {
                qicut_set_status(window, "Select an active project version first");
                return 0;
            };
            let prompt = qicut_wide(&format!(
                "Restore ‘{}’ captured at revision {}? The complete current project will be replaced, and this restore can be undone.",
                version.name, version.project_revision
            ));
            let title = qicut_wide("QiCut — Restore Project Version");
            if unsafe {
                MessageBoxW(
                    window,
                    prompt.as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONWARNING,
                )
            } == 6
            {
                match qicut_editor::qicut_spawn_project_version_restore(window, version.version_id)
                {
                    Ok(()) => unsafe { qicut_set_operation_running(window, true) },
                    Err(error) => qicut_set_status(window, &error),
                }
            }
            0
        }
        (QICUT_PROJECT_VERSION_DELETE_RECOVER, 0) => {
            let selected = qicut_project_version_context()
                .lock()
                .ok()
                .and_then(|context| {
                    let state = context.as_ref()?;
                    state
                        .selected_version_id
                        .as_ref()
                        .and_then(|selected| {
                            state
                                .versions
                                .iter()
                                .find(|version| &version.version_id == selected)
                        })
                        .cloned()
                        .map(|version| (state.store.clone(), version))
                });
            let Some((store, version)) = selected else {
                qicut_set_status(window, "Select a project version first");
                return 0;
            };
            let result = if version.deleted_at_unix_ms.is_some() {
                store.recover_project_version(&version.version_id)
            } else {
                store.delete_project_version(&version.version_id)
            };
            match result {
                Ok(_) => unsafe { qicut_reload_versions(window) },
                Err(error) => {
                    qicut_set_status(window, &format!("Project version update failed: {error}"))
                }
            }
            0
        }
        (QICUT_PROJECT_VERSION_INCLUDE_DELETED, 0) => {
            if let Ok(mut context) = qicut_project_version_context().lock()
                && let Some(state) = context.as_mut()
            {
                state.include_deleted = !state.include_deleted;
            }
            unsafe { qicut_reload_versions(window) };
            0
        }
        (QICUT_PROJECT_VERSION_REFRESH, 0) => {
            unsafe { qicut_reload_versions(window) };
            0
        }
        (QICUT_PROJECT_VERSION_COMPARE, 0) => {
            qicut_start_version_comparison(window);
            0
        }
        (QICUT_PROJECT_VERSION_PURGE, 0) => {
            qicut_start_version_gc_preview(window);
            0
        }
        (QICUT_PROJECT_VERSION_CLOSE, 0) => {
            qicut_close(window);
            0
        }
        _ => unsafe { DefWindowProcW(window, WM_COMMAND, wparam, 0) },
    }
}

unsafe fn qicut_set_operation_running(window: HWND, running: bool) {
    if let Ok(mut context) = qicut_project_version_context().lock()
        && let Some(state) = context.as_mut()
    {
        state.operation_running = running;
    }
    for id in [
        QICUT_PROJECT_VERSION_NAME_EDIT,
        QICUT_PROJECT_VERSION_SAVE,
        QICUT_PROJECT_VERSION_INCLUDE_DELETED,
        QICUT_PROJECT_VERSION_REFRESH,
        QICUT_PROJECT_VERSION_COMPARE,
        QICUT_PROJECT_VERSION_RESTORE,
        QICUT_PROJECT_VERSION_DELETE_RECOVER,
        QICUT_PROJECT_VERSION_PURGE,
        QICUT_PROJECT_VERSION_BRANCH_CREATE,
        QICUT_PROJECT_VERSION_BRANCH_LIST,
        QICUT_PROJECT_VERSION_BRANCH_SWITCH,
    ] {
        unsafe { EnableWindow(GetDlgItem(window, i32::from(id)), i32::from(!running)) };
    }
    if running {
        unsafe { SetTimer(window, QICUT_PROJECT_VERSION_TIMER, 200, None) };
        qicut_set_status(
            window,
            "Working… the editor is locked until the operation finishes.",
        );
    } else {
        unsafe { KillTimer(window, QICUT_PROJECT_VERSION_TIMER) };
    }
}

unsafe fn qicut_poll_operation(window: HWND) {
    let running = qicut_editor::qicut_lock_state().is_some_and(|state| state.busy);
    if running {
        return;
    }
    unsafe { qicut_set_operation_running(window, false) };
    unsafe { qicut_reload_versions(window) };
    let status = qicut_editor::qicut_lock_state()
        .map(|state| state.status.clone())
        .unwrap_or_else(|| "Version operation finished".to_owned());
    qicut_set_status(window, &status);
}

fn qicut_set_status(window: HWND, message: &str) {
    let text = qicut_wide(message);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_PROJECT_VERSION_STATUS)),
            text.as_ptr(),
        );
    }
}

fn qicut_format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn qicut_draw_action_button(draw_item: *const DRAWITEMSTRUCT) -> bool {
    let Some(item) = (unsafe { draw_item.as_ref() }) else {
        return false;
    };
    let id = item.CtlID as u16;
    let primary = matches!(
        id,
        QICUT_PROJECT_VERSION_SAVE
            | QICUT_PROJECT_VERSION_RESTORE
            | QICUT_PROJECT_VERSION_BRANCH_SWITCH
    );
    let button_ids = [
        QICUT_PROJECT_VERSION_SAVE,
        QICUT_PROJECT_VERSION_INCLUDE_DELETED,
        QICUT_PROJECT_VERSION_REFRESH,
        QICUT_PROJECT_VERSION_COMPARE,
        QICUT_PROJECT_VERSION_RESTORE,
        QICUT_PROJECT_VERSION_DELETE_RECOVER,
        QICUT_PROJECT_VERSION_PURGE,
        QICUT_PROJECT_VERSION_BRANCH_CREATE,
        QICUT_PROJECT_VERSION_BRANCH_SWITCH,
        QICUT_PROJECT_VERSION_CLOSE,
    ];
    if !button_ids.contains(&id) {
        return false;
    }
    let pressed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let background = if disabled {
        qicut_project_version_brushes().disabled as _
    } else if primary && pressed {
        qicut_project_version_brushes().accent_pressed as _
    } else if primary {
        qicut_project_version_brushes().accent as _
    } else {
        qicut_project_version_brushes().field as _
    };
    unsafe {
        FillRect(item.hDC, &item.rcItem, background);
        FrameRect(
            item.hDC,
            &item.rcItem,
            qicut_project_version_brushes().border as _,
        );
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(
            item.hDC,
            if disabled {
                super::qicut_workspace_layout::QICUT_TEXT_MUTED
            } else {
                super::qicut_workspace_layout::QICUT_TEXT
            },
        );
        let previous = SelectObject(item.hDC, qicut_project_version_font() as _);
        let mut label = vec![0u16; 256];
        let count = GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
        if count > 0 {
            let mut text_rect = item.rcItem;
            DrawTextW(
                item.hDC,
                label.as_mut_ptr(),
                count,
                &mut text_rect,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
            );
        }
        SelectObject(item.hDC, previous);
        if item.itemState & ODS_FOCUS != 0 {
            let mut focus_rect = item.rcItem;
            focus_rect.left += 3;
            focus_rect.right -= 3;
            focus_rect.top += 3;
            focus_rect.bottom -= 3;
            let focus_brush = GetStockObject(5);
            FrameRect(item.hDC, &focus_rect, focus_brush as _);
        }
    }
    true
}

fn qicut_close(window: HWND) {
    unsafe { DestroyWindow(window) };
}

fn qicut_release_window(window: HWND) {
    let parent = qicut_project_version_context()
        .lock()
        .ok()
        .and_then(|mut context| context.take().map(|state| state.parent as HWND));
    if let Some(parent) = parent {
        unsafe {
            EnableWindow(parent, 1);
            windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(parent);
        }
    }
    let _ = window;
}

//! Native searchable caption cue browser with revision-checked batch editing.

use std::{
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_core::QiCutEditCommand;
use qicut_project::{QiCutCaptionCue, QiCutTrack};
use serde_json::json;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::DRAWITEMSTRUCT,
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            BS_OWNERDRAW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DestroyWindow, EN_CHANGE, GetClientRect, GetDlgItem, GetWindowTextLengthW,
            GetWindowTextW, IDC_ARROW, IDYES, LB_ADDSTRING, LB_ERR, LB_GETCARETINDEX,
            LB_GETSELCOUNT, LB_GETSELITEMS, LB_INITSTORAGE, LB_RESETCONTENT, LBN_DBLCLK,
            LBN_SELCHANGE, LBS_EXTENDEDSEL, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LoadCursorW,
            MB_ICONWARNING, MB_YESNO, MessageBoxW, MoveWindow, PostMessageW, RegisterClassW,
            SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, WM_CLOSE,
            WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
            WM_DRAWITEM, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{
    QICUT_WM_CAPTION_BATCH_SELECTION, QICUT_WM_CAPTION_EDIT_SELECTION, QICUT_WM_REFRESH,
    qicut_editor,
};

const QICUT_CAPTION_BROWSER_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 67, 97, 112, 116, 105, 111, 110, 66, 114, 111, 119, 115, 101, 114, 87,
    105, 110, 100, 111, 119, 0,
];
const QICUT_CAPTION_BROWSER_DELETE_FINISHED: u32 = 0x8000 + 47;
const QICUT_CAPTION_BROWSER_TRANSLATION_OPTIONS_FINISHED: u32 = 0x8000 + 86;
const QICUT_CAPTION_BROWSER_SEARCH_LABEL: u16 = 4450;
const QICUT_CAPTION_BROWSER_SEARCH: u16 = 4451;
const QICUT_CAPTION_BROWSER_LIST: u16 = 4452;
const QICUT_CAPTION_BROWSER_STATUS: u16 = 4453;
const QICUT_CAPTION_BROWSER_SEEK: u16 = 4454;
const QICUT_CAPTION_BROWSER_DELETE: u16 = 4455;
const QICUT_CAPTION_BROWSER_CLOSE: u16 = 4456;
const QICUT_CAPTION_BROWSER_STYLE: u16 = 4457;
const QICUT_CAPTION_BROWSER_EDIT: u16 = 4458;
const QICUT_CAPTION_BROWSER_ADD_AFTER: u16 = 4459;
const QICUT_CAPTION_BROWSER_CUT_TRANSCRIPT: u16 = 4460;
const QICUT_CAPTION_BROWSER_TRANSLATE: u16 = 4461;
const QICUT_CAPTION_BROWSER_DELETE_LIMIT: usize = 4096;
const QICUT_CAPTION_BROWSER_STYLE_LIMIT: usize = 256;
const QICUT_CAPTION_BROWSER_EN_CHANGE: u16 = EN_CHANGE as u16;
const QICUT_CAPTION_BROWSER_LBN_SELCHANGE: u16 = LBN_SELCHANGE as u16;
const QICUT_CAPTION_BROWSER_LBN_DBLCLK: u16 = LBN_DBLCLK as u16;
const QICUT_CAPTION_BROWSER_TEXT_LIMIT: usize = 240;

static QICUT_CAPTION_BROWSER_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_CAPTION_BROWSER_CONTEXT: OnceLock<Mutex<Option<QiCutCaptionBrowserState>>> =
    OnceLock::new();

struct QiCutCaptionBrowserState {
    parent: isize,
    window: isize,
    manifest_path: PathBuf,
    project_id: String,
    revision: u64,
    sequence_id: String,
    track_id: String,
    track: QiCutTrack,
    visible_caption_ids: Vec<String>,
    locked: bool,
    busy: bool,
    status: String,
}

struct QiCutCaptionBrowserDeleteFinished {
    result: Result<(), String>,
    caption_ids: Vec<String>,
}

struct QiCutCaptionBrowserTranslationOptionsFinished {
    source: qicut_editor::QiCutCaptionTranscriptSnapshot,
    result: Result<
        (
            Vec<super::qicut_agent_workspace::QiCutCaptionTranslationService>,
            serde_json::Value,
        ),
        String,
    >,
}

struct QiCutCaptionBrowserSelectedCue {
    cue: QiCutCaptionCue,
    manifest_path: PathBuf,
    project_id: String,
    revision: u64,
    sequence_id: String,
    track_id: String,
    parent: HWND,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let snapshot = qicut_editor::qicut_selected_caption_transcript_snapshot()?;
    let locked = snapshot.track.locked;
    *qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())? =
        Some(QiCutCaptionBrowserState {
            parent: parent as isize,
            window: 0,
            manifest_path: snapshot.manifest_path,
            project_id: snapshot.project_id,
            revision: snapshot.revision,
            sequence_id: snapshot.sequence_id,
            track_id: snapshot.track_id,
            track: snapshot.track,
            visible_caption_ids: Vec::new(),
            locked,
            busy: false,
            status: String::new(),
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Caption Browser");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_CAPTION_BROWSER_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            680,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_caption_browser_context()
            .lock()
            .map_err(|_| "QiCut caption browser state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's caption browser".to_owned());
    }
    if let Ok(mut state) = qicut_caption_browser_context().lock()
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
    QICUT_CAPTION_BROWSER_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_caption_browser_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: super::qicut_native_dialog_theme::qicut_native_dialog_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: QICUT_CAPTION_BROWSER_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's caption browser window".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_caption_browser_context() -> &'static Mutex<Option<QiCutCaptionBrowserState>> {
    QICUT_CAPTION_BROWSER_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_caption_browser_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_render_page(window);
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
                    (QICUT_CAPTION_BROWSER_SEARCH, QICUT_CAPTION_BROWSER_EN_CHANGE) => {
                        qicut_render_page(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_LIST, QICUT_CAPTION_BROWSER_LBN_SELCHANGE) => {
                        qicut_update_selection_status(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_LIST, QICUT_CAPTION_BROWSER_LBN_DBLCLK)
                    | (QICUT_CAPTION_BROWSER_SEEK, 0) => {
                        qicut_seek_selected(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_DELETE, 0) => {
                        qicut_start_delete(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_STYLE, 0) => {
                        qicut_start_visual_style_selection(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_EDIT, 0) => {
                        qicut_edit_selected(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_ADD_AFTER, 0) => {
                        qicut_add_after_selected(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_CUT_TRANSCRIPT, 0) => {
                        qicut_open_transcript_cut(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_TRANSLATE, 0) => {
                        qicut_start_translation(window);
                        0
                    }
                    (QICUT_CAPTION_BROWSER_CLOSE, 0) => {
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
                    QICUT_CAPTION_BROWSER_TRANSLATE,
                ) {
                    1
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            QICUT_CAPTION_BROWSER_DELETE_FINISHED => {
                qicut_finish_delete(window, lparam);
                0
            }
            QICUT_CAPTION_BROWSER_TRANSLATION_OPTIONS_FINISHED => {
                qicut_finish_translation_options(window, lparam);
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
    let list_class = qicut_wide("LISTBOX");
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CAPTION_BROWSER_SEARCH_LABEL, "Search cues"),
        (QICUT_CAPTION_BROWSER_STATUS, ""),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                static_class.as_ptr(),
                label.as_ptr(),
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
    let search = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows_sys::Win32::UI::WindowsAndMessaging::ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_CAPTION_BROWSER_SEARCH as usize as *mut _,
            instance,
            null(),
        )
    };
    if search.is_null() {
        qicut_set_status("Windows could not create the caption search field".to_owned());
    }
    let list_style = WS_CHILD
        | WS_VISIBLE
        | WS_TABSTOP
        | WS_VSCROLL
        | LBS_NOTIFY as u32
        | LBS_EXTENDEDSEL as u32
        | LBS_NOINTEGRALHEIGHT as u32;
    let list = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            list_class.as_ptr(),
            qicut_wide("").as_ptr(),
            list_style,
            0,
            0,
            0,
            0,
            window,
            QICUT_CAPTION_BROWSER_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    if list.is_null() {
        qicut_set_status("Windows could not create the caption cue list".to_owned());
    }
    for (id, label) in [
        (QICUT_CAPTION_BROWSER_EDIT, "Edit Cue"),
        (QICUT_CAPTION_BROWSER_ADD_AFTER, "Add After"),
        (QICUT_CAPTION_BROWSER_SEEK, "Seek to Cue"),
        (QICUT_CAPTION_BROWSER_DELETE, "Delete Selected"),
        (QICUT_CAPTION_BROWSER_STYLE, "Style Selected"),
        (QICUT_CAPTION_BROWSER_CLOSE, "Close"),
        (QICUT_CAPTION_BROWSER_CUT_TRANSCRIPT, "Cut by Transcript"),
        (QICUT_CAPTION_BROWSER_TRANSLATE, "Translate…"),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                label.as_ptr(),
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
    unsafe { qicut_layout_controls(window) };
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let search_label = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_SEARCH_LABEL)) };
    let search = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_SEARCH)) };
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_LIST)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_STATUS)) };
    let cut_transcript =
        unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_CUT_TRANSCRIPT)) };
    let translate = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_TRANSLATE)) };
    let seek = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_SEEK)) };
    let delete = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_DELETE)) };
    let style = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_STYLE)) };
    let edit = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_EDIT)) };
    let add_after = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_ADD_AFTER)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_CLOSE)) };
    let footer_top = (height - 72).max(118);
    unsafe {
        MoveWindow(search_label, 16, 14, 84, 24, 1);
        MoveWindow(search, 100, 10, (width - 250).max(1), 28, 1);
        MoveWindow(translate, width - 238, 10, 100, 30, 1);
        MoveWindow(cut_transcript, width - 132, 10, 116, 30, 1);
        MoveWindow(list, 16, 48, width - 32, footer_top - 58, 1);
        MoveWindow(status, 16, footer_top, (width - 680).max(1), 28, 1);
        MoveWindow(edit, width - 664, footer_top - 2, 90, 30, 1);
        MoveWindow(add_after, width - 564, footer_top - 2, 92, 30, 1);
        MoveWindow(style, width - 462, footer_top - 2, 110, 30, 1);
        MoveWindow(seek, width - 340, footer_top - 2, 104, 30, 1);
        MoveWindow(delete, width - 228, footer_top - 2, 126, 30, 1);
        MoveWindow(close, width - 84, footer_top - 2, 68, 30, 1);
    }
}

fn qicut_render_page(window: HWND) {
    let search = qicut_read_search(window)
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let (captions, total, busy, locked, prior_status) = {
        let Ok(state) = qicut_caption_browser_context().lock() else {
            return;
        };
        let Some(context) = state.as_ref() else {
            return;
        };
        (
            context.track.captions.clone(),
            context.track.captions.len(),
            context.busy,
            context.locked,
            context.status.clone(),
        )
    };
    let visible = captions
        .into_iter()
        .filter(|cue| search.is_empty() || cue.text.to_lowercase().contains(&search))
        .collect::<Vec<_>>();
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_LIST)) };
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        SendMessageW(
            list,
            LB_INITSTORAGE,
            visible.len(),
            visible
                .len()
                .saturating_mul(QICUT_CAPTION_BROWSER_TEXT_LIMIT.saturating_mul(2))
                as isize,
        );
    }
    let mut visible_ids = Vec::with_capacity(visible.len());
    let mut list_error = false;
    for cue in &visible {
        let line = format!(
            "{} – {}    {}",
            qicut_format_time(cue.start_us),
            qicut_format_time(cue.end_us),
            qicut_display_text(&cue.text)
        );
        let wide = qicut_wide(&line);
        if unsafe { SendMessageW(list, LB_ADDSTRING, 0, wide.as_ptr() as LPARAM) }
            == LB_ERR as isize
        {
            list_error = true;
            break;
        }
        visible_ids.push(cue.id.clone());
    }
    let status = if list_error {
        "Windows could not display every matching cue".to_owned()
    } else if busy {
        prior_status
    } else if locked {
        format!("{} cue(s) · Track locked", visible.len())
    } else {
        format!("{} of {total} cue(s)", visible.len())
    };
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.visible_caption_ids = visible_ids;
        context.status = status.clone();
    }
    qicut_write_status(window, &status);
    qicut_update_button_state(window, 0);
}

fn qicut_update_selection_status(window: HWND) {
    let selected_count = qicut_selected_row_count(window).unwrap_or(0);
    let total_visible = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|context| context.visible_caption_ids.len())
        })
        .unwrap_or(0);
    let status = if selected_count > QICUT_CAPTION_BROWSER_DELETE_LIMIT {
        format!(
            "{selected_count} selected · select no more than {QICUT_CAPTION_BROWSER_DELETE_LIMIT} cues"
        )
    } else if selected_count == 0 {
        format!("{total_visible} matching cue(s)")
    } else {
        format!("{selected_count} cue(s) selected")
    };
    qicut_write_status(window, &status);
    qicut_update_button_state(window, selected_count);
}

fn qicut_update_button_state(window: HWND, selection_count: usize) {
    let (locked, busy, has_cues) = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| {
            state.as_ref().map(|context| {
                (
                    context.locked,
                    context.busy,
                    !context.track.captions.is_empty(),
                )
            })
        })
        .unwrap_or((true, true, false));
    let delete = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_DELETE)) };
    let style = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_STYLE)) };
    let edit = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_EDIT)) };
    let add_after = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_ADD_AFTER)) };
    let cut_transcript =
        unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_CUT_TRANSCRIPT)) };
    let translate = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_TRANSLATE)) };
    unsafe {
        EnableWindow(cut_transcript, i32::from(!busy && !locked && has_cues));
        EnableWindow(translate, i32::from(!busy && !locked && has_cues));
        EnableWindow(edit, i32::from(!busy && selection_count == 1));
        EnableWindow(
            add_after,
            i32::from(!locked && !busy && selection_count == 1),
        );
        EnableWindow(
            delete,
            i32::from(
                !locked
                    && !busy
                    && selection_count > 0
                    && selection_count <= QICUT_CAPTION_BROWSER_DELETE_LIMIT,
            ),
        );
        EnableWindow(
            style,
            i32::from(
                !locked
                    && !busy
                    && selection_count > 0
                    && selection_count <= QICUT_CAPTION_BROWSER_STYLE_LIMIT,
            ),
        );
    }
}

fn qicut_selected_caption_target(window: HWND) -> Result<QiCutCaptionBrowserSelectedCue, String> {
    let caption_ids = qicut_selected_caption_ids(window)?;
    if caption_ids.len() != 1 {
        return Err("Select exactly one caption cue".to_owned());
    }
    let caption_id = &caption_ids[0];
    let state = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())?;
    let context = state
        .as_ref()
        .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
    if context.busy {
        return Err("Wait for the current caption edit to finish".to_owned());
    }
    let cue = context
        .track
        .captions
        .iter()
        .find(|cue| cue.id == *caption_id)
        .cloned()
        .ok_or_else(|| "The selected caption cue is no longer available".to_owned())?;
    Ok(QiCutCaptionBrowserSelectedCue {
        cue,
        manifest_path: context.manifest_path.clone(),
        project_id: context.project_id.clone(),
        revision: context.revision,
        sequence_id: context.sequence_id.clone(),
        track_id: context.track_id.clone(),
        parent: context.parent as HWND,
    })
}

fn qicut_current_selected_caption(
    window: HWND,
) -> Result<
    (
        QiCutCaptionBrowserSelectedCue,
        qicut_editor::QiCutCaptionTranscriptSnapshot,
    ),
    String,
> {
    let target = qicut_selected_caption_target(window)?;
    qicut_editor::qicut_sync_external_project();
    let snapshot = qicut_editor::qicut_caption_transcript_snapshot_for_identity(
        &target.manifest_path,
        &target.project_id,
        &target.sequence_id,
        &target.track_id,
    )?;
    if snapshot.revision != target.revision {
        return Err(
            "The project changed while Caption Browser was open; close and reopen it".to_owned(),
        );
    }
    let cue = snapshot
        .track
        .captions
        .iter()
        .find(|cue| cue.id == target.cue.id)
        .ok_or_else(|| "The selected caption cue was removed from the project".to_owned())?;
    if cue != &target.cue {
        return Err(
            "The selected caption cue changed; close and reopen Caption Browser".to_owned(),
        );
    }
    Ok((target, snapshot))
}

fn qicut_edit_selected(window: HWND) {
    let (target, _) = match qicut_current_selected_caption(window) {
        Ok(target) => target,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    qicut_editor::qicut_select_caption(target.cue.id, target.cue.start_us);
    unsafe {
        qicut_close(window);
        SetForegroundWindow(target.parent);
        PostMessageW(target.parent, QICUT_WM_CAPTION_EDIT_SELECTION, 0, 0);
    }
}

fn qicut_add_after_selected(window: HWND) {
    let (target, snapshot) = match qicut_current_selected_caption(window) {
        Ok(target) => target,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    if snapshot.track.locked {
        qicut_write_status(window, "Unlock the captions track before adding a cue");
        return;
    }
    if let Err(error) = qicut_editor::qicut_create_caption_at_track_time(
        &target.manifest_path,
        &target.sequence_id,
        &target.track_id,
        target.cue.end_us,
        target.revision,
    ) {
        qicut_write_status(window, error);
        return;
    }
    unsafe {
        qicut_close(window);
        SetForegroundWindow(target.parent);
        PostMessageW(target.parent, QICUT_WM_CAPTION_EDIT_SELECTION, 0, 0);
    }
}

fn qicut_open_transcript_cut(window: HWND) {
    let target = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())
        .and_then(|state| {
            let context = state
                .as_ref()
                .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
            if context.busy {
                return Err("Wait for the current caption edit to finish".to_owned());
            }
            Ok((
                context.manifest_path.clone(),
                context.project_id.clone(),
                context.revision,
                context.sequence_id.clone(),
                context.track_id.clone(),
                context.parent as HWND,
            ))
        });
    let (manifest_path, project_id, revision, sequence_id, track_id, parent) = match target {
        Ok(target) => target,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    qicut_editor::qicut_sync_external_project();
    let snapshot = match qicut_editor::qicut_caption_transcript_snapshot_for_identity(
        &manifest_path,
        &project_id,
        &sequence_id,
        &track_id,
    ) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    if snapshot.revision != revision {
        qicut_write_status(
            window,
            "The project changed while Caption Browser was open; close and reopen it",
        );
        return;
    }
    if snapshot.track.locked {
        qicut_write_status(
            window,
            "Unlock the captions track before cutting by transcript",
        );
        return;
    }
    if snapshot.track.captions.is_empty() {
        qicut_write_status(window, "Add caption cues before cutting by transcript");
        return;
    }
    unsafe {
        qicut_close(window);
        SetForegroundWindow(parent);
    }
    if let Err(error) = super::qicut_transcript_dialog::qicut_open(parent) {
        super::qicut_set_status(format!("Could not open Cut by Transcript: {error}"));
    }
}

fn qicut_start_translation(window: HWND) {
    let snapshot = match qicut_current_caption_track_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
        && context.project_id == snapshot.project_id
        && context.sequence_id == snapshot.sequence_id
        && context.track_id == snapshot.track_id
        && context.revision == snapshot.revision
        && !context.busy
    {
        context.busy = true;
        context.status = "Loading translation services and model catalog…".to_owned();
    } else {
        qicut_write_status(
            window,
            "Caption Browser changed while translation options loaded",
        );
        return;
    }
    qicut_render_page(window);
    let window_handle = window as isize;
    let manifest_path = snapshot.manifest_path.clone();
    let project_id = snapshot.project_id.clone();
    let completion_source = snapshot.clone();
    let spawned = thread::Builder::new()
        .name("qicut-caption-translation-catalog".to_owned())
        .spawn(move || {
            let result = super::qicut_agent_workspace::qicut_caption_translation_services()
                .and_then(|services| {
                    super::qicut_agent_workspace::qicut_caption_translation_call(
                        &manifest_path,
                        "caption.translate_models",
                        &json!({"project_id": project_id}),
                    )
                    .map(|catalog| (services, catalog))
                });
            let completion = Box::new(QiCutCaptionBrowserTranslationOptionsFinished {
                source: completion_source,
                result,
            });
            let pointer = Box::into_raw(completion);
            if unsafe {
                PostMessageW(
                    window_handle as HWND,
                    QICUT_CAPTION_BROWSER_TRANSLATION_OPTIONS_FINISHED,
                    0,
                    pointer as isize,
                )
            } == 0
            {
                unsafe { drop(Box::from_raw(pointer)) };
            }
        });
    if let Err(error) = spawned {
        if let Ok(mut state) = qicut_caption_browser_context().lock()
            && let Some(context) = state.as_mut()
        {
            context.busy = false;
            context.status = format!("Could not load translation options: {error}");
        }
        qicut_render_page(window);
    }
}

fn qicut_finish_translation_options(window: HWND, lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let completion =
        unsafe { Box::from_raw(lparam as *mut QiCutCaptionBrowserTranslationOptionsFinished) };
    let source = completion.source;
    let is_current = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| {
            state.as_ref().map(|context| {
                context.busy
                    && context.project_id == source.project_id
                    && context.revision == source.revision
                    && context.sequence_id == source.sequence_id
                    && context.track_id == source.track_id
            })
        })
        .unwrap_or(false);
    if !is_current {
        qicut_write_status(
            window,
            "Caption Browser changed while translation options were loading",
        );
        qicut_translation_options_reset_busy();
        qicut_render_page(window);
        return;
    }
    let (services, catalog) = match completion.result {
        Ok(options) => options,
        Err(error) => {
            qicut_translation_options_reset_busy();
            qicut_write_status(
                window,
                format!("Could not load translation options: {error}"),
            );
            qicut_render_page(window);
            return;
        }
    };
    if let Err(error) =
        super::qicut_caption_translation_dialog::qicut_open(window, source, services, catalog)
    {
        qicut_translation_options_reset_busy();
        qicut_write_status(
            window,
            format!("Could not open caption translation: {error}"),
        );
        qicut_render_page(window);
    }
}

fn qicut_translation_options_reset_busy() {
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = false;
    }
}

fn qicut_current_caption_track_snapshot()
-> Result<qicut_editor::QiCutCaptionTranscriptSnapshot, String> {
    let (manifest_path, project_id, revision, sequence_id, track_id, locked, busy) = {
        let state = qicut_caption_browser_context()
            .lock()
            .map_err(|_| "QiCut caption browser state is unavailable".to_owned())?;
        let context = state
            .as_ref()
            .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
        (
            context.manifest_path.clone(),
            context.project_id.clone(),
            context.revision,
            context.sequence_id.clone(),
            context.track_id.clone(),
            context.locked,
            context.busy,
        )
    };
    if busy {
        return Err("Wait for the current caption operation to finish".to_owned());
    }
    if locked {
        return Err("Unlock the captions track before translating it".to_owned());
    }
    qicut_editor::qicut_sync_external_project();
    let snapshot = qicut_editor::qicut_caption_transcript_snapshot_for_identity(
        &manifest_path,
        &project_id,
        &sequence_id,
        &track_id,
    )?;
    if snapshot.revision != revision {
        return Err(
            "The project changed while Caption Browser was open; close and reopen it".to_owned(),
        );
    }
    if snapshot.track.locked {
        return Err("Unlock the captions track before translating it".to_owned());
    }
    if snapshot.track.captions.is_empty() {
        return Err("Add caption cues before translating this track".to_owned());
    }
    Ok(snapshot)
}

pub(super) fn qicut_translation_dialog_closed(window: HWND) {
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = false;
    }
    if !window.is_null() {
        qicut_render_page(window);
        unsafe { SetForegroundWindow(window) };
    }
}

pub(super) fn qicut_translation_committed(
    window: HWND,
    source: &qicut_editor::QiCutCaptionTranscriptSnapshot,
    translated_track_id: &str,
) -> Result<(), String> {
    qicut_editor::qicut_sync_external_project();
    let translated = qicut_editor::qicut_caption_transcript_snapshot_for_identity(
        &source.manifest_path,
        &source.project_id,
        &source.sequence_id,
        translated_track_id,
    )?;
    if translated.revision <= source.revision {
        return Err("The translated track did not advance the project revision".to_owned());
    }
    if translated.track.captions.len() != source.track.captions.len() {
        return Err("The translated track does not contain the expected cue count".to_owned());
    }
    qicut_editor::qicut_select_track(translated.track_id.clone(), false);
    let (parent, status) = {
        let mut state = qicut_caption_browser_context()
            .lock()
            .map_err(|_| "QiCut caption browser state is unavailable".to_owned())?;
        let context = state
            .as_mut()
            .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
        if context.project_id != source.project_id
            || context.sequence_id != source.sequence_id
            || context.revision != source.revision
        {
            return Err("Caption Browser changed while translation was running".to_owned());
        }
        context.track_id = translated.track_id;
        context.track = translated.track;
        context.revision = translated.revision;
        context.locked = context.track.locked;
        context.busy = false;
        context.status = format!(
            "Created translated track · {} cue(s)",
            context.track.captions.len()
        );
        (context.parent as HWND, context.status.clone())
    };
    unsafe { PostMessageW(parent, QICUT_WM_REFRESH, 0, 0) };
    qicut_render_page(window);
    qicut_write_status(window, status);
    Ok(())
}

fn qicut_selected_row_count(window: HWND) -> Option<usize> {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_LIST)) };
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    (count >= 0).then_some(count as usize)
}

fn qicut_selected_caption_ids(window: HWND) -> Result<Vec<String>, String> {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_LIST)) };
    let count = qicut_selected_row_count(window).unwrap_or(0);
    if count == 0 {
        return Err("Select at least one caption cue".to_owned());
    }
    if count > QICUT_CAPTION_BROWSER_DELETE_LIMIT {
        return Err(format!(
            "Select no more than {QICUT_CAPTION_BROWSER_DELETE_LIMIT} caption cues at a time"
        ));
    }
    let mut rows = vec![0_i32; count];
    let selected = unsafe {
        SendMessageW(
            list,
            LB_GETSELITEMS,
            rows.len(),
            rows.as_mut_ptr() as LPARAM,
        )
    };
    if selected < 0 {
        return Err("Windows could not read the selected caption cues".to_owned());
    }
    rows.truncate((selected as usize).min(rows.len()));
    let visible = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())?
        .as_ref()
        .map(|context| context.visible_caption_ids.clone())
        .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
    let ids = rows
        .into_iter()
        .filter_map(|row| visible.get(row as usize).cloned())
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Err("No caption cues are selected".to_owned());
    }
    Ok(ids)
}

fn qicut_start_visual_style_selection(window: HWND) {
    let caption_ids = match qicut_selected_caption_ids(window) {
        Ok(ids) => ids,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    if caption_ids.len() > QICUT_CAPTION_BROWSER_STYLE_LIMIT {
        qicut_write_status(
            window,
            format!(
                "Select no more than {QICUT_CAPTION_BROWSER_STYLE_LIMIT} cues for visual styling"
            ),
        );
        return;
    }
    let context = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())
        .and_then(|state| {
            let context = state
                .as_ref()
                .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
            if context.busy {
                return Err("Wait for the current caption edit to finish".to_owned());
            }
            if context.locked {
                return Err("Unlock the captions track before styling cues".to_owned());
            }
            Ok((
                context.sequence_id.clone(),
                context.track_id.clone(),
                context.parent as HWND,
            ))
        });
    let (sequence_id, track_id, parent) = match context {
        Ok(context) => context,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    if let Err(error) = qicut_editor::qicut_select_caption_batch_for_visual_style(
        sequence_id,
        track_id,
        caption_ids.clone(),
    ) {
        qicut_write_status(window, error);
        return;
    }
    unsafe {
        PostMessageW(parent, QICUT_WM_CAPTION_BATCH_SELECTION, 0, 0);
        SetForegroundWindow(parent);
    }
    qicut_write_status(
        window,
        format!(
            "Loaded {} cue(s). The first cue supplies the visual template; edit it and choose Apply Visual to copy it to the selection.",
            caption_ids.len()
        ),
    );
}

fn qicut_seek_selected(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_LIST)) };
    let caret = unsafe { SendMessageW(list, LB_GETCARETINDEX, 0, 0) };
    let visible = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|context| context.visible_caption_ids.clone())
        });
    let track = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|context| context.track.clone()));
    if caret < 0 {
        qicut_write_status(window, "Select a caption cue to seek to it");
        return;
    }
    let Some(caption_id) = visible.and_then(|ids| ids.get(caret as usize).cloned()) else {
        qicut_write_status(window, "The selected caption cue is no longer available");
        return;
    };
    let Some(cue) =
        track.and_then(|track| track.captions.into_iter().find(|cue| cue.id == caption_id))
    else {
        qicut_write_status(window, "The selected caption cue is no longer available");
        return;
    };
    qicut_editor::qicut_select_caption(cue.id, cue.start_us);
    let parent = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|context| context.parent as HWND))
        .unwrap_or(window);
    unsafe { PostMessageW(parent, QICUT_WM_REFRESH, 0, 0) };
    qicut_write_status(
        window,
        format!("Timeline moved to {}", qicut_format_time(cue.start_us)),
    );
}

fn qicut_start_delete(window: HWND) {
    let caption_ids = match qicut_selected_caption_ids(window) {
        Ok(ids) => ids,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    let prepared = qicut_caption_browser_context()
        .lock()
        .map_err(|_| "QiCut caption browser state is unavailable".to_owned())
        .and_then(|state| {
            let context = state
                .as_ref()
                .ok_or_else(|| "QiCut caption browser is closed".to_owned())?;
            if context.busy {
                return Err("Wait for the current caption edit to finish".to_owned());
            }
            if context.locked {
                return Err("Unlock the captions track before deleting cues".to_owned());
            }
            Ok((
                context.manifest_path.clone(),
                context.project_id.clone(),
                context.revision,
                context.sequence_id.clone(),
                context.track_id.clone(),
                context.parent as HWND,
            ))
        });
    let (manifest_path, project_id, revision, sequence_id, track_id, _parent) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            qicut_write_status(window, error);
            return;
        }
    };
    let prompt = qicut_wide(&format!(
        "Delete {} selected caption cue(s)?\nYou can undo this edit with Ctrl+Z.",
        caption_ids.len()
    ));
    let title = qicut_wide("QiCut — Delete Caption Cues");
    if unsafe {
        MessageBoxW(
            window,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } != IDYES
    {
        return;
    }
    let command = QiCutEditCommand::DeleteCaptionCues {
        sequence_id: sequence_id.clone(),
        track_id: track_id.clone(),
        caption_ids: caption_ids.clone(),
    };
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = true;
        context.status = format!("Deleting {} caption cue(s)…", caption_ids.len());
    }
    qicut_update_selection_status(window);
    let window_handle = window as isize;
    let spawned = thread::Builder::new()
        .name("qicut-caption-batch-delete".to_owned())
        .spawn(move || {
            let result = qicut_editor::qicut_caption_transcript_snapshot_for_identity(
                &manifest_path,
                &project_id,
                &sequence_id,
                &track_id,
            )
            .and_then(|snapshot| {
                if snapshot.revision != revision {
                    return Err(
                        "The project changed after the caption list was inspected".to_owned()
                    );
                }
                qicut_editor::qicut_apply_command_for_project_at_revision(
                    &manifest_path,
                    command,
                    format!("Deleted {} caption cues", caption_ids.len()),
                    revision,
                    "desktop_caption_delete_batch",
                )
            });
            let completion = Box::new(QiCutCaptionBrowserDeleteFinished {
                result,
                caption_ids,
            });
            let completion_pointer = Box::into_raw(completion);
            if unsafe {
                PostMessageW(
                    window_handle as HWND,
                    QICUT_CAPTION_BROWSER_DELETE_FINISHED,
                    0,
                    completion_pointer as isize,
                )
            } == 0
            {
                unsafe { drop(Box::from_raw(completion_pointer)) };
            }
        });
    if let Err(error) = spawned {
        if let Ok(mut state) = qicut_caption_browser_context().lock()
            && let Some(context) = state.as_mut()
        {
            context.busy = false;
            context.status = format!("Could not start caption deletion: {error}");
        }
        qicut_render_page(window);
    }
}

fn qicut_finish_delete(window: HWND, lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let completion = unsafe { Box::from_raw(lparam as *mut QiCutCaptionBrowserDeleteFinished) };
    let identity = qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| {
            state.as_ref().map(|context| {
                (
                    context.manifest_path.clone(),
                    context.project_id.clone(),
                    context.sequence_id.clone(),
                    context.track_id.clone(),
                    context.parent as HWND,
                )
            })
        });
    if let Some((manifest_path, project_id, sequence_id, track_id, parent)) = identity {
        match completion.result {
            Ok(()) => match qicut_editor::qicut_caption_transcript_snapshot_for_identity(
                &manifest_path,
                &project_id,
                &sequence_id,
                &track_id,
            ) {
                Ok(snapshot) => {
                    qicut_editor::qicut_clear_deleted_caption_selection(&completion.caption_ids);
                    if let Ok(mut state) = qicut_caption_browser_context().lock()
                        && let Some(context) = state.as_mut()
                    {
                        context.revision = snapshot.revision;
                        context.track = snapshot.track;
                        context.locked = context.track.locked;
                        context.status =
                            format!("Deleted {} caption cue(s)", completion.caption_ids.len());
                    }
                    unsafe { PostMessageW(parent, QICUT_WM_REFRESH, 0, 0) };
                }
                Err(error) => qicut_set_status(format!(
                    "Cues were deleted, but the browser could not refresh: {error}"
                )),
            },
            Err(error) => {
                qicut_editor::qicut_sync_external_project();
                match qicut_editor::qicut_caption_transcript_snapshot_for_identity(
                    &manifest_path,
                    &project_id,
                    &sequence_id,
                    &track_id,
                ) {
                    Ok(snapshot) => {
                        if let Ok(mut state) = qicut_caption_browser_context().lock()
                            && let Some(context) = state.as_mut()
                        {
                            let changed = snapshot.revision != context.revision;
                            context.revision = snapshot.revision;
                            context.track = snapshot.track;
                            context.locked = context.track.locked;
                            context.status = if changed {
                                "The project changed. Caption list refreshed; select cues again."
                                    .to_owned()
                            } else {
                                error
                            };
                        }
                    }
                    Err(refresh_error) => qicut_set_status(format!("{error} · {refresh_error}")),
                }
            }
        }
    }
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = false;
    }
    qicut_render_page(window);
}

fn qicut_write_status(window: HWND, message: impl AsRef<str>) {
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_STATUS)) };
    unsafe { SetWindowTextW(status, qicut_wide(message.as_ref()).as_ptr()) };
}

fn qicut_set_status(message: String) {
    if let Ok(mut state) = qicut_caption_browser_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.status = message.clone();
        let window = context.window as HWND;
        if !window.is_null() {
            qicut_write_status(window, message);
        }
    }
}

fn qicut_is_busy() -> bool {
    qicut_caption_browser_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|context| context.busy))
        .unwrap_or(false)
}

fn qicut_close(window: HWND) {
    unsafe { DestroyWindow(window) };
}

fn qicut_release_window(window: HWND) {
    let parent = {
        let Ok(mut state) = qicut_caption_browser_context().lock() else {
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
    unsafe {
        EnableWindow(parent, 1);
        SetForegroundWindow(parent);
        PostMessageW(parent, QICUT_WM_REFRESH, 0, 0);
    }
}

fn qicut_read_search(window: HWND) -> Result<String, String> {
    let search = unsafe { GetDlgItem(window, i32::from(QICUT_CAPTION_BROWSER_SEARCH)) };
    let length = unsafe { GetWindowTextLengthW(search) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let read = unsafe { GetWindowTextW(search, buffer.as_mut_ptr(), buffer.len() as i32) }.max(0);
    Ok(String::from_utf16_lossy(&buffer[..read as usize]))
}

fn qicut_format_time(time_us: u64) -> String {
    format!("{:.3}s", time_us as f64 / 1_000_000.0)
}

fn qicut_display_text(text: &str) -> String {
    let mut displayed = text
        .chars()
        .take(QICUT_CAPTION_BROWSER_TEXT_LIMIT)
        .collect::<String>();
    if text.chars().count() > QICUT_CAPTION_BROWSER_TEXT_LIMIT {
        displayed.push('…');
    }
    displayed
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

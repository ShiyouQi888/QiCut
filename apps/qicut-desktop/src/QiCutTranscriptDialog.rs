//! Native, paged transcript selection window shared with the MCP transcript model.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
    thread,
};

use qicut_core::QiCutEditCommand;
use qicut_project::{
    QICUT_TRANSCRIPT_PAGE_LIMIT, QICUT_TRANSCRIPT_SELECTION_LIMIT, QiCutTrack, QiCutTranscriptWord,
    qicut_transcript_page, qicut_transcript_selection_ranges,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_DELETE, VK_ESCAPE},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GetClientRect, GetDlgItem, IDC_ARROW, LB_ADDSTRING, LB_ERR, LB_GETCARETINDEX,
            LB_GETSELCOUNT, LB_GETSELITEMS, LB_INITSTORAGE, LB_RESETCONTENT, LB_SETSEL,
            LBN_SELCHANGE, LBS_EXTENDEDSEL, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LoadCursorW,
            MoveWindow, PostMessageW, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_LBUTTONUP,
            WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
            WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_TRANSCRIPT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 84, 114, 97, 110, 115, 99, 114, 105, 112, 116, 87, 105, 110, 100, 111,
    119, 0,
];
const QICUT_TRANSCRIPT_CUT_FINISHED: u32 = 0x8000 + 46;
const QICUT_TRANSCRIPT_LIST: u16 = 4401;
const QICUT_TRANSCRIPT_PREVIOUS: u16 = 4402;
const QICUT_TRANSCRIPT_NEXT: u16 = 4403;
const QICUT_TRANSCRIPT_CUT: u16 = 4404;
const QICUT_TRANSCRIPT_CLOSE: u16 = 4405;
const QICUT_TRANSCRIPT_PAGE_LABEL: u16 = 4406;
const QICUT_TRANSCRIPT_SELECTION_LABEL: u16 = 4407;
const QICUT_TRANSCRIPT_HINT: u16 = 4408;
const QICUT_TRANSCRIPT_CLEAR_SELECTION: u16 = 4409;
const QICUT_TRANSCRIPT_SEEK_CARET: u16 = 4410;
const QICUT_TRANSCRIPT_TEXT_DISPLAY_LIMIT: usize = 480;
const QICUT_TRANSCRIPT_RANGE_MERGE_GAP_US: u64 = 1_000;

static QICUT_TRANSCRIPT_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_TRANSCRIPT_CONTEXT: OnceLock<Mutex<Option<QiCutTranscriptDialogState>>> =
    OnceLock::new();

struct QiCutTranscriptDialogState {
    parent: isize,
    window: isize,
    manifest_path: PathBuf,
    project_id: String,
    revision: u64,
    sequence_id: String,
    track_id: String,
    track: QiCutTrack,
    page_offset: usize,
    page_words: Vec<QiCutTranscriptWord>,
    total_words: usize,
    selected_words: BTreeMap<usize, QiCutTranscriptWord>,
    locked: bool,
    busy: bool,
    status: String,
}

struct QiCutTranscriptCutFinished {
    result: Result<(), String>,
    selected_word_count: usize,
    cut_range_count: usize,
    removed_duration_us: u64,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_transcript_context()
        .lock()
        .map_err(|_| "QiCut transcript window state is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let snapshot = qicut_editor::qicut_selected_caption_transcript_snapshot()?;
    let initial_page = qicut_transcript_page(&snapshot.track, 0, QICUT_TRANSCRIPT_PAGE_LIMIT)?;
    let locked = snapshot.track.locked;
    let state = QiCutTranscriptDialogState {
        parent: parent as isize,
        window: 0,
        manifest_path: snapshot.manifest_path,
        project_id: snapshot.project_id,
        revision: snapshot.revision,
        sequence_id: snapshot.sequence_id,
        track_id: snapshot.track_id,
        track: snapshot.track,
        page_offset: 0,
        page_words: initial_page.0,
        total_words: initial_page.1,
        selected_words: BTreeMap::new(),
        locked,
        busy: false,
        status: String::new(),
    };
    *qicut_transcript_context()
        .lock()
        .map_err(|_| "QiCut transcript window state is unavailable".to_owned())? = Some(state);

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Cut by Transcript");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_TRANSCRIPT_CLASS_NAME.as_ptr(),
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
        *qicut_transcript_context()
            .lock()
            .map_err(|_| "QiCut transcript window state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's transcript selection window".to_owned());
    }
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
    }
    Ok(())
}

fn qicut_register_class() -> Result<(), String> {
    QICUT_TRANSCRIPT_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_transcript_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_TRANSCRIPT_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's transcript window".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_transcript_context() -> &'static Mutex<Option<QiCutTranscriptDialogState>> {
    QICUT_TRANSCRIPT_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_transcript_window_proc(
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
                    (id, notification)
                        if id == QICUT_TRANSCRIPT_LIST && notification == LBN_SELCHANGE as u16 =>
                    {
                        qicut_update_selection(window);
                        0
                    }
                    (QICUT_TRANSCRIPT_PREVIOUS, 0) => {
                        qicut_change_page(window, false);
                        0
                    }
                    (QICUT_TRANSCRIPT_NEXT, 0) => {
                        qicut_change_page(window, true);
                        0
                    }
                    (QICUT_TRANSCRIPT_CUT, 0) => {
                        qicut_start_cut(window);
                        0
                    }
                    (QICUT_TRANSCRIPT_CLEAR_SELECTION, 0) => {
                        qicut_clear_selection(window);
                        0
                    }
                    (QICUT_TRANSCRIPT_SEEK_CARET, 0) => {
                        qicut_seek_caret(window);
                        0
                    }
                    (QICUT_TRANSCRIPT_CLOSE, 0) => {
                        let busy = qicut_transcript_context()
                            .lock()
                            .ok()
                            .and_then(|state| state.as_ref().map(|state| state.busy))
                            .unwrap_or(false);
                        if !busy {
                            qicut_close(window);
                        }
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            QICUT_TRANSCRIPT_CUT_FINISHED => {
                qicut_finish_cut(window, lparam);
                0
            }
            WM_CLOSE => {
                let busy = qicut_transcript_context()
                    .lock()
                    .ok()
                    .and_then(|state| state.as_ref().map(|state| state.busy))
                    .unwrap_or(false);
                if !busy {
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
    let button_class = qicut_wide("BUTTON");
    let listbox_class = qicut_wide("LISTBOX");
    for (id, label) in [
        (
            QICUT_TRANSCRIPT_HINT,
            "Select runs by dragging. Shift-click extends; Ctrl-click toggles. Selecting text seeks the timeline.",
        ),
        (QICUT_TRANSCRIPT_PAGE_LABEL, ""),
        (QICUT_TRANSCRIPT_SELECTION_LABEL, ""),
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
            listbox_class.as_ptr(),
            qicut_wide("").as_ptr(),
            list_style,
            0,
            0,
            0,
            0,
            window,
            QICUT_TRANSCRIPT_LIST as usize as *mut _,
            instance,
            null(),
        )
    };
    if list.is_null() {
        qicut_set_status("Windows could not create the transcript list".to_owned());
    } else if unsafe {
        SetWindowSubclass(
            list,
            Some(qicut_transcript_list_subclass_proc),
            1,
            window as usize,
        )
    } == 0
    {
        qicut_set_status(
            "Keyboard shortcuts are unavailable; use the Cut and Close buttons".to_owned(),
        );
    }
    for (id, label) in [
        (QICUT_TRANSCRIPT_PREVIOUS, "Previous"),
        (QICUT_TRANSCRIPT_NEXT, "Next"),
        (QICUT_TRANSCRIPT_CUT, "Cut Selected"),
        (QICUT_TRANSCRIPT_CLOSE, "Close"),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                label.as_ptr(),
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
    unsafe { qicut_layout_controls(window) };
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_LIST)) };
    let hint = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_HINT)) };
    let page = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_PAGE_LABEL)) };
    let selection = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_SELECTION_LABEL)) };
    let previous = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_PREVIOUS)) };
    let next = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_NEXT)) };
    let cut = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_CUT)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_CLOSE)) };
    let list_top = 76;
    let footer_top = (height - 84).max(list_top + 40);
    unsafe {
        MoveWindow(hint, 16, 12, width - 32, 42, 1);
        MoveWindow(previous, 16, 48, 92, 24, 1);
        MoveWindow(page, 120, 48, (width - 240).max(1), 24, 1);
        MoveWindow(next, width - 108, 48, 92, 24, 1);
        MoveWindow(
            list,
            16,
            list_top,
            width - 32,
            footer_top - list_top - 12,
            1,
        );
        MoveWindow(selection, 16, footer_top, width - 32, 24, 1);
        MoveWindow(cut, width - 224, footer_top + 32, 122, 28, 1);
        MoveWindow(close, width - 92, footer_top + 32, 76, 28, 1);
    }
}

fn qicut_render_page(window: HWND) {
    let (selected, words) = {
        let Ok(mut state) = qicut_transcript_context().lock() else {
            return;
        };
        let Some(context) = state.as_mut() else {
            return;
        };
        let page = match qicut_transcript_page(
            &context.track,
            context.page_offset,
            QICUT_TRANSCRIPT_PAGE_LIMIT,
        ) {
            Ok(page) => page,
            Err(error) => {
                context.status = error;
                (Vec::new(), context.total_words)
            }
        };
        context.page_words = page.0;
        context.total_words = page.1;
        (
            context
                .selected_words
                .keys()
                .copied()
                .collect::<BTreeSet<_>>(),
            context.page_words.clone(),
        )
    };
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_LIST)) };
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        SendMessageW(
            list,
            LB_INITSTORAGE,
            words.len(),
            (words
                .len()
                .saturating_mul(QICUT_TRANSCRIPT_TEXT_DISPLAY_LIMIT)
                .saturating_mul(2)) as isize,
        );
    }
    for (row, word) in words.iter().enumerate() {
        let line = format!(
            "{} – {}    {}",
            qicut_format_time(word.start_us),
            qicut_format_time(word.end_us),
            qicut_display_text(&word.text)
        );
        let wide = qicut_wide(&line);
        let result = unsafe { SendMessageW(list, LB_ADDSTRING, 0, wide.as_ptr() as isize) };
        if result == LB_ERR as isize {
            if let Ok(mut state) = qicut_transcript_context().lock()
                && let Some(context) = state.as_mut()
            {
                context.status = "Windows could not populate the transcript page".to_owned();
            }
            break;
        }
        if selected.contains(&word.index) {
            unsafe { SendMessageW(list, LB_SETSEL, 1, row as isize) };
        }
    }

    let (page_offset, total_words, status, selected_words, busy, locked) =
        qicut_transcript_context()
            .lock()
            .ok()
            .and_then(|state| {
                state.as_ref().map(|state| {
                    (
                        state.page_offset,
                        state.total_words,
                        state.status.clone(),
                        state.selected_words.clone(),
                        state.busy,
                        state.locked,
                    )
                })
            })
            .unwrap_or_default();
    let first = if total_words == 0 {
        0
    } else {
        page_offset.saturating_add(1)
    };
    let last = page_offset.saturating_add(words.len()).min(total_words);
    let page_count = total_words.div_ceil(QICUT_TRANSCRIPT_PAGE_LIMIT);
    let page_number = if page_count == 0 {
        0
    } else {
        page_offset / QICUT_TRANSCRIPT_PAGE_LIMIT + 1
    };
    let page_label = qicut_wide(&format!(
        "Page {page_number} of {page_count} · entries {first}–{last} of {total_words} · revision {}",
        qicut_transcript_context()
            .lock()
            .ok()
            .and_then(|state| state.as_ref().map(|state| state.revision))
            .unwrap_or_default()
    ));
    let (range_count, duration_us) = qicut_selection_summary(&selected_words);
    let selected_count = selected_words.len();
    let selection_text = if !status.is_empty() {
        status
    } else if locked {
        format!(
            "Captions track is locked · {selected_count} selected · {range_count} cut range(s) · {:.1} s",
            duration_us as f64 / 1_000_000.0
        )
    } else {
        format!(
            "{selected_count} selected · {range_count} cut range(s) · {:.1} s removed",
            duration_us as f64 / 1_000_000.0
        )
    };
    let page_label_control = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_PAGE_LABEL)) };
    let selection_label =
        unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_SELECTION_LABEL)) };
    let previous = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_PREVIOUS)) };
    let next = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_NEXT)) };
    let cut = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_CUT)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_CLOSE)) };
    unsafe {
        SetWindowTextW(page_label_control, page_label.as_ptr());
        let selection_wide = qicut_wide(&selection_text);
        SetWindowTextW(selection_label, selection_wide.as_ptr());
        EnableWindow(previous, qicut_enabled(!busy && page_offset > 0));
        EnableWindow(next, qicut_enabled(!busy && last < total_words));
        EnableWindow(cut, qicut_enabled(!busy && !locked && selected_count > 0));
        EnableWindow(close, qicut_enabled(!busy));
        EnableWindow(list, qicut_enabled(!busy));
    }
}

fn qicut_change_page(window: HWND, next_page: bool) {
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
        && !context.busy
    {
        if next_page {
            if context
                .page_offset
                .saturating_add(QICUT_TRANSCRIPT_PAGE_LIMIT)
                < context.total_words
            {
                context.page_offset = context
                    .page_offset
                    .saturating_add(QICUT_TRANSCRIPT_PAGE_LIMIT);
            }
        } else {
            context.page_offset = context
                .page_offset
                .saturating_sub(QICUT_TRANSCRIPT_PAGE_LIMIT);
        }
        context.status.clear();
    }
    qicut_render_page(window);
}

fn qicut_clear_selection(window: HWND) {
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.selected_words.clear();
        context.status.clear();
    }
    qicut_render_page(window);
}

unsafe extern "system" fn qicut_transcript_list_subclass_proc(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    dialog_window: usize,
) -> LRESULT {
    if message == WM_KEYDOWN {
        let command = if wparam == VK_DELETE as usize {
            Some(QICUT_TRANSCRIPT_CUT)
        } else if wparam == VK_ESCAPE as usize {
            Some(QICUT_TRANSCRIPT_CLEAR_SELECTION)
        } else {
            None
        };
        if let Some(command) = command {
            unsafe {
                SendMessageW(dialog_window as HWND, WM_COMMAND, command as WPARAM, 0);
            }
            return 0;
        }
    }
    let result = unsafe { DefSubclassProc(list, message, wparam, lparam) };
    if message == WM_LBUTTONUP {
        unsafe {
            SendMessageW(
                dialog_window as HWND,
                WM_COMMAND,
                QICUT_TRANSCRIPT_SEEK_CARET as WPARAM,
                0,
            );
        }
    }
    result
}

fn qicut_update_selection(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_LIST)) };
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if count < 0 {
        return;
    }
    let mut rows = vec![0_i32; (count as usize).min(QICUT_TRANSCRIPT_PAGE_LIMIT)];
    let selected_count =
        unsafe { SendMessageW(list, LB_GETSELITEMS, rows.len(), rows.as_mut_ptr() as isize) };
    if selected_count < 0 {
        return;
    }
    rows.truncate((selected_count as usize).min(rows.len()));
    let (page_words, prior) = {
        let Ok(state) = qicut_transcript_context().lock() else {
            return;
        };
        let Some(context) = state.as_ref() else {
            return;
        };
        (context.page_words.clone(), context.selected_words.clone())
    };
    let mut candidate = prior;
    for word in &page_words {
        candidate.remove(&word.index);
    }
    for row in rows {
        if let Some(word) = page_words.get(row as usize) {
            candidate.insert(word.index, word.clone());
        }
    }
    if candidate.len() > QICUT_TRANSCRIPT_SELECTION_LIMIT {
        if let Ok(mut state) = qicut_transcript_context().lock()
            && let Some(context) = state.as_mut()
        {
            context.status =
                format!("Selection limit is {QICUT_TRANSCRIPT_SELECTION_LIMIT} transcript entries");
        }
        qicut_render_page(window);
        return;
    }
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.selected_words = candidate;
        context.status.clear();
    }
    qicut_seek_caret(window);
    qicut_render_page(window);
}

fn qicut_seek_caret(window: HWND) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_TRANSCRIPT_LIST)) };
    let caret = unsafe { SendMessageW(list, LB_GETCARETINDEX, 0, 0) };
    let page_words = qicut_transcript_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.page_words.clone()));
    if caret >= 0
        && let Some(word) = page_words.and_then(|words| words.get(caret as usize).cloned())
    {
        qicut_editor::qicut_set_playhead(word.start_us);
        if let Ok(state) = qicut_transcript_context().lock()
            && let Some(context) = state.as_ref()
        {
            unsafe {
                windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                    context.parent as HWND,
                    null(),
                    0,
                );
            }
        }
    }
}

fn qicut_start_cut(window: HWND) {
    let prepared = {
        let Ok(state) = qicut_transcript_context().lock() else {
            return;
        };
        let Some(context) = state.as_ref() else {
            return;
        };
        if context.busy || context.locked || context.selected_words.is_empty() {
            return;
        }
        qicut_transcript_selection_ranges(
            &context.track,
            &context.selected_words.keys().copied().collect::<Vec<_>>(),
        )
        .map(|selection| {
            (
                context.manifest_path.clone(),
                context.project_id.clone(),
                context.revision,
                context.sequence_id.clone(),
                context.track_id.clone(),
                selection,
            )
        })
    };
    let (manifest_path, project_id, revision, sequence_id, track_id, selection) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            if let Ok(mut state) = qicut_transcript_context().lock()
                && let Some(context) = state.as_mut()
            {
                context.status = error;
            }
            qicut_render_page(window);
            return;
        }
    };
    let selected_word_count = selection.selected_word_count;
    let cut_range_count = selection.ranges.len();
    let removed_duration_us = selection.removed_duration_us;
    let command = QiCutEditCommand::CutTimelineRanges {
        sequence_id: sequence_id.clone(),
        ranges: selection.ranges,
    };
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = true;
        context.status = "Applying transcript cuts…".to_owned();
    }
    qicut_render_page(window);
    let window_handle = window as isize;
    let spawned = thread::Builder::new()
        .name("qicut-transcript-cut".to_owned())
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
                        "The project changed after this transcript was inspected".to_owned()
                    );
                }
                qicut_editor::qicut_apply_command_for_project_at_revision(
                    &manifest_path,
                    command,
                    format!("Cut {selected_word_count} transcript entries"),
                    revision,
                    "desktop_transcript_cut",
                )
            });
            let completion = Box::new(QiCutTranscriptCutFinished {
                result,
                selected_word_count,
                cut_range_count,
                removed_duration_us,
            });
            let completion_pointer = Box::into_raw(completion);
            let posted = unsafe {
                PostMessageW(
                    window_handle as HWND,
                    QICUT_TRANSCRIPT_CUT_FINISHED,
                    0,
                    completion_pointer as isize,
                )
            };
            if posted == 0 {
                unsafe { drop(Box::from_raw(completion_pointer)) };
            }
        });
    if let Err(error) = spawned {
        if let Ok(mut state) = qicut_transcript_context().lock()
            && let Some(context) = state.as_mut()
        {
            context.busy = false;
            context.status = format!("Could not start transcript cut: {error}");
        }
        qicut_render_page(window);
    }
}

fn qicut_finish_cut(window: HWND, lparam: LPARAM) {
    if lparam == 0 {
        return;
    }
    let completion = unsafe { Box::from_raw(lparam as *mut QiCutTranscriptCutFinished) };
    let identity = qicut_transcript_context().lock().ok().and_then(|state| {
        state.as_ref().map(|context| {
            (
                context.manifest_path.clone(),
                context.project_id.clone(),
                context.sequence_id.clone(),
                context.track_id.clone(),
            )
        })
    });
    if let Some((manifest_path, project_id, sequence_id, track_id)) = identity {
        match completion.result {
            Ok(()) => match qicut_editor::qicut_caption_transcript_snapshot_for_identity(
                &manifest_path,
                &project_id,
                &sequence_id,
                &track_id,
            ) {
                Ok(snapshot) => {
                    if let Ok(mut state) = qicut_transcript_context().lock()
                        && let Some(context) = state.as_mut()
                    {
                        context.revision = snapshot.revision;
                        context.track = snapshot.track;
                        context.total_words = 0;
                        context.page_offset = 0;
                        context.selected_words.clear();
                        context.locked = context.track.locked;
                        context.busy = false;
                        context.status = format!(
                            "Cut {} entries in {} ranges · {:.1} s removed",
                            completion.selected_word_count,
                            completion.cut_range_count,
                            completion.removed_duration_us as f64 / 1_000_000.0
                        );
                    }
                    unsafe { PostMessageW(snapshot_parent(window), QICUT_WM_REFRESH, 0, 0) };
                }
                Err(error) => qicut_set_error(window, error),
            },
            Err(error) => {
                qicut_editor::qicut_sync_external_project();
                let refreshed = qicut_editor::qicut_caption_transcript_snapshot_for_identity(
                    &manifest_path,
                    &project_id,
                    &sequence_id,
                    &track_id,
                );
                if let Ok(snapshot) = refreshed
                    && let Ok(mut state) = qicut_transcript_context().lock()
                    && let Some(context) = state.as_mut()
                    && snapshot.revision != context.revision
                {
                    context.revision = snapshot.revision;
                    context.track = snapshot.track;
                    context.page_offset = 0;
                    context.selected_words.clear();
                    context.locked = context.track.locked;
                    context.status =
                        "The project changed. Transcript refreshed; select again.".to_owned();
                } else if let Ok(mut state) = qicut_transcript_context().lock()
                    && let Some(context) = state.as_mut()
                {
                    context.status = error;
                }
            }
        }
    }
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = false;
    }
    qicut_render_page(window);
}

fn snapshot_parent(window: HWND) -> HWND {
    qicut_transcript_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.parent as HWND))
        .unwrap_or(window)
}

fn qicut_set_error(window: HWND, message: String) {
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.busy = false;
        context.status = message;
    }
    qicut_render_page(window);
}

fn qicut_set_status(message: String) {
    if let Ok(mut state) = qicut_transcript_context().lock()
        && let Some(context) = state.as_mut()
    {
        context.status = message;
    }
}

fn qicut_close(window: HWND) {
    unsafe { DestroyWindow(window) };
}

fn qicut_release_window(window: HWND) {
    let parent = {
        let Ok(mut state) = qicut_transcript_context().lock() else {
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

fn qicut_selection_summary(selected: &BTreeMap<usize, QiCutTranscriptWord>) -> (usize, u64) {
    if selected.is_empty() {
        return (0, 0);
    }
    let mut ranges = Vec::<(u64, u64)>::new();
    let mut run: Option<(usize, u64, u64)> = None;
    for word in selected.values() {
        match run.take() {
            Some((last_index, start_us, _end_us)) if last_index + 1 == word.index => {
                run = Some((word.index, start_us, word.end_us));
            }
            Some((_last_index, start_us, end_us)) => {
                ranges.push((start_us, end_us));
                run = Some((word.index, word.start_us, word.end_us));
            }
            None => run = Some((word.index, word.start_us, word.end_us)),
        }
    }
    if let Some((_last_index, start_us, end_us)) = run {
        ranges.push((start_us, end_us));
    }
    ranges.retain(|(start_us, end_us)| end_us > start_us);
    ranges.sort_by_key(|(start_us, end_us)| (*start_us, *end_us));
    let mut merged = Vec::<(u64, u64)>::with_capacity(ranges.len());
    for (start_us, end_us) in ranges {
        if let Some(last) = merged.last_mut()
            && start_us <= last.1.saturating_add(QICUT_TRANSCRIPT_RANGE_MERGE_GAP_US)
        {
            last.1 = last.1.max(end_us);
        } else {
            merged.push((start_us, end_us));
        }
    }
    let duration_us = merged.iter().fold(0_u64, |total, (start_us, end_us)| {
        total.saturating_add(end_us.saturating_sub(*start_us))
    });
    (merged.len(), duration_us)
}

fn qicut_display_text(text: &str) -> String {
    let normalized = text.replace(['\r', '\n'], " ");
    let mut display = normalized
        .chars()
        .take(QICUT_TRANSCRIPT_TEXT_DISPLAY_LIMIT)
        .collect::<String>();
    if normalized.chars().count() > QICUT_TRANSCRIPT_TEXT_DISPLAY_LIMIT {
        display.push('…');
    }
    display
}

fn qicut_format_time(time_us: u64) -> String {
    let total_milliseconds = time_us / 1_000;
    let milliseconds = total_milliseconds % 1_000;
    let total_seconds = total_milliseconds / 1_000;
    let seconds = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes = total_minutes % 60;
    let hours = total_minutes / 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{milliseconds:03}")
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn qicut_enabled(enabled: bool) -> i32 {
    if enabled { 1 } else { 0 }
}

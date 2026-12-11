//! Native, frame-aligned still moment picker shared with QiCut's MCP suggestions.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_preferences::QiCutStillMomentStore;
use qicut_project::QiCutSequence;
use qicut_render::{QiCutStillMomentSuggestionSource, qicut_still_moment_suggestions};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST,
            CBS_HASSTRINGS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW,
            DestroyWindow, GetClientRect, GetDlgItem, IDC_ARROW, LB_ADDSTRING, LB_ERR,
            LB_GETSELCOUNT, LB_GETSELITEMS, LB_RESETCONTENT, LB_SETSEL, LBN_SELCHANGE,
            LBS_EXTENDEDSEL, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LoadCursorW, MoveWindow,
            PostMessageW, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_NCDESTROY,
            WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
            WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_STILL_MOMENT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 83, 116, 105, 108, 108, 77, 111, 109, 101, 110, 116, 68, 105, 97, 108,
    111, 103, 0,
];
const QICUT_STILL_SOURCE: u16 = 4610;
const QICUT_STILL_INTERVAL: u16 = 4611;
const QICUT_STILL_GENERATE: u16 = 4612;
const QICUT_STILL_LIST: u16 = 4613;
const QICUT_STILL_STATUS: u16 = 4614;
const QICUT_STILL_SELECT_ALL: u16 = 4615;
const QICUT_STILL_SELECT_NONE: u16 = 4616;
const QICUT_STILL_SAVE: u16 = 4617;
const QICUT_STILL_CLOSE: u16 = 4618;
const QICUT_STILL_HINT: u16 = 4619;
const QICUT_STILL_SOURCE_LABEL: u16 = 4620;
const QICUT_STILL_INTERVAL_LABEL: u16 = 4621;
const QICUT_STILL_MAX_MOMENTS: usize = 500;
const QICUT_STILL_INTERVALS: [u8; 8] = [1, 2, 3, 5, 10, 15, 30, 60];

static QICUT_STILL_MOMENT_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_STILL_MOMENT_CONTEXT: OnceLock<Mutex<Option<QiCutStillMomentDialogState>>> =
    OnceLock::new();

struct QiCutStillMomentDialogState {
    parent: isize,
    window: isize,
    project_id: String,
    project_revision: u64,
    sequence_id: String,
    sequence: QiCutSequence,
    duration_us: u64,
    candidates: Vec<u64>,
    saved_count: usize,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_still_moment_context()
        .lock()
        .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .cloned()
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let saved = QiCutStillMomentStore::for_current_user()
        .and_then(|store| store.get(&project.project_id, &sequence_id))
        .map_err(|error| format!("Could not read saved QiCut still moments: {error}"))?;
    let candidates = saved.map_or_else(Vec::new, |selection| selection.at_us);
    let saved_count = candidates.len();
    *qicut_still_moment_context()
        .lock()
        .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())? =
        Some(QiCutStillMomentDialogState {
            parent: parent as isize,
            window: 0,
            project_id: project.project_id,
            project_revision: project.revision,
            sequence_id,
            duration_us: qicut_editor::qicut_sequence_duration_us(&sequence),
            sequence,
            candidates,
            saved_count,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide("QiCut — Still Moment Selection");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            QICUT_STILL_MOMENT_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            820,
            640,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_still_moment_context()
            .lock()
            .map_err(|_| "QiCut still-moment window state is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's still-moment picker".to_owned());
    }
    if let Ok(mut state) = qicut_still_moment_context().lock()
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
    QICUT_STILL_MOMENT_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_still_moment_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: QICUT_STILL_MOMENT_CLASS_NAME.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's still-moment picker".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_still_moment_context() -> &'static Mutex<Option<QiCutStillMomentDialogState>> {
    QICUT_STILL_MOMENT_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_still_moment_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_render_candidates(window, true);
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
                        if id == QICUT_STILL_SOURCE && notification == CBN_SELCHANGE as u16 =>
                    {
                        qicut_update_interval_enabled(window);
                        0
                    }
                    (id, notification)
                        if id == QICUT_STILL_LIST && notification == LBN_SELCHANGE as u16 =>
                    {
                        qicut_update_status(window, None);
                        0
                    }
                    (QICUT_STILL_GENERATE, 0) => {
                        qicut_generate_candidates(window);
                        0
                    }
                    (QICUT_STILL_SELECT_ALL, 0) => {
                        qicut_select_all(window, true);
                        0
                    }
                    (QICUT_STILL_SELECT_NONE, 0) => {
                        qicut_select_all(window, false);
                        0
                    }
                    (QICUT_STILL_SAVE, 0) => {
                        qicut_save_selection(window);
                        0
                    }
                    (QICUT_STILL_CLOSE, 0) => {
                        DestroyWindow(window);
                        0
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
                DestroyWindow(window);
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            WM_NCDESTROY => {
                let parent = qicut_still_moment_context()
                    .lock()
                    .ok()
                    .and_then(|mut context| context.take().map(|state| state.parent as HWND));
                if let Some(parent) = parent {
                    EnableWindow(parent, 1);
                    SetForegroundWindow(parent);
                    PostMessageW(parent, QICUT_WM_REFRESH, 0, 0);
                }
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
    let combo_class = qicut_wide("COMBOBOX");
    let list_class = qicut_wide("LISTBOX");
    for (id, label) in [
        (QICUT_STILL_SOURCE_LABEL, "Candidate source"),
        (QICUT_STILL_INTERVAL_LABEL, "Interval"),
        (
            QICUT_STILL_HINT,
            "Choose quick picks and save them; saving none restores automatic scene midpoints on export.",
        ),
        (QICUT_STILL_STATUS, ""),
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
    for (id, label) in [
        (QICUT_STILL_SELECT_ALL, "Select All"),
        (QICUT_STILL_SELECT_NONE, "Select None"),
        (QICUT_STILL_GENERATE, "Generate Picks"),
        (QICUT_STILL_SAVE, "Save Selection"),
        (QICUT_STILL_CLOSE, "Close"),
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
    for (id, label) in [
        (QICUT_STILL_SOURCE, "STATIC"),
        (QICUT_STILL_INTERVAL, "STATIC"),
    ] {
        let label = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                combo_class.as_ptr(),
                label.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | CBS_DROPDOWNLIST as u32
                    | CBS_HASSTRINGS as u32,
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
    unsafe {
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
            QICUT_STILL_LIST as usize as *mut _,
            instance,
            null(),
        );
    }
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    for label in ["Scene Midpoints", "Timeline Markers", "Every N Seconds"] {
        let label = qicut_wide(label);
        unsafe { SendMessageW(source, CB_ADDSTRING, 0, label.as_ptr() as isize) };
    }
    unsafe { SendMessageW(source, CB_SETCURSEL, 0, 0) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    for seconds in QICUT_STILL_INTERVALS {
        let label = qicut_wide(&format!("{seconds} seconds"));
        unsafe { SendMessageW(interval, CB_ADDSTRING, 0, label.as_ptr() as isize) };
    }
    unsafe {
        SendMessageW(interval, CB_SETCURSEL, 3, 0);
        qicut_layout_controls(window);
        qicut_update_interval_enabled(window);
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let source_label = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE_LABEL)) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    let interval_label = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL_LABEL)) };
    let generate = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_GENERATE)) };
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    let hint = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_HINT)) };
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_STATUS)) };
    let select_all = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SELECT_ALL)) };
    let select_none = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SELECT_NONE)) };
    let save = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SAVE)) };
    let close = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_CLOSE)) };
    let list_top = 108;
    let footer_top = (height - 96).max(list_top + 40);
    unsafe {
        MoveWindow(hint, 16, 12, width - 32, 28, 1);
        MoveWindow(source_label, 16, 42, (width / 3 - 16).max(100), 18, 1);
        MoveWindow(
            interval_label,
            width / 3 + 8,
            42,
            (width / 3 - 16).max(100),
            18,
            1,
        );
        MoveWindow(source, 16, 62, (width / 3 - 16).max(100), 28, 1);
        MoveWindow(
            interval,
            width / 3 + 8,
            62,
            (width / 3 - 16).max(100),
            28,
            1,
        );
        MoveWindow(
            generate,
            width * 2 / 3 + 8,
            62,
            (width / 3 - 24).max(100),
            28,
            1,
        );
        MoveWindow(
            list,
            16,
            list_top,
            width - 32,
            footer_top - list_top - 10,
            1,
        );
        MoveWindow(status, 16, footer_top, width - 32, 24, 1);
        MoveWindow(select_all, 16, footer_top + 34, 100, 28, 1);
        MoveWindow(select_none, 124, footer_top + 34, 104, 28, 1);
        MoveWindow(close, width - 92, footer_top + 34, 76, 28, 1);
        MoveWindow(save, width - 232, footer_top + 34, 132, 28, 1);
    }
}

fn qicut_update_interval_enabled(window: HWND) {
    let source = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let interval = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
    let every_selected = unsafe { SendMessageW(source, CB_GETCURSEL, 0, 0) } == 2;
    unsafe { EnableWindow(interval, i32::from(every_selected)) };
}

fn qicut_generate_candidates(window: HWND) {
    let source_control = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_SOURCE)) };
    let source_index = unsafe { SendMessageW(source_control, CB_GETCURSEL, 0, 0) };
    let source = match source_index {
        0 => QiCutStillMomentSuggestionSource::Scenes,
        1 => QiCutStillMomentSuggestionSource::Markers,
        2 => {
            let interval_control = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_INTERVAL)) };
            let interval_index = unsafe { SendMessageW(interval_control, CB_GETCURSEL, 0, 0) };
            let Some(seconds) = usize::try_from(interval_index)
                .ok()
                .and_then(|index| QICUT_STILL_INTERVALS.get(index))
                .copied()
            else {
                qicut_update_status(window, Some("Choose a supported interval."));
                return;
            };
            QiCutStillMomentSuggestionSource::EverySeconds(seconds)
        }
        _ => {
            qicut_update_status(window, Some("Choose a candidate source."));
            return;
        }
    };
    let result = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|state| (state.sequence.clone(), state.duration_us))
        })
        .ok_or_else(|| "QiCut still-moment window state is unavailable".to_owned())
        .and_then(|(sequence, duration_us)| {
            qicut_still_moment_suggestions(&sequence, duration_us, source, QICUT_STILL_MAX_MOMENTS)
                .map_err(str::to_owned)
        });
    match result {
        Ok(candidates) => {
            if let Ok(mut state) = qicut_still_moment_context().lock()
                && let Some(state) = state.as_mut()
            {
                state.candidates = candidates;
                state.saved_count = 0;
            }
            qicut_render_candidates(window, true);
        }
        Err(message) => qicut_update_status(window, Some(&message)),
    }
}

fn qicut_render_candidates(window: HWND, select_all: bool) {
    let candidates = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.candidates.clone()))
        .unwrap_or_default();
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    unsafe { SendMessageW(list, LB_RESETCONTENT, 0, 0) };
    let mut failed = false;
    for at_us in &candidates {
        let label = qicut_wide(&qicut_format_moment(*at_us));
        if unsafe { SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize) }
            == LB_ERR as isize
        {
            failed = true;
            break;
        }
    }
    if select_all && !candidates.is_empty() {
        unsafe { SendMessageW(list, LB_SETSEL, 1, -1) };
    }
    qicut_update_status(
        window,
        failed.then_some("Windows could not populate the still-moment list."),
    );
}

fn qicut_select_all(window: HWND, selected: bool) {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    unsafe { SendMessageW(list, LB_SETSEL, usize::from(selected), -1) };
    qicut_update_status(window, None);
}

fn qicut_selected_rows(window: HWND) -> Result<Vec<usize>, String> {
    let list = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_LIST)) };
    let count = unsafe { SendMessageW(list, LB_GETSELCOUNT, 0, 0) };
    if count == LB_ERR as isize || count <= 0 {
        return Ok(Vec::new());
    }
    let mut rows = vec![0_i32; count as usize];
    let selected =
        unsafe { SendMessageW(list, LB_GETSELITEMS, rows.len(), rows.as_mut_ptr() as isize) };
    if selected != count {
        return Err("Windows could not read the selected still moments".to_owned());
    }
    rows.into_iter()
        .map(|row| {
            usize::try_from(row)
                .map_err(|_| "The still-moment list returned an invalid row".to_owned())
        })
        .collect()
}

fn qicut_update_status(window: HWND, message: Option<&str>) {
    let selected_count = qicut_selected_rows(window).map_or(0, |rows| rows.len());
    let (candidate_count, saved_count) = qicut_still_moment_context()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .as_ref()
                .map(|state| (state.candidates.len(), state.saved_count))
        })
        .unwrap_or_default();
    let text = message.map_or_else(
        || format!(
            "Selected {selected_count} of {candidate_count} displayed moments. Last saved selection: {saved_count}."
        ),
        str::to_owned,
    );
    let status = unsafe { GetDlgItem(window, i32::from(QICUT_STILL_STATUS)) };
    let wide = qicut_wide(&text);
    unsafe { SetWindowTextW(status, wide.as_ptr()) };
}

fn qicut_save_selection(window: HWND) {
    let selected_rows = match qicut_selected_rows(window) {
        Ok(rows) => rows,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    let identity = qicut_still_moment_context().lock().ok().and_then(|state| {
        state.as_ref().map(|state| {
            (
                state.project_id.clone(),
                state.project_revision,
                state.sequence_id.clone(),
                state.candidates.clone(),
            )
        })
    });
    let Some((project_id, revision, sequence_id, candidates)) = identity else {
        qicut_update_status(
            window,
            Some("QiCut still-moment window state is unavailable."),
        );
        return;
    };
    let mut at_us = Vec::with_capacity(selected_rows.len());
    for row in selected_rows {
        let Some(time_us) = candidates.get(row).copied() else {
            qicut_update_status(
                window,
                Some("The still-moment list changed. Generate the picks again."),
            );
            return;
        };
        at_us.push(time_us);
    }
    let (_, project, current_sequence_id) = match qicut_editor::qicut_operation_context() {
        Ok(context) => context,
        Err(message) => {
            qicut_update_status(window, Some(&message));
            return;
        }
    };
    if project.project_id != project_id
        || project.revision != revision
        || current_sequence_id != sequence_id
        || !project
            .sequences
            .iter()
            .any(|sequence| sequence.id == sequence_id)
    {
        qicut_update_status(
            window,
            Some("The project changed while this picker was open. Close it and reopen the picker."),
        );
        return;
    }
    match QiCutStillMomentStore::for_current_user()
        .and_then(|store| store.save(&project_id, &sequence_id, at_us.clone()))
    {
        Ok(_) => {
            if let Ok(mut state) = qicut_still_moment_context().lock()
                && let Some(state) = state.as_mut()
            {
                state.saved_count = at_us.len();
            }
            qicut_update_status(
                window,
                Some(&format!(
                    "Saved {} still moments for this sequence.",
                    at_us.len()
                )),
            );
        }
        Err(error) => qicut_update_status(
            window,
            Some(&format!("Could not save still moments: {error}")),
        ),
    }
}

fn qicut_format_moment(time_us: u64) -> String {
    let total_seconds = time_us / 1_000_000;
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds / 60) % 60;
    let seconds = total_seconds % 60;
    let micros = time_us % 1_000_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{micros:06}")
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

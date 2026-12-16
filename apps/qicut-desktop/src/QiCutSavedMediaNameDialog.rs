//! Native name and path entry for the Saved media library.

use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
            GWLP_USERDATA, GetDlgItem, GetMessageW, GetWindowLongPtrW, GetWindowTextLengthW,
            GetWindowTextW, IDC_ARROW, IsDialogMessageW, LoadCursorW, MSG, PostQuitMessage,
            RegisterClassW, SW_SHOW, SetWindowLongPtrW, ShowWindow, TranslateMessage, WM_CLOSE,
            WM_COMMAND, WM_KEYDOWN, WM_NCCREATE, WNDCLASSW, WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE,
            WS_EX_DLGMODALFRAME, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
        },
    },
};

const EDIT: usize = 101;
const ACCEPT: usize = 102;
const CANCEL: usize = 103;
static CLASS: OnceLock<Result<(), String>> = OnceLock::new();

struct NameState {
    result: Option<String>,
}

pub(super) fn qicut_prompt(
    parent: HWND,
    title: &str,
    label: &str,
    initial: &str,
) -> Result<Option<String>, String> {
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = super::qicut_wide("QiCutSavedMediaNameWindow");
    CLASS
        .get_or_init(|| {
            let definition = WNDCLASSW {
                lpfnWndProc: Some(qicut_name_proc),
                hInstance: instance,
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                lpszClassName: class.as_ptr(),
                ..unsafe { std::mem::zeroed() }
            };
            if unsafe { RegisterClassW(&definition) } == 0 {
                Err("Windows could not register the Saved media dialog".to_owned())
            } else {
                Ok(())
            }
        })
        .clone()?;
    let mut state = NameState { result: None };
    let title = super::qicut_wide(title);
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_SYSMENU,
            160,
            160,
            480,
            170,
            parent,
            null_mut(),
            instance,
            (&mut state as *mut NameState).cast(),
        )
    };
    if window.is_null() {
        return Err("Windows could not open the Saved media dialog".to_owned());
    }
    let create = |class: &str, text: &str, style: u32, ex: u32, id: usize, x, y, width, height| {
        let class = super::qicut_wide(class);
        let text = super::qicut_wide(text);
        unsafe {
            CreateWindowExW(
                ex,
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                width,
                height,
                window,
                id as _,
                instance,
                null(),
            )
        }
    };
    let label_control = create("STATIC", label, 0, 0, 0, 14, 12, 440, 22);
    let edit = create(
        "EDIT",
        initial,
        WS_TABSTOP | WS_BORDER | 0x0080,
        WS_EX_CLIENTEDGE,
        EDIT,
        14,
        38,
        435,
        26,
    );
    let accept = create("BUTTON", "OK", WS_TABSTOP | 1, 0, ACCEPT, 270, 76, 84, 28);
    let cancel = create("BUTTON", "Cancel", WS_TABSTOP, 0, CANCEL, 365, 76, 84, 28);
    if [label_control, edit, accept, cancel]
        .iter()
        .any(|handle| handle.is_null())
    {
        unsafe { DestroyWindow(window) };
        return Err("Windows could not create the Saved media dialog controls".to_owned());
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetFocus(edit);
    }
    let mut message: MSG = unsafe { std::mem::zeroed() };
    let mut error = None;
    while unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(window) } != 0 {
        let status = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if status <= 0 {
            if status == 0 {
                unsafe { PostQuitMessage(message.wParam as i32) };
            } else {
                error = Some("Windows could not read dialog messages".to_owned());
            }
            unsafe { DestroyWindow(window) };
            break;
        }
        if message.message == WM_KEYDOWN && (message.wParam == 13 || message.wParam == 27) {
            let command = if message.wParam == 13 { ACCEPT } else { CANCEL };
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                    window, WM_COMMAND, command, 0,
                );
            }
            continue;
        }
        if unsafe { IsDialogMessageW(window, &message) } == 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    unsafe {
        EnableWindow(parent, 1);
        SetFocus(parent);
    }
    if let Some(error) = error {
        return Err(error);
    }
    Ok(state.result)
}

unsafe extern "system" fn qicut_name_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_NCCREATE => {
                let create = &*(lparam as *const CREATESTRUCTW);
                SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_COMMAND => {
                match wparam & 0xffff {
                    ACCEPT => {
                        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut NameState;
                        let edit = GetDlgItem(window, EDIT as i32);
                        let length = GetWindowTextLengthW(edit).clamp(0, 32767) as usize;
                        let mut buffer = vec![0u16; length + 1];
                        let copied = GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32)
                            .max(0) as usize;
                        if !state.is_null() {
                            (*state).result = Some(
                                String::from_utf16_lossy(&buffer[..copied])
                                    .trim()
                                    .to_owned(),
                            );
                        }
                        DestroyWindow(window);
                    }
                    CANCEL | 2 => {
                        DestroyWindow(window);
                    }
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

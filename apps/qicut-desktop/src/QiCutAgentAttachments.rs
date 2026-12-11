//! Bounded native image attachment selection for QiCut's AI workspace.

use std::{ffi::OsString, mem::size_of, os::windows::ffi::OsStringExt, path::PathBuf};

use windows_sys::Win32::{
    Foundation::HWND,
    UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
    UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
};

pub(super) unsafe fn qicut_agent_choose_files(owner: HWND) -> Option<Vec<PathBuf>> {
    let mut filename = vec![0_u16; 32_768];
    let filter = qicut_agent_wide(
        "Image files\0*.png;*.jpg;*.jpeg;*.webp\0PNG images\0*.png\0JPEG images\0*.jpg;*.jpeg\0WebP images\0*.webp\0",
    );
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        Flags: OFN_ALLOWMULTISELECT
            | OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST,
        ..OPENFILENAMEW::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let mut entries = filename
        .split(|unit| *unit == 0)
        .take_while(|entry| !entry.is_empty())
        .map(|entry| PathBuf::from(OsString::from_wide(entry)));
    let first = entries.next()?;
    let names = entries.collect::<Vec<_>>();
    if names.is_empty() {
        Some(vec![first])
    } else {
        Some(names.into_iter().map(|name| first.join(name)).collect())
    }
}

pub(super) unsafe fn qicut_agent_enable_file_drop(hwnd: HWND) {
    unsafe { DragAcceptFiles(hwnd, 1) };
}

pub(super) unsafe fn qicut_agent_take_dropped_files(drop: HDROP) -> Vec<PathBuf> {
    if drop.is_null() {
        return Vec::new();
    }
    let file_count = unsafe { DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) };
    let mut paths = Vec::with_capacity(file_count.min(21) as usize);
    for index in 0..file_count.min(21) {
        let length = unsafe { DragQueryFileW(drop, index, std::ptr::null_mut(), 0) } as usize;
        if length == 0 {
            continue;
        }
        let mut filename = vec![0_u16; length.saturating_add(1)];
        let copied =
            unsafe { DragQueryFileW(drop, index, filename.as_mut_ptr(), filename.len() as u32) }
                as usize;
        if copied > 0 && copied <= filename.len() {
            filename.truncate(copied);
            paths.push(PathBuf::from(OsString::from_wide(&filename)));
        }
    }
    unsafe { DragFinish(drop) };
    paths
}

fn qicut_agent_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

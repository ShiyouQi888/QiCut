//! Bounded native image attachment selection for QiCut's AI workspace.

use std::{ffi::OsString, mem::size_of, os::windows::ffi::OsStringExt, path::PathBuf};

use windows_sys::Win32::{
    Foundation::HWND,
    UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    },
};

pub(super) unsafe fn qicut_agent_choose_image_file(owner: HWND) -> Option<PathBuf> {
    let mut filename = vec![0_u16; 32_768];
    let filter = qicut_agent_wide(
        "Image files\0*.png;*.jpg;*.jpeg;*.webp\0PNG images\0*.png\0JPEG images\0*.jpg;*.jpeg\0WebP images\0*.webp\0All files\0*.*\0",
    );
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..OPENFILENAMEW::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let end = filename.iter().position(|unit| *unit == 0)?;
    Some(PathBuf::from(OsString::from_wide(&filename[..end])))
}

fn qicut_agent_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

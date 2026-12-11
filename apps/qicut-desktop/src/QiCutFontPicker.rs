//! Shared native font-family picker backed by QiCut's project and renderer catalogs.

use std::{collections::BTreeSet, sync::OnceLock};

use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CB_ADDSTRING, CB_RESETCONTENT, CBS_AUTOHSCROLL, CBS_DROPDOWN, CBS_HASSTRINGS,
        CreateWindowExW, GetDlgItem, SendMessageW, WS_CHILD, WS_EX_CLIENTEDGE, WS_TABSTOP,
        WS_VSCROLL,
    },
};

static QICUT_FONT_PICKER_SYSTEM_FAMILIES: OnceLock<Vec<String>> = OnceLock::new();

pub(super) unsafe fn qicut_create_font_picker(hwnd: HWND, control_id: u16) {
    let combo_class = super::qicut_wide("COMBOBOX");
    let empty = super::qicut_wide("");
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            combo_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD
                | WS_TABSTOP
                | WS_VSCROLL
                | CBS_DROPDOWN as u32
                | CBS_HASSTRINGS as u32
                | CBS_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            control_id as usize as *mut _,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
    }
}

pub(super) fn qicut_populate_font_picker(hwnd: HWND, control_id: u16) {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    unsafe { SendMessageW(combo, CB_RESETCONTENT, 0, 0) };

    let mut families = qicut_recent_font_families();
    families.extend(
        super::qicut_editor::qicut_operation_context()
            .ok()
            .map(|(_, project, _)| {
                project
                    .fonts
                    .into_iter()
                    .map(|font| font.family)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    );
    families.extend(qicut_font_picker_system_families().iter().cloned());

    let mut seen = BTreeSet::new();
    for family in families {
        if family.trim().is_empty() || !seen.insert(family.to_lowercase()) {
            continue;
        }
        let family = super::qicut_wide(&family);
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, family.as_ptr() as isize) };
    }
}

pub(super) fn qicut_record_recent_font(family: &str) -> Result<(), String> {
    qicut_preferences::QiCutRecentFontStore::for_current_user()
        .and_then(|store| store.record(family).map(|_| ()))
        .map_err(|error| error.to_string())
}

fn qicut_recent_font_families() -> Vec<String> {
    qicut_preferences::QiCutRecentFontStore::for_current_user()
        .and_then(|store| store.list())
        .unwrap_or_default()
}

fn qicut_font_picker_system_families() -> &'static [String] {
    QICUT_FONT_PICKER_SYSTEM_FAMILIES
        .get_or_init(|| {
            qicut_render::qicut_list_system_fonts_cjk_first()
                .into_iter()
                .map(|font| font.family)
                .collect()
        })
        .as_slice()
}

//! Shared native font-family picker backed by QiCut's project and renderer catalogs.

use std::{collections::BTreeSet, sync::OnceLock};

use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateFontIndirectW, DEFAULT_CHARSET, DEFAULT_PITCH, DEFAULT_QUALITY, DT_END_ELLIPSIS,
        DT_LEFT, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawFocusRect, DrawTextW, FF_DONTCARE,
        FW_NORMAL, FillRect, GetSysColor, GetSysColorBrush, LOGFONTW, OUT_DEFAULT_PRECIS,
        SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::Controls::{DRAWITEMSTRUCT, ODS_COMBOBOXEDIT, ODS_FOCUS, ODS_SELECTED, ODT_COMBOBOX},
    UI::WindowsAndMessaging::{
        CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_GETITEMDATA, CB_GETLBTEXT, CB_GETLBTEXTLEN,
        CB_RESETCONTENT, CB_SETCURSEL, CB_SETDROPPEDWIDTH, CB_SETITEMDATA, CB_SETITEMHEIGHT,
        CBS_AUTOHSCROLL, CBS_DROPDOWN, CBS_HASSTRINGS, CBS_OWNERDRAWFIXED, CreateWindowExW,
        GetDlgItem, GetWindowTextLengthW, GetWindowTextW, SendMessageW, SetWindowTextW, WS_CHILD,
        WS_EX_CLIENTEDGE, WS_TABSTOP, WS_VSCROLL,
    },
};

const QICUT_FONT_PICKER_PROJECT_ROW: isize = 1;
const QICUT_FONT_PICKER_RECENT_ROW: isize = 2;
const QICUT_FONT_PICKER_SYSTEM_ROW: isize = 3;
const QICUT_FONT_PICKER_GROUP_ROW: isize = 4;
const QICUT_FONT_PICKER_CURRENT_PAGE_ROW: isize = 5;
const QICUT_FONT_PICKER_MAX_FAMILY_UNITS: i32 = 256;
static QICUT_FONT_PICKER_SYSTEM_FAMILIES: OnceLock<Vec<qicut_render::QiCutSystemFontFamily>> =
    OnceLock::new();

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
                | CBS_OWNERDRAWFIXED as u32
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

pub(super) fn qicut_populate_font_picker(
    hwnd: HWND,
    control_id: u16,
    source_document_path: Option<&str>,
) {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    unsafe { SendMessageW(combo, CB_RESETCONTENT, 0, 0) };

    let (mut project_families, mut current_page_families) =
        super::qicut_editor::qicut_operation_context()
            .ok()
            .map(|(_, project, _)| {
                let project_families = project
                    .fonts
                    .iter()
                    .map(|font| font.family.clone())
                    .collect::<Vec<_>>();
                let current_page_families = source_document_path
                    .map(|source_document_path| {
                        project
                            .fonts
                            .iter()
                            .filter(|font| {
                                font.openfilm_sources
                                    .iter()
                                    .any(|source| source.document_path == source_document_path)
                            })
                            .map(|font| font.family.clone())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                (project_families, current_page_families)
            })
            .unwrap_or_default();
    project_families.sort_by_key(|family| family.to_lowercase());
    current_page_families.sort_by_key(|family| family.to_lowercase());

    let mut seen = BTreeSet::new();
    qicut_add_font_picker_group(
        combo,
        "OPENFILM PAGE FONTS",
        current_page_families,
        QICUT_FONT_PICKER_CURRENT_PAGE_ROW,
        &mut seen,
    );
    qicut_add_font_picker_group(
        combo,
        "PROJECT FONTS",
        project_families,
        QICUT_FONT_PICKER_PROJECT_ROW,
        &mut seen,
    );
    qicut_add_font_picker_group(
        combo,
        "RECENTLY USED",
        qicut_recent_font_families(),
        QICUT_FONT_PICKER_RECENT_ROW,
        &mut seen,
    );

    let system_families = qicut_font_picker_system_families();
    for (locale, title) in [
        ("zh-CN", "SIMPLIFIED CHINESE"),
        ("ja-JP", "JAPANESE"),
        ("ko-KR", "KOREAN"),
        ("latin", "LATIN / OTHER"),
    ] {
        qicut_add_font_picker_group(
            combo,
            title,
            system_families
                .iter()
                .filter(|font| font.locale == locale)
                .map(|font| font.family.clone())
                .collect(),
            QICUT_FONT_PICKER_SYSTEM_ROW,
            &mut seen,
        );
    }
    unsafe {
        if SendMessageW(combo, CB_GETCOUNT, 0, 0) > 0 {
            SendMessageW(combo, CB_SETITEMHEIGHT, 0, 22);
        }
        SendMessageW(combo, CB_SETITEMHEIGHT, usize::MAX, 22);
        let count = SendMessageW(combo, CB_GETCOUNT, 0, 0).max(0);
        for index in 0..count as usize {
            if SendMessageW(combo, CB_GETITEMDATA, index, 0) == QICUT_FONT_PICKER_GROUP_ROW {
                SendMessageW(combo, CB_SETITEMHEIGHT, index, 20);
            }
        }
        SendMessageW(combo, CB_SETDROPPEDWIDTH, 0, 380);
    }
}

pub(super) fn qicut_selected_font_picker_family(hwnd: HWND, control_id: u16) -> Option<String> {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    if combo.is_null() {
        return None;
    }
    let index = unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) };
    if index < 0
        || unsafe { SendMessageW(combo, CB_GETITEMDATA, index as usize, 0) }
            == QICUT_FONT_PICKER_GROUP_ROW
    {
        return None;
    }
    qicut_font_picker_item_text(combo, index)
}

pub(super) fn qicut_select_font_picker_family(hwnd: HWND, control_id: u16, family: &str) {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    if combo.is_null() {
        return;
    }
    let count = unsafe { SendMessageW(combo, CB_GETCOUNT, 0, 0) }.max(0);
    for index in 0..count as usize {
        if unsafe { SendMessageW(combo, CB_GETITEMDATA, index, 0) } == QICUT_FONT_PICKER_GROUP_ROW {
            continue;
        }
        if qicut_font_picker_item_text(combo, index as isize)
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(family))
        {
            unsafe { SendMessageW(combo, CB_SETCURSEL, index, 0) };
            return;
        }
    }
    let family = super::qicut_wide(family);
    unsafe {
        SendMessageW(combo, CB_SETCURSEL, usize::MAX, 0);
        SetWindowTextW(combo, family.as_ptr());
    }
}

fn qicut_add_font_picker_group(
    combo: HWND,
    title: &str,
    families: Vec<String>,
    row_kind: isize,
    seen: &mut BTreeSet<String>,
) {
    let families = families
        .into_iter()
        .filter(|family| !family.trim().is_empty() && seen.insert(family.to_lowercase()))
        .collect::<Vec<_>>();
    if families.is_empty() {
        return;
    }
    let title = super::qicut_wide(title);
    let index = unsafe { SendMessageW(combo, CB_ADDSTRING, 0, title.as_ptr() as isize) };
    if index >= 0 {
        unsafe {
            SendMessageW(
                combo,
                CB_SETITEMDATA,
                index as usize,
                QICUT_FONT_PICKER_GROUP_ROW,
            )
        };
    }
    for family in families {
        qicut_add_font_picker_family(combo, &family, row_kind);
    }
}

fn qicut_add_font_picker_family(combo: HWND, family: &str, row_kind: isize) {
    let family = super::qicut_wide(family);
    let item = unsafe { SendMessageW(combo, CB_ADDSTRING, 0, family.as_ptr() as isize) };
    if item >= 0 {
        unsafe { SendMessageW(combo, CB_SETITEMDATA, item as usize, row_kind) };
    }
}

pub(super) unsafe fn qicut_draw_item(control_id: u16, draw_item: *const DRAWITEMSTRUCT) -> bool {
    let Some(draw_item) = (unsafe { draw_item.as_ref() }) else {
        return false;
    };
    if draw_item.CtlType != ODT_COMBOBOX || draw_item.CtlID != u32::from(control_id) {
        return false;
    }

    let combo = draw_item.hwndItem;
    let item_index = if draw_item.itemID == u32::MAX {
        unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) }
    } else {
        i32::try_from(draw_item.itemID).unwrap_or(-1) as isize
    };
    let text = qicut_font_picker_item_text(combo, item_index);
    let row_kind = if item_index >= 0 {
        unsafe { SendMessageW(combo, CB_GETITEMDATA, item_index as usize, 0) }
    } else {
        0
    };
    let font_metadata = text
        .as_deref()
        .and_then(qicut_font_picker_system_font_for_name);
    qicut_paint_font_picker_row(draw_item, row_kind, text.as_deref(), font_metadata);
    true
}

fn qicut_font_picker_item_text(combo: HWND, item_index: isize) -> Option<String> {
    let length = if item_index < 0 {
        unsafe { GetWindowTextLengthW(combo) }
    } else {
        unsafe { SendMessageW(combo, CB_GETLBTEXTLEN, item_index as usize, 0) as i32 }
    };
    if !(0..=QICUT_FONT_PICKER_MAX_FAMILY_UNITS).contains(&length) || length == 0 {
        return None;
    }
    let mut buffer = vec![0_u16; length as usize + 1];
    let copied = if item_index < 0 {
        unsafe { GetWindowTextW(combo, buffer.as_mut_ptr(), length + 1) }
    } else {
        unsafe {
            SendMessageW(
                combo,
                CB_GETLBTEXT,
                item_index as usize,
                buffer.as_mut_ptr() as isize,
            ) as i32
        }
    };
    (copied > 0).then(|| String::from_utf16_lossy(&buffer[..copied as usize]))
}

fn qicut_font_picker_system_font_for_name(
    family: &str,
) -> Option<&'static qicut_render::QiCutSystemFontFamily> {
    qicut_font_picker_system_families().iter().find(|font| {
        font.family.eq_ignore_ascii_case(family)
            || font
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(family))
    })
}

fn qicut_paint_font_picker_row(
    draw_item: &DRAWITEMSTRUCT,
    row_kind: isize,
    family: Option<&str>,
    metadata: Option<&qicut_render::QiCutSystemFontFamily>,
) {
    let selected = draw_item.itemState & ODS_SELECTED != 0;
    let background = if selected {
        COLOR_HIGHLIGHT
    } else {
        COLOR_WINDOW
    };
    let foreground = unsafe {
        GetSysColor(if selected {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        })
    };
    unsafe {
        FillRect(
            draw_item.hDC,
            &draw_item.rcItem,
            GetSysColorBrush(background),
        );
        SetBkMode(draw_item.hDC, TRANSPARENT as i32);
        SetTextColor(draw_item.hDC, foreground);
    }

    let family = family.unwrap_or_default();
    let family_wide = super::qicut_wide(family);
    if row_kind == QICUT_FONT_PICKER_GROUP_ROW && draw_item.itemState & ODS_COMBOBOXEDIT == 0 {
        let mut group_rect = draw_item.rcItem;
        group_rect.left += 8;
        unsafe {
            FillRect(
                draw_item.hDC,
                &draw_item.rcItem,
                GetSysColorBrush(COLOR_WINDOW),
            );
            SetBkMode(draw_item.hDC, TRANSPARENT as i32);
            SetTextColor(draw_item.hDC, GetSysColor(COLOR_GRAYTEXT));
            DrawTextW(
                draw_item.hDC,
                family_wide.as_ptr(),
                -1,
                &mut group_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
        return;
    }
    if draw_item.itemState & ODS_COMBOBOXEDIT != 0 {
        let mut edit_rect = draw_item.rcItem;
        edit_rect.left += 4;
        edit_rect.right -= 4;
        unsafe {
            DrawTextW(
                draw_item.hDC,
                family_wide.as_ptr(),
                -1,
                &mut edit_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            if draw_item.itemState & ODS_FOCUS != 0 {
                DrawFocusRect(draw_item.hDC, &draw_item.rcItem);
            }
        }
        return;
    }

    let mut locale_rect = draw_item.rcItem;
    locale_rect.left += 6;
    locale_rect.right = locale_rect.left + 46;
    let mut text_rect = draw_item.rcItem;
    text_rect.left += 58;
    text_rect.right -= 34;
    let mut sample_rect = draw_item.rcItem;
    sample_rect.left = sample_rect.right - 29;
    sample_rect.right -= 5;

    let locale_label = match row_kind {
        QICUT_FONT_PICKER_CURRENT_PAGE_ROW => "本页",
        QICUT_FONT_PICKER_PROJECT_ROW => "项目",
        QICUT_FONT_PICKER_RECENT_ROW => "最近",
        _ => match metadata.map(|font| font.locale).unwrap_or("latin") {
            "zh-CN" => "简中",
            "ja-JP" => "日本",
            "ko-KR" => "한국",
            _ => "Latin",
        },
    };
    let locale = super::qicut_wide(locale_label);
    let sample_wide = metadata
        .and_then(|font| font.sample.as_deref())
        .map(super::qicut_wide);

    unsafe {
        SetTextColor(
            draw_item.hDC,
            if selected {
                foreground
            } else {
                GetSysColor(COLOR_GRAYTEXT)
            },
        );
        DrawTextW(
            draw_item.hDC,
            locale.as_ptr(),
            -1,
            &mut locale_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    let mut logfont = LOGFONTW {
        lfHeight: -16,
        lfWeight: FW_NORMAL as i32,
        lfCharSet: DEFAULT_CHARSET,
        lfOutPrecision: OUT_DEFAULT_PRECIS,
        lfQuality: DEFAULT_QUALITY,
        lfPitchAndFamily: DEFAULT_PITCH | FF_DONTCARE,
        ..LOGFONTW::default()
    };
    let face_name_length = logfont.lfFaceName.len();
    for (destination, source) in logfont
        .lfFaceName
        .iter_mut()
        .take(face_name_length - 1)
        .zip(super::qicut_wide(family))
    {
        *destination = source;
    }
    let font = unsafe { CreateFontIndirectW(&logfont) };
    let previous_font = if font.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { SelectObject(draw_item.hDC, font) }
    };
    unsafe {
        SetTextColor(draw_item.hDC, foreground);
        DrawTextW(
            draw_item.hDC,
            family_wide.as_ptr(),
            -1,
            &mut text_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        if let Some(sample) = sample_wide {
            DrawTextW(
                draw_item.hDC,
                sample.as_ptr(),
                -1,
                &mut sample_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        if draw_item.itemState & ODS_FOCUS != 0 {
            DrawFocusRect(draw_item.hDC, &draw_item.rcItem);
        }
    }
    if !font.is_null() {
        unsafe {
            SelectObject(draw_item.hDC, previous_font);
            DeleteObject(font);
        }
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

fn qicut_font_picker_system_families() -> &'static [qicut_render::QiCutSystemFontFamily] {
    QICUT_FONT_PICKER_SYSTEM_FAMILIES
        .get_or_init(qicut_render::qicut_list_system_fonts)
        .as_slice()
}

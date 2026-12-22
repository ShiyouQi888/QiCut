//! Native Animation-inspector access to OpenFilm-compatible clip motion presets.

use std::ptr::null;

use qicut_project::{QiCutClipMotionSlot, qicut_clip_motion_preset_catalog};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TrackPopupMenu,
    },
};

use super::qicut_editor;

const QICUT_CLIP_MOTION_COMMAND_BASE: u32 = super::QICUT_MENU_CLIP_MOTION_BASE;

pub(super) fn qicut_show_clip_motion_slot_menu(
    hwnd: HWND,
    mut point: POINT,
    slot: QiCutClipMotionSlot,
) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the clip-motion menu".to_owned());
    }
    let catalog = qicut_clip_motion_preset_catalog();
    let (slot_index, slot_label) = match slot {
        QiCutClipMotionSlot::In => (0_u32, "In"),
        QiCutClipMotionSlot::Out => (1_u32, "Out"),
        QiCutClipMotionSlot::Loop => (2_u32, "Loop"),
    };
    let result = (|| {
        for (index, preset) in catalog
            .iter()
            .enumerate()
            .filter(|(_, preset)| preset.slot == slot)
        {
            let label = super::qicut_wide(&format!(
                "{} · {:.1} s",
                preset.name,
                preset.default_duration_us as f64 / 1_000_000.0,
            ));
            let command = QICUT_CLIP_MOTION_COMMAND_BASE
                .checked_add(index as u32)
                .ok_or_else(|| "The clip-motion menu exhausted command IDs".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not populate clip-motion presets".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not separate clip-motion actions".to_owned());
        }
        let clear_command = QICUT_CLIP_MOTION_COMMAND_BASE
            .checked_add(catalog.len() as u32)
            .and_then(|base| base.checked_add(slot_index))
            .ok_or_else(|| "The clip-motion menu exhausted command IDs".to_owned())?;
        let clear_label = super::qicut_wide(&format!("Clear {slot_label} Motion"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                clear_command as usize,
                clear_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the clip-motion clear action".to_owned());
        }
        unsafe { super::ClientToScreen(hwnd, &mut point) };
        Ok(unsafe {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                null(),
            ) as u32
        })
    })();
    unsafe { DestroyMenu(menu) };
    let command = result?;
    if command == 0 {
        return Ok(());
    }
    if let Some(index) = command
        .checked_sub(QICUT_CLIP_MOTION_COMMAND_BASE)
        .and_then(|index| usize::try_from(index).ok())
        .filter(|index| *index < catalog.len())
    {
        let preset = catalog
            .get(index)
            .filter(|preset| preset.slot == slot)
            .ok_or_else(|| {
                "The selected clip-motion preset no longer matches its slot".to_owned()
            })?;
        return qicut_editor::qicut_apply_selected_clip_motion_preset(preset.id);
    }
    let clear_base = QICUT_CLIP_MOTION_COMMAND_BASE + catalog.len() as u32;
    if command == clear_base + slot_index {
        return qicut_editor::qicut_clear_selected_clip_motion_preset(slot);
    }
    Err("Windows returned an unknown clip-motion command".to_owned())
}

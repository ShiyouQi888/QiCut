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
const QICUT_CLIP_MOTION_CUSTOM_DURATION_COMMAND_OFFSET: u32 = 3;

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
        let custom_duration_command = QICUT_CLIP_MOTION_COMMAND_BASE
            .checked_add(catalog.len() as u32)
            .and_then(|base| base.checked_add(QICUT_CLIP_MOTION_CUSTOM_DURATION_COMMAND_OFFSET))
            .ok_or_else(|| "The clip-motion menu exhausted command IDs".to_owned())?;
        let custom_duration_label = super::qicut_wide("Choose preset + custom duration…");
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                custom_duration_command as usize,
                custom_duration_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add custom clip-motion duration".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not separate clip-motion actions".to_owned());
        }
        let clear_command = QICUT_CLIP_MOTION_COMMAND_BASE
            .checked_add(catalog.len() as u32)
            .and_then(|base| {
                base.checked_add(QICUT_CLIP_MOTION_CUSTOM_DURATION_COMMAND_OFFSET + 1 + slot_index)
            })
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
    let custom_duration_command = QICUT_CLIP_MOTION_COMMAND_BASE
        .checked_add(catalog.len() as u32)
        .and_then(|base| base.checked_add(QICUT_CLIP_MOTION_CUSTOM_DURATION_COMMAND_OFFSET))
        .ok_or_else(|| "The clip-motion menu exhausted command IDs".to_owned())?;
    if command == custom_duration_command {
        let Some(preset_index) =
            qicut_show_custom_duration_preset_menu(hwnd, point, &catalog, slot)?
        else {
            return Ok(());
        };
        let preset = catalog
            .get(preset_index)
            .filter(|preset| preset.slot == slot)
            .ok_or_else(|| "The selected preset no longer matches its motion slot".to_owned())?;
        let initial_duration = qicut_clip_motion_format_seconds(preset.default_duration_us);
        let Some(value) = super::qicut_saved_media_name_dialog::qicut_prompt(
            hwnd,
            "Custom Motion Duration",
            "Duration in seconds (up to 6 decimal places):",
            &initial_duration,
        )?
        else {
            return Ok(());
        };
        let duration_us = qicut_clip_motion_parse_seconds(&value, slot)?;
        return qicut_editor::qicut_apply_selected_clip_motion_preset_with_custom_duration(
            preset.id,
            duration_us,
        );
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
    let clear_base = QICUT_CLIP_MOTION_COMMAND_BASE
        + catalog.len() as u32
        + QICUT_CLIP_MOTION_CUSTOM_DURATION_COMMAND_OFFSET
        + 1;
    if command == clear_base + slot_index {
        return qicut_editor::qicut_clear_selected_clip_motion_preset(slot);
    }
    Err("Windows returned an unknown clip-motion command".to_owned())
}

fn qicut_show_custom_duration_preset_menu(
    hwnd: HWND,
    point: POINT,
    catalog: &[qicut_project::QiCutClipMotionPresetDescriptor],
    slot: QiCutClipMotionSlot,
) -> Result<Option<usize>, String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the custom-duration preset menu".to_owned());
    }
    let result = (|| {
        for (index, preset) in catalog
            .iter()
            .enumerate()
            .filter(|(_, preset)| preset.slot == slot)
        {
            let label = super::qicut_wide(&format!("{} · custom…", preset.name));
            let command = QICUT_CLIP_MOTION_COMMAND_BASE
                .checked_add(index as u32)
                .ok_or_else(|| "The clip-motion menu exhausted command IDs".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not populate custom-duration presets".to_owned());
            }
        }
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
        return Ok(None);
    }
    command
        .checked_sub(QICUT_CLIP_MOTION_COMMAND_BASE)
        .and_then(|index| usize::try_from(index).ok())
        .filter(|index| {
            catalog
                .get(*index)
                .is_some_and(|preset| preset.slot == slot)
        })
        .map(Some)
        .ok_or_else(|| "Windows returned an unknown custom-duration preset".to_owned())
}

fn qicut_clip_motion_format_seconds(duration_us: u64) -> String {
    format!("{}.{:06}", duration_us / 1_000_000, duration_us % 1_000_000)
}

fn qicut_clip_motion_parse_seconds(value: &str, slot: QiCutClipMotionSlot) -> Result<u64, String> {
    let value = value.trim();
    let mut parts = value.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.is_some_and(|digits| {
            digits.is_empty()
                || digits.len() > 6
                || !digits.bytes().all(|byte| byte.is_ascii_digit())
        })
        || parts.next().is_some()
    {
        return Err(
            "Enter a positive duration in seconds with at most 6 decimal places".to_owned(),
        );
    }
    let whole_seconds = whole
        .parse::<u64>()
        .map_err(|_| "Duration is outside the supported range".to_owned())?;
    let fraction_us = fraction
        .map(|digits| {
            digits
                .parse::<u64>()
                .map(|value| value * 10_u64.pow((6 - digits.len()) as u32))
                .map_err(|_| "Duration is outside the supported range".to_owned())
        })
        .transpose()?
        .unwrap_or(0);
    let duration_us = whole_seconds
        .checked_mul(1_000_000)
        .and_then(|whole| whole.checked_add(fraction_us))
        .ok_or_else(|| "Duration is outside the supported range".to_owned())?;
    if duration_us < 100_000 {
        return Err("Clip motion duration must be at least 0.1 seconds".to_owned());
    }
    if slot == QiCutClipMotionSlot::Loop && duration_us > 10_000_000 {
        return Err("Loop motion duration must not exceed 10 seconds".to_owned());
    }
    Ok(duration_us)
}

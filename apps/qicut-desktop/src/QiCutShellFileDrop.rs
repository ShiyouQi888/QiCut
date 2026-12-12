use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};

use windows_sys::Win32::{
    Foundation::POINT,
    UI::Shell::{DragFinish, DragQueryFileW, DragQueryPoint, HDROP},
};

const QICUT_MAX_SHELL_DROP_FILES: u32 = 32;
const QICUT_MAX_SHELL_DROP_PATH_UNITS: u32 = 32_767;

struct QiCutShellDrop(HDROP);

pub(super) struct QiCutDroppedFiles {
    pub paths: Vec<PathBuf>,
    pub client_point: Option<(i32, i32)>,
}

impl Drop for QiCutShellDrop {
    fn drop(&mut self) {
        // WM_DROPFILES transfers the handle to this receiver, which must always release it.
        unsafe { DragFinish(self.0) };
    }
}

/// Reads a bounded set of paths from an owned WM_DROPFILES handle.
///
/// # Safety
/// `drop` must be the valid HDROP handle delivered with a WM_DROPFILES message.
pub(super) unsafe fn qicut_take_dropped_paths(drop: HDROP) -> Result<QiCutDroppedFiles, String> {
    if drop.is_null() {
        return Err("Windows supplied an empty drop handle".to_owned());
    }
    let _drop_guard = QiCutShellDrop(drop);

    // SAFETY: The handle is owned from WM_DROPFILES for the duration of this call.
    let file_count = unsafe { DragQueryFileW(drop, u32::MAX, null_mut(), 0) };
    if file_count == 0 {
        return Err("The drop did not contain any files".to_owned());
    }
    if file_count > QICUT_MAX_SHELL_DROP_FILES {
        return Err("Drop at most 32 media files at once".to_owned());
    }

    let mut point = POINT::default();
    // SAFETY: DragQueryPoint writes one POINT while the owned HDROP remains alive.
    let has_client_point = unsafe { DragQueryPoint(drop, &mut point) } != 0;

    let mut paths = Vec::with_capacity(file_count as usize);
    for file_index in 0..file_count {
        // SAFETY: A null output buffer with zero capacity requests this path's UTF-16 length.
        let path_units = unsafe { DragQueryFileW(drop, file_index, null_mut(), 0) };
        if path_units == 0 || path_units > QICUT_MAX_SHELL_DROP_PATH_UNITS {
            return Err(
                "A dropped file path is empty or exceeds the Windows path limit".to_owned(),
            );
        }

        let mut path_buffer = vec![0_u16; path_units as usize + 1];
        // SAFETY: The buffer has path_units + 1 writable UTF-16 slots and the handle is valid.
        let copied_units = unsafe {
            DragQueryFileW(
                drop,
                file_index,
                path_buffer.as_mut_ptr(),
                path_buffer.len() as u32,
            )
        };
        if copied_units != path_units {
            return Err("Windows could not read a complete dropped file path".to_owned());
        }

        path_buffer.truncate(copied_units as usize);
        paths.push(PathBuf::from(OsString::from_wide(&path_buffer)));
    }

    Ok(QiCutDroppedFiles {
        paths,
        client_point: has_client_point.then_some((point.x, point.y)),
    })
}

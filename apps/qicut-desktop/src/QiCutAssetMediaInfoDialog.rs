//! Read-only native view of the selected asset's technical media metadata.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use qicut_project::{QiCutAssetAudioStream, QiCutAssetVideoStream};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE},
        WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GetClientRect, GetDlgItem, IDC_ARROW,
            LoadCursorW, MoveWindow, PostMessageW, RegisterClassW, SW_SHOW, SetForegroundWindow,
            SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_KEYDOWN, WM_NCDESTROY,
            WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_MAXIMIZEBOX,
            WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};

const QICUT_MEDIA_INFO_HEADER: u16 = 4_570;
const QICUT_MEDIA_INFO_TEXT: u16 = 4_571;
const QICUT_MEDIA_INFO_CLOSE: u16 = 4_572;

static QICUT_MEDIA_INFO_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_MEDIA_INFO_CONTEXT: OnceLock<Mutex<Option<QiCutAssetMediaInfoDialogState>>> =
    OnceLock::new();

struct QiCutAssetMediaInfoDialogState {
    parent: isize,
    window: isize,
    details: String,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_class()?;
    if let Some(state) = qicut_media_info_context()
        .lock()
        .map_err(|_| "QiCut asset details window is unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let snapshot = qicut_editor::qicut_selected_asset_media_info_snapshot()?;
    let details = qicut_format_asset_details(&snapshot);
    *qicut_media_info_context()
        .lock()
        .map_err(|_| "QiCut asset details window is unavailable".to_owned())? =
        Some(QiCutAssetMediaInfoDialogState {
            parent: parent as isize,
            window: 0,
            details,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = qicut_wide(&format!("QiCut — Technical Details: {}", snapshot.title));
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            qicut_class_name().as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            720,
            650,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_media_info_context()
            .lock()
            .map_err(|_| "QiCut asset details window is unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut's asset details window".to_owned());
    }
    if let Ok(mut state) = qicut_media_info_context().lock()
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
    QICUT_MEDIA_INFO_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class_name = qicut_class_name();
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_media_info_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: (COLOR_BTNFACE + 1) as usize as *mut c_void,
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut's asset details window".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_class_name() -> Vec<u16> {
    qicut_wide("QiCutAssetMediaInfoWindow")
}

fn qicut_media_info_context() -> &'static Mutex<Option<QiCutAssetMediaInfoDialogState>> {
    QICUT_MEDIA_INFO_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn qicut_media_info_window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_CREATE => {
                qicut_create_controls(window);
                qicut_layout_controls(window);
                0
            }
            WM_SIZE => {
                qicut_layout_controls(window);
                0
            }
            WM_COMMAND if (wparam & 0xffff) as u16 == QICUT_MEDIA_INFO_CLOSE => {
                DestroyWindow(window);
                0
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
                let parent = qicut_media_info_context()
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
    let header = qicut_wide(
        "FFprobe snapshot — captured at the last successful import or relink; it may be stale.",
    );
    let empty = qicut_wide("");
    unsafe {
        CreateWindowExW(
            0,
            qicut_wide("STATIC").as_ptr(),
            header.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            window,
            QICUT_MEDIA_INFO_HEADER as usize as *mut _,
            instance,
            null(),
        );
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            qicut_wide("EDIT").as_ptr(),
            empty.as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_VSCROLL
                | ES_MULTILINE as u32
                | ES_AUTOVSCROLL as u32
                | ES_READONLY as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_MEDIA_INFO_TEXT as usize as *mut _,
            instance,
            null(),
        );
        let close_label = qicut_wide("Close");
        CreateWindowExW(
            0,
            qicut_wide("BUTTON").as_ptr(),
            close_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            0,
            0,
            0,
            0,
            window,
            QICUT_MEDIA_INFO_CLOSE as usize as *mut _,
            instance,
            null(),
        );
    }
    if let Some(details) = qicut_media_info_context()
        .lock()
        .ok()
        .and_then(|context| context.as_ref().map(|state| state.details.clone()))
    {
        unsafe {
            SetWindowTextW(
                GetDlgItem(window, i32::from(QICUT_MEDIA_INFO_TEXT)),
                qicut_wide(&details).as_ptr(),
            );
        }
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = windows_sys::Win32::Foundation::RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_MEDIA_INFO_HEADER)),
            18,
            16,
            width - 36,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_MEDIA_INFO_TEXT)),
            18,
            48,
            width - 36,
            height - 112,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_MEDIA_INFO_CLOSE)),
            width - 104,
            height - 50,
            86,
            30,
            1,
        );
    }
}

fn qicut_format_asset_details(snapshot: &qicut_editor::QiCutAssetMediaInfoSnapshot) -> String {
    let mut lines = vec![
        format!("Name: {}", snapshot.title),
        format!("Asset ID: {}", snapshot.asset_id),
        format!("Type: {}", qicut_asset_kind_label(snapshot.kind)),
        format!("Project path: {}", snapshot.relative_path),
        format!(
            "Source: {}",
            if snapshot.linked_source {
                "external link (absolute path hidden)"
            } else {
                "managed project media"
            }
        ),
        format!("Duration: {}", qicut_format_duration(snapshot.duration_us)),
        format!(
            "Dimensions: {}",
            qicut_format_dimensions(snapshot.dimensions)
        ),
        String::new(),
        "Container and file".to_owned(),
    ];
    if let Some(probe) = snapshot.media_probe.as_ref() {
        lines.extend([
            format!("  Format: {}", qicut_join_or_unknown(&probe.format_names)),
            format!("  Size: {}", qicut_format_bytes(probe.size_bytes)),
            format!("  Bit rate: {}", qicut_format_bitrate(probe.bit_rate_bps)),
            String::new(),
            format!("Video streams ({})", probe.video_streams.len()),
        ]);
        if probe.video_streams.is_empty() {
            lines.push("  None recorded".to_owned());
        } else {
            lines.extend(probe.video_streams.iter().map(qicut_format_video_stream));
        }
        lines.extend([
            String::new(),
            format!("Audio streams ({})", probe.audio_streams.len()),
        ]);
        if probe.audio_streams.is_empty() {
            lines.push("  None recorded".to_owned());
        } else {
            lines.extend(probe.audio_streams.iter().map(qicut_format_audio_stream));
        }
        lines.push(String::new());
        lines.push("For a current read after the source changes, use MCP media.probe.".to_owned());
    } else {
        lines.extend([
            "  No FFprobe snapshot is stored for this asset.".to_owned(),
            String::new(),
            "Legacy projects, manually registered media, and generated outputs may not have a snapshot.".to_owned(),
            "Use MCP media.probe to inspect the current source, or relink/import to capture a new snapshot.".to_owned(),
        ]);
    }
    lines.join("\r\n")
}

fn qicut_format_video_stream(stream: &QiCutAssetVideoStream) -> String {
    let dimensions = match (stream.width, stream.height) {
        (Some(width), Some(height)) => format!("{width}×{height}"),
        (Some(width), None) => format!("{width}×?"),
        (None, Some(height)) => format!("?×{height}"),
        (None, None) => "unknown dimensions".to_owned(),
    };
    let frame_rate = stream.frame_rate.map_or_else(
        || "unknown frame rate".to_owned(),
        |rate| {
            if rate.denominator == 1 {
                format!("{} fps", rate.numerator)
            } else {
                format!("{}/{} fps", rate.numerator, rate.denominator)
            }
        },
    );
    format!(
        "  Stream {}: codec {}; {}; {}; pixel format {}; duration {}",
        stream.index,
        stream.codec.as_deref().unwrap_or("unknown"),
        dimensions,
        frame_rate,
        stream.pixel_format.as_deref().unwrap_or("unknown"),
        qicut_format_duration(stream.duration_us)
    )
}

fn qicut_format_audio_stream(stream: &QiCutAssetAudioStream) -> String {
    format!(
        "  Stream {}: codec {}; sample rate {}; channels {}; layout {}",
        stream.index,
        stream.codec.as_deref().unwrap_or("unknown"),
        stream
            .sample_rate_hz
            .map_or_else(|| "unknown".to_owned(), |rate| format!("{rate} Hz")),
        stream
            .channels
            .map_or_else(|| "unknown".to_owned(), |channels| channels.to_string()),
        stream.channel_layout.as_deref().unwrap_or("unknown")
    )
}

fn qicut_asset_kind_label(kind: qicut_project::QiCutAssetKind) -> &'static str {
    match kind {
        qicut_project::QiCutAssetKind::Video => "Video",
        qicut_project::QiCutAssetKind::Audio => "Audio",
        qicut_project::QiCutAssetKind::Image => "Image",
    }
}

fn qicut_format_duration(duration_us: Option<u64>) -> String {
    duration_us.map_or_else(
        || "unknown".to_owned(),
        |duration| {
            let seconds = duration / 1_000_000;
            let micros = duration % 1_000_000;
            format!("{seconds}.{micros:06} seconds")
        },
    )
}

fn qicut_format_dimensions(dimensions: Option<qicut_project::QiCutAssetDimensions>) -> String {
    dimensions.map_or_else(
        || "unknown".to_owned(),
        |dimensions| format!("{}×{}", dimensions.width, dimensions.height),
    )
}

fn qicut_format_bytes(size: Option<u64>) -> String {
    size.map_or_else(|| "unknown".to_owned(), |size| format!("{size} bytes"))
}

fn qicut_format_bitrate(bit_rate: Option<u64>) -> String {
    bit_rate.map_or_else(|| "unknown".to_owned(), |rate| format!("{rate} bit/s"))
}

fn qicut_join_or_unknown(values: &[String]) -> String {
    if values.is_empty() {
        "unknown".to_owned()
    } else {
        values.join(", ")
    }
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

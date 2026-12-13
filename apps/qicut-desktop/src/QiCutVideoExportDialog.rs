//! Native, composable H.264/H.265/AAC export settings for the QiCut editor.

use std::{
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CreateSolidBrush, HBRUSH, HDC, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, CS_HREDRAW, CS_VREDRAW,
            CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL,
            GetClientRect, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW,
            LoadCursorW, MB_ICONWARNING, MB_OK, MessageBoxW, MoveWindow, PostMessageW,
            RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow,
            WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
            WM_CTLCOLORSTATIC, WM_KEYDOWN, WM_NCDESTROY, WM_SIZE, WNDCLASSW, WS_CHILD,
            WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_MAXIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_TABSTOP,
            WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
        },
    },
};

use super::{QICUT_WM_REFRESH, qicut_editor};
use qicut_preferences::QiCutVideoExportSettingsStore;

use qicut_editor::{
    QiCutVideoExportCodec, QiCutVideoExportConfiguration, QiCutVideoExportDialogContext,
    QiCutVideoExportQuality, QiCutVideoExportRange,
};

const QICUT_EXPORT_TITLE: u16 = 4700;
const QICUT_EXPORT_SUBTITLE: u16 = 4701;
const QICUT_EXPORT_RESOLUTION_LABEL: u16 = 4702;
const QICUT_EXPORT_RESOLUTION: u16 = 4703;
const QICUT_EXPORT_RANGE_LABEL: u16 = 4704;
const QICUT_EXPORT_RANGE: u16 = 4705;
const QICUT_EXPORT_BLUR_LABEL: u16 = 4706;
const QICUT_EXPORT_BLUR: u16 = 4707;
const QICUT_EXPORT_LOUDNESS_LABEL: u16 = 4708;
const QICUT_EXPORT_LOUDNESS: u16 = 4709;
const QICUT_EXPORT_CAPTIONS_LABEL: u16 = 4710;
const QICUT_EXPORT_CAPTIONS: u16 = 4711;
const QICUT_EXPORT_HINT: u16 = 4712;
const QICUT_EXPORT_STATUS: u16 = 4713;
const QICUT_EXPORT_START: u16 = 4714;
const QICUT_EXPORT_CANCEL: u16 = 4715;
const QICUT_EXPORT_QUALITY_LABEL: u16 = 4716;
const QICUT_EXPORT_QUALITY: u16 = 4717;
const QICUT_EXPORT_BITRATE: u16 = 4718;
const QICUT_EXPORT_BITRATE_UNIT: u16 = 4719;
const QICUT_EXPORT_AUDIO_LABEL: u16 = 4720;
const QICUT_EXPORT_AUDIO: u16 = 4721;
const QICUT_EXPORT_CODEC_LABEL: u16 = 4722;
const QICUT_EXPORT_CODEC: u16 = 4723;

const QICUT_EXPORT_BLUR_CHOICES: [Option<u32>; 6] =
    [None, Some(4), Some(8), Some(16), Some(32), Some(64)];
const QICUT_EXPORT_LOUDNESS_CHOICES: [Option<f64>; 4] =
    [None, Some(-14.0), Some(-16.0), Some(-23.0)];

static QICUT_EXPORT_WINDOW_CLASS: OnceLock<Result<(), String>> = OnceLock::new();
static QICUT_EXPORT_PANEL_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_EXPORT_FIELD_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_EXPORT_CONTEXT: OnceLock<Mutex<Option<QiCutVideoExportDialogState>>> = OnceLock::new();

struct QiCutVideoExportDialogState {
    parent: isize,
    window: isize,
    choices: QiCutVideoExportDialogContext,
    configuration: QiCutVideoExportConfiguration,
    settings_store: Option<QiCutVideoExportSettingsStore>,
    warning: Option<String>,
}

pub(super) fn qicut_open(parent: HWND) -> Result<(), String> {
    qicut_register_window_class()?;
    if let Some(state) = qicut_export_context()
        .lock()
        .map_err(|_| "QiCut video export settings are unavailable".to_owned())?
        .as_ref()
        && state.window != 0
    {
        unsafe { SetForegroundWindow(state.window as HWND) };
        return Ok(());
    }

    let choices = qicut_editor::qicut_video_export_dialog_context()?;
    let (settings_store, saved_configuration, warning) =
        match QiCutVideoExportSettingsStore::for_current_user() {
            Ok(store) => match store.load() {
                Ok(settings) => (Some(store), settings, None),
                Err(error) => (
                    Some(store),
                    QiCutVideoExportConfiguration::default(),
                    Some(format!(
                        "Could not load previous video export settings; defaults will be used: {error}"
                    )),
                ),
            },
            Err(error) => (
                None,
                QiCutVideoExportConfiguration::default(),
                Some(format!(
                    "QiCut user preferences are unavailable; defaults will be used: {error}"
                )),
            ),
        };
    let configuration = qicut_normalize_configuration(saved_configuration, &choices);
    *qicut_export_context()
        .lock()
        .map_err(|_| "QiCut video export settings are unavailable".to_owned())? =
        Some(QiCutVideoExportDialogState {
            parent: parent as isize,
            window: 0,
            choices,
            configuration,
            settings_store,
            warning,
        });

    let instance = unsafe { GetModuleHandleW(null()) };
    let title = super::qicut_wide("QiCut - Video Export");
    let window = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            qicut_export_class_name().as_ptr(),
            title.as_ptr(),
            (WS_OVERLAPPEDWINDOW & !WS_THICKFRAME & !WS_MAXIMIZEBOX) | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            680,
            666,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        *qicut_export_context()
            .lock()
            .map_err(|_| "QiCut video export settings are unavailable".to_owned())? = None;
        return Err("Windows could not open QiCut video export settings".to_owned());
    }
    if let Ok(mut state) = qicut_export_context().lock()
        && let Some(state) = state.as_mut()
    {
        state.window = window as isize;
    }
    unsafe {
        EnableWindow(parent, 0);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(GetDlgItem(window, i32::from(QICUT_EXPORT_RESOLUTION)));
    }
    Ok(())
}

fn qicut_register_window_class() -> Result<(), String> {
    QICUT_EXPORT_WINDOW_CLASS
        .get_or_init(|| {
            let instance = unsafe { GetModuleHandleW(null()) };
            if instance.is_null() {
                return Err("Windows could not provide QiCut's module handle".to_owned());
            }
            let class_name = qicut_export_class_name();
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(qicut_export_window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                hbrBackground: qicut_export_panel_brush(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            if unsafe { RegisterClassW(&window_class) } == 0 {
                return Err("Windows could not register QiCut video export settings".to_owned());
            }
            Ok(())
        })
        .clone()
}

fn qicut_export_class_name() -> Vec<u16> {
    super::qicut_wide("QiCutVideoExportSettingsWindow")
}

fn qicut_export_panel_brush() -> HBRUSH {
    *QICUT_EXPORT_PANEL_BRUSH.get_or_init(|| unsafe { CreateSolidBrush(0x001C_1B1A) as isize })
        as HBRUSH
}

fn qicut_export_field_brush() -> HBRUSH {
    *QICUT_EXPORT_FIELD_BRUSH.get_or_init(|| unsafe { CreateSolidBrush(0x0026_2422) as isize })
        as HBRUSH
}

fn qicut_export_context() -> &'static Mutex<Option<QiCutVideoExportDialogState>> {
    QICUT_EXPORT_CONTEXT.get_or_init(|| Mutex::new(None))
}

fn qicut_normalize_configuration(
    mut configuration: QiCutVideoExportConfiguration,
    choices: &QiCutVideoExportDialogContext,
) -> QiCutVideoExportConfiguration {
    if configuration
        .short_edge
        .is_some_and(|short_edge| !choices.short_edges.contains(&short_edge))
    {
        configuration.short_edge = None;
    }
    if !choices.ranges.contains(&configuration.range) {
        configuration.range = QiCutVideoExportRange::FullSequence;
    }
    if configuration
        .motion_blur_samples
        .is_some_and(|samples| !QICUT_EXPORT_BLUR_CHOICES.contains(&Some(samples)))
    {
        configuration.motion_blur_samples = None;
    }
    if configuration
        .loudness_lufs
        .is_some_and(|target| !QICUT_EXPORT_LOUDNESS_CHOICES.contains(&Some(target)))
    {
        configuration.loudness_lufs = None;
    }
    if configuration
        .bitrate_bps
        .is_some_and(|bitrate| !(100_000..=200_000_000).contains(&bitrate))
    {
        configuration.bitrate_bps = None;
    }
    if configuration.bitrate_bps.is_some() {
        configuration.quality = None;
    } else if configuration.quality.is_none() {
        configuration.quality = Some(QiCutVideoExportQuality::High);
    }
    if !configuration.include_audio {
        configuration.loudness_lufs = None;
    }
    configuration
}

unsafe extern "system" fn qicut_export_window_proc(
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
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                SetTextColor(dc, 0x00ED_EDED);
                SetBkMode(dc, TRANSPARENT as i32);
                qicut_export_panel_brush() as LRESULT
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wparam as HDC;
                SetTextColor(dc, 0x00ED_EDED);
                SetBkColor(dc, 0x0026_2422);
                qicut_export_field_brush() as LRESULT
            }
            WM_CTLCOLORBTN => {
                let dc = wparam as HDC;
                SetTextColor(dc, 0x00ED_EDED);
                SetBkColor(dc, 0x0026_2422);
                qicut_export_field_brush() as LRESULT
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xffff) as u16;
                match control_id {
                    QICUT_EXPORT_START => qicut_start_export(window),
                    QICUT_EXPORT_CANCEL => {
                        DestroyWindow(window);
                    }
                    QICUT_EXPORT_QUALITY | QICUT_EXPORT_AUDIO | QICUT_EXPORT_CODEC => {
                        qicut_update_control_states(window);
                    }
                    _ => return DefWindowProcW(window, message, wparam, lparam),
                }
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
                DestroyWindow(window);
                0
            }
            WM_KEYDOWN if wparam as u16 == VK_RETURN => {
                qicut_start_export(window);
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            WM_NCDESTROY => {
                let parent = qicut_export_context()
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
    for (id, label) in [
        (QICUT_EXPORT_TITLE, "Video export settings"),
        (
            QICUT_EXPORT_SUBTITLE,
            "H.264/H.265 MP4, VP9 WebM, ProRes MOV or silent PNG sequence ZIP  |  project exports folder",
        ),
        (QICUT_EXPORT_RESOLUTION_LABEL, "Resolution"),
        (QICUT_EXPORT_QUALITY_LABEL, "Quality / rate"),
        (QICUT_EXPORT_CODEC_LABEL, "Video codec"),
        (QICUT_EXPORT_BITRATE_UNIT, "Mbps"),
        (QICUT_EXPORT_RANGE_LABEL, "Export range"),
        (QICUT_EXPORT_BLUR_LABEL, "Motion blur"),
        (QICUT_EXPORT_LOUDNESS_LABEL, "Audio loudness"),
        (QICUT_EXPORT_AUDIO_LABEL, "Audio"),
        (QICUT_EXPORT_CAPTIONS_LABEL, "Caption tracks"),
        (
            QICUT_EXPORT_HINT,
            "H.264/H.265/VP9 use codec quality or bitrate. ProRes uses fixed profiles; PNG writes a silent ZIP (up to 108000 frames / 32 GiB). VP9, ProRes 4444 and PNG can preserve alpha.",
        ),
        (QICUT_EXPORT_STATUS, ""),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                super::qicut_wide("STATIC").as_ptr(),
                super::qicut_wide(label).as_ptr(),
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

    for id in [
        QICUT_EXPORT_RESOLUTION,
        QICUT_EXPORT_QUALITY,
        QICUT_EXPORT_CODEC,
        QICUT_EXPORT_RANGE,
        QICUT_EXPORT_BLUR,
        QICUT_EXPORT_LOUDNESS,
        QICUT_EXPORT_AUDIO,
        QICUT_EXPORT_CAPTIONS,
    ] {
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                super::qicut_wide("COMBOBOX").as_ptr(),
                super::qicut_wide("").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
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

    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            super::qicut_wide("EDIT").as_ptr(),
            super::qicut_wide("8.0").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            window,
            QICUT_EXPORT_BITRATE as usize as *mut _,
            instance,
            null(),
        );
    }

    for (id, label) in [
        (QICUT_EXPORT_START, "Export video"),
        (QICUT_EXPORT_CANCEL, "Cancel"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                super::qicut_wide("BUTTON").as_ptr(),
                super::qicut_wide(label).as_ptr(),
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

    let Some(state) = qicut_export_context().lock().ok().and_then(|context| {
        context.as_ref().map(|state| {
            (
                state.choices.clone(),
                state.configuration,
                state.warning.clone(),
            )
        })
    }) else {
        qicut_set_status(window, "QiCut export settings are unavailable");
        return;
    };

    let mut resolution_labels = vec!["Native sequence size".to_owned()];
    resolution_labels.extend(
        state
            .0
            .short_edges
            .iter()
            .map(|short_edge| format!("{short_edge} px short edge")),
    );
    qicut_fill_combo(window, QICUT_EXPORT_RESOLUTION, &resolution_labels);
    qicut_fill_combo(
        window,
        QICUT_EXPORT_QUALITY,
        &[
            "Standard quality",
            "High quality",
            "Master quality",
            "Target bitrate",
        ]
        .map(str::to_owned),
    );
    qicut_fill_combo(
        window,
        QICUT_EXPORT_CODEC,
        &[
            "H.264 / AVC",
            "H.265 / HEVC",
            "WebM VP9 / Alpha",
            "ProRes 422 HQ",
            "ProRes 4444 / Alpha",
            "PNG Sequence ZIP / Alpha",
        ]
        .map(str::to_owned),
    );
    qicut_fill_combo(
        window,
        QICUT_EXPORT_AUDIO,
        &["Include AAC audio", "Video only"].map(str::to_owned),
    );

    let range_labels = state
        .0
        .ranges
        .iter()
        .map(|range| match range {
            QiCutVideoExportRange::FullSequence => "Full sequence".to_owned(),
            QiCutVideoExportRange::SelectedClip => "Selected clip range".to_owned(),
            QiCutVideoExportRange::MarkedRange => "Marked timeline range".to_owned(),
        })
        .collect::<Vec<_>>();
    qicut_fill_combo(window, QICUT_EXPORT_RANGE, &range_labels);

    qicut_fill_combo(
        window,
        QICUT_EXPORT_BLUR,
        &[
            "Off",
            "4 samples",
            "8 samples",
            "16 samples",
            "32 samples",
            "64 samples",
        ]
        .map(str::to_owned),
    );
    qicut_fill_combo(
        window,
        QICUT_EXPORT_LOUDNESS,
        &["Keep source mix", "-14 LUFS", "-16 LUFS", "-23 LUFS"].map(str::to_owned),
    );
    qicut_fill_combo(
        window,
        QICUT_EXPORT_CAPTIONS,
        &["Burn caption tracks", "Omit caption tracks"].map(str::to_owned),
    );

    let resolution_index = state
        .1
        .short_edge
        .and_then(|edge| {
            state
                .0
                .short_edges
                .iter()
                .position(|choice| *choice == edge)
        })
        .map_or(0, |index| index + 1);
    let range_index = state
        .0
        .ranges
        .iter()
        .position(|range| *range == state.1.range)
        .unwrap_or_default();
    let blur_index = QICUT_EXPORT_BLUR_CHOICES
        .iter()
        .position(|samples| *samples == state.1.motion_blur_samples)
        .unwrap_or_default();
    let loudness_index = QICUT_EXPORT_LOUDNESS_CHOICES
        .iter()
        .position(|target| *target == state.1.loudness_lufs)
        .unwrap_or_default();
    let quality_index = if state.1.bitrate_bps.is_some() {
        3
    } else {
        match state.1.quality.unwrap_or(QiCutVideoExportQuality::High) {
            QiCutVideoExportQuality::Standard => 0,
            QiCutVideoExportQuality::High => 1,
            QiCutVideoExportQuality::Master => 2,
        }
    };
    let codec_index = match state.1.video_codec {
        QiCutVideoExportCodec::H264 => 0,
        QiCutVideoExportCodec::H265 => 1,
        QiCutVideoExportCodec::Vp9 => 2,
        QiCutVideoExportCodec::Prores422Hq => 3,
        QiCutVideoExportCodec::Prores4444 => 4,
        QiCutVideoExportCodec::Png => 5,
    };
    let audio_index = usize::from(!state.1.include_audio);
    let bitrate_text = state.1.bitrate_bps.map_or_else(
        || "8.0".to_owned(),
        |rate| format!("{:.1}", rate as f64 / 1_000_000.0),
    );
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_EXPORT_BITRATE)),
            super::qicut_wide(&bitrate_text).as_ptr(),
        );
    }
    let captions_index = usize::from(!state.1.burn_captions);
    for (id, index) in [
        (QICUT_EXPORT_RESOLUTION, resolution_index),
        (QICUT_EXPORT_QUALITY, quality_index),
        (QICUT_EXPORT_CODEC, codec_index),
        (QICUT_EXPORT_AUDIO, audio_index),
        (QICUT_EXPORT_RANGE, range_index),
        (QICUT_EXPORT_BLUR, blur_index),
        (QICUT_EXPORT_LOUDNESS, loudness_index),
        (QICUT_EXPORT_CAPTIONS, captions_index),
    ] {
        unsafe {
            SendMessageW(GetDlgItem(window, i32::from(id)), CB_SETCURSEL, index, 0);
        }
    }
    qicut_update_control_states(window);
    if let Some(warning) = state.2 {
        qicut_set_status(window, &warning);
    }
}
fn qicut_fill_combo(window: HWND, control_id: u16, labels: &[String]) {
    let combo = unsafe { GetDlgItem(window, i32::from(control_id)) };
    for label in labels {
        let wide_label = super::qicut_wide(label);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, wide_label.as_ptr() as LPARAM);
        }
    }
}

unsafe fn qicut_layout_controls(window: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) };
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    unsafe {
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_TITLE)),
            24,
            18,
            width - 48,
            28,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_SUBTITLE)),
            24,
            50,
            width - 48,
            24,
            1,
        );
        for (index, (label_id, combo_id)) in [
            (QICUT_EXPORT_RESOLUTION_LABEL, QICUT_EXPORT_RESOLUTION),
            (QICUT_EXPORT_QUALITY_LABEL, QICUT_EXPORT_QUALITY),
            (QICUT_EXPORT_CODEC_LABEL, QICUT_EXPORT_CODEC),
            (QICUT_EXPORT_RANGE_LABEL, QICUT_EXPORT_RANGE),
            (QICUT_EXPORT_BLUR_LABEL, QICUT_EXPORT_BLUR),
            (QICUT_EXPORT_LOUDNESS_LABEL, QICUT_EXPORT_LOUDNESS),
            (QICUT_EXPORT_AUDIO_LABEL, QICUT_EXPORT_AUDIO),
            (QICUT_EXPORT_CAPTIONS_LABEL, QICUT_EXPORT_CAPTIONS),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 94 + index as i32 * 54;
            MoveWindow(
                GetDlgItem(window, i32::from(label_id)),
                24,
                y + 6,
                210,
                24,
                1,
            );
            if combo_id == QICUT_EXPORT_QUALITY {
                MoveWindow(
                    GetDlgItem(window, i32::from(combo_id)),
                    244,
                    y,
                    width - 465,
                    34,
                    1,
                );
                MoveWindow(
                    GetDlgItem(window, i32::from(QICUT_EXPORT_BITRATE_UNIT)),
                    width - 200,
                    y + 6,
                    44,
                    22,
                    1,
                );
                MoveWindow(
                    GetDlgItem(window, i32::from(QICUT_EXPORT_BITRATE)),
                    width - 152,
                    y,
                    128,
                    34,
                    1,
                );
            } else {
                MoveWindow(
                    GetDlgItem(window, i32::from(combo_id)),
                    244,
                    y,
                    width - 268,
                    34,
                    1,
                );
            }
        }
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_HINT)),
            24,
            height - 112,
            width - 48,
            22,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_STATUS)),
            24,
            height - 84,
            width - 48,
            22,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_START)),
            width - 246,
            height - 54,
            108,
            34,
            1,
        );
        MoveWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_CANCEL)),
            width - 126,
            height - 54,
            102,
            34,
            1,
        );
    }
}

fn qicut_selected_index(window: HWND, control_id: u16) -> Option<usize> {
    let selection = unsafe {
        SendMessageW(
            GetDlgItem(window, i32::from(control_id)),
            CB_GETCURSEL,
            0,
            0,
        )
    };
    usize::try_from(selection).ok()
}

fn qicut_control_text(window: HWND, control_id: u16) -> String {
    let control = unsafe { GetDlgItem(window, i32::from(control_id)) };
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let read = unsafe {
        GetWindowTextW(
            control,
            buffer.as_mut_ptr(),
            buffer.len().try_into().unwrap_or(i32::MAX),
        )
    }
    .max(0) as usize;
    String::from_utf16_lossy(&buffer[..read.min(buffer.len())])
}

fn qicut_update_control_states(window: HWND) {
    let bitrate_mode = qicut_selected_index(window, QICUT_EXPORT_QUALITY) == Some(3);
    let include_audio = qicut_selected_index(window, QICUT_EXPORT_AUDIO) == Some(0);
    let codec_index = qicut_selected_index(window, QICUT_EXPORT_CODEC);
    let fixed_profile = matches!(codec_index, Some(3..=5));
    let png_sequence = codec_index == Some(5);
    unsafe {
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_QUALITY)),
            i32::from(!fixed_profile),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_BITRATE)),
            i32::from(bitrate_mode && !fixed_profile),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_AUDIO)),
            i32::from(!png_sequence),
        );
        EnableWindow(
            GetDlgItem(window, i32::from(QICUT_EXPORT_LOUDNESS)),
            i32::from(include_audio && !png_sequence),
        );
    }
}

fn qicut_configuration_from_controls(
    window: HWND,
) -> Result<QiCutVideoExportConfiguration, String> {
    let choices = qicut_export_context()
        .lock()
        .map_err(|_| "QiCut video export settings are unavailable".to_owned())?
        .as_ref()
        .map(|state| state.choices.clone())
        .ok_or_else(|| "QiCut video export settings are unavailable".to_owned())?;
    let resolution_index = qicut_selected_index(window, QICUT_EXPORT_RESOLUTION)
        .ok_or_else(|| "Choose an output resolution".to_owned())?;
    let range_index = qicut_selected_index(window, QICUT_EXPORT_RANGE)
        .ok_or_else(|| "Choose an export range".to_owned())?;
    let blur_index = qicut_selected_index(window, QICUT_EXPORT_BLUR)
        .ok_or_else(|| "Choose a motion blur setting".to_owned())?;
    let loudness_index = qicut_selected_index(window, QICUT_EXPORT_LOUDNESS)
        .ok_or_else(|| "Choose an audio loudness setting".to_owned())?;
    let captions_index = qicut_selected_index(window, QICUT_EXPORT_CAPTIONS)
        .ok_or_else(|| "Choose whether to burn caption tracks".to_owned())?;
    let quality_index = qicut_selected_index(window, QICUT_EXPORT_QUALITY)
        .ok_or_else(|| "Choose a video quality or target bitrate".to_owned())?;
    let codec_index = qicut_selected_index(window, QICUT_EXPORT_CODEC)
        .ok_or_else(|| "Choose a video encoding".to_owned())?;
    let video_codec = match codec_index {
        0 => QiCutVideoExportCodec::H264,
        1 => QiCutVideoExportCodec::H265,
        2 => QiCutVideoExportCodec::Vp9,
        3 => QiCutVideoExportCodec::Prores422Hq,
        4 => QiCutVideoExportCodec::Prores4444,
        5 => QiCutVideoExportCodec::Png,
        _ => return Err("The selected video codec is unavailable".to_owned()),
    };
    let audio_index = qicut_selected_index(window, QICUT_EXPORT_AUDIO)
        .ok_or_else(|| "Choose whether to include sequence audio".to_owned())?;

    let short_edge = if resolution_index == 0 {
        None
    } else {
        Some(
            *choices
                .short_edges
                .get(resolution_index - 1)
                .ok_or_else(|| "The selected output resolution is unavailable".to_owned())?,
        )
    };
    let range = *choices
        .ranges
        .get(range_index)
        .ok_or_else(|| "The selected export range is unavailable".to_owned())?;
    let motion_blur_samples = *QICUT_EXPORT_BLUR_CHOICES
        .get(blur_index)
        .ok_or_else(|| "The selected motion blur setting is unavailable".to_owned())?;
    let loudness_lufs = if video_codec == QiCutVideoExportCodec::Png {
        None
    } else {
        *QICUT_EXPORT_LOUDNESS_CHOICES
            .get(loudness_index)
            .ok_or_else(|| "The selected audio loudness setting is unavailable".to_owned())?
    };
    let fixed_profile = matches!(
        video_codec,
        QiCutVideoExportCodec::Prores422Hq
            | QiCutVideoExportCodec::Prores4444
            | QiCutVideoExportCodec::Png
    );
    let (quality, bitrate_bps) = if fixed_profile {
        if quality_index == 3 {
            return Err(
                "The selected format uses fixed encoding and does not accept target bitrate"
                    .to_owned(),
            );
        }
        (None, None)
    } else {
        match quality_index {
            0 => (Some(QiCutVideoExportQuality::Standard), None),
            1 => (Some(QiCutVideoExportQuality::High), None),
            2 => (Some(QiCutVideoExportQuality::Master), None),
            3 => {
                let mbps = qicut_control_text(window, QICUT_EXPORT_BITRATE)
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "Enter target bitrate in Mbps (0.1–200)".to_owned())?;
                if !mbps.is_finite() || !(0.1..=200.0).contains(&mbps) {
                    return Err("Target bitrate must be between 0.1 and 200 Mbps".to_owned());
                }
                (None, Some((mbps * 1_000_000.0).round() as u64))
            }
            _ => return Err("The selected video quality is unavailable".to_owned()),
        }
    };
    let include_audio = if video_codec == QiCutVideoExportCodec::Png {
        false
    } else {
        match audio_index {
            0 => true,
            1 => false,
            _ => return Err("The selected audio setting is unavailable".to_owned()),
        }
    };
    let burn_captions = match captions_index {
        0 => true,
        1 => false,
        _ => return Err("The selected caption setting is unavailable".to_owned()),
    };
    Ok(QiCutVideoExportConfiguration {
        short_edge,
        range,
        motion_blur_samples,
        loudness_lufs: if include_audio { loudness_lufs } else { None },
        burn_captions,
        video_codec,
        quality,
        bitrate_bps,
        include_audio,
    })
}

fn qicut_start_export(window: HWND) {
    let configuration = match qicut_configuration_from_controls(window) {
        Ok(configuration) => configuration,
        Err(error) => {
            qicut_set_status(window, &error);
            return;
        }
    };
    let Some((parent, settings_store)) = qicut_export_context().lock().ok().and_then(|context| {
        context
            .as_ref()
            .map(|state| (state.parent as HWND, state.settings_store.clone()))
    }) else {
        qicut_set_status(window, "QiCut editor window is unavailable");
        return;
    };
    match qicut_editor::qicut_spawn_configured_video_export(parent, configuration) {
        Ok(()) => {
            if let Some(store) = settings_store
                && let Err(error) = store.save(&configuration)
            {
                let message = super::qicut_wide(&format!(
                    "The export started, but QiCut could not save these settings: {error}"
                ));
                let title = super::qicut_wide("QiCut video export settings");
                unsafe {
                    MessageBoxW(
                        window,
                        message.as_ptr(),
                        title.as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
            unsafe { DestroyWindow(window) };
        }
        Err(error) => qicut_set_status(window, &error),
    }
}
fn qicut_set_status(window: HWND, message: &str) {
    let text = super::qicut_wide(message);
    unsafe {
        SetWindowTextW(
            GetDlgItem(window, i32::from(QICUT_EXPORT_STATUS)),
            text.as_ptr(),
        );
    }
}

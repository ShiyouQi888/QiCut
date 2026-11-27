#[path = "qicut_audio_output.rs"]
mod qicut_audio_output;
#[path = "QiCutColorScopesView.rs"]
mod qicut_color_scopes_view;
#[path = "qicut_editor.rs"]
mod qicut_editor;
#[path = "qicut_paint.rs"]
mod qicut_paint;
#[path = "qicut_timeline.rs"]
mod qicut_timeline;
#[path = "qicut_timeline_selection.rs"]
mod qicut_timeline_selection;

use std::{
    ffi::OsString,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, ClientToScreen, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient,
        UpdateWindow,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::Dialogs::{
            GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
            OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Input::KeyboardAndMouse::{
            GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_DELETE, VK_DOWN,
            VK_ESCAPE, VK_LEFT, VK_MENU, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SHIFT, VK_SPACE,
            VK_UP,
        },
        WindowsAndMessaging::{
            AppendMenuW, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE,
            CBS_DROPDOWNLIST, CBS_HASSTRINGS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT,
            CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
            EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetClientRect,
            GetCursorPos, GetDlgItem, GetMessageW, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW,
            IDYES, KillTimer, LoadCursorW, MB_ICONWARNING, MB_YESNO, MF_GRAYED, MF_SEPARATOR,
            MF_STRING, MSG, MessageBoxW, MoveWindow, PostQuitMessage, RegisterClassW, SW_HIDE,
            SW_SHOW, SendMessageW, SetTimer, SetWindowTextW, ShowWindow, TPM_RETURNCMD,
            TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_CAPTURECHANGED, WM_COMMAND,
            WM_CREATE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL,
            WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_SIZE, WM_TIMER, WNDCLASSW,
            WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            WS_VSCROLL,
        },
    },
};

use qicut_editor::{QICUT_CANVAS_ORIGIN_X, QICUT_CANVAS_ORIGIN_Y, QICUT_STATE};
use qicut_project::{QiCutEffect, QiCutTrackKind};

const QICUT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 68, 101, 115, 107, 116, 111, 112, 87, 105, 110, 100, 111, 119, 0,
];
pub(super) const QICUT_WM_REFRESH: u32 = 0x8000 + 41;
const QICUT_BUTTON_NEW: u16 = 4101;
const QICUT_BUTTON_OPEN: u16 = 4102;
const QICUT_BUTTON_IMPORT: u16 = 4103;
const QICUT_BUTTON_PREVIEW: u16 = 4104;
const QICUT_BUTTON_EXPORT: u16 = 4105;
const QICUT_BUTTON_SPLIT: u16 = 4106;
const QICUT_BUTTON_DELETE: u16 = 4107;
const QICUT_BUTTON_ADD_VIDEO_TRACK: u16 = 4108;
const QICUT_BUTTON_ADD_AUDIO_TRACK: u16 = 4109;
const QICUT_BUTTON_ADD_OVERLAY_TRACK: u16 = 4110;
const QICUT_BUTTON_DELETE_TRACK: u16 = 4111;
const QICUT_BUTTON_MOVE_TRACK_UP: u16 = 4112;
const QICUT_BUTTON_MOVE_TRACK_DOWN: u16 = 4113;
const QICUT_BUTTON_ADD_CAPTIONS_TRACK: u16 = 4114;
const QICUT_BUTTON_ADD_SEQUENCE: u16 = 4115;
const QICUT_BUTTON_DELETE_SEQUENCE: u16 = 4116;
const QICUT_BUTTON_SEQUENCE_SETTINGS: u16 = 4117;
const QICUT_BUTTON_TOGGLE_SNAP: u16 = 4118;
const QICUT_BUTTON_PLAY_PAUSE: u16 = 4119;
const QICUT_BUTTON_REVIEW: u16 = 4120;
const QICUT_BUTTON_CANVAS: u16 = 4121;
const QICUT_BUTTON_LIBRARY: u16 = 4122;
const QICUT_MENU_LUT_IMPORT: u32 = 1;
const QICUT_MENU_ADD_CSS_GLOW: u32 = 2;
const QICUT_MENU_ADD_RGB_CURVES: u32 = 3;
const QICUT_MENU_RGB_CURVE_CHANNEL_BASE: u32 = 4;
const QICUT_MENU_ADD_HUE_CURVES: u32 = 8;
const QICUT_MENU_ADD_CHROMA_KEY: u32 = 9;
const QICUT_MENU_HUE_CURVE_CHANNEL_BASE: u32 = 20;
const QICUT_MENU_EXPORT_MP4: u32 = 10;
const QICUT_MENU_EXPORT_4K_MP4: u32 = 12;
const QICUT_MENU_EXPORT_ALPHA_MOV: u32 = 11;
const QICUT_MENU_EXPORT_SELECTED_RANGE_MP4: u32 = 13;
const QICUT_MENU_EXPORT_MOTION_BLUR_MP4: u32 = 14;
const QICUT_MENU_EXPORT_LOUDNESS_MP4: u32 = 15;
const QICUT_MENU_EXPORT_MARKED_RANGE_MP4: u32 = 16;
const QICUT_MENU_ADD_CSS_DROP_SHADOW: u32 = 17;
const QICUT_MENU_LUT_APPLY_BASE: u32 = 1_000;
const QICUT_MENU_LUT_REMOVE_BASE: u32 = 0x4000_0000;
const QICUT_MENU_SOUND_BASE: u32 = 3_000;
const QICUT_PLAYBACK_TIMER: usize = 1;
const QICUT_CONTROL_CAPTION_TEXT: u16 = 4201;
const QICUT_CONTROL_CAPTION_START: u16 = 4202;
const QICUT_CONTROL_CAPTION_END: u16 = 4203;
const QICUT_CONTROL_CAPTION_SAVE: u16 = 4204;
const QICUT_CONTROL_CAPTION_NEW: u16 = 4205;
const QICUT_CONTROL_CAPTION_STYLES_TEXT: u16 = 4206;
const QICUT_CONTROL_CAPTION_STYLES_TOGGLE: u16 = 4207;
const QICUT_CONTROL_CAPTION_STYLES_APPLY: u16 = 4208;
const QICUT_CONTROL_CAPTION_VISUAL_FONT: u16 = 4290;
const QICUT_CONTROL_CAPTION_VISUAL_SIZE: u16 = 4291;
const QICUT_CONTROL_CAPTION_VISUAL_COLOR: u16 = 4292;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND: u16 = 4293;
const QICUT_CONTROL_CAPTION_VISUAL_APPLY: u16 = 4294;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL: u16 = 4295;
const QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL: u16 = 4296;
const QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL: u16 = 4297;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL: u16 = 4298;
const QICUT_CONTROL_CAPTION_VISUAL_WEIGHT: u16 = 4400;
const QICUT_CONTROL_CAPTION_VISUAL_ITALIC: u16 = 4401;
const QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE: u16 = 4402;
const QICUT_CONTROL_CAPTION_VISUAL_STRIKE: u16 = 4403;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH: u16 = 4404;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR: u16 = 4405;
const QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL: u16 = 4406;
const QICUT_CONTROL_CAPTION_VISUAL_ITALIC_LABEL: u16 = 4407;
const QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL: u16 = 4408;
const QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL: u16 = 4409;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL: u16 = 4410;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL: u16 = 4411;
const QICUT_EM_SETLIMITTEXT: u32 = 0x00c5;
const QICUT_CAPTION_STYLES_TEXT_LIMIT: usize = 65_536;
const QICUT_CONTROL_KEYFRAME_PROPERTY: u16 = 4210;
const QICUT_CONTROL_KEYFRAME_VALUE: u16 = 4211;
const QICUT_CONTROL_KEYFRAME_SET: u16 = 4212;
const QICUT_CONTROL_KEYFRAME_REMOVE: u16 = 4213;
const QICUT_CONTROL_STATIC_TRANSFORM_VALUE: u16 = 4214;
const QICUT_CONTROL_STATIC_TRANSFORM_APPLY: u16 = 4215;
const QICUT_CONTROL_KEYFRAME_EASING: u16 = 4216;
const QICUT_CONTROL_KEYFRAME_CURVE_MODE: u16 = 4217;
const QICUT_CONTROL_TEXT_ANIMATION_LAYER: u16 = 4270;
const QICUT_CONTROL_TEXT_ANIMATION_PRESET: u16 = 4271;
const QICUT_CONTROL_TEXT_ANIMATION_SPLIT: u16 = 4272;
const QICUT_CONTROL_TEXT_ANIMATION_ORDER: u16 = 4273;
const QICUT_CONTROL_TEXT_ANIMATION_DIRECTION: u16 = 4274;
const QICUT_CONTROL_TEXT_ANIMATION_START: u16 = 4275;
const QICUT_CONTROL_TEXT_ANIMATION_STAGGER: u16 = 4276;
const QICUT_CONTROL_TEXT_ANIMATION_DURATION: u16 = 4277;
const QICUT_CONTROL_TEXT_ANIMATION_APPLY: u16 = 4278;
const QICUT_CONTROL_TEXT_ANIMATION_CLEAR: u16 = 4279;
const QICUT_CONTROL_MEDIA_SEARCH: u16 = 4220;
const QICUT_CONTROL_MEDIA_PLACE: u16 = 4221;
const QICUT_CONTROL_MEDIA_RELINK: u16 = 4223;
const QICUT_CONTROL_SEQUENCE_SELECT: u16 = 4222;
const QICUT_CONTROL_SEQUENCE_NAME: u16 = 4230;
const QICUT_CONTROL_SEQUENCE_WIDTH: u16 = 4231;
const QICUT_CONTROL_SEQUENCE_HEIGHT: u16 = 4232;
const QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR: u16 = 4233;
const QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR: u16 = 4234;
const QICUT_CONTROL_SEQUENCE_AUDIO_RATE: u16 = 4235;
const QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE: u16 = 4236;
const QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL: u16 = 4237;
const QICUT_CONTROL_REVIEW_BODY: u16 = 4240;
const QICUT_CONTROL_REVIEW_START: u16 = 4241;
const QICUT_CONTROL_REVIEW_END: u16 = 4242;
const QICUT_CONTROL_REVIEW_NEW: u16 = 4243;
const QICUT_CONTROL_REVIEW_SAVE: u16 = 4244;
const QICUT_CONTROL_REVIEW_RESOLVE: u16 = 4245;
const QICUT_CONTROL_REVIEW_DELETE: u16 = 4246;
const QICUT_CONTROL_REVIEW_REPLY_BODY: u16 = 4260;
const QICUT_CONTROL_REVIEW_REPLY_ADD: u16 = 4261;
const QICUT_CONTROL_REVIEW_REPLY_DELETE: u16 = 4262;
const QICUT_CONTROL_PREVIEW_PREV_FRAME: u16 = 4247;
const QICUT_CONTROL_PREVIEW_NEXT_FRAME: u16 = 4248;
const QICUT_CONTROL_CANVAS_BOARD: u16 = 4250;
const QICUT_CONTROL_CANVAS_NEW_BOARD: u16 = 4251;
const QICUT_CONTROL_CANVAS_NEW_NOTE: u16 = 4252;
const QICUT_CONTROL_CANVAS_NEW_CUT: u16 = 4253;
const QICUT_CONTROL_CANVAS_LINK: u16 = 4254;
const QICUT_CONTROL_CANVAS_TO_TIMELINE: u16 = 4255;
const QICUT_CONTROL_CANVAS_DELETE_BOARD: u16 = 4256;
const QICUT_CONTROL_CANVAS_GROUP: u16 = 4257;
const QICUT_CONTROL_CANVAS_NEW_GENERATION: u16 = 4258;
const QICUT_TRACK_CONTROL_BASE: u16 = 4300;
const QICUT_TRACK_CONTROL_COUNT: u16 = 16;
pub(super) const QICUT_MEDIA_PANEL_WIDTH: i32 = 220;
pub(super) const QICUT_MEDIA_LIST_TOP: i32 = 180;
pub(super) const QICUT_MEDIA_ROW_HEIGHT: i32 = 48;
const QICUT_MEDIA_BOTTOM_RESERVE: i32 = 44;
static QICUT_KEYFRAME_CURVE_MODE: AtomicBool = AtomicBool::new(false);
static QICUT_CAPTION_STYLE_EDITOR_OPEN: AtomicBool = AtomicBool::new(false);

pub(super) fn qicut_run(manifest_path: Option<PathBuf>) -> Result<(), String> {
    let state = qicut_editor::qicut_initial_state(manifest_path)?;
    QICUT_STATE
        .set(Mutex::new(state))
        .map_err(|_| "QiCut editor state was already initialized".to_owned())?;

    // The message loop owns the HWND until WM_QUIT and the process owns the class buffer.
    unsafe {
        let instance = GetModuleHandleW(null());
        if instance.is_null() {
            return Err("Windows could not provide the application module handle".to_owned());
        }
        let window_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(qicut_window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: QICUT_CLASS_NAME.as_ptr(),
        };
        if RegisterClassW(&window_class) == 0 {
            return Err("QiCut could not register its native window class".to_owned());
        }
        let title = qicut_wide("QiCut — Native Video Editor");
        let window = CreateWindowExW(
            0,
            QICUT_CLASS_NAME.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1440,
            900,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err("QiCut could not create its native editor window".to_owned());
        }
        ShowWindow(window, SW_SHOW);
        UpdateWindow(window);

        let mut message = MSG::default();
        loop {
            let status = GetMessageW(&mut message, null_mut(), 0, 0);
            if status == 0 {
                break;
            }
            if status < 0 {
                return Err("QiCut's Windows message loop failed".to_owned());
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn qicut_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // All borrowed message data is consumed synchronously inside this window procedure.
    unsafe {
        match message {
            WM_CREATE => {
                SetTimer(hwnd, QICUT_PLAYBACK_TIMER, 33, None);
                if let Err(error) = qicut_editor::qicut_start_playback_control_server(hwnd) {
                    qicut_set_status(format!("MCP playback control unavailable: {error}"));
                }
                qicut_create_toolbar(hwnd);
                qicut_sync_playback_button(hwnd);
                qicut_sync_review_button(hwnd);
                qicut_sync_canvas_button(hwnd);
                qicut_create_preview_controls(hwnd);
                qicut_create_sequence_controls(hwnd);
                qicut_create_sequence_settings_controls(hwnd);
                qicut_create_caption_controls(hwnd);
                qicut_create_review_controls(hwnd);
                qicut_create_canvas_controls(hwnd);
                qicut_create_keyframe_controls(hwnd);
                qicut_create_text_animation_controls(hwnd);
                qicut_create_media_controls(hwnd);
                qicut_create_track_state_controls(hwnd);
                qicut_layout_media_controls(hwnd);
                qicut_layout_sequence_controls(hwnd);
                qicut_layout_preview_controls(hwnd);
                qicut_layout_sequence_settings_controls(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_layout_review_controls(hwnd);
                qicut_layout_canvas_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_layout_text_animation_controls(hwnd);
                qicut_sync_text_animation_controls(hwnd);
                0
            }
            WM_SIZE => {
                qicut_layout_toolbar(hwnd);
                qicut_layout_preview_controls(hwnd);
                qicut_layout_media_controls(hwnd);
                qicut_layout_sequence_controls(hwnd);
                qicut_layout_sequence_settings_controls(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_layout_review_controls(hwnd);
                qicut_layout_canvas_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_layout_text_animation_controls(hwnd);
                0
            }
            WM_TIMER if wparam == QICUT_PLAYBACK_TIMER => {
                let external_project_changed = qicut_editor::qicut_sync_external_project();
                qicut_editor::qicut_publish_desktop_context();
                let was_playing = qicut_editor::qicut_playback_active();
                let changed = qicut_editor::qicut_playback_tick();
                qicut_color_scopes_view::qicut_request_color_scopes(hwnd);
                let is_playing = qicut_editor::qicut_playback_active();
                if was_playing != is_playing {
                    qicut_sync_playback_button(hwnd);
                }
                if changed || external_project_changed {
                    InvalidateRect(hwnd, null(), 0);
                }
                if external_project_changed {
                    qicut_sync_review_button(hwnd);
                    qicut_sync_canvas_button(hwnd);
                    qicut_layout_track_state_controls(hwnd);
                    qicut_layout_sequence_controls(hwnd);
                    qicut_layout_sequence_settings_controls(hwnd);
                    qicut_layout_caption_controls(hwnd);
                    qicut_layout_review_controls(hwnd);
                    qicut_layout_canvas_controls(hwnd);
                    qicut_sync_caption_controls(hwnd);
                    if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed) {
                        qicut_sync_caption_style_controls(hwnd);
                    }
                    qicut_sync_review_controls(hwnd);
                    qicut_sync_sequence_settings_controls(hwnd);
                    qicut_sync_keyframe_controls(hwnd);
                    qicut_layout_keyframe_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_layout_text_animation_controls(hwnd);
                }
                0
            }
            WM_COMMAND => {
                let notification = (wparam >> 16) as u16;
                let command = (wparam & 0xffff) as u16;
                if command == QICUT_CONTROL_MEDIA_SEARCH && notification == EN_CHANGE as u16 {
                    if let Ok(search) = qicut_read_control_text(hwnd, command) {
                        qicut_editor::qicut_update_media_search(search);
                    }
                    qicut_layout_media_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_KEYFRAME_PROPERTY
                    && notification == CBN_SELCHANGE as u16
                {
                    QICUT_KEYFRAME_CURVE_MODE.store(false, Ordering::Relaxed);
                    qicut_sync_keyframe_controls(hwnd);
                    qicut_layout_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_KEYFRAME_EASING && notification == CBN_SELCHANGE as u16
                {
                    QICUT_KEYFRAME_CURVE_MODE.store(false, Ordering::Relaxed);
                    qicut_layout_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_TEXT_ANIMATION_LAYER
                    && notification == CBN_SELCHANGE as u16
                {
                    let combo = GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER));
                    let index = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                    if index >= 0
                        && let Err(error) =
                            qicut_editor::qicut_select_composition_text_layer(index as usize)
                    {
                        qicut_set_status(format!("Could not select text layer: {error}"));
                    }
                    qicut_sync_text_animation_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_SEQUENCE_SELECT && notification == CBN_SELCHANGE as u16
                {
                    let combo = GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SELECT));
                    let index = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                    if index >= 0
                        && let Err(error) = qicut_editor::qicut_switch_sequence(index as usize)
                    {
                        qicut_set_status(format!("Could not switch sequence: {error}"));
                    }
                    qicut_layout_sequence_controls(hwnd);
                    qicut_layout_preview_controls(hwnd);
                    qicut_layout_sequence_settings_controls(hwnd);
                    qicut_layout_track_state_controls(hwnd);
                    qicut_layout_caption_controls(hwnd);
                    qicut_layout_review_controls(hwnd);
                    qicut_layout_keyframe_controls(hwnd);
                    qicut_layout_text_animation_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_sync_review_controls(hwnd);
                    qicut_sync_playback_button(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_CANVAS_BOARD && notification == CBN_SELCHANGE as u16 {
                    let combo = GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CANVAS_BOARD));
                    let index = SendMessageW(combo, CB_GETCURSEL, 0, 0);
                    if index >= 0
                        && let Err(error) = qicut_editor::qicut_switch_canvas_board(index as usize)
                    {
                        qicut_set_status(format!("Could not switch Canvas board: {error}"));
                    }
                    qicut_sync_review_controls(hwnd);
                    qicut_layout_canvas_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if notification != 0 {
                    return 0;
                }
                qicut_handle_command(hwnd, command);
                qicut_layout_media_controls(hwnd);
                qicut_layout_sequence_controls(hwnd);
                qicut_layout_preview_controls(hwnd);
                qicut_layout_sequence_settings_controls(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_layout_review_controls(hwnd);
                qicut_layout_canvas_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_layout_text_animation_controls(hwnd);
                qicut_sync_playback_button(hwnd);
                qicut_sync_review_button(hwnd);
                qicut_sync_canvas_button(hwnd);
                if command == QICUT_BUTTON_SEQUENCE_SETTINGS {
                    qicut_sync_sequence_settings_controls(hwnd);
                    SetFocus(GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_NAME)));
                } else {
                    SetFocus(hwnd);
                }
                0
            }
            WM_LBUTTONDOWN => {
                SetFocus(hwnd);
                if qicut_handle_media_click(hwnd, lparam) {
                    qicut_layout_media_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_canvas_click(hwnd, lparam) {
                    qicut_layout_canvas_controls(hwnd);
                    qicut_layout_review_controls(hwnd);
                    qicut_sync_review_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_begin_review_region_drag(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_review_click(hwnd, lparam) {
                    qicut_layout_review_controls(hwnd);
                    qicut_sync_review_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_inspector_click(hwnd, lparam) {
                    qicut_sync_playback_button(hwnd);
                    qicut_sync_keyframe_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    return 0;
                }
                let caption_style_track_before =
                    qicut_editor::qicut_selected_caption_styles().map(|(track_id, _, _)| track_id);
                if qicut_handle_timeline_click(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                qicut_sync_playback_button(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                    && caption_style_track_before
                        != qicut_editor::qicut_selected_caption_styles()
                            .map(|(track_id, _, _)| track_id)
                {
                    qicut_sync_caption_style_controls(hwnd);
                }
                qicut_layout_review_controls(hwnd);
                qicut_sync_review_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_sync_keyframe_controls(hwnd);
                qicut_layout_text_animation_controls(hwnd);
                qicut_sync_text_animation_controls(hwnd);
                0
            }
            WM_MOUSEMOVE => {
                if qicut_editor::qicut_curve_graph_drag_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    let left = (client.right - 280).max(390);
                    qicut_editor::qicut_update_curve_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        qicut_editor::qicut_curve_graph_plot_rect(left, client.right),
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_drag_active() {
                    qicut_editor::qicut_update_canvas_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_review_region_drag_active() {
                    if let Some(image_rect) = qicut_review_image_rect(hwnd) {
                        qicut_editor::qicut_update_review_region_drag(
                            image_rect,
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        );
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let interaction = qicut_editor::qicut_lock_state().and_then(|state| {
                    if state.timeline_drag.is_some() {
                        Some(3)
                    } else if state.timeline_marquee.is_some() {
                        Some(2)
                    } else if state.timeline_range_drag.is_some() {
                        Some(1)
                    } else if state.timeline_scrub.is_some() {
                        Some(0)
                    } else {
                        None
                    }
                });
                if let Some(interaction) = interaction {
                    match interaction {
                        3 => qicut_editor::qicut_update_clip_drag((lparam as i16) as i32),
                        2 => qicut_timeline_selection::qicut_update_timeline_marquee(
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        ),
                        1 => qicut_editor::qicut_update_timeline_range_drag((lparam as i16) as i32),
                        _ => qicut_editor::qicut_update_timeline_scrub((lparam as i16) as i32),
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                if qicut_handle_canvas_wheel(hwnd, message, wparam, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_inspector_wheel(hwnd, message, wparam, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_review_wheel(hwnd, message, wparam, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_media_wheel(hwnd, message, wparam, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_timeline_wheel(hwnd, message, wparam, lparam) {
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_CAPTURECHANGED => {
                if qicut_editor::qicut_curve_graph_drag_active() {
                    qicut_editor::qicut_cancel_curve_graph_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_timeline_selection::qicut_timeline_marquee_active() {
                    qicut_timeline_selection::qicut_cancel_timeline_marquee();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_range_drag_active() {
                    qicut_editor::qicut_cancel_timeline_range_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_LBUTTONUP => {
                if qicut_editor::qicut_curve_graph_drag_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    let left = (client.right - 280).max(390);
                    qicut_editor::qicut_update_curve_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        qicut_editor::qicut_curve_graph_plot_rect(left, client.right),
                    );
                    if let Err(error) = qicut_editor::qicut_finish_curve_graph_drag() {
                        qicut_set_status(format!("Curve edit failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_drag_active() {
                    ReleaseCapture();
                    qicut_editor::qicut_update_canvas_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    if let Err(error) = qicut_editor::qicut_finish_canvas_drag() {
                        qicut_set_status(format!("Canvas node move failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_review_region_drag_active() {
                    ReleaseCapture();
                    if let Some(image_rect) = qicut_review_image_rect(hwnd) {
                        qicut_editor::qicut_update_review_region_drag(
                            image_rect,
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        );
                    }
                    match qicut_editor::qicut_finish_review_region_drag() {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!("Marked region; preview failed: {error}"));
                            }
                        }
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Region selection failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_range_drag_active() {
                    qicut_editor::qicut_finish_timeline_range_drag((lparam as i16) as i32);
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_timeline_selection::qicut_timeline_marquee_active() {
                    qicut_timeline_selection::qicut_finish_timeline_marquee(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    ReleaseCapture();
                    qicut_sync_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let interaction = qicut_editor::qicut_lock_state().and_then(|state| {
                    if state.timeline_drag.is_some() {
                        Some(true)
                    } else if state.timeline_scrub.is_some() {
                        Some(false)
                    } else {
                        None
                    }
                });
                if let Some(is_clip_drag) = interaction {
                    ReleaseCapture();
                    if is_clip_drag {
                        if let Err(error) =
                            qicut_editor::qicut_finish_clip_drag((lparam as i16) as i32)
                        {
                            qicut_set_status(format!("Move failed: {error}"));
                        }
                    } else {
                        qicut_editor::qicut_finish_timeline_scrub();
                    }
                    qicut_sync_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                qicut_sync_playback_button(hwnd);
                0
            }
            WM_RBUTTONDOWN => {
                if qicut_handle_curve_graph_context_click(hwnd, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_KEYDOWN => {
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_curve_graph_drag_active()
                {
                    qicut_editor::qicut_cancel_curve_graph_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_timeline_selection::qicut_timeline_marquee_active()
                {
                    qicut_timeline_selection::qicut_cancel_timeline_marquee();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_range_drag_active()
                {
                    qicut_editor::qicut_cancel_timeline_range_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && let Some(sequence_id) = qicut_editor::qicut_lock_state()
                        .and_then(|state| state.selected_sequence_id.clone())
                    && qicut_editor::qicut_marked_timeline_range().is_some()
                {
                    qicut_editor::qicut_clear_marked_timeline_range(&sequence_id);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_SPACE) {
                    match qicut_editor::qicut_toggle_playback() {
                        Ok(_) => qicut_sync_playback_button(hwnd),
                        Err(error) => qicut_set_status(format!("Playback failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                qicut_handle_key(wparam as u32);
                qicut_sync_playback_button(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed) {
                    qicut_sync_caption_style_controls(hwnd);
                }
                qicut_layout_review_controls(hwnd);
                qicut_sync_review_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_sync_keyframe_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_PAINT => {
                qicut_editor::qicut_request_media_thumbnails(hwnd);
                qicut_paint_window(hwnd);
                0
            }
            QICUT_WM_REFRESH => {
                qicut_layout_media_controls(hwnd);
                qicut_layout_sequence_controls(hwnd);
                qicut_layout_preview_controls(hwnd);
                qicut_layout_sequence_settings_controls(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_layout_review_controls(hwnd);
                qicut_layout_canvas_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_DESTROY => {
                qicut_editor::qicut_stop_playback();
                KillTimer(hwnd, QICUT_PLAYBACK_TIMER);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

unsafe fn qicut_create_sequence_controls(hwnd: HWND) {
    let combo_class = qicut_wide("COMBOBOX");
    unsafe {
        CreateWindowExW(
            0,
            combo_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_SEQUENCE_SELECT as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let button_class = qicut_wide("BUTTON");
    let label = qicut_wide("+ Sequence");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_ADD_SEQUENCE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let label = qicut_wide("Delete Sequence");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_DELETE_SEQUENCE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let label = qicut_wide("Settings");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_SEQUENCE_SETTINGS as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let label = qicut_wide("Snap: On");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_TOGGLE_SNAP as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
}

unsafe fn qicut_create_preview_controls(hwnd: HWND) {
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CONTROL_PREVIEW_PREV_FRAME, "Prev frame"),
        (QICUT_CONTROL_PREVIEW_NEXT_FRAME, "Next frame"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_sequence_settings_controls(hwnd: HWND) {
    let edit_class = qicut_wide("EDIT");
    for id in [
        QICUT_CONTROL_SEQUENCE_NAME,
        QICUT_CONTROL_SEQUENCE_WIDTH,
        QICUT_CONTROL_SEQUENCE_HEIGHT,
        QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR,
        QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR,
        QICUT_CONTROL_SEQUENCE_AUDIO_RATE,
    ] {
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                qicut_wide("").as_ptr(),
                WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE, "Save Settings"),
        (QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL, "Cancel"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_toolbar(hwnd: HWND) {
    let buttons = [
        (QICUT_BUTTON_NEW, "New"),
        (QICUT_BUTTON_OPEN, "Open"),
        (QICUT_BUTTON_IMPORT, "Add Media"),
        (QICUT_BUTTON_LIBRARY, "CC0 SFX"),
        (QICUT_BUTTON_PREVIEW, "Preview Frame"),
        (QICUT_BUTTON_EXPORT, "Export…"),
        (QICUT_BUTTON_SPLIT, "Split"),
        (QICUT_BUTTON_DELETE, "Delete"),
        (QICUT_BUTTON_ADD_VIDEO_TRACK, "+ Video"),
        (QICUT_BUTTON_ADD_AUDIO_TRACK, "+ Audio"),
        (QICUT_BUTTON_ADD_OVERLAY_TRACK, "+ Overlay"),
        (QICUT_BUTTON_DELETE_TRACK, "Track -"),
        (QICUT_BUTTON_MOVE_TRACK_UP, "Track ↑"),
        (QICUT_BUTTON_MOVE_TRACK_DOWN, "Track ↓"),
        (QICUT_BUTTON_ADD_CAPTIONS_TRACK, "+ Captions"),
        (QICUT_BUTTON_PLAY_PAUSE, "Play"),
        (QICUT_BUTTON_REVIEW, "Review"),
        (QICUT_BUTTON_CANVAS, "Canvas"),
    ];
    for (id, label) in buttons {
        let button_class = qicut_wide("BUTTON");
        let button_label = qicut_wide(label);
        // CreateWindowExW copies the class and label during this call.
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                button_label.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                8,
                8,
                96,
                30,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    unsafe { qicut_layout_toolbar(hwnd) };
}

unsafe fn qicut_create_caption_controls(hwnd: HWND) {
    let text_class = qicut_wide("EDIT");
    let text = qicut_wide("");
    // Child controls stay hidden until the inspector is showing the matching selection.
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            text_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD
                | WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CAPTION_TEXT as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let styles_text = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            text_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD
                | WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CAPTION_STYLES_TEXT as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    if !styles_text.is_null() {
        unsafe {
            SendMessageW(
                styles_text,
                QICUT_EM_SETLIMITTEXT,
                QICUT_CAPTION_STYLES_TEXT_LIMIT,
                0,
            );
        }
    }
    for id in [
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_ITALIC,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
    ] {
        let class = qicut_wide("EDIT");
        let value = qicut_wide("");
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                class.as_ptr(),
                value.as_ptr(),
                WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    for (id, label) in [
        (QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL, "Font family"),
        (QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL, "Font size px"),
        (QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL, "Text color"),
        (QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL, "Background"),
        (QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL, "Weight"),
        (QICUT_CONTROL_CAPTION_VISUAL_ITALIC_LABEL, "Italic"),
        (QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL, "Underline"),
        (QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL, "Strike"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL,
            "Outline px",
        ),
        (
            QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL,
            "Outline color",
        ),
    ] {
        let class = qicut_wide("STATIC");
        let caption = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    for id in [QICUT_CONTROL_CAPTION_START, QICUT_CONTROL_CAPTION_END] {
        let class = qicut_wide("EDIT");
        let value = qicut_wide("");
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                class.as_ptr(),
                value.as_ptr(),
                WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    for (id, label) in [
        (QICUT_CONTROL_CAPTION_SAVE, "Save Cue"),
        (QICUT_CONTROL_CAPTION_NEW, "New Cue"),
        (QICUT_CONTROL_CAPTION_STYLES_TOGGLE, "Edit CSS"),
        (QICUT_CONTROL_CAPTION_STYLES_APPLY, "Apply CSS"),
        (QICUT_CONTROL_CAPTION_VISUAL_APPLY, "Apply Visual"),
    ] {
        let class = qicut_wide("BUTTON");
        let caption = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_review_controls(hwnd: HWND) {
    let edit_class = qicut_wide("EDIT");
    for id in [
        QICUT_CONTROL_REVIEW_BODY,
        QICUT_CONTROL_REVIEW_REPLY_BODY,
        QICUT_CONTROL_REVIEW_START,
        QICUT_CONTROL_REVIEW_END,
    ] {
        let style = if id == QICUT_CONTROL_REVIEW_BODY || id == QICUT_CONTROL_REVIEW_REPLY_BODY {
            WS_CHILD
                | WS_BORDER
                | WS_TABSTOP
                | WS_VSCROLL
                | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32
        } else {
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32
        };
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                qicut_wide("").as_ptr(),
                style,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CONTROL_REVIEW_NEW, "New Note"),
        (QICUT_CONTROL_REVIEW_SAVE, "Save Note"),
        (QICUT_CONTROL_REVIEW_RESOLVE, "Resolve"),
        (QICUT_CONTROL_REVIEW_DELETE, "Delete"),
        (QICUT_CONTROL_REVIEW_REPLY_ADD, "Add Reply"),
        (QICUT_CONTROL_REVIEW_REPLY_DELETE, "Delete Reply"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_canvas_controls(hwnd: HWND) {
    let combo_class = qicut_wide("COMBOBOX");
    unsafe {
        CreateWindowExW(
            0,
            combo_class.as_ptr(),
            qicut_wide("").as_ptr(),
            WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CANVAS_BOARD as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CONTROL_CANVAS_NEW_BOARD, "+ Board"),
        (QICUT_CONTROL_CANVAS_DELETE_BOARD, "Delete Board"),
        (QICUT_CONTROL_CANVAS_NEW_NOTE, "+ Note"),
        (QICUT_CONTROL_CANVAS_NEW_CUT, "+ Cut"),
        (QICUT_CONTROL_CANVAS_NEW_GENERATION, "+ Generate"),
        (QICUT_CONTROL_CANVAS_GROUP, "Group"),
        (QICUT_CONTROL_CANVAS_LINK, "Connect"),
        (QICUT_CONTROL_CANVAS_TO_TIMELINE, "To Timeline"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_keyframe_controls(hwnd: HWND) {
    let combo_class = qicut_wide("COMBOBOX");
    let combo_text = qicut_wide("");
    let combo = unsafe {
        CreateWindowExW(
            0,
            combo_class.as_ptr(),
            combo_text.as_ptr(),
            WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_KEYFRAME_PROPERTY as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    let properties = [
        "Position (px, x,y)",
        "Scale (x,y)",
        "Anchor offset (px, x,y)",
        "Rotation (degrees)",
        "Opacity (0–1)",
        "Brightness filter (×)",
        "Contrast filter (×)",
        "Saturation filter (×)",
        "Hue filter (degrees)",
        "Grayscale filter (0–1)",
        "Invert filter (0–1)",
        "Glow filter (px, 0–64)",
        "Blur filter (px, 0–64)",
        "Mask position (%, x,y)",
        "Mask size (%, x,y)",
        "Mask rotation (degrees)",
        "Mask feather (percent)",
        "Mask corner radius (percent)",
    ];
    for label in properties {
        let value = qicut_wide(label);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM);
        }
    }
    unsafe { SendMessageW(combo, CB_SETCURSEL, 0, 0) };

    let easing_combo = unsafe {
        CreateWindowExW(
            0,
            combo_class.as_ptr(),
            combo_text.as_ptr(),
            WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_KEYFRAME_EASING as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    for label in ["Linear", "Hold", "Ease in / out"] {
        let value = qicut_wide(label);
        unsafe { SendMessageW(easing_combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    unsafe { SendMessageW(easing_combo, CB_SETCURSEL, 0, 0) };

    let edit_class = qicut_wide("EDIT");
    let empty = qicut_wide("");
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_KEYFRAME_VALUE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_STATIC_TRANSFORM_VALUE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    for (id, label) in [
        (QICUT_CONTROL_KEYFRAME_SET, "Set"),
        (QICUT_CONTROL_KEYFRAME_REMOVE, "Remove"),
        (QICUT_CONTROL_STATIC_TRANSFORM_APPLY, "Apply"),
        (QICUT_CONTROL_KEYFRAME_CURVE_MODE, "Edit Bezier curve"),
    ] {
        let class = qicut_wide("BUTTON");
        let caption = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_text_animation_controls(hwnd: HWND) {
    let combo_class = qicut_wide("COMBOBOX");
    let empty = qicut_wide("");
    for (id, options) in [
        (QICUT_CONTROL_TEXT_ANIMATION_LAYER, &[][..]),
        (
            QICUT_CONTROL_TEXT_ANIMATION_PRESET,
            &["Fade", "Rise", "Pop", "Blur", "Typewriter", "Drop"][..],
        ),
        (
            QICUT_CONTROL_TEXT_ANIMATION_SPLIT,
            &["Character", "Word", "Line"][..],
        ),
        (
            QICUT_CONTROL_TEXT_ANIMATION_ORDER,
            &["Forward", "Reverse", "Center", "Random"][..],
        ),
        (QICUT_CONTROL_TEXT_ANIMATION_DIRECTION, &["In", "Out"][..]),
    ] {
        let control = unsafe {
            CreateWindowExW(
                0,
                combo_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            )
        };
        for option in options {
            let value = qicut_wide(option);
            unsafe { SendMessageW(control, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
        }
        if !options.is_empty() {
            unsafe { SendMessageW(control, CB_SETCURSEL, 0, 0) };
        }
    }

    let edit_class = qicut_wide("EDIT");
    for id in [
        QICUT_CONTROL_TEXT_ANIMATION_START,
        QICUT_CONTROL_TEXT_ANIMATION_STAGGER,
        QICUT_CONTROL_TEXT_ANIMATION_DURATION,
    ] {
        unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    let button_class = qicut_wide("BUTTON");
    for (id, label) in [
        (QICUT_CONTROL_TEXT_ANIMATION_APPLY, "Apply text animation"),
        (QICUT_CONTROL_TEXT_ANIMATION_CLEAR, "Clear text animation"),
    ] {
        let caption = qicut_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                hwnd,
                id as usize as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
}

unsafe fn qicut_create_media_controls(hwnd: HWND) {
    let edit_class = qicut_wide("EDIT");
    let empty = qicut_wide("");
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            edit_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_SEARCH as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let button_class = qicut_wide("BUTTON");
    let label = qicut_wide("Place at Playhead");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_PLACE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let relink_label = qicut_wide("Relink Selected Asset");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            relink_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_RELINK as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
}

unsafe fn qicut_create_track_state_controls(hwnd: HWND) {
    let button_class = qicut_wide("BUTTON");
    for row in 0..4_u16 {
        for column in 0..4_u16 {
            let id = QICUT_TRACK_CONTROL_BASE + row * 4 + column;
            let label = qicut_wide("—");
            unsafe {
                CreateWindowExW(
                    0,
                    button_class.as_ptr(),
                    label.as_ptr(),
                    WS_CHILD | WS_TABSTOP,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    id as usize as *mut _,
                    GetModuleHandleW(null()),
                    null(),
                );
            }
        }
    }
}

unsafe fn qicut_layout_track_state_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_states = qicut_editor::qicut_lock_state().and_then(|state| {
        if state.canvas_panel_open {
            return None;
        }
        let project = state.project.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
        Some(
            sequence
                .tracks
                .iter()
                .skip(state.timeline_track_scroll)
                .take(4)
                .map(|track| {
                    (
                        track.enabled,
                        track.muted,
                        track.locked,
                        state.playback_solo_track_ids.contains(&track.id),
                        track.kind != QiCutTrackKind::Captions,
                    )
                })
                .collect::<Vec<_>>(),
        )
    });
    let lefts = [222, 260, 298, 336];
    for row in 0..4_usize {
        let track_state = track_states.as_ref().and_then(|tracks| tracks.get(row));
        for (column, left) in lefts.into_iter().enumerate() {
            let id = QICUT_TRACK_CONTROL_BASE + row as u16 * 4 + column as u16;
            let button = unsafe { GetDlgItem(hwnd, i32::from(id)) };
            let top = timeline_top + 59 + row as i32 * 40;
            let label = match (column, track_state) {
                (0, Some((true, _, _, _, _))) => Some("On"),
                (0, Some((false, _, _, _, _))) => Some("Off"),
                (1, Some((_, true, _, _, _))) => Some("Mute"),
                (1, Some((_, false, _, _, _))) => Some("Live"),
                (2, Some((_, _, true, _, _))) => Some("Lock"),
                (2, Some((_, _, false, _, _))) => Some("Free"),
                (3, Some((_, _, _, true, true))) => Some("Solo"),
                (3, Some((_, _, _, false, true))) => Some("S"),
                _ => None,
            };
            unsafe {
                MoveWindow(button, left, top, 34, 24, 1);
                if let Some(label) = label {
                    SetWindowTextW(button, qicut_wide(label).as_ptr());
                    ShowWindow(button, SW_SHOW);
                } else {
                    ShowWindow(button, SW_HIDE);
                }
            }
        }
    }
}

unsafe fn qicut_layout_media_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let canvas_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    let panel_bottom = if canvas_open {
        client.bottom
    } else {
        timeline_top
    };
    let controls_width = (client.right.min(QICUT_MEDIA_PANEL_WIDTH) - 16).max(1);
    let (has_project, has_selected_asset) = qicut_editor::qicut_lock_state()
        .map_or((false, false), |state| {
            (state.project.is_some(), state.selected_asset_id.is_some())
        });
    let search = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)) };
    let place = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_PLACE)) };
    let relink = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_RELINK)) };
    unsafe {
        MoveWindow(search, 8, 146, controls_width, 24, 1);
        MoveWindow(place, 8, panel_bottom - 68, controls_width, 26, 1);
        MoveWindow(relink, 8, panel_bottom - 36, controls_width, 26, 1);
        ShowWindow(
            search,
            if has_project && panel_bottom > QICUT_MEDIA_LIST_TOP + 70 {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            place,
            if has_project
                && has_selected_asset
                && !canvas_open
                && timeline_top > QICUT_MEDIA_LIST_TOP + 70
            {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            relink,
            if has_project
                && has_selected_asset
                && !canvas_open
                && panel_bottom > QICUT_MEDIA_LIST_TOP + 70
            {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }
}

unsafe fn qicut_layout_sequence_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SELECT)) };
    let add = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_ADD_SEQUENCE)) };
    let delete = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_DELETE_SEQUENCE)) };
    let settings = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_SEQUENCE_SETTINGS)) };
    let snap = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_SNAP)) };
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
        unsafe {
            for control in [combo, add, delete, settings, snap] {
                ShowWindow(control, SW_HIDE);
            }
        }
        return;
    }
    let sequence_data = qicut_editor::qicut_lock_state().and_then(|state| {
        let project = state.project.as_ref()?;
        let selected_index = project
            .sequences
            .iter()
            .position(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            .unwrap_or(0);
        Some((
            project
                .sequences
                .iter()
                .map(|sequence| sequence.name.clone())
                .collect::<Vec<_>>(),
            selected_index,
            project.sequences.len() > 1,
            state.timeline_snap_enabled,
        ))
    });
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        if let Some((labels, selected_index, can_delete, snap_enabled)) = sequence_data {
            for label in labels {
                let wide = qicut_wide(&label);
                SendMessageW(combo, CB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
            }
            SendMessageW(combo, CB_SETCURSEL, selected_index, 0);
            MoveWindow(combo, 126, timeline_top + 5, 204, 25, 1);
            MoveWindow(add, 338, timeline_top + 5, 92, 26, 1);
            MoveWindow(delete, 434, timeline_top + 5, 94, 26, 1);
            MoveWindow(settings, 534, timeline_top + 5, 82, 26, 1);
            MoveWindow(snap, 18, timeline_top + 29, 88, 24, 1);
            SetWindowTextW(
                snap,
                qicut_wide(if snap_enabled {
                    "Snap: On"
                } else {
                    "Snap: Off"
                })
                .as_ptr(),
            );
            ShowWindow(combo, SW_SHOW);
            ShowWindow(add, SW_SHOW);
            ShowWindow(delete, if can_delete { SW_SHOW } else { SW_HIDE });
            ShowWindow(settings, SW_SHOW);
            ShowWindow(snap, SW_SHOW);
        } else {
            ShowWindow(combo, SW_HIDE);
            ShowWindow(add, SW_HIDE);
            ShowWindow(delete, SW_HIDE);
            ShowWindow(settings, SW_HIDE);
            ShowWindow(snap, SW_HIDE);
        }
    }
}

unsafe fn qicut_layout_sequence_settings_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let left = (client.right - 280).max(390);
    let available_width = (client.right - left - 32).max(1);
    let settings_open = qicut_editor::qicut_lock_state().is_some_and(|state| {
        state.sequence_settings_open
            && !state.canvas_panel_open
            && state.project.as_ref().is_some_and(|project| {
                project
                    .sequences
                    .iter()
                    .any(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            })
    });
    let settings = settings_open && timeline_top >= 440 && available_width >= 180;
    let name = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_NAME)) };
    let width = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_WIDTH)) };
    let height = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_HEIGHT)) };
    let fps_numerator =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR)) };
    let fps_denominator =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR)) };
    let audio_rate = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_AUDIO_RATE)) };
    let save = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE)) };
    let cancel = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL)) };
    let field_width = ((available_width - 24) / 2).max(1);
    let visible = if settings { SW_SHOW } else { SW_HIDE };
    unsafe {
        MoveWindow(name, left + 16, 146, available_width, 24, 1);
        MoveWindow(width, left + 16, 198, field_width, 24, 1);
        MoveWindow(height, left + 24 + field_width, 198, field_width, 24, 1);
        MoveWindow(fps_numerator, left + 16, 250, field_width, 24, 1);
        MoveWindow(
            fps_denominator,
            left + 24 + field_width,
            250,
            field_width,
            24,
            1,
        );
        MoveWindow(audio_rate, left + 16, 302, available_width, 24, 1);
        MoveWindow(save, left + 16, 346, 124, 28, 1);
        MoveWindow(cancel, left + 148, 346, 90, 28, 1);
        for control in [
            name,
            width,
            height,
            fps_numerator,
            fps_denominator,
            audio_rate,
            save,
            cancel,
        ] {
            ShowWindow(control, visible);
        }
    }
}

unsafe fn qicut_layout_caption_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let style_editor_requested = QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
    let panel_width = if style_editor_requested { 420 } else { 280 };
    let left = (client.right - panel_width).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let controls_fit = timeline_top >= 350 && available_width >= 180;
    let selected = qicut_editor::qicut_lock_state().map(|state| {
        (
            state.project.is_some(),
            state.selected_clip_id.is_some(),
            state.selected_caption_id.is_some(),
            state.sequence_settings_open,
            state.review_panel_open,
            state.canvas_panel_open,
        )
    });
    let (
        has_project,
        has_clip,
        has_caption,
        sequence_settings_open,
        review_panel_open,
        canvas_open,
    ) = selected.unwrap_or_default();
    let panel_visible = controls_fit
        && has_project
        && !sequence_settings_open
        && !review_panel_open
        && !canvas_open;
    let has_caption_track = qicut_editor::qicut_selected_caption_styles().is_some();
    let style_editor_open =
        QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed) && has_caption_track;
    if !has_caption_track {
        QICUT_CAPTION_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
    }
    let show_caption = panel_visible && has_caption && !style_editor_open;
    let show_new = panel_visible && !has_clip && !has_caption && !style_editor_open;
    let show_styles_toggle = panel_visible && has_caption_track;
    let show_styles_editor = show_styles_toggle && style_editor_open;
    let show_visual_style_controls =
        show_styles_editor && timeline_top >= 500 && available_width >= 330;
    let text = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_TEXT)) };
    let styles_text = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TEXT)) };
    let start = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_START)) };
    let end = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_END)) };
    let save = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_SAVE)) };
    let new_cue = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_NEW)) };
    let styles_toggle = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TOGGLE)) };
    let styles_apply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_APPLY)) };
    let visual_fields = [
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_ITALIC,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
    ]
    .map(|id| unsafe { GetDlgItem(hwnd, i32::from(id)) });
    let visual_labels = [
        QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_ITALIC_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL,
    ]
    .map(|id| unsafe { GetDlgItem(hwnd, i32::from(id)) });
    let visual_apply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_APPLY)) };
    let field_width = ((available_width - 38) / 2).max(1);
    let styles_text_top = if show_visual_style_controls { 322 } else { 136 };
    let styles_height = if show_visual_style_controls {
        (timeline_top - 414).max(80)
    } else {
        (timeline_top - 250).max(100)
    };
    let styles_button_y = if style_editor_open {
        timeline_top - 74
    } else if has_caption {
        304
    } else {
        136
    };
    let styles_toggle_label = qicut_wide(if style_editor_open {
        "Close CSS"
    } else {
        "Edit CSS"
    });
    unsafe {
        MoveWindow(text, left + 16, 136, available_width, 94, 1);
        MoveWindow(
            styles_text,
            left + 16,
            styles_text_top,
            available_width,
            styles_height,
            1,
        );
        MoveWindow(start, left + 16, 264, field_width, 24, 1);
        MoveWindow(end, left + 22 + field_width, 264, field_width, 24, 1);
        MoveWindow(save, left + 16, 304, 108, 28, 1);
        MoveWindow(new_cue, left + 16, 136, 120, 28, 1);
        MoveWindow(styles_toggle, left + 132, styles_button_y, 108, 28, 1);
        MoveWindow(styles_apply, left + 16, timeline_top - 74, 108, 28, 1);
        MoveWindow(visual_apply, left + 16, 286, 108, 28, 1);
        for index in 0..visual_fields.len() {
            let row_y = 136 + (index / 2) as i32 * 30;
            let column = (index % 2) as i32;
            let cell_width = ((available_width - 8) / 2).max(1);
            let cell_left = left + 16 + column * (cell_width + 8);
            MoveWindow(visual_labels[index], cell_left, row_y + 4, 74, 22, 1);
            MoveWindow(
                visual_fields[index],
                cell_left + 76,
                row_y,
                (cell_width - 78).max(1),
                24,
                1,
            );
            ShowWindow(
                visual_labels[index],
                if show_visual_style_controls {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
            ShowWindow(
                visual_fields[index],
                if show_visual_style_controls {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
        SetWindowTextW(styles_toggle, styles_toggle_label.as_ptr());
        ShowWindow(text, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            styles_text,
            if show_styles_editor { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(start, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(end, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(save, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(new_cue, if show_new { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            styles_toggle,
            if show_styles_toggle { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(
            styles_apply,
            if show_styles_editor { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(
            visual_apply,
            if show_visual_style_controls {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }
}

unsafe fn qicut_layout_review_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let state_summary = qicut_editor::qicut_lock_state().map(|state| {
        let selected = state.selected_review_annotation_id.as_ref().and_then(|id| {
            state
                .project
                .as_ref()?
                .review_annotations
                .iter()
                .find(|annotation| &annotation.id == id)
        });
        let selected_canvas_node = state.selected_canvas_node_ids.first().and_then(|id| {
            state
                .project
                .as_ref()?
                .canvases
                .iter()
                .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())?
                .nodes
                .iter()
                .find(|node| &node.id == id)
        });
        (
            state.review_panel_open,
            state.canvas_panel_open,
            state.project.is_some(),
            selected.is_some(),
            selected.is_some_and(|annotation| {
                state
                    .selected_review_reply_id
                    .as_ref()
                    .is_some_and(|reply_id| {
                        annotation.replies.iter().any(|reply| &reply.id == reply_id)
                    })
            }),
            selected.is_some_and(|annotation| annotation.resolved),
            selected_canvas_node.is_some(),
            selected_canvas_node.is_some_and(|node| {
                matches!(
                    &node.kind,
                    qicut_project::QiCutCanvasNodeKind::Note { .. }
                        | qicut_project::QiCutCanvasNodeKind::Generation { .. }
                )
            }),
            selected_canvas_node.is_some_and(|node| {
                matches!(
                    &node.kind,
                    qicut_project::QiCutCanvasNodeKind::Generation { .. }
                )
            }),
        )
    });
    let (
        panel_open,
        canvas_open,
        has_project,
        has_annotation,
        has_reply,
        resolved,
        has_canvas_node,
        has_canvas_editor,
        has_canvas_generation,
    ) = state_summary.unwrap_or_default();
    let controls_fit =
        (timeline_top >= 480 || (canvas_open && client.bottom >= 480)) && available_width >= 180;
    let show_panel = (panel_open || canvas_open) && controls_fit;
    let show_content_editor = show_panel
        && if canvas_open {
            has_canvas_editor
        } else {
            has_annotation
        };
    let show_reply_editor = show_panel && !canvas_open && has_annotation && timeline_top >= 624;
    let body = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_BODY)) };
    let reply_body = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_REPLY_BODY)) };
    let add_reply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_REPLY_ADD)) };
    let delete_reply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_REPLY_DELETE)) };
    let start = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_START)) };
    let end = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_END)) };
    let new_note = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_NEW)) };
    let save = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_SAVE)) };
    let resolve = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_RESOLVE)) };
    let delete = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_DELETE)) };
    let field_width = ((available_width - 38) / 2).max(1);
    let button_width = ((available_width - 24) / 2).max(1);
    let visible = if show_content_editor {
        SW_SHOW
    } else {
        SW_HIDE
    };
    unsafe {
        if canvas_open {
            MoveWindow(body, left + 16, 146, available_width, 132, 1);
            MoveWindow(start, left + 16, 302, available_width, 24, 1);
            MoveWindow(end, left + 16, 0, 0, 0, 1);
            MoveWindow(new_note, left + 16, 342, button_width, 28, 1);
            MoveWindow(save, left + 24 + button_width, 342, button_width, 28, 1);
            MoveWindow(resolve, left + 16, 378, button_width, 28, 1);
            MoveWindow(delete, left + 24 + button_width, 378, button_width, 28, 1);
            MoveWindow(reply_body, left + 16, 0, 0, 0, 1);
            MoveWindow(add_reply, left + 16, 0, 0, 0, 1);
            MoveWindow(delete_reply, left + 16, 0, 0, 0, 1);
        } else {
            MoveWindow(body, left + 16, 280, available_width, 68, 1);
            MoveWindow(start, left + 16, 374, field_width, 24, 1);
            MoveWindow(end, left + 22 + field_width, 374, field_width, 24, 1);
            MoveWindow(new_note, left + 16, 406, button_width, 28, 1);
            MoveWindow(save, left + 24 + button_width, 406, button_width, 28, 1);
            MoveWindow(resolve, left + 16, 440, button_width, 28, 1);
            MoveWindow(delete, left + 24 + button_width, 440, button_width, 28, 1);
            MoveWindow(reply_body, left + 16, 544, available_width, 48, 1);
            MoveWindow(add_reply, left + 16, 596, button_width, 26, 1);
            MoveWindow(
                delete_reply,
                left + 24 + button_width,
                596,
                button_width,
                26,
                1,
            );
        }
        ShowWindow(body, visible);
        ShowWindow(start, visible);
        ShowWindow(
            end,
            if !canvas_open && show_content_editor {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            new_note,
            if show_panel && has_project {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            save,
            if show_content_editor {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            resolve,
            if !canvas_open && show_content_editor {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            delete,
            if (canvas_open && show_panel && has_canvas_node)
                || (!canvas_open && show_content_editor)
            {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            reply_body,
            if show_reply_editor { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(add_reply, if show_reply_editor { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            delete_reply,
            if show_reply_editor && has_reply {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        SetWindowTextW(new_note, qicut_wide("New Note").as_ptr());
        SetWindowTextW(
            save,
            qicut_wide(if canvas_open && has_canvas_generation {
                "Save Brief"
            } else {
                "Save Note"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            delete,
            qicut_wide(if canvas_open { "Delete Node" } else { "Delete" }).as_ptr(),
        );
        SetWindowTextW(
            resolve,
            qicut_wide(if resolved { "Reopen" } else { "Resolve" }).as_ptr(),
        );
        SetWindowTextW(
            add_reply,
            qicut_wide(if has_reply { "Save Reply" } else { "Add Reply" }).as_ptr(),
        );
        SetWindowTextW(delete_reply, qicut_wide("Delete Reply").as_ptr());
    }
}

unsafe fn qicut_sync_review_controls(hwnd: HWND) {
    let selected = qicut_editor::qicut_lock_state().and_then(|state| {
        if state.canvas_panel_open {
            let canvas_node = state.selected_canvas_node_ids.first().and_then(|id| {
                state
                    .project
                    .as_ref()?
                    .canvases
                    .iter()
                    .find(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())?
                    .nodes
                    .iter()
                    .find(|node| &node.id == id)
            });
            return match canvas_node.map(|node| &node.kind) {
                Some(qicut_project::QiCutCanvasNodeKind::Note { title, text, .. }) => Some((
                    text.clone(),
                    title.clone().unwrap_or_default(),
                    String::new(),
                )),
                Some(qicut_project::QiCutCanvasNodeKind::Generation { task }) => Some((
                    task.prompt.clone(),
                    task.title.clone().unwrap_or_default(),
                    String::new(),
                )),
                _ => Some((String::new(), String::new(), String::new())),
            };
        }
        let annotation_id = state.selected_review_annotation_id.as_ref()?;
        state
            .project
            .as_ref()?
            .review_annotations
            .iter()
            .find(|annotation| &annotation.id == annotation_id)
            .map(|annotation| {
                (
                    annotation.body.clone(),
                    format!("{:.6}", annotation.start_us as f64 / 1_000_000.0),
                    annotation.end_us.map_or_else(String::new, |time| {
                        format!("{:.6}", time as f64 / 1_000_000.0)
                    }),
                )
            })
    });
    let Some((body, start, end)) = selected else {
        return;
    };
    for (id, value) in [
        (QICUT_CONTROL_REVIEW_BODY, body),
        (QICUT_CONTROL_REVIEW_START, start),
        (QICUT_CONTROL_REVIEW_END, end),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        unsafe { SetWindowTextW(control, qicut_wide(&value).as_ptr()) };
    }
    let reply_body = qicut_editor::qicut_selected_review_reply_body().unwrap_or_default();
    let reply_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_REPLY_BODY)) };
    unsafe { SetWindowTextW(reply_control, qicut_wide(&reply_body).as_ptr()) };
}

unsafe fn qicut_layout_keyframe_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let sequence_settings_open =
        qicut_editor::qicut_lock_state().is_some_and(|state| state.sequence_settings_open);
    let review_panel_open =
        qicut_editor::qicut_lock_state().is_some_and(|state| state.review_panel_open);
    let canvas_panel_open =
        qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    let show = timeline_top >= 612
        && !sequence_settings_open
        && !review_panel_open
        && !canvas_panel_open
        && qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
        })
        && qicut_editor::qicut_selected_clip_supports_visual_properties();
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_PROPERTY)) };
    let easing_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_EASING)) };
    let value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_VALUE)) };
    let set = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_SET)) };
    let remove = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_REMOVE)) };
    let curve_mode = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_CURVE_MODE)) };
    let static_value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_STATIC_TRANSFORM_VALUE)) };
    let apply_static = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_STATIC_TRANSFORM_APPLY)) };
    let curve_available = qicut_editor::qicut_selected_clip_keyframe_easing(unsafe {
        qicut_selected_keyframe_property(hwnd)
    }) == Some(qicut_project::QiCutEasing::Bezier)
        && unsafe { qicut_selected_keyframe_easing(hwnd) } == qicut_project::QiCutEasing::Bezier;
    if !curve_available {
        QICUT_KEYFRAME_CURVE_MODE.store(false, Ordering::Relaxed);
    }
    let curve_editing = curve_available && QICUT_KEYFRAME_CURVE_MODE.load(Ordering::Relaxed);
    let value_width = (available_width - 164).max(1);
    let set_left = left + 16 + value_width + 6;
    let remove_left = set_left + 72 + 6;
    let remove_width = (available_width - (remove_left - (left + 16))).max(1);
    let static_value_width = (available_width - 80).max(1);
    let static_apply_left = left + 16 + static_value_width + 6;
    unsafe {
        MoveWindow(combo, left + 16, 458, available_width, 25, 1);
        MoveWindow(easing_combo, left + 16, 488, available_width, 24, 1);
        MoveWindow(curve_mode, left + 16, 516, available_width, 22, 1);
        MoveWindow(value, left + 16, 542, value_width, 24, 1);
        MoveWindow(set, set_left, 542, 72, 24, 1);
        MoveWindow(remove, remove_left, 542, remove_width, 24, 1);
        MoveWindow(static_value, left + 16, 586, static_value_width, 24, 1);
        MoveWindow(apply_static, static_apply_left, 586, 74, 24, 1);
        ShowWindow(combo, if show { SW_SHOW } else { SW_HIDE });
        ShowWindow(easing_combo, if show { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            curve_mode,
            if show && curve_available {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(value, if show { SW_SHOW } else { SW_HIDE });
        ShowWindow(set, if show { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            remove,
            if show && !curve_editing {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(static_value, if show { SW_SHOW } else { SW_HIDE });
        ShowWindow(apply_static, if show { SW_SHOW } else { SW_HIDE });
    }
}

unsafe fn qicut_layout_text_animation_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let panel_available = timeline_top >= 634
        && !qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.sequence_settings_open || state.review_panel_open || state.canvas_panel_open
        })
        && qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::TextAnimation
        })
        && qicut_editor::qicut_selected_clip_supports_visual_properties();
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let preset_control =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_PRESET)) };
    let split_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_SPLIT)) };
    let order_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_ORDER)) };
    let direction_control =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_DIRECTION)) };
    let start_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_START)) };
    let stagger_control =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_STAGGER)) };
    let duration_control =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_DURATION)) };
    let apply_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_APPLY)) };
    let clear_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_CLEAR)) };
    let column_width = ((available_width - 12) / 3).max(1);
    let second_column = left + 16 + column_width + 6;
    let third_column = second_column + column_width + 6;
    let button_width = ((available_width - 6) / 2).max(1);
    let clear_left = left + 16 + button_width + 6;
    let has_text_layer = qicut_editor::qicut_selected_composition_has_text_layers();
    let show_controls = panel_available && has_text_layer;
    unsafe {
        MoveWindow(layer_control, left + 16, 458, available_width, 23, 1);
        MoveWindow(preset_control, left + 16, 495, available_width, 23, 1);
        MoveWindow(split_control, left + 16, 532, column_width, 23, 1);
        MoveWindow(order_control, second_column, 532, column_width, 23, 1);
        MoveWindow(direction_control, third_column, 532, column_width, 23, 1);
        MoveWindow(start_control, left + 16, 569, column_width, 23, 1);
        MoveWindow(stagger_control, second_column, 569, column_width, 23, 1);
        MoveWindow(duration_control, third_column, 569, column_width, 23, 1);
        MoveWindow(apply_control, left + 16, 600, button_width, 24, 1);
        MoveWindow(clear_control, clear_left, 600, button_width, 24, 1);
        for control in [
            layer_control,
            preset_control,
            split_control,
            order_control,
            direction_control,
            start_control,
            stagger_control,
            duration_control,
            apply_control,
            clear_control,
        ] {
            ShowWindow(control, if show_controls { SW_SHOW } else { SW_HIDE });
        }
    }
}

unsafe fn qicut_sync_text_animation_controls(hwnd: HWND) {
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let layers = qicut_editor::qicut_selected_composition_text_layers();
    let selected_layer_id = qicut_editor::qicut_selected_composition_text_layer_id();
    unsafe { SendMessageW(layer_control, CB_RESETCONTENT, 0, 0) };
    for (layer_id, layer_name) in &layers {
        let label = qicut_wide(&format!("{layer_name} · {layer_id}"));
        unsafe { SendMessageW(layer_control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    let selected_index = layers
        .iter()
        .position(|(layer_id, _)| Some(layer_id) == selected_layer_id.as_ref())
        .unwrap_or(0);
    if !layers.is_empty() {
        unsafe { SendMessageW(layer_control, CB_SETCURSEL, selected_index as WPARAM, 0) };
        let _ = qicut_editor::qicut_select_composition_text_layer(selected_index);
    }

    let animation = qicut_editor::qicut_selected_composition_text_animation();
    let preset = animation
        .as_ref()
        .map_or(qicut_project::QiCutTextPreset::Fade, |value| value.preset);
    let split = animation
        .as_ref()
        .map_or(qicut_project::QiCutTextSplit::Character, |value| {
            value.split
        });
    let order = animation
        .as_ref()
        .map_or(qicut_project::QiCutTextOrder::Forward, |value| value.order);
    let direction = animation
        .as_ref()
        .map_or(qicut_project::QiCutTextDirection::In, |value| {
            value.direction
        });
    let start_us = animation.as_ref().map_or(0, |value| value.start_us);
    let stagger_us = animation.as_ref().map_or_else(
        || preset.default_stagger_us(),
        |value| value.resolved_stagger_us(),
    );
    let duration_us = animation.as_ref().map_or_else(
        || preset.default_duration_us(),
        |value| value.resolved_duration_us(),
    );
    let preset_index = match preset {
        qicut_project::QiCutTextPreset::Fade => 0,
        qicut_project::QiCutTextPreset::Rise => 1,
        qicut_project::QiCutTextPreset::Pop => 2,
        qicut_project::QiCutTextPreset::Blur => 3,
        qicut_project::QiCutTextPreset::Typewriter => 4,
        qicut_project::QiCutTextPreset::Drop => 5,
    };
    let split_index = match split {
        qicut_project::QiCutTextSplit::Character => 0,
        qicut_project::QiCutTextSplit::Word => 1,
        qicut_project::QiCutTextSplit::Line => 2,
    };
    let order_index = match order {
        qicut_project::QiCutTextOrder::Forward => 0,
        qicut_project::QiCutTextOrder::Reverse => 1,
        qicut_project::QiCutTextOrder::Center => 2,
        qicut_project::QiCutTextOrder::Random => 3,
    };
    let direction_index = match direction {
        qicut_project::QiCutTextDirection::In => 0,
        qicut_project::QiCutTextDirection::Out => 1,
    };
    for (id, selected_index) in [
        (QICUT_CONTROL_TEXT_ANIMATION_PRESET, preset_index),
        (QICUT_CONTROL_TEXT_ANIMATION_SPLIT, split_index),
        (QICUT_CONTROL_TEXT_ANIMATION_ORDER, order_index),
        (QICUT_CONTROL_TEXT_ANIMATION_DIRECTION, direction_index),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        unsafe { SendMessageW(control, CB_SETCURSEL, selected_index, 0) };
    }
    for (id, value_us) in [
        (QICUT_CONTROL_TEXT_ANIMATION_START, start_us),
        (QICUT_CONTROL_TEXT_ANIMATION_STAGGER, stagger_us),
        (QICUT_CONTROL_TEXT_ANIMATION_DURATION, duration_us),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        let seconds = format!("{:.6}", value_us as f64 / 1_000_000.0);
        unsafe { SetWindowTextW(control, qicut_wide(&seconds).as_ptr()) };
    }
    unsafe { qicut_layout_text_animation_controls(hwnd) };
}

unsafe fn qicut_sync_caption_controls(hwnd: HWND) {
    let selected = qicut_editor::qicut_lock_state().and_then(|state| {
        let caption_id = state.selected_caption_id.as_ref()?;
        state
            .project
            .as_ref()?
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.captions)
            .find(|cue| &cue.id == caption_id)
            .map(|cue| {
                (
                    cue.text.clone(),
                    cue.start_us as f64 / 1_000_000.0,
                    cue.end_us as f64 / 1_000_000.0,
                )
            })
    });
    let Some((text, start, end)) = selected else {
        return;
    };
    let text_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_TEXT)) };
    let start_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_START)) };
    let end_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_END)) };
    unsafe {
        SetWindowTextW(text_control, qicut_wide(&text).as_ptr());
        SetWindowTextW(start_control, qicut_wide(&format!("{start:.6}")).as_ptr());
        SetWindowTextW(end_control, qicut_wide(&format!("{end:.6}")).as_ptr());
    }
}

unsafe fn qicut_sync_caption_style_controls(hwnd: HWND) {
    let css = qicut_editor::qicut_selected_caption_styles()
        .map(|(_, styles, _)| styles.join("\n\n"))
        .unwrap_or_default();
    let control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TEXT)) };
    unsafe { SetWindowTextW(control, qicut_wide(&css).as_ptr()) };
    let values = qicut_editor::qicut_selected_caption_visual_values().unwrap_or_default();
    for (id, value) in [
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_ITALIC,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
    ]
    .into_iter()
    .zip(values)
    {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        unsafe { SetWindowTextW(control, qicut_wide(&value).as_ptr()) };
    }
}

unsafe fn qicut_save_caption_styles_from_controls(hwnd: HWND) -> Result<(), String> {
    let css = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_STYLES_TEXT)? };
    qicut_editor::qicut_save_selected_caption_styles(css)
}

unsafe fn qicut_save_caption_visual_from_controls(hwnd: HWND) -> Result<(), String> {
    let read = |control_id| unsafe { qicut_read_control_text(hwnd, control_id) };
    qicut_editor::qicut_apply_selected_caption_visual_style([
        read(QICUT_CONTROL_CAPTION_VISUAL_FONT)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SIZE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_COLOR)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_WEIGHT)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_ITALIC)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_STRIKE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR)?,
    ])
}

unsafe fn qicut_sync_sequence_settings_controls(hwnd: HWND) {
    let settings = qicut_editor::qicut_lock_state().and_then(|state| {
        let project = state.project.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
        Some((
            sequence.name.clone(),
            sequence.width,
            sequence.height,
            sequence.frame_rate.numerator,
            sequence.frame_rate.denominator,
            sequence.audio_sample_rate,
        ))
    });
    let Some((name, width, height, fps_numerator, fps_denominator, audio_rate)) = settings else {
        return;
    };
    for (id, value) in [
        (QICUT_CONTROL_SEQUENCE_NAME, name),
        (QICUT_CONTROL_SEQUENCE_WIDTH, width.to_string()),
        (QICUT_CONTROL_SEQUENCE_HEIGHT, height.to_string()),
        (
            QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR,
            fps_numerator.to_string(),
        ),
        (
            QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR,
            fps_denominator.to_string(),
        ),
        (QICUT_CONTROL_SEQUENCE_AUDIO_RATE, audio_rate.to_string()),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        unsafe { SetWindowTextW(control, qicut_wide(&value).as_ptr()) };
    }
}

unsafe fn qicut_save_sequence_settings_from_controls(hwnd: HWND) -> Result<(), String> {
    let name = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_SEQUENCE_NAME)? }
        .trim()
        .to_owned();
    let parse_u32 = |control_id: u16, field_name: &str| -> Result<u32, String> {
        let value = unsafe { qicut_read_control_text(hwnd, control_id)? };
        value
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("{field_name} must be a whole number"))
    };
    let width = parse_u32(QICUT_CONTROL_SEQUENCE_WIDTH, "Width")?;
    let height = parse_u32(QICUT_CONTROL_SEQUENCE_HEIGHT, "Height")?;
    let fps_numerator = parse_u32(QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR, "Frame rate numerator")?;
    let fps_denominator = parse_u32(
        QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR,
        "Frame rate denominator",
    )?;
    let audio_sample_rate = parse_u32(QICUT_CONTROL_SEQUENCE_AUDIO_RATE, "Audio sample rate")?;
    qicut_editor::qicut_update_selected_sequence_settings(
        name,
        width,
        height,
        qicut_project::QiCutRational {
            numerator: fps_numerator,
            denominator: fps_denominator,
        },
        audio_sample_rate,
    )
}

unsafe fn qicut_sync_keyframe_controls(hwnd: HWND) {
    let property = unsafe { qicut_selected_keyframe_property(hwnd) };
    let easing = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_EASING)) };
    let value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_VALUE)) };
    let set = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_SET)) };
    let curve_mode = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_CURVE_MODE)) };
    let static_value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_STATIC_TRANSFORM_VALUE)) };
    let curve_editing = QICUT_KEYFRAME_CURVE_MODE.load(Ordering::Relaxed);
    let value_text = if curve_editing {
        qicut_editor::qicut_selected_clip_keyframe_bezier(property)
            .map(qicut_format_bezier_curve)
            .unwrap_or_else(
                || qicut_format_bezier_curve(qicut_project::QiCutBezierCurve::default()),
            )
    } else {
        qicut_editor::qicut_selected_clip_animation_value(property).unwrap_or_default()
    };
    let static_value_text =
        qicut_editor::qicut_selected_clip_static_transform_value(property).unwrap_or_default();
    let easing_index = match qicut_editor::qicut_selected_clip_keyframe_easing(property) {
        Some(qicut_project::QiCutEasing::Hold) => 1,
        Some(qicut_project::QiCutEasing::Bezier) => 2,
        _ => 0,
    };
    unsafe {
        SendMessageW(easing, CB_SETCURSEL, easing_index, 0);
        SetWindowTextW(value, qicut_wide(&value_text).as_ptr());
        SetWindowTextW(static_value, qicut_wide(&static_value_text).as_ptr());
        SetWindowTextW(
            set,
            qicut_wide(if curve_editing { "Apply curve" } else { "Set" }).as_ptr(),
        );
        SetWindowTextW(
            curve_mode,
            qicut_wide(if curve_editing {
                "Edit keyframe value"
            } else {
                "Edit Bezier curve"
            })
            .as_ptr(),
        );
    }
}
unsafe fn qicut_selected_keyframe_property(hwnd: HWND) -> qicut_project::QiCutAnimatedProperty {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_PROPERTY)) };
    match unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) } {
        1 => qicut_project::QiCutAnimatedProperty::Scale,
        2 => qicut_project::QiCutAnimatedProperty::Anchor,
        3 => qicut_project::QiCutAnimatedProperty::RotationDeg,
        4 => qicut_project::QiCutAnimatedProperty::Opacity,
        5 => qicut_project::QiCutAnimatedProperty::FilterBrightness,
        6 => qicut_project::QiCutAnimatedProperty::FilterContrast,
        7 => qicut_project::QiCutAnimatedProperty::FilterSaturation,
        8 => qicut_project::QiCutAnimatedProperty::FilterHueDeg,
        9 => qicut_project::QiCutAnimatedProperty::FilterGrayscale,
        10 => qicut_project::QiCutAnimatedProperty::FilterInvert,
        11 => qicut_project::QiCutAnimatedProperty::FilterGlowPx,
        12 => qicut_project::QiCutAnimatedProperty::FilterBlurPx,
        13 => qicut_project::QiCutAnimatedProperty::MaskPosition,
        14 => qicut_project::QiCutAnimatedProperty::MaskSize,
        15 => qicut_project::QiCutAnimatedProperty::MaskRotationDeg,
        16 => qicut_project::QiCutAnimatedProperty::MaskFeatherPercent,
        17 => qicut_project::QiCutAnimatedProperty::MaskRadiusPercent,
        _ => qicut_project::QiCutAnimatedProperty::Position,
    }
}

unsafe fn qicut_selected_keyframe_easing(hwnd: HWND) -> qicut_project::QiCutEasing {
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_EASING)) };
    match unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) } {
        1 => qicut_project::QiCutEasing::Hold,
        2 => qicut_project::QiCutEasing::Bezier,
        _ => qicut_project::QiCutEasing::Linear,
    }
}

fn qicut_format_bezier_curve(curve: qicut_project::QiCutBezierCurve) -> String {
    format!(
        "{:.6}, {:.6}, {:.6}, {:.6}",
        curve.x1, curve.y1, curve.x2, curve.y2
    )
}

fn qicut_parse_bezier_curve(text: &str) -> Result<qicut_project::QiCutBezierCurve, String> {
    let coordinates = text
        .split(',')
        .map(|coordinate| {
            coordinate
                .trim()
                .parse::<f64>()
                .map_err(|_| "Enter four comma-separated Bezier values from 0 to 1".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let [x1, y1, x2, y2] = coordinates.as_slice() else {
        return Err("Enter four comma-separated Bezier values from 0 to 1".to_owned());
    };
    if [x1, y1, x2, y2]
        .into_iter()
        .any(|coordinate| !coordinate.is_finite() || !(0.0..=1.0).contains(coordinate))
    {
        return Err("Bezier control points must be finite values from 0 to 1".to_owned());
    }
    Ok(qicut_project::QiCutBezierCurve {
        x1: *x1,
        y1: *y1,
        x2: *x2,
        y2: *y2,
    })
}

unsafe fn qicut_read_control_text(hwnd: HWND, control_id: u16) -> Result<String, String> {
    let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
    if control.is_null() {
        return Err("Caption inspector controls are unavailable".to_owned());
    }
    let length = unsafe { GetWindowTextLengthW(control) }.max(0) as usize;
    let mut buffer = vec![0_u16; length.saturating_add(1)];
    let copied = unsafe { GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32) };
    if copied < 0 {
        return Err("Could not read a caption inspector field".to_owned());
    }
    buffer.truncate(copied as usize);
    Ok(String::from_utf16_lossy(&buffer))
}

fn qicut_parse_caption_time(field: &str, label: &str) -> Result<u64, String> {
    let seconds = field
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("{label} must be a nonnegative number of seconds"))?;
    let microseconds = seconds * 1_000_000.0;
    if !seconds.is_finite()
        || seconds < 0.0
        || !microseconds.is_finite()
        || microseconds >= u64::MAX as f64
    {
        return Err(format!("{label} is outside the supported time range"));
    }
    Ok(microseconds.round() as u64)
}

unsafe fn qicut_save_text_animation_from_controls(hwnd: HWND) -> Result<(), String> {
    let selected_index = |control_id: u16, label: &str| -> Result<usize, String> {
        let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
        let index = unsafe { SendMessageW(control, CB_GETCURSEL, 0, 0) };
        usize::try_from(index).map_err(|_| format!("Choose a {label}"))
    };
    let preset = match selected_index(QICUT_CONTROL_TEXT_ANIMATION_PRESET, "text preset")? {
        0 => qicut_project::QiCutTextPreset::Fade,
        1 => qicut_project::QiCutTextPreset::Rise,
        2 => qicut_project::QiCutTextPreset::Pop,
        3 => qicut_project::QiCutTextPreset::Blur,
        4 => qicut_project::QiCutTextPreset::Typewriter,
        5 => qicut_project::QiCutTextPreset::Drop,
        _ => return Err("Choose a supported text animation preset".to_owned()),
    };
    let split = match selected_index(QICUT_CONTROL_TEXT_ANIMATION_SPLIT, "split mode")? {
        0 => qicut_project::QiCutTextSplit::Character,
        1 => qicut_project::QiCutTextSplit::Word,
        2 => qicut_project::QiCutTextSplit::Line,
        _ => return Err("Choose a supported split mode".to_owned()),
    };
    let order = match selected_index(QICUT_CONTROL_TEXT_ANIMATION_ORDER, "text order")? {
        0 => qicut_project::QiCutTextOrder::Forward,
        1 => qicut_project::QiCutTextOrder::Reverse,
        2 => qicut_project::QiCutTextOrder::Center,
        3 => qicut_project::QiCutTextOrder::Random,
        _ => return Err("Choose a supported text order".to_owned()),
    };
    let direction = match selected_index(
        QICUT_CONTROL_TEXT_ANIMATION_DIRECTION,
        "text animation direction",
    )? {
        0 => qicut_project::QiCutTextDirection::In,
        1 => qicut_project::QiCutTextDirection::Out,
        _ => return Err("Choose an animation direction".to_owned()),
    };
    let start_us = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_TEXT_ANIMATION_START)? },
        "Text animation start",
    )?;
    let stagger_us = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_TEXT_ANIMATION_STAGGER)? },
        "Text animation stagger",
    )?;
    let duration_us = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_TEXT_ANIMATION_DURATION)? },
        "Text animation duration",
    )?;
    let animation = qicut_project::QiCutTextAnimation {
        split,
        preset,
        duration_us: if duration_us == preset.default_duration_us() {
            0
        } else {
            duration_us
        },
        start_us,
        stagger_us: (stagger_us != preset.default_stagger_us()).then_some(stagger_us),
        order,
        direction,
    };
    qicut_editor::qicut_set_selected_composition_text_animation(Some(animation))
}

unsafe fn qicut_save_caption_from_controls(hwnd: HWND) -> Result<(), String> {
    let text =
        unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_TEXT)? }.replace("\r\n", "\n");
    let start = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_START)? },
        "Caption start",
    )?;
    let end = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_END)? },
        "Caption end",
    )?;
    qicut_editor::qicut_save_selected_caption(text, start, end)
}

unsafe fn qicut_save_review_from_controls(hwnd: HWND) -> Result<(), String> {
    let body =
        unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_BODY)? }.replace("\r\n", "\n");
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
        let title = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_START)? };
        return qicut_editor::qicut_save_selected_canvas_content(title, body);
    }
    let start = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_START)? },
        "Review start",
    )?;
    let end_text = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_END)? };
    let end = if end_text.trim().is_empty() {
        None
    } else {
        Some(qicut_parse_caption_time(&end_text, "Review end")?)
    };
    if end.is_some_and(|end_us| end_us <= start) {
        return Err("Review end must be after its start".to_owned());
    }
    qicut_editor::qicut_save_selected_review_annotation(body, start, end)
}

unsafe fn qicut_save_review_reply_from_controls(hwnd: HWND) -> Result<(), String> {
    let body = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_REPLY_BODY)? }
        .replace("\r\n", "\n");
    if body.trim().is_empty() {
        return Err("Enter a reply before adding it to the thread".to_owned());
    }
    if qicut_editor::qicut_lock_state()
        .is_some_and(|state| state.selected_review_reply_id.is_some())
    {
        qicut_editor::qicut_save_selected_review_reply(body)?;
    } else {
        qicut_editor::qicut_add_review_reply(body)?;
    }
    unsafe { qicut_sync_review_controls(hwnd) };
    Ok(())
}

unsafe fn qicut_confirm_delete_sequence(hwnd: HWND) -> Result<(), String> {
    let (sequence_name, item_count) = qicut_editor::qicut_sequence_deletion_summary()?;
    let detail = if item_count == 0 {
        "This sequence has no clips or captions.".to_owned()
    } else {
        format!("This will also remove {item_count} clip or caption item(s).")
    };
    let prompt = qicut_wide(&format!(
        "Delete sequence \"{sequence_name}\"?\n{detail}\nYou can undo this edit with Ctrl+Z."
    ));
    let title = qicut_wide("QiCut — Delete Sequence");
    let result = unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    };
    if result != IDYES {
        return Ok(());
    }
    qicut_editor::qicut_delete_selected_sequence()
}

unsafe fn qicut_confirm_delete_canvas_board(hwnd: HWND) -> Result<(), String> {
    let (board_name, node_count) = qicut_editor::qicut_canvas_board_deletion_summary()?;
    let detail = if node_count == 0 {
        "This board is empty.".to_owned()
    } else {
        format!("This will also remove {node_count} Canvas node(s) and their connections.")
    };
    let prompt = qicut_wide(&format!(
        "Delete Canvas board \"{board_name}\"?\n{detail}\nYou can undo this edit with Ctrl+Z."
    ));
    let title = qicut_wide("QiCut — Delete Canvas Board");
    let result = unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    };
    if result != IDYES {
        return Ok(());
    }
    qicut_editor::qicut_delete_selected_canvas_board()
}

unsafe fn qicut_layout_toolbar(hwnd: HWND) {
    let widths = [
        76, 76, 100, 78, 122, 102, 72, 80, 82, 82, 88, 90, 82, 82, 92, 70, 78, 82,
    ];
    let ids = [
        QICUT_BUTTON_NEW,
        QICUT_BUTTON_OPEN,
        QICUT_BUTTON_IMPORT,
        QICUT_BUTTON_LIBRARY,
        QICUT_BUTTON_PREVIEW,
        QICUT_BUTTON_EXPORT,
        QICUT_BUTTON_SPLIT,
        QICUT_BUTTON_DELETE,
        QICUT_BUTTON_ADD_VIDEO_TRACK,
        QICUT_BUTTON_ADD_AUDIO_TRACK,
        QICUT_BUTTON_ADD_OVERLAY_TRACK,
        QICUT_BUTTON_DELETE_TRACK,
        QICUT_BUTTON_MOVE_TRACK_UP,
        QICUT_BUTTON_MOVE_TRACK_DOWN,
        QICUT_BUTTON_ADD_CAPTIONS_TRACK,
        QICUT_BUTTON_PLAY_PAUSE,
        QICUT_BUTTON_REVIEW,
        QICUT_BUTTON_CANVAS,
    ];
    let mut left = 8;
    for (id, width) in ids.into_iter().zip(widths) {
        unsafe {
            MoveWindow(GetDlgItem(hwnd, i32::from(id)), left, 8, width, 30, 1);
        }
        left += width + 8;
    }
}

unsafe fn qicut_layout_canvas_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let canvas_state = qicut_editor::qicut_lock_state().map(|state| {
        let selected_index = state
            .project
            .as_ref()
            .and_then(|project| {
                project
                    .canvases
                    .iter()
                    .position(|board| Some(&board.id) == state.selected_canvas_board_id.as_ref())
            })
            .unwrap_or(0);
        let labels = state.project.as_ref().map_or_else(Vec::new, |project| {
            project
                .canvases
                .iter()
                .map(|board| board.name.clone())
                .collect::<Vec<_>>()
        });
        (
            state.canvas_panel_open && state.project.is_some(),
            labels,
            selected_index,
        )
    });
    let (visible, labels, selected_index) = canvas_state.unwrap_or_default();
    let right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    let available = (right - QICUT_CANVAS_ORIGIN_X - 12).max(1);
    let compact = available < 600;
    let widths = if compact {
        [104, 40, 42, 42, 40, 50, 44, 44, 50]
    } else {
        [140, 64, 72, 56, 56, 74, 56, 56, 84]
    };
    let controls = [
        QICUT_CONTROL_CANVAS_BOARD,
        QICUT_CONTROL_CANVAS_NEW_BOARD,
        QICUT_CONTROL_CANVAS_DELETE_BOARD,
        QICUT_CONTROL_CANVAS_NEW_NOTE,
        QICUT_CONTROL_CANVAS_NEW_CUT,
        QICUT_CONTROL_CANVAS_NEW_GENERATION,
        QICUT_CONTROL_CANVAS_GROUP,
        QICUT_CONTROL_CANVAS_LINK,
        QICUT_CONTROL_CANVAS_TO_TIMELINE,
    ];
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CANVAS_BOARD)) };
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        for label in labels {
            let wide = qicut_wide(&label);
            SendMessageW(combo, CB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
        }
        SendMessageW(combo, CB_SETCURSEL, selected_index as WPARAM, 0);
        if compact {
            for (id, label) in [
                (QICUT_CONTROL_CANVAS_NEW_BOARD, "+"),
                (QICUT_CONTROL_CANVAS_DELETE_BOARD, "Del"),
                (QICUT_CONTROL_CANVAS_NEW_NOTE, "Note"),
                (QICUT_CONTROL_CANVAS_NEW_CUT, "Cut"),
                (QICUT_CONTROL_CANVAS_NEW_GENERATION, "Gen"),
                (
                    QICUT_CONTROL_CANVAS_GROUP,
                    if qicut_editor::qicut_canvas_group_button_label() == "Ungroup" {
                        "UnGrp"
                    } else {
                        "Group"
                    },
                ),
                (QICUT_CONTROL_CANVAS_LINK, "Link"),
                (QICUT_CONTROL_CANVAS_TO_TIMELINE, "Send"),
            ] {
                SetWindowTextW(GetDlgItem(hwnd, i32::from(id)), qicut_wide(label).as_ptr());
            }
        } else {
            for (id, label) in [
                (QICUT_CONTROL_CANVAS_NEW_BOARD, "+ Board"),
                (QICUT_CONTROL_CANVAS_DELETE_BOARD, "Delete Board"),
                (QICUT_CONTROL_CANVAS_NEW_NOTE, "+ Note"),
                (QICUT_CONTROL_CANVAS_NEW_CUT, "+ Cut"),
                (QICUT_CONTROL_CANVAS_NEW_GENERATION, "+ Generate"),
                (
                    QICUT_CONTROL_CANVAS_GROUP,
                    qicut_editor::qicut_canvas_group_button_label(),
                ),
                (QICUT_CONTROL_CANVAS_LINK, "Connect"),
                (QICUT_CONTROL_CANVAS_TO_TIMELINE, "To Timeline"),
            ] {
                SetWindowTextW(GetDlgItem(hwnd, i32::from(id)), qicut_wide(label).as_ptr());
            }
        }
        let mut left = QICUT_CANVAS_ORIGIN_X;
        for (id, width) in controls.into_iter().zip(widths) {
            let control = GetDlgItem(hwnd, i32::from(id));
            MoveWindow(control, left, 54, width, 26, 1);
            ShowWindow(control, if visible { SW_SHOW } else { SW_HIDE });
            left += width + 6;
        }
    }
}

unsafe fn qicut_layout_preview_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let preview_right = (client.right - 280).max(400);
    let has_sequence = qicut_editor::qicut_lock_state().is_some_and(|state| {
        !state.canvas_panel_open
            && state.project.as_ref().is_some_and(|project| {
                project
                    .sequences
                    .iter()
                    .any(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            })
    });
    let prev = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_PREVIEW_PREV_FRAME)) };
    let next = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_PREVIEW_NEXT_FRAME)) };
    unsafe {
        MoveWindow(prev, preview_right - 180, 52, 84, 26, 1);
        MoveWindow(next, preview_right - 92, 52, 84, 26, 1);
        let visibility = if has_sequence { SW_SHOW } else { SW_HIDE };
        ShowWindow(prev, visibility);
        ShowWindow(next, visibility);
    }
}

unsafe fn qicut_sync_playback_button(hwnd: HWND) {
    let label = qicut_wide(if qicut_editor::qicut_playback_active() {
        "Pause"
    } else {
        "Play"
    });
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_PLAY_PAUSE)),
            label.as_ptr(),
        );
    }
}

unsafe fn qicut_sync_review_button(hwnd: HWND) {
    let label = qicut_wide(
        if qicut_editor::qicut_lock_state().is_some_and(|state| state.review_panel_open) {
            "Review *"
        } else {
            "Review"
        },
    );
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_REVIEW)),
            label.as_ptr(),
        );
    }
}

unsafe fn qicut_sync_canvas_button(hwnd: HWND) {
    let label = qicut_wide(
        if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
            "Canvas *"
        } else {
            "Canvas"
        },
    );
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_CANVAS)),
            label.as_ptr(),
        );
    }
}

fn qicut_step_preview_frame(hwnd: HWND, direction: i8) -> Result<(), String> {
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let (_, project, sequence_id) = qicut_editor::qicut_operation_context()?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let current_us = qicut_editor::qicut_lock_state()
        .map(|state| state.playhead_us)
        .unwrap_or(0);
    let next_us = qicut_project::qicut_step_frame_time_us(
        sequence.frame_rate,
        duration_us,
        current_us,
        direction,
    )?;
    qicut_editor::qicut_set_playhead(next_us);
    qicut_editor::qicut_spawn_preview(hwnd)
}

unsafe fn qicut_handle_command(hwnd: HWND, command: u16) {
    let result = match command {
        QICUT_BUTTON_NEW => unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::SaveProject) }
            .map(qicut_editor::qicut_create_project)
            .unwrap_or(Ok(())),
        QICUT_BUTTON_OPEN => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::OpenProject) }
                .map(qicut_editor::qicut_open_project)
                .unwrap_or(Ok(()))
        }
        QICUT_BUTTON_IMPORT => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportMedia) }
                .map(|path| qicut_editor::qicut_spawn_import(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_BUTTON_LIBRARY => qicut_show_sound_library_menu(hwnd),
        QICUT_BUTTON_PREVIEW => qicut_editor::qicut_spawn_preview(hwnd),
        QICUT_BUTTON_PLAY_PAUSE => qicut_editor::qicut_toggle_playback().map(|_| ()),
        QICUT_CONTROL_PREVIEW_PREV_FRAME => qicut_step_preview_frame(hwnd, -1),
        QICUT_CONTROL_PREVIEW_NEXT_FRAME => qicut_step_preview_frame(hwnd, 1),
        QICUT_BUTTON_EXPORT => qicut_show_export_menu(hwnd),
        QICUT_BUTTON_SPLIT => qicut_editor::qicut_split_selected_clip(),
        QICUT_BUTTON_DELETE => qicut_editor::qicut_delete_selected_clip(),
        QICUT_BUTTON_ADD_VIDEO_TRACK => {
            qicut_editor::qicut_create_track(qicut_project::QiCutTrackKind::Video)
        }
        QICUT_BUTTON_ADD_AUDIO_TRACK => {
            qicut_editor::qicut_create_track(qicut_project::QiCutTrackKind::Audio)
        }
        QICUT_BUTTON_ADD_OVERLAY_TRACK => {
            qicut_editor::qicut_create_track(qicut_project::QiCutTrackKind::Overlay)
        }
        QICUT_BUTTON_DELETE_TRACK => qicut_editor::qicut_delete_selected_track(),
        QICUT_BUTTON_MOVE_TRACK_UP => qicut_editor::qicut_move_selected_track(-1),
        QICUT_BUTTON_MOVE_TRACK_DOWN => qicut_editor::qicut_move_selected_track(1),
        QICUT_BUTTON_ADD_CAPTIONS_TRACK => {
            qicut_editor::qicut_create_track(qicut_project::QiCutTrackKind::Captions)
        }
        QICUT_BUTTON_ADD_SEQUENCE => qicut_editor::qicut_create_sequence(),
        QICUT_BUTTON_DELETE_SEQUENCE => unsafe { qicut_confirm_delete_sequence(hwnd) },
        QICUT_BUTTON_SEQUENCE_SETTINGS => {
            let currently_open =
                qicut_editor::qicut_lock_state().is_some_and(|state| state.sequence_settings_open);
            qicut_editor::qicut_set_sequence_settings_open(!currently_open)
        }
        QICUT_BUTTON_TOGGLE_SNAP => {
            qicut_editor::qicut_toggle_timeline_snap();
            Ok(())
        }
        QICUT_BUTTON_REVIEW => {
            qicut_editor::qicut_toggle_review_panel();
            Ok(())
        }
        QICUT_BUTTON_CANVAS => {
            qicut_editor::qicut_toggle_canvas_panel();
            Ok(())
        }
        QICUT_CONTROL_CANVAS_NEW_BOARD => qicut_editor::qicut_create_canvas_board(),
        QICUT_CONTROL_CANVAS_DELETE_BOARD => unsafe { qicut_confirm_delete_canvas_board(hwnd) },
        QICUT_CONTROL_CANVAS_NEW_NOTE => qicut_editor::qicut_create_canvas_note(),
        QICUT_CONTROL_CANVAS_NEW_CUT => qicut_editor::qicut_create_canvas_cut(),
        QICUT_CONTROL_CANVAS_NEW_GENERATION => qicut_editor::qicut_create_canvas_generation(),
        QICUT_CONTROL_CANVAS_GROUP => qicut_editor::qicut_toggle_canvas_group(),
        QICUT_CONTROL_CANVAS_LINK => qicut_editor::qicut_connect_canvas_selection(),
        QICUT_CONTROL_CANVAS_TO_TIMELINE => {
            qicut_editor::qicut_canvas_send_selected_cut_to_timeline()
        }
        QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE => unsafe {
            qicut_save_sequence_settings_from_controls(hwnd)
        },
        QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL => {
            qicut_editor::qicut_set_sequence_settings_open(false)
        }
        QICUT_CONTROL_CAPTION_NEW => qicut_editor::qicut_create_caption_at_playhead(),
        QICUT_CONTROL_CAPTION_SAVE => unsafe { qicut_save_caption_from_controls(hwnd) },
        QICUT_CONTROL_CAPTION_STYLES_TOGGLE => {
            let open = !QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
            QICUT_CAPTION_STYLE_EDITOR_OPEN.store(open, Ordering::Relaxed);
            Ok(())
        }
        QICUT_CONTROL_CAPTION_STYLES_APPLY => unsafe {
            qicut_save_caption_styles_from_controls(hwnd)
        },
        QICUT_CONTROL_CAPTION_VISUAL_APPLY => unsafe {
            qicut_save_caption_visual_from_controls(hwnd)
        },
        QICUT_CONTROL_REVIEW_NEW => {
            if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
                qicut_editor::qicut_create_canvas_note()
            } else {
                qicut_editor::qicut_create_review_annotation()
            }
        }
        QICUT_CONTROL_REVIEW_SAVE => unsafe { qicut_save_review_from_controls(hwnd) },
        QICUT_CONTROL_REVIEW_REPLY_ADD => unsafe { qicut_save_review_reply_from_controls(hwnd) },
        QICUT_CONTROL_REVIEW_REPLY_DELETE => qicut_editor::qicut_delete_selected_review_reply(),
        QICUT_CONTROL_REVIEW_RESOLVE => qicut_editor::qicut_toggle_selected_review_resolved(),
        QICUT_CONTROL_REVIEW_DELETE => {
            if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
                qicut_editor::qicut_delete_selected_canvas_nodes()
            } else {
                qicut_editor::qicut_delete_selected_review_annotation()
            }
        }
        QICUT_CONTROL_KEYFRAME_CURVE_MODE => {
            let property = unsafe { qicut_selected_keyframe_property(hwnd) };
            if qicut_editor::qicut_selected_clip_keyframe_easing(property)
                != Some(qicut_project::QiCutEasing::Bezier)
            {
                Err("Set a Bezier keyframe at the playhead before editing its curve".to_owned())
            } else {
                let editing = !QICUT_KEYFRAME_CURVE_MODE.load(Ordering::Relaxed);
                QICUT_KEYFRAME_CURVE_MODE.store(editing, Ordering::Relaxed);
                Ok(())
            }
        }
        QICUT_CONTROL_KEYFRAME_SET => {
            let property = unsafe { qicut_selected_keyframe_property(hwnd) };
            let value = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_KEYFRAME_VALUE) };
            let easing = unsafe { qicut_selected_keyframe_easing(hwnd) };
            value.and_then(|value| {
                if QICUT_KEYFRAME_CURVE_MODE.load(Ordering::Relaxed) {
                    qicut_parse_bezier_curve(&value).and_then(|curve| {
                        qicut_editor::qicut_set_selected_clip_keyframe_bezier(property, curve)
                    })
                } else {
                    qicut_editor::qicut_set_selected_clip_keyframe(property, &value, easing)
                }
            })
        }
        QICUT_CONTROL_STATIC_TRANSFORM_APPLY => {
            let property = unsafe { qicut_selected_keyframe_property(hwnd) };
            let value =
                unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_STATIC_TRANSFORM_VALUE) };
            value.and_then(|value| {
                qicut_editor::qicut_set_selected_clip_static_transform(property, &value)
            })
        }
        QICUT_CONTROL_KEYFRAME_REMOVE => {
            let property = unsafe { qicut_selected_keyframe_property(hwnd) };
            qicut_editor::qicut_remove_selected_clip_keyframe(property)
        }
        QICUT_CONTROL_TEXT_ANIMATION_APPLY => unsafe {
            qicut_save_text_animation_from_controls(hwnd)
        },
        QICUT_CONTROL_TEXT_ANIMATION_CLEAR => {
            qicut_editor::qicut_set_selected_composition_text_animation(None)
        }
        QICUT_CONTROL_MEDIA_PLACE => qicut_editor::qicut_place_selected_asset(),
        QICUT_CONTROL_MEDIA_RELINK => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::RelinkMedia) }
                .map(|path| qicut_editor::qicut_spawn_asset_relink(hwnd, path))
                .unwrap_or(Ok(()))
        }
        value
            if (QICUT_TRACK_CONTROL_BASE..QICUT_TRACK_CONTROL_BASE + QICUT_TRACK_CONTROL_COUNT)
                .contains(&value) =>
        {
            let offset = value - QICUT_TRACK_CONTROL_BASE;
            let visible_row = usize::from(offset / 4);
            match offset % 4 {
                0 => qicut_editor::qicut_toggle_visible_track_state(
                    visible_row,
                    qicut_editor::QiCutDesktopTrackState::Enabled,
                ),
                1 => qicut_editor::qicut_toggle_visible_track_state(
                    visible_row,
                    qicut_editor::QiCutDesktopTrackState::Muted,
                ),
                2 => qicut_editor::qicut_toggle_visible_track_state(
                    visible_row,
                    qicut_editor::QiCutDesktopTrackState::Locked,
                ),
                _ => qicut_editor::qicut_toggle_solo_track(
                    visible_row,
                    unsafe { GetKeyState(VK_MENU as i32) } < 0,
                ),
            }
        }
        _ => return,
    };
    match result {
        Ok(()) => {
            if matches!(
                command,
                QICUT_CONTROL_CAPTION_NEW | QICUT_CONTROL_CAPTION_SAVE
            ) {
                unsafe { qicut_sync_caption_controls(hwnd) };
            }
            if command == QICUT_CONTROL_CAPTION_STYLES_TOGGLE
                && QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
            {
                unsafe { qicut_sync_caption_style_controls(hwnd) };
            }
            if matches!(
                command,
                QICUT_CONTROL_CAPTION_STYLES_APPLY | QICUT_CONTROL_CAPTION_VISUAL_APPLY
            ) {
                unsafe { qicut_sync_caption_style_controls(hwnd) };
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Caption style saved; preview failed: {error}"));
                }
            }
            if matches!(
                command,
                QICUT_CONTROL_REVIEW_NEW
                    | QICUT_CONTROL_REVIEW_SAVE
                    | QICUT_CONTROL_REVIEW_REPLY_ADD
                    | QICUT_CONTROL_REVIEW_REPLY_DELETE
                    | QICUT_CONTROL_REVIEW_RESOLVE
                    | QICUT_CONTROL_REVIEW_DELETE
                    | QICUT_BUTTON_REVIEW
                    | QICUT_BUTTON_CANVAS
                    | QICUT_CONTROL_CANVAS_NEW_BOARD
                    | QICUT_CONTROL_CANVAS_NEW_NOTE
                    | QICUT_CONTROL_CANVAS_NEW_CUT
                    | QICUT_CONTROL_CANVAS_NEW_GENERATION
                    | QICUT_CONTROL_CANVAS_LINK
                    | QICUT_CONTROL_CANVAS_TO_TIMELINE
            ) {
                unsafe {
                    qicut_layout_review_controls(hwnd);
                    qicut_sync_review_controls(hwnd);
                }
            }
            if matches!(
                command,
                QICUT_CONTROL_REVIEW_NEW
                    | QICUT_CONTROL_REVIEW_SAVE
                    | QICUT_CONTROL_REVIEW_RESOLVE
                    | QICUT_CONTROL_REVIEW_DELETE
            ) && !qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open)
                && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd)
            {
                qicut_set_status(format!("Note saved; preview failed: {error}"));
            }
            if matches!(
                command,
                QICUT_CONTROL_KEYFRAME_CURVE_MODE
                    | QICUT_CONTROL_KEYFRAME_SET
                    | QICUT_CONTROL_KEYFRAME_REMOVE
            ) {
                unsafe { qicut_layout_keyframe_controls(hwnd) };
                unsafe { qicut_sync_keyframe_controls(hwnd) };
            }
            if matches!(
                command,
                QICUT_CONTROL_TEXT_ANIMATION_APPLY | QICUT_CONTROL_TEXT_ANIMATION_CLEAR
            ) {
                unsafe { qicut_sync_text_animation_controls(hwnd) };
            }
        }
        Err(error) => qicut_set_status(format!("Operation failed: {error}")),
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

#[derive(Clone, Copy)]
enum QiCutFileDialogPurpose {
    SaveProject,
    OpenProject,
    ImportMedia,
    RelinkMedia,
    ImportCubeLut,
}

unsafe fn qicut_choose_file(hwnd: HWND, purpose: QiCutFileDialogPurpose) -> Option<PathBuf> {
    let save = matches!(purpose, QiCutFileDialogPurpose::SaveProject);
    let mut filename = vec![0_u16; 32_768];
    if save {
        let initial = qicut_wide("QiCut.project.json");
        let copy_length = initial.len().min(filename.len());
        filename[..copy_length].copy_from_slice(&initial[..copy_length]);
    }
    let (filter_text, default_extension) = match purpose {
        QiCutFileDialogPurpose::SaveProject | QiCutFileDialogPurpose::OpenProject => (
            "QiCut project\0QiCut.project.json\0JSON files\0*.json\0All files\0*.*\0",
            "json",
        ),
        QiCutFileDialogPurpose::ImportMedia | QiCutFileDialogPurpose::RelinkMedia => (
            "Media and WebVTT files\0*.mp4;*.mov;*.mkv;*.webm;*.wav;*.mp3;*.m4a;*.aac;*.ogg;*.flac;*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.avif;*.vtt\0All files\0*.*\0",
            "",
        ),
        QiCutFileDialogPurpose::ImportCubeLut => (
            "3D color LUT (.cube, .ctf, .clf)\0*.cube;*.ctf;*.clf\0All files\0*.*\0",
            "cube",
        ),
    };
    let filter = qicut_wide(filter_text);
    let default_extension = qicut_wide(default_extension);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        lpstrDefExt: default_extension.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..OPENFILENAMEW::default()
    };
    // The dialog reads the buffers only for the duration of this synchronous call.
    let chosen = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if chosen == 0 {
        return None;
    }
    let end = filename.iter().position(|unit| *unit == 0)?;
    Some(PathBuf::from(OsString::from_wide(&filename[..end])))
}

fn qicut_show_export_menu(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the export menu".to_owned());
    }
    let marked_range_flags = MF_STRING
        | if qicut_editor::qicut_marked_timeline_range().is_some() {
            0
        } else {
            MF_GRAYED
        };
    let labels = [
        qicut_wide("H.264/AAC MP4"),
        qicut_wide("Motion Blur MP4 (8 samples, 0.5 shutter)"),
        qicut_wide("Selected Clip Range MP4"),
        qicut_wide("Marked Timeline Range MP4"),
        qicut_wide("4K H.264/AAC MP4 (3840 px wide)"),
        qicut_wide("Normalize to -14 LUFS MP4"),
        qicut_wide("Transparent QTRLE/ARGB MOV"),
    ];
    let result = (|| {
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_EXPORT_MP4 as usize,
                labels[0].as_ptr(),
            )
        } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_MOTION_BLUR_MP4 as usize,
                    labels[1].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_SELECTED_RANGE_MP4 as usize,
                    labels[2].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    marked_range_flags,
                    QICUT_MENU_EXPORT_MARKED_RANGE_MP4 as usize,
                    labels[3].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_4K_MP4 as usize,
                    labels[4].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_LOUDNESS_MP4 as usize,
                    labels[5].as_ptr(),
                )
            } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_ALPHA_MOV as usize,
                    labels[6].as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the export menu".to_owned());
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the export menu position".to_owned());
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
    match result? {
        QICUT_MENU_EXPORT_MP4 => qicut_editor::qicut_spawn_export(hwnd),
        QICUT_MENU_EXPORT_MOTION_BLUR_MP4 => qicut_editor::qicut_spawn_motion_blur_export(hwnd),
        QICUT_MENU_EXPORT_SELECTED_RANGE_MP4 => {
            qicut_editor::qicut_spawn_selected_range_export(hwnd)
        }
        QICUT_MENU_EXPORT_MARKED_RANGE_MP4 => qicut_editor::qicut_spawn_marked_range_export(hwnd),
        QICUT_MENU_EXPORT_4K_MP4 => qicut_editor::qicut_spawn_4k_export(hwnd),
        QICUT_MENU_EXPORT_LOUDNESS_MP4 => qicut_editor::qicut_spawn_loudness_export(hwnd),
        QICUT_MENU_EXPORT_ALPHA_MOV => qicut_editor::qicut_spawn_alpha_export(hwnd),
        _ => Ok(()),
    }
}

fn qicut_show_sound_library_menu(hwnd: HWND) -> Result<(), String> {
    let mut sounds =
        qicut_media::qicut_search_builtin_sounds("", 100).map_err(|error| error.to_string())?;
    sounds.sort_by(|left, right| {
        left.collection
            .cmp(right.collection)
            .then_with(|| left.title.cmp(right.title))
    });
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the CC0 sound menu".to_owned());
    }
    let mut labels = Vec::<Vec<u16>>::with_capacity(sounds.len().max(1));
    let result = (|| {
        if sounds.is_empty() {
            labels.push(qicut_wide("No bundled sound effects"));
            if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0 {
                return Err("Windows could not populate the sound library menu".to_owned());
            }
        } else {
            let mut previous_collection = None;
            for (index, sound) in sounds.iter().enumerate() {
                if previous_collection.is_some_and(|collection| collection != sound.collection)
                    && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
                {
                    return Err("Windows could not add a sound category separator".to_owned());
                }
                previous_collection = Some(sound.collection);
                labels.push(qicut_wide(&format!(
                    "[{}] {} · {} · {:.1}s · CC0",
                    sound.collection,
                    sound.title,
                    sound.title_zh,
                    sound.duration_us as f64 / 1_000_000.0
                )));
                let label = labels
                    .last()
                    .ok_or_else(|| "Sound menu label was not created".to_owned())?;
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        (QICUT_MENU_SOUND_BASE + index as u32) as usize,
                        label.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add a sound library item".to_owned());
                }
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the sound menu position".to_owned());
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
    if command >= QICUT_MENU_SOUND_BASE {
        let index = (command - QICUT_MENU_SOUND_BASE) as usize;
        let Some(sound) = sounds.get(index) else {
            return Err("Windows returned an unknown sound library item".to_owned());
        };
        qicut_editor::qicut_spawn_builtin_sound(hwnd, sound.id.to_owned())?;
    }
    Ok(())
}

unsafe fn qicut_handle_media_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let canvas_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if !(8..QICUT_MEDIA_PANEL_WIDTH - 8).contains(&x)
        || !(QICUT_MEDIA_LIST_TOP..list_bottom).contains(&y)
    {
        return false;
    }
    let row = ((y - QICUT_MEDIA_LIST_TOP) / QICUT_MEDIA_ROW_HEIGHT) as usize;
    let visible_rows =
        ((list_bottom - QICUT_MEDIA_LIST_TOP).max(0) / QICUT_MEDIA_ROW_HEIGHT) as usize;
    if row >= visible_rows {
        return false;
    }
    let scroll = qicut_editor::qicut_lock_state().map_or(0, |state| state.media_asset_scroll);
    let Some(asset) = qicut_editor::qicut_visible_media_assets()
        .into_iter()
        .nth(scroll.saturating_add(row))
    else {
        return false;
    };
    qicut_editor::qicut_select_media_asset(asset.id);
    true
}

unsafe fn qicut_handle_canvas_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || state.project.is_none() {
        return false;
    }
    let canvas_open = state.canvas_panel_open;
    let canvas_pan_x = state.canvas_pan_x;
    let canvas_pan_y = state.canvas_pan_y;
    let selected_asset = state.selected_asset_id.is_some();
    drop(state);
    if !canvas_open {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let canvas_right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    if x < QICUT_CANVAS_ORIGIN_X - 8 || x >= canvas_right || !(88..client.bottom - 24).contains(&y)
    {
        return false;
    }
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if let Some(node_id) = qicut_editor::qicut_canvas_node_at(x, y) {
        qicut_editor::qicut_select_canvas_node(node_id.clone(), shift_down);
        if !shift_down && qicut_editor::qicut_begin_canvas_drag(node_id, x, y) {
            unsafe { SetCapture(hwnd) };
        }
        return true;
    }
    if shift_down {
        return true;
    }
    qicut_editor::qicut_clear_canvas_selection();
    if selected_asset {
        let x_px = f64::from(x - QICUT_CANVAS_ORIGIN_X - canvas_pan_x)
            - f64::from(qicut_editor::QICUT_CANVAS_CARD_WIDTH) / 2.0;
        let y_px = f64::from(y - QICUT_CANVAS_ORIGIN_Y - canvas_pan_y)
            - f64::from(qicut_editor::QICUT_CANVAS_CARD_HEIGHT) / 2.0;
        if let Err(error) = qicut_editor::qicut_add_selected_asset_to_canvas_at(x_px, y_px) {
            qicut_set_status(format!("Could not add media to Canvas: {error}"));
        }
    }
    true
}

unsafe fn qicut_handle_canvas_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if qicut_editor::qicut_lock_state().is_none_or(|state| !state.canvas_panel_open) {
        return false;
    }
    let mut point = POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let canvas_right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    if point.x < QICUT_CANVAS_ORIGIN_X
        || point.x >= canvas_right
        || point.y < 88
        || point.y >= client.bottom - 24
    {
        return false;
    }
    if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
        return true;
    }
    let horizontal = message == WM_MOUSEHWHEEL || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let wheel_delta = ((wparam >> 16) as i16) as i32;
    let steps = qicut_timeline::qicut_wheel_steps(wheel_delta, horizontal);
    qicut_editor::qicut_scroll_canvas(steps, horizontal);
    true
}

unsafe fn qicut_handle_media_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if message != WM_MOUSEWHEEL {
        return false;
    }
    let mut point = POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let canvas_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if point.x < 0
        || point.x >= QICUT_MEDIA_PANEL_WIDTH
        || !(QICUT_MEDIA_LIST_TOP..list_bottom).contains(&point.y)
    {
        return false;
    }
    let visible_rows =
        ((list_bottom - QICUT_MEDIA_LIST_TOP).max(0) / QICUT_MEDIA_ROW_HEIGHT) as usize;
    let delta = ((wparam >> 16) as i16) as i32;
    let steps = qicut_editor::qicut_media_wheel_steps(delta);
    qicut_editor::qicut_scroll_media_assets(-steps, visible_rows);
    true
}

unsafe fn qicut_handle_timeline_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    if y < timeline_top {
        return false;
    }
    let track_area_top = timeline_top + 54;
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    else {
        return false;
    };
    let sequence_id = sequence.id.clone();
    let frame_rate = sequence.frame_rate;
    if (timeline_top + 28..timeline_top + 51).contains(&y) && (18..205).contains(&x) {
        let has_range = state
            .timeline_range
            .as_ref()
            .is_some_and(|(range_sequence_id, _)| range_sequence_id == &sequence_id);
        if has_range && x < 74 {
            drop(state);
            if let Err(error) = qicut_editor::qicut_play_marked_timeline_range() {
                qicut_set_status(format!("Could not play marked range: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
        if has_range && (76..140).contains(&x) {
            drop(state);
            if let Err(error) = qicut_editor::qicut_spawn_marked_range_export(hwnd) {
                qicut_set_status(format!("Could not export marked range: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
        if has_range && (143..205).contains(&x) {
            drop(state);
            qicut_editor::qicut_clear_marked_timeline_range(&sequence_id);
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
    }
    if x < 390 {
        return false;
    }
    let timeline_left = 390;
    let timeline_right = client.right - 280;
    let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
    let duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    if y < track_area_top {
        if !(timeline_top + 26..track_area_top).contains(&y)
            || x > timeline_left + timeline_width as i32
        {
            return false;
        }
        drop(state);
        let began = if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
            qicut_editor::qicut_begin_timeline_range_drag(
                qicut_editor::QiCutTimelineRangeDragStart {
                    sequence_id,
                    frame_rate,
                    cursor_x: x,
                    timeline_left,
                    timeline_width_px: timeline_width,
                    view_start_us,
                    view_duration_us,
                    sequence_duration_us: duration_us,
                },
            )
        } else {
            qicut_editor::qicut_begin_timeline_scrub(
                x,
                timeline_left,
                timeline_width,
                view_start_us,
                view_duration_us,
                duration_us,
            )
        };
        if began {
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return began;
    }
    let row = ((y - track_area_top) / 40) as usize + state.timeline_track_scroll;
    let Some(track) = sequence.tracks.get(row) else {
        return false;
    };
    if x > timeline_left + timeline_width as i32 {
        return false;
    }
    let track_id = track.id.clone();
    let track_scroll = state.timeline_track_scroll;
    let is_caption_track = matches!(track.kind, QiCutTrackKind::Captions);
    let mut selected = None;
    for clip in &track.clips {
        let Some(duration) = clip.timeline_duration_us() else {
            continue;
        };
        let clip_end = clip.start_us.saturating_add(duration);
        if clip_end <= view_start_us || clip.start_us >= view_end_us {
            continue;
        }
        let clip_left = timeline_left
            + ((clip.start_us.max(view_start_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        let clip_right = timeline_left
            + ((clip_end.min(view_end_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        let hit_right = clip_right
            .max(clip_left + 8)
            .min(timeline_left + timeline_width as i32);
        if (clip_left..=hit_right).contains(&x) {
            let edge_width = 7;
            let drag_kind = if clip.start_us >= view_start_us && x < clip_left + edge_width {
                qicut_editor::QiCutTimelineDragKind::TrimStart
            } else if clip_end <= view_end_us && x > hit_right - edge_width {
                qicut_editor::QiCutTimelineDragKind::TrimEnd
            } else {
                qicut_editor::QiCutTimelineDragKind::Move
            };
            selected = Some((
                clip.id.clone(),
                clip.start_us,
                clip.source_in_us,
                clip.source_out_us,
                clip.playback_rate,
                drag_kind,
            ));
            break;
        }
    }
    let mut selected_caption = None;
    for cue in &track.captions {
        if cue.end_us <= view_start_us || cue.start_us >= view_end_us {
            continue;
        }
        let cue_left = timeline_left
            + ((cue.start_us.max(view_start_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        let cue_right = timeline_left
            + ((cue.end_us.min(view_end_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        if (cue_left..=cue_right.max(cue_left + 1)).contains(&x) {
            selected_caption = Some((cue.id.clone(), cue.start_us));
            break;
        }
    }
    drop(state);
    let additive_selection = unsafe { GetKeyState(VK_CONTROL as i32) } < 0
        || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if let Some((caption_id, start_us)) = selected_caption {
        qicut_editor::qicut_select_track(track_id, false);
        qicut_editor::qicut_select_caption(caption_id, start_us);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return false;
    }
    if let Some((clip_id, start_us, source_in_us, source_out_us, playback_rate, drag_kind)) =
        selected
    {
        qicut_editor::qicut_select_track(track_id, true);
        return qicut_editor::qicut_begin_clip_drag(qicut_editor::QiCutTimelineDragStart {
            clip_id,
            additive_selection,
            start_us,
            source_in_us,
            source_out_us,
            playback_rate,
            kind: drag_kind,
            start_x: x,
            timeline_duration_us: view_duration_us,
            timeline_width_px: timeline_width,
        });
    }
    if !is_caption_track {
        return qicut_timeline_selection::qicut_begin_timeline_marquee(
            qicut_timeline_selection::QiCutTimelineMarqueeStart {
                sequence_id,
                track_id,
                start_x: x,
                start_y: y,
                timeline_left,
                timeline_width_px: timeline_width,
                view_start_us,
                view_duration_us,
                sequence_duration_us: duration_us,
                track_area_top,
                track_scroll,
                additive: additive_selection,
            },
        );
    }
    qicut_editor::qicut_select_track(track_id, false);
    let elapsed = (x - timeline_left).clamp(0, timeline_width as i32) as f64;
    let playhead_us = view_start_us
        .saturating_add((elapsed / timeline_width * view_duration_us as f64).round() as u64)
        .min(duration_us.saturating_sub(1));
    qicut_editor::qicut_set_playhead(playhead_us);
    unsafe { InvalidateRect(hwnd, null(), 0) };
    false
}

unsafe fn qicut_handle_timeline_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    let mut point = POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let timeline_right = client.right - 280;
    if point.x < 0
        || point.x >= client.right
        || point.y < timeline_top
        || point.y >= client.bottom - 25
    {
        return false;
    }
    let wheel_delta = ((wparam >> 16) as i16) as i32;
    let horizontal = message == WM_MOUSEHWHEEL;
    let steps = qicut_timeline::qicut_wheel_steps(wheel_delta, horizontal);
    if steps == 0 {
        return true;
    }
    let control_down = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if control_down {
        if point.x < 390 || point.x >= timeline_right {
            return false;
        }
        let timeline_width = (timeline_right - 390 - 12).max(1) as f64;
        let anchor_fraction = ((point.x - 390) as f64 / timeline_width).clamp(0.0, 1.0);
        qicut_timeline::qicut_adjust_timeline_zoom_at(steps, anchor_fraction);
    } else if horizontal {
        qicut_timeline::qicut_pan_timeline(steps);
    } else if shift_down {
        qicut_timeline::qicut_pan_timeline(-steps);
    } else {
        qicut_timeline::qicut_scroll_timeline_tracks(-steps);
    }
    true
}

unsafe fn qicut_handle_inspector_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let right = client.right;
    let left = (right - 280).max(390);
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    if x < left || y < 47 || y >= qicut_timeline::qicut_timeline_top(client.bottom) {
        return false;
    }
    if qicut_editor::qicut_lock_state().is_none_or(|state| state.selected_clip_id.is_none()) {
        return false;
    }
    let visual_properties = qicut_editor::qicut_selected_clip_supports_visual_properties();
    if visual_properties {
        if (qicut_editor::QICUT_INSPECTOR_MODE_TOP..qicut_editor::QICUT_INSPECTOR_MODE_TOP + 20)
            .contains(&y)
        {
            let tab_offset = x - left - 8;
            let tab_width = qicut_editor::QICUT_INSPECTOR_MODE_TAB_WIDTH;
            let mode = if (0..10 * tab_width).contains(&tab_offset)
                && tab_offset % tab_width < tab_width - 1
            {
                match (tab_offset / tab_width) as usize {
                    0 => Some(qicut_editor::QiCutDesktopInspectorMode::Animation),
                    1 => Some(qicut_editor::QiCutDesktopInspectorMode::TextAnimation),
                    2 => Some(qicut_editor::QiCutDesktopInspectorMode::Color),
                    3 => Some(qicut_editor::QiCutDesktopInspectorMode::ColorScopes),
                    4 => Some(qicut_editor::QiCutDesktopInspectorMode::ColorWheels),
                    5 => Some(qicut_editor::QiCutDesktopInspectorMode::Effects),
                    6 => Some(qicut_editor::QiCutDesktopInspectorMode::Blend),
                    7 => Some(qicut_editor::QiCutDesktopInspectorMode::Crop),
                    8 => Some(qicut_editor::QiCutDesktopInspectorMode::Mask),
                    9 => Some(qicut_editor::QiCutDesktopInspectorMode::Transform),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(mode) = mode {
                qicut_editor::qicut_set_inspector_mode(mode);
                unsafe {
                    qicut_layout_keyframe_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_layout_text_animation_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                return true;
            }
        }
        let mode = qicut_editor::qicut_lock_state()
            .map(|state| state.inspector_mode)
            .unwrap_or_default();
        let handled = match mode {
            qicut_editor::QiCutDesktopInspectorMode::Animation => false,
            qicut_editor::QiCutDesktopInspectorMode::TextAnimation => false,
            qicut_editor::QiCutDesktopInspectorMode::Color => {
                qicut_handle_color_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorScopes => {
                qicut_color_scopes_view::qicut_handle_scope_click(hwnd, x, y, left, right)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorWheels => {
                qicut_handle_color_wheels_inspector_click(x, y, right)
            }
            qicut_editor::QiCutDesktopInspectorMode::Effects => {
                qicut_handle_effect_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Blend => {
                qicut_handle_blend_inspector_click(y, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Crop => {
                qicut_handle_crop_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Mask => {
                qicut_handle_mask_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Transform => {
                qicut_handle_anchor_inspector_click(x, y, right, client.bottom)
            }
        };
        if handled {
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    let property = if visual_properties {
        match y {
            166..=183 => Some(qicut_editor::QiCutDesktopClipProperty::PlaybackRate),
            198..=215 => Some(qicut_editor::QiCutDesktopClipProperty::PositionX),
            222..=239 => Some(qicut_editor::QiCutDesktopClipProperty::PositionY),
            246..=263 => Some(qicut_editor::QiCutDesktopClipProperty::Opacity),
            270..=287 => Some(qicut_editor::QiCutDesktopClipProperty::Rotation),
            294..=311 => Some(qicut_editor::QiCutDesktopClipProperty::Size),
            318..=335 => Some(qicut_editor::QiCutDesktopClipProperty::AudioGain),
            342..=359 => Some(qicut_editor::QiCutDesktopClipProperty::AudioPan),
            366..=383 => Some(qicut_editor::QiCutDesktopClipProperty::Enabled),
            390..=407 => Some(qicut_editor::QiCutDesktopClipProperty::FadeIn),
            414..=431 => Some(qicut_editor::QiCutDesktopClipProperty::FadeOut),
            _ => None,
        }
    } else {
        match y {
            166..=183 => Some(qicut_editor::QiCutDesktopClipProperty::PlaybackRate),
            198..=215 => Some(qicut_editor::QiCutDesktopClipProperty::AudioGain),
            222..=239 => Some(qicut_editor::QiCutDesktopClipProperty::AudioPan),
            246..=263 => Some(qicut_editor::QiCutDesktopClipProperty::Enabled),
            270..=287 => Some(qicut_editor::QiCutDesktopClipProperty::FadeIn),
            294..=311 => Some(qicut_editor::QiCutDesktopClipProperty::FadeOut),
            _ => None,
        }
    };
    let Some(property) = property else {
        return false;
    };
    let direction = if matches!(property, qicut_editor::QiCutDesktopClipProperty::Enabled) {
        if x >= right - 52 && x < right - 8 {
            1
        } else {
            return false;
        }
    } else if x >= right - 56 && x < right - 34 {
        -1
    } else if x >= right - 30 && x < right - 8 {
        1
    } else {
        return false;
    };
    if let Err(error) = qicut_editor::qicut_adjust_selected_clip_property(property, direction) {
        qicut_set_status(format!("Property edit failed: {error}"));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

fn qicut_handle_blend_inspector_click(y: i32, client_height: i32) -> bool {
    let list_top = qicut_editor::QICUT_INSPECTOR_BLEND_LIST_TOP;
    let row_height = qicut_editor::QICUT_INSPECTOR_BLEND_ROW_HEIGHT;
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if y < list_top || y >= timeline_top {
        return false;
    }
    let visible_rows = (timeline_top - 10 - list_top).max(0) / row_height;
    if visible_rows == 0 {
        return false;
    }
    let state = qicut_editor::qicut_lock_state();
    let Some(state) = state else {
        return false;
    };
    let first_row = state.inspector_blend_scroll.min(
        qicut_project::QiCutBlendMode::ALL
            .len()
            .saturating_sub(visible_rows as usize),
    );
    drop(state);
    let row = ((y - list_top) / row_height) as usize;
    if row >= visible_rows as usize {
        return false;
    }
    let Some(mode) = qicut_project::QiCutBlendMode::ALL
        .get(first_row + row)
        .copied()
    else {
        return false;
    };
    if let Err(error) = qicut_editor::qicut_set_selected_clip_blend_mode(mode) {
        qicut_set_status(format!("Blend mode update failed: {error}"));
    }
    true
}

fn qicut_handle_crop_inspector_click(x: i32, y: i32, right: i32, client_height: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_CROP_LIST_TOP, QICUT_INSPECTOR_CROP_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y) {
        if (right - 56..right - 12).contains(&x) {
            if let Err(error) = qicut_editor::qicut_reset_selected_clip_crop() {
                qicut_set_status(format!("Crop reset failed: {error}"));
            }
            return true;
        }
        return false;
    }
    if y < QICUT_INSPECTOR_CROP_LIST_TOP || y >= timeline_top {
        return false;
    }
    let row = ((y - QICUT_INSPECTOR_CROP_LIST_TOP) / QICUT_INSPECTOR_CROP_ROW_HEIGHT) as usize;
    let edge = match row {
        0 => qicut_editor::QiCutDesktopCropEdge::Top,
        1 => qicut_editor::QiCutDesktopCropEdge::Right,
        2 => qicut_editor::QiCutDesktopCropEdge::Bottom,
        3 => qicut_editor::QiCutDesktopCropEdge::Left,
        _ => return true,
    };
    let direction = if (right - 56..right - 34).contains(&x) {
        -1
    } else if (right - 30..right - 8).contains(&x) {
        1
    } else {
        return true;
    };
    if let Err(error) = qicut_editor::qicut_adjust_selected_clip_crop(edge, direction) {
        qicut_set_status(format!("Crop adjustment failed: {error}"));
    }
    true
}

fn qicut_handle_mask_inspector_click(x: i32, y: i32, right: i32, client_height: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_MASK_LIST_TOP, QICUT_INSPECTOR_MASK_ROW_COUNT,
        QICUT_INSPECTOR_MASK_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP, QiCutDesktopMaskField,
    };

    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y)
        && (right - 56..right - 12).contains(&x)
    {
        match qicut_editor::qicut_selected_clip_has_mask() {
            Ok(true) => {
                if let Err(error) = qicut_editor::qicut_clear_selected_clip_mask() {
                    qicut_set_status(format!("Mask clear failed: {error}"));
                }
            }
            Ok(false) => {
                if let Err(error) = qicut_editor::qicut_add_selected_clip_mask() {
                    qicut_set_status(format!("Mask creation failed: {error}"));
                }
            }
            Err(error) => qicut_set_status(format!("Mask update failed: {error}")),
        }
        return true;
    }
    if y < QICUT_INSPECTOR_MASK_LIST_TOP {
        return false;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if y >= timeline_top {
        return false;
    }
    let row = ((y - QICUT_INSPECTOR_MASK_LIST_TOP) / QICUT_INSPECTOR_MASK_ROW_HEIGHT) as usize;
    if row >= QICUT_INSPECTOR_MASK_ROW_COUNT {
        return true;
    }
    let has_mask = match qicut_editor::qicut_selected_clip_has_mask() {
        Ok(has_mask) => has_mask,
        Err(error) => {
            qicut_set_status(format!("Mask inspector failed: {error}"));
            return true;
        }
    };
    let fade_row = if has_mask {
        QICUT_INSPECTOR_MASK_ROW_COUNT - 2
    } else {
        0
    };
    if row == fade_row {
        let panel_left = (right - 280).max(390);
        let side_buttons = [
            (
                qicut_editor::QiCutDesktopMaskFadeSide::Left,
                panel_left + 78,
            ),
            (
                qicut_editor::QiCutDesktopMaskFadeSide::Top,
                panel_left + 106,
            ),
            (
                qicut_editor::QiCutDesktopMaskFadeSide::Right,
                panel_left + 134,
            ),
            (
                qicut_editor::QiCutDesktopMaskFadeSide::Bottom,
                panel_left + 162,
            ),
        ];
        if let Some((side, _)) = side_buttons
            .into_iter()
            .find(|(_, button_left)| (*button_left..*button_left + 22).contains(&x))
        {
            if let Err(error) = qicut_editor::qicut_toggle_selected_clip_mask_fade_side(side) {
                qicut_set_status(format!("Mask fade update failed: {error}"));
            }
        } else if let Some(direction) = if (right - 56..right - 34).contains(&x) {
            Some(-1)
        } else if (right - 30..right - 8).contains(&x) {
            Some(1)
        } else {
            None
        } && let Err(error) =
            qicut_editor::qicut_adjust_selected_clip_mask_fade_size(direction)
        {
            qicut_set_status(format!("Mask fade adjustment failed: {error}"));
        }
        return true;
    }
    if has_mask && row == QICUT_INSPECTOR_MASK_ROW_COUNT - 1 {
        let stroke_row_top = QICUT_INSPECTOR_MASK_LIST_TOP
            + QICUT_INSPECTOR_MASK_ROW_HEIGHT * (QICUT_INSPECTOR_MASK_ROW_COUNT as i32 - 1);
        if stroke_row_top + 22 > timeline_top - 10 {
            return true;
        }
        let panel_left = (right - 280).max(390);
        if (panel_left + 92..panel_left + 126).contains(&x) {
            if let Err(error) = qicut_editor::qicut_cycle_selected_clip_mask_stroke_color() {
                qicut_set_status(format!("Mask stroke color update failed: {error}"));
            }
        } else if (panel_left + 130..panel_left + 192).contains(&x) {
            if let Err(error) = qicut_editor::qicut_cycle_selected_clip_mask_stroke_position() {
                qicut_set_status(format!("Mask stroke position update failed: {error}"));
            }
        } else if (right - 82..right - 60).contains(&x) {
            if let Err(error) = qicut_editor::qicut_toggle_selected_clip_mask_stroke() {
                qicut_set_status(format!("Mask stroke update failed: {error}"));
            }
        } else if let Some(direction) = if (right - 56..right - 34).contains(&x) {
            Some(-1)
        } else if (right - 30..right - 8).contains(&x) {
            Some(1)
        } else {
            None
        } && let Err(error) =
            qicut_editor::qicut_adjust_selected_clip_mask_stroke_width(direction)
        {
            qicut_set_status(format!("Mask stroke width update failed: {error}"));
        }
        return true;
    }
    if !has_mask {
        return true;
    }
    let pair_direction = |minus_left: i32, plus_left: i32| {
        if (minus_left..minus_left + 22).contains(&x) {
            Some(-1)
        } else if (plus_left..plus_left + 22).contains(&x) {
            Some(1)
        } else {
            None
        }
    };
    let adjustment = match row {
        0 => match pair_direction(right - 56, right - 30) {
            Some(direction) => qicut_editor::qicut_cycle_selected_clip_mask_shape(direction),
            None => return true,
        },
        1 => {
            if let Some(direction) = pair_direction(right - 108, right - 82) {
                qicut_editor::qicut_adjust_selected_clip_mask(
                    QiCutDesktopMaskField::PositionX,
                    direction,
                )
            } else if let Some(direction) = pair_direction(right - 56, right - 30) {
                qicut_editor::qicut_adjust_selected_clip_mask(
                    QiCutDesktopMaskField::PositionY,
                    direction,
                )
            } else {
                return true;
            }
        }
        2..=4 => {
            if row == 4 && (right - 56..right - 8).contains(&x) {
                qicut_editor::qicut_toggle_selected_clip_mask_invert()
            } else {
                let (left_field, right_field) = match row {
                    2 => (QiCutDesktopMaskField::Width, QiCutDesktopMaskField::Height),
                    3 => (
                        QiCutDesktopMaskField::Rotation,
                        QiCutDesktopMaskField::Feather,
                    ),
                    _ => (QiCutDesktopMaskField::Radius, QiCutDesktopMaskField::Radius),
                };
                if let Some(direction) = pair_direction(right - 108, right - 82) {
                    qicut_editor::qicut_adjust_selected_clip_mask(left_field, direction)
                } else if let Some(direction) = pair_direction(right - 56, right - 30) {
                    qicut_editor::qicut_adjust_selected_clip_mask(right_field, direction)
                } else {
                    return true;
                }
            }
        }
        _ => return true,
    };
    if let Err(error) = adjustment {
        qicut_set_status(format!("Mask adjustment failed: {error}"));
    }
    true
}

fn qicut_handle_anchor_inspector_click(x: i32, y: i32, right: i32, client_height: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_ANCHOR_LIST_TOP, QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT,
        QICUT_INSPECTOR_PANEL_TOP,
    };

    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y) {
        if (right - 56..right - 12).contains(&x) {
            if let Err(error) = qicut_editor::qicut_reset_selected_clip_anchor() {
                qicut_set_status(format!("Anchor reset failed: {error}"));
            }
            return true;
        }
        return false;
    }
    if !(QICUT_INSPECTOR_ANCHOR_LIST_TOP..timeline_top).contains(&y) {
        return false;
    }
    let axis = match (y - QICUT_INSPECTOR_ANCHOR_LIST_TOP) / QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT {
        0 => qicut_editor::QiCutDesktopAnchorAxis::X,
        1 => qicut_editor::QiCutDesktopAnchorAxis::Y,
        _ => return true,
    };
    let direction = if (right - 56..right - 34).contains(&x) {
        -1
    } else if (right - 30..right - 8).contains(&x) {
        1
    } else {
        return true;
    };
    if let Err(error) = qicut_editor::qicut_adjust_selected_clip_anchor(axis, direction) {
        qicut_set_status(format!("Anchor adjustment failed: {error}"));
    }
    true
}

unsafe fn qicut_review_image_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (image_source_width, image_source_height) =
        qicut_editor::qicut_lock_state().and_then(|state| {
            state
                .preview
                .as_ref()
                .map(|preview| (preview.width, preview.height))
                .or_else(|| {
                    let project = state.project.as_ref()?;
                    let sequence = project.sequences.iter().find(|sequence| {
                        Some(&sequence.id) == state.selected_sequence_id.as_ref()
                    })?;
                    Some((sequence.width, sequence.height))
                })
        })?;
    if image_source_width == 0 || image_source_height == 0 {
        return None;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let preview_right = (client.right - 280).max(400);
    let target = RECT {
        left: 408,
        top: 106,
        right: (preview_right - 18).max(430),
        bottom: (timeline_top - 18).max(206),
    };
    let target_width = (target.right - target.left).max(1);
    let target_height = (target.bottom - target.top).max(1);
    let scale = (target_width as f64 / image_source_width as f64)
        .min(target_height as f64 / image_source_height as f64);
    let image_width = (image_source_width as f64 * scale).round() as i32;
    let image_height = (image_source_height as f64 * scale).round() as i32;
    let left = target.left + (target_width - image_width) / 2;
    let top = target.top + (target_height - image_height) / 2;
    Some((left, top, left + image_width, top + image_height))
}

unsafe fn qicut_begin_review_region_drag(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some(image_rect) = (unsafe { qicut_review_image_rect(hwnd) }) else {
        return false;
    };
    qicut_editor::qicut_begin_review_region_drag(
        image_rect,
        (lparam as i16) as i32,
        ((lparam >> 16) as i16) as i32,
    )
}

unsafe fn qicut_handle_review_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    if x < left || x >= client.right {
        return false;
    }
    if (488..524).contains(&y)
        && qicut_editor::qicut_lock_state()
            .is_some_and(|state| state.review_panel_open && !state.canvas_panel_open)
    {
        let selected_reply = qicut_editor::qicut_lock_state().and_then(|state| {
            if !state.review_panel_open || state.canvas_panel_open {
                return None;
            }
            let annotation_id = state.selected_review_annotation_id.as_ref()?;
            let row = ((y - 488) / 18) as usize;
            state
                .project
                .as_ref()?
                .review_annotations
                .iter()
                .find(|annotation| &annotation.id == annotation_id)?
                .replies
                .get(state.review_reply_scroll.saturating_add(row))
                .map(|reply| reply.id.clone())
        });
        if let Some(reply_id) = selected_reply {
            if let Err(error) = qicut_editor::qicut_select_review_reply(reply_id) {
                qicut_set_status(format!("Could not select review reply: {error}"));
            }
            unsafe { qicut_sync_review_controls(hwnd) };
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return true;
    }
    if !(136..256).contains(&y) {
        return false;
    }
    let selected = qicut_editor::qicut_lock_state().and_then(|state| {
        if !state.review_panel_open {
            return None;
        }
        let project = state.project.as_ref()?;
        let row = ((y - 136) / 40) as usize;
        project
            .review_annotations
            .iter()
            .filter(|annotation| {
                Some(&annotation.sequence_id) == state.selected_sequence_id.as_ref()
            })
            .nth(state.review_annotation_scroll.saturating_add(row))
            .map(|annotation| annotation.id.clone())
    });
    let Some(annotation_id) = selected else {
        return qicut_editor::qicut_lock_state().is_some_and(|state| state.review_panel_open);
    };
    match qicut_editor::qicut_select_review_annotation(annotation_id) {
        Ok(_) => {
            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                qicut_set_status(format!("Could not render review frame: {error}"));
            }
        }
        Err(error) => qicut_set_status(format!("Could not open review note: {error}")),
    }
    true
}

unsafe fn qicut_handle_review_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if message != WM_MOUSEWHEEL {
        return false;
    }
    let mut point = POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    if point.x < left || point.x >= client.right {
        return false;
    }
    let panel_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.review_panel_open);
    if !panel_open {
        return false;
    }
    let delta = ((wparam >> 16) as i16) as i32;
    if (470..525).contains(&point.y)
        && !qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open)
    {
        let steps = qicut_editor::qicut_review_reply_wheel_steps(delta);
        if steps != 0 {
            qicut_editor::qicut_scroll_review_replies(-steps, 2);
        }
        return true;
    }
    if !(136..256).contains(&point.y) {
        return false;
    }
    let steps = qicut_editor::qicut_review_annotation_wheel_steps(delta);
    if steps != 0 {
        qicut_editor::qicut_scroll_review_annotations(-steps, 3);
    }
    true
}

fn qicut_handle_effect_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT, QICUT_INSPECTOR_CURVE_GRAPH_TOP,
        QICUT_INSPECTOR_CURVE_LIST_TOP, QICUT_INSPECTOR_EFFECT_ADD_TOP,
        QICUT_INSPECTOR_EFFECT_ROW_HEIGHT,
    };

    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if timeline_top < qicut_editor::QICUT_INSPECTOR_EFFECT_ADD_TOP + 22 {
        return false;
    }
    let left = (right - 280).max(390);
    if (QICUT_INSPECTOR_EFFECT_ADD_TOP..QICUT_INSPECTOR_EFFECT_ADD_TOP + 20).contains(&y) {
        let relative_x = x - (left + 46);
        if relative_x < 0 {
            return false;
        }
        let column = relative_x / 29;
        if column >= 7 || relative_x % 29 >= 27 {
            return false;
        }
        if column == 6 {
            if let Err(error) = qicut_show_lut_menu(hwnd, x, y) {
                qicut_set_status(format!("LUT menu failed: {error}"));
            }
            return true;
        }
        let Some(effect) = qicut_effect_for_toolbar(column as usize) else {
            return false;
        };
        if let Err(error) = qicut_editor::qicut_add_selected_clip_effect(effect) {
            qicut_set_status(format!("Effect edit failed: {error}"));
        }
        return true;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let effects = state
        .project
        .as_ref()
        .and_then(|project| {
            let clip_id = state.selected_clip_id.as_deref()?;
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .map_or_else(Vec::new, |clip| clip.visual.effects.clone());
    let list_top = qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top);
    let curve_selected = qicut_editor::qicut_curve_effect_selected(&state, &effects).is_some();
    let effect_scroll = state.inspector_effect_scroll;
    drop(state);
    if curve_selected
        && list_top == QICUT_INSPECTOR_CURVE_LIST_TOP
        && (QICUT_INSPECTOR_CURVE_GRAPH_TOP
            ..QICUT_INSPECTOR_CURVE_GRAPH_TOP + QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT)
            .contains(&y)
    {
        let plot = qicut_editor::qicut_curve_graph_plot_rect(left, right);
        match qicut_editor::qicut_begin_curve_graph_drag(x, y, plot) {
            Ok(true) => {
                if qicut_editor::qicut_curve_graph_drag_active() {
                    unsafe { SetCapture(hwnd) };
                }
            }
            Ok(false) => {}
            Err(error) => qicut_set_status(format!("Curve edit failed: {error}")),
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if y < list_top || y >= timeline_top {
        return false;
    }
    let visible_rows = (timeline_top - 10 - list_top).max(0) / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT;
    if visible_rows == 0 {
        return false;
    }
    let first_effect = effect_scroll.min(effects.len().saturating_sub(visible_rows as usize));
    let row = ((y - list_top) / QICUT_INSPECTOR_EFFECT_ROW_HEIGHT) as usize;
    if row >= visible_rows as usize {
        return false;
    }
    let effect_index = first_effect + row;
    if effect_index >= effects.len() {
        return false;
    }
    if x < right - 82 {
        qicut_editor::qicut_select_curve_effect(effect_index);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let result = if (right - 82..right - 60).contains(&x) {
        qicut_editor::qicut_adjust_selected_clip_effect(effect_index, -1)
    } else if (right - 56..right - 34).contains(&x) {
        qicut_editor::qicut_adjust_selected_clip_effect(effect_index, 1)
    } else if (right - 30..right - 8).contains(&x) {
        qicut_editor::qicut_remove_selected_clip_effect(effect_index)
    } else {
        return true;
    };
    if let Err(error) = result {
        qicut_set_status(format!("Effect edit failed: {error}"));
    }
    true
}

fn qicut_handle_curve_graph_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let left = (client.right - 280).max(390);
    let plot = qicut_editor::qicut_curve_graph_plot_rect(left, client.right);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if state.inspector_mode != qicut_editor::QiCutDesktopInspectorMode::Effects {
        return false;
    }
    let effects = state
        .project
        .as_ref()
        .and_then(|project| {
            let clip_id = state.selected_clip_id.as_deref()?;
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .map_or_else(Vec::new, |clip| clip.visual.effects.clone());
    let graph_is_open = qicut_editor::qicut_curve_effect_selected(&state, &effects).is_some()
        && qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top)
            == qicut_editor::QICUT_INSPECTOR_CURVE_LIST_TOP;
    drop(state);
    if !graph_is_open || x < plot.left || x >= plot.right || y < plot.top || y >= plot.bottom {
        return false;
    }
    match qicut_editor::qicut_remove_curve_graph_point(x, y, plot) {
        Ok(true) => {}
        Ok(false) => return false,
        Err(error) => qicut_set_status(format!("Curve edit failed: {error}")),
    }
    true
}

fn qicut_show_lut_menu(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    let (luts, used_lut_ids, selected_curve_channel, selected_hue_curve_channel) = {
        let state = qicut_editor::qicut_lock_state()
            .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let used = project
            .sequences
            .iter()
            .flat_map(|sequence| &sequence.tracks)
            .flat_map(|track| &track.clips)
            .flat_map(|clip| &clip.visual.effects)
            .filter_map(|effect| match effect {
                QiCutEffect::Lut3d { lut_id } => Some(lut_id.clone()),
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>();
        (
            project.luts.clone(),
            used,
            state.inspector_rgb_curve_channel,
            state.inspector_hue_curve_channel,
        )
    };
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create a popup menu".to_owned());
    }
    let mut labels = Vec::<Vec<u16>>::new();
    let result = (|| {
        labels.push(qicut_wide("Import 3D LUT (.cube/.ctf/.clf)…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LUT_IMPORT as usize,
                labels[0].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the LUT import menu item".to_owned());
        }
        labels.push(qicut_wide("Add OpenFilm Glow"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CSS_GLOW as usize,
                labels[1].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the OpenFilm glow menu item".to_owned());
        }
        labels.push(qicut_wide("Add CSS Drop Shadow"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CSS_DROP_SHADOW as usize,
                labels[2].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the CSS drop-shadow menu item".to_owned());
        }
        labels.push(qicut_wide("Add RGB Curves"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_RGB_CURVES as usize,
                labels[3].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the RGB curves menu item".to_owned());
        }
        labels.push(qicut_wide("Add Hue Curves"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_HUE_CURVES as usize,
                labels[4].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the hue curves menu item".to_owned());
        }
        labels.push(qicut_wide("Add Chroma Key (green)"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CHROMA_KEY as usize,
                labels[5].as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the chroma key menu item".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add an RGB curve channel separator".to_owned());
        }
        for (offset, (channel, label)) in [
            (qicut_editor::QiCutRgbCurveChannel::Master, "Master"),
            (qicut_editor::QiCutRgbCurveChannel::Red, "Red"),
            (qicut_editor::QiCutRgbCurveChannel::Green, "Green"),
            (qicut_editor::QiCutRgbCurveChannel::Blue, "Blue"),
        ]
        .into_iter()
        .enumerate()
        {
            let marker = if channel == selected_curve_channel {
                "•"
            } else {
                " "
            };
            labels.push(qicut_wide(&format!("{marker} Edit {label} curve")));
            let Some(command) = u32::try_from(offset)
                .ok()
                .and_then(|offset| QICUT_MENU_RGB_CURVE_CHANNEL_BASE.checked_add(offset))
            else {
                return Err("RGB curve menu command is out of range".to_owned());
            };
            let menu_label = labels
                .last()
                .ok_or_else(|| "RGB curve menu label was not created".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, menu_label.as_ptr()) } == 0 {
                return Err("Windows could not add an RGB curve channel".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a hue curve channel separator".to_owned());
        }
        for (offset, (channel, label)) in [
            (qicut_editor::QiCutHueCurveChannel::HueHue, "Hue-Hue"),
            (qicut_editor::QiCutHueCurveChannel::HueSat, "Hue-Sat"),
            (qicut_editor::QiCutHueCurveChannel::HueLum, "Hue-Lum"),
            (qicut_editor::QiCutHueCurveChannel::LumSat, "Lum-Sat"),
            (qicut_editor::QiCutHueCurveChannel::SatSat, "Sat-Sat"),
            (qicut_editor::QiCutHueCurveChannel::LumLum, "Lum-Lum"),
            (qicut_editor::QiCutHueCurveChannel::SatLum, "Sat-Lum"),
            (qicut_editor::QiCutHueCurveChannel::HueFx, "Hue-Fx"),
        ]
        .into_iter()
        .enumerate()
        {
            let marker = if channel == selected_hue_curve_channel {
                "•"
            } else {
                " "
            };
            labels.push(qicut_wide(&format!("{marker} Edit {label} curve")));
            let Some(command) = u32::try_from(offset)
                .ok()
                .and_then(|offset| QICUT_MENU_HUE_CURVE_CHANNEL_BASE.checked_add(offset))
            else {
                return Err("Hue curve menu command is out of range".to_owned());
            };
            let menu_label = labels
                .last()
                .ok_or_else(|| "Hue curve menu label was not created".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, menu_label.as_ptr()) } == 0 {
                return Err("Windows could not add a hue curve channel".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a LUT menu separator".to_owned());
        }
        if luts.is_empty() {
            labels.push(qicut_wide("No registered LUTs"));
            let label = labels
                .last()
                .ok_or_else(|| "Empty LUT menu label was not created".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the LUT menu".to_owned());
            }
        } else {
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add a LUT menu separator".to_owned());
            }
            for (index, lut) in luts.iter().enumerate() {
                let Some(command) = u32::try_from(index)
                    .ok()
                    .and_then(|index| QICUT_MENU_LUT_APPLY_BASE.checked_add(index))
                else {
                    break;
                };
                let title = lut
                    .title
                    .as_deref()
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or(&lut.id);
                labels.push(qicut_wide(&format!("Apply: {title}  [{id}]", id = lut.id)));
                let label = labels
                    .last()
                    .ok_or_else(|| "LUT menu label was not created".to_owned())?;
                if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                    return Err("Windows could not add a LUT selection".to_owned());
                }
            }
            let removable = luts
                .iter()
                .enumerate()
                .filter(|(_, lut)| !used_lut_ids.contains(&lut.id))
                .collect::<Vec<_>>();
            if !removable.is_empty() {
                if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                    return Err("Windows could not add a LUT removal separator".to_owned());
                }
                for (index, lut) in removable {
                    let Some(command) = u32::try_from(index)
                        .ok()
                        .and_then(|index| QICUT_MENU_LUT_REMOVE_BASE.checked_add(index))
                    else {
                        break;
                    };
                    let title = lut
                        .title
                        .as_deref()
                        .filter(|title| !title.trim().is_empty())
                        .unwrap_or(&lut.id);
                    labels.push(qicut_wide(&format!(
                        "Remove unused: {title}  [{id}]",
                        id = lut.id
                    )));
                    let label = labels
                        .last()
                        .ok_or_else(|| "LUT menu label was not created".to_owned())?;
                    if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) }
                        == 0
                    {
                        return Err("Windows could not add a LUT removal action".to_owned());
                    }
                }
            }
        }
        let mut point = POINT { x, y };
        if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
            return Err("Windows could not position the LUT menu".to_owned());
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
    if command == QICUT_MENU_LUT_IMPORT {
        if let Some(path) =
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportCubeLut) }
        {
            qicut_editor::qicut_spawn_lut_import(hwnd, path)?;
        }
    } else if command == QICUT_MENU_ADD_CSS_GLOW {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::CssGlow { sigma_px: 0.0 })?;
    } else if command == QICUT_MENU_ADD_CSS_DROP_SHADOW {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::CssDropShadow {
            offset_x_px: 4.0,
            offset_y_px: 4.0,
            sigma_px: 4.0,
            color: "000000".to_owned(),
            alpha: 0.65,
        })?;
    } else if command == QICUT_MENU_ADD_RGB_CURVES {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::qicut_identity_rgb_curves())?;
    } else if command == QICUT_MENU_ADD_HUE_CURVES {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::qicut_identity_hue_curves())?;
    } else if command == QICUT_MENU_ADD_CHROMA_KEY {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::ChromaKey {
            color: "00FF00".to_owned(),
            similarity: 0.01,
            blend: 0.0,
        })?;
    } else if (QICUT_MENU_RGB_CURVE_CHANNEL_BASE..QICUT_MENU_RGB_CURVE_CHANNEL_BASE + 4)
        .contains(&command)
    {
        let channel = match command - QICUT_MENU_RGB_CURVE_CHANNEL_BASE {
            0 => qicut_editor::QiCutRgbCurveChannel::Master,
            1 => qicut_editor::QiCutRgbCurveChannel::Red,
            2 => qicut_editor::QiCutRgbCurveChannel::Green,
            _ => qicut_editor::QiCutRgbCurveChannel::Blue,
        };
        qicut_editor::qicut_set_rgb_curve_channel(channel);
        unsafe { InvalidateRect(hwnd, null(), 0) };
    } else if (QICUT_MENU_HUE_CURVE_CHANNEL_BASE..QICUT_MENU_HUE_CURVE_CHANNEL_BASE + 8)
        .contains(&command)
    {
        let channel = match command - QICUT_MENU_HUE_CURVE_CHANNEL_BASE {
            0 => qicut_editor::QiCutHueCurveChannel::HueHue,
            1 => qicut_editor::QiCutHueCurveChannel::HueSat,
            2 => qicut_editor::QiCutHueCurveChannel::HueLum,
            3 => qicut_editor::QiCutHueCurveChannel::LumSat,
            4 => qicut_editor::QiCutHueCurveChannel::SatSat,
            5 => qicut_editor::QiCutHueCurveChannel::LumLum,
            6 => qicut_editor::QiCutHueCurveChannel::SatLum,
            _ => qicut_editor::QiCutHueCurveChannel::HueFx,
        };
        qicut_editor::qicut_set_hue_curve_channel(channel);
        unsafe { InvalidateRect(hwnd, null(), 0) };
    } else if command >= QICUT_MENU_LUT_REMOVE_BASE {
        let index = (command - QICUT_MENU_LUT_REMOVE_BASE) as usize;
        if let Some(lut) = luts.get(index) {
            qicut_editor::qicut_remove_registered_lut(lut.id.clone())?;
        }
    } else if command >= QICUT_MENU_LUT_APPLY_BASE {
        let index = (command - QICUT_MENU_LUT_APPLY_BASE) as usize;
        if let Some(lut) = luts.get(index) {
            qicut_editor::qicut_apply_selected_clip_lut(lut.id.clone())?;
        }
    }
    Ok(())
}

fn qicut_handle_color_wheels_inspector_click(x: i32, y: i32, right: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y, QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP,
        QICUT_INSPECTOR_COLOR_WHEEL_RADIUS, QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP,
        QICUT_INSPECTOR_PANEL_TOP, QiCutDesktopColorWheelZone,
    };

    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y) {
        if (right - 56..right - 12).contains(&x) {
            if let Err(error) = qicut_editor::qicut_reset_selected_clip_color_wheels() {
                qicut_set_status(format!("Color wheel reset failed: {error}"));
            }
            return true;
        }
        return false;
    }
    if (QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP..QICUT_INSPECTOR_COLOR_WHEEL_ZONE_TOP + 20)
        .contains(&y)
    {
        let left = (right - 280).max(390);
        for (index, zone) in [
            QiCutDesktopColorWheelZone::Shadows,
            QiCutDesktopColorWheelZone::Midtones,
            QiCutDesktopColorWheelZone::Highlights,
        ]
        .into_iter()
        .enumerate()
        {
            let button_left = left + 12 + index as i32 * 84;
            if (button_left..button_left + 78).contains(&x) {
                qicut_editor::qicut_set_color_wheel_zone(zone);
                return true;
            }
        }
        return false;
    }
    let left = (right - 280).max(390);
    let center_x = (left + right) / 2;
    let delta_x = x - center_x;
    let delta_y = QICUT_INSPECTOR_COLOR_WHEEL_CENTER_Y - y;
    let radius = QICUT_INSPECTOR_COLOR_WHEEL_RADIUS;
    if delta_x * delta_x + delta_y * delta_y <= radius * radius {
        let hue = f64::from(delta_y)
            .atan2(f64::from(delta_x))
            .rem_euclid(std::f64::consts::TAU)
            / std::f64::consts::TAU;
        let far = f64::from(delta_x).hypot(f64::from(delta_y)) / f64::from(radius);
        let zone = qicut_editor::qicut_lock_state()
            .map(|state| state.inspector_color_wheel_zone)
            .unwrap_or_default();
        if let Err(error) = qicut_editor::qicut_set_selected_clip_color_wheel_puck(zone, hue, far) {
            qicut_set_status(format!("Color wheel edit failed: {error}"));
        }
        return true;
    }
    if (QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP..QICUT_INSPECTOR_COLOR_WHEEL_MASTER_TOP + 22)
        .contains(&y)
    {
        let direction = if (right - 56..right - 34).contains(&x) {
            -1
        } else if (right - 30..right - 8).contains(&x) {
            1
        } else {
            return false;
        };
        let zone = qicut_editor::qicut_lock_state()
            .map(|state| state.inspector_color_wheel_zone)
            .unwrap_or_default();
        if let Err(error) =
            qicut_editor::qicut_adjust_selected_clip_color_wheel_master(zone, direction)
        {
            qicut_set_status(format!("Color wheel edit failed: {error}"));
        }
        return true;
    }
    false
}

fn qicut_handle_color_inspector_click(x: i32, y: i32, right: i32, client_height: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_LIST_TOP, QICUT_INSPECTOR_COLOR_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP,
    };

    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y) {
        if (right - 56..right - 12).contains(&x) {
            if let Err(error) = qicut_editor::qicut_reset_selected_clip_color() {
                qicut_set_status(format!("Color adjustment failed: {error}"));
            }
            return true;
        }
        return false;
    }
    if y < QICUT_INSPECTOR_COLOR_LIST_TOP || y >= timeline_top {
        return false;
    }
    let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_COLOR_LIST_TOP).max(0)
        / QICUT_INSPECTOR_COLOR_ROW_HEIGHT;
    if visible_rows == 0 {
        return false;
    }
    let state = qicut_editor::qicut_lock_state();
    let Some(state) = state else {
        return false;
    };
    let first_row = state
        .inspector_effect_scroll
        .min(7_usize.saturating_sub(visible_rows as usize));
    drop(state);
    let row = ((y - QICUT_INSPECTOR_COLOR_LIST_TOP) / QICUT_INSPECTOR_COLOR_ROW_HEIGHT) as usize;
    let property = match first_row + row {
        0 => qicut_editor::QiCutDesktopColorProperty::Temperature,
        1 => qicut_editor::QiCutDesktopColorProperty::Tint,
        2 => qicut_editor::QiCutDesktopColorProperty::Exposure,
        3 => qicut_editor::QiCutDesktopColorProperty::Contrast,
        4 => qicut_editor::QiCutDesktopColorProperty::Highlights,
        5 => qicut_editor::QiCutDesktopColorProperty::Shadows,
        6 => qicut_editor::QiCutDesktopColorProperty::Saturation,
        _ => return false,
    };
    let direction = if (right - 56..right - 34).contains(&x) {
        -1
    } else if (right - 30..right - 8).contains(&x) {
        1
    } else {
        return true;
    };
    if let Err(error) = qicut_editor::qicut_adjust_selected_clip_color(property, direction) {
        qicut_set_status(format!("Color adjustment failed: {error}"));
    }
    true
}

fn qicut_effect_for_toolbar(index: usize) -> Option<QiCutEffect> {
    match index {
        0 => Some(QiCutEffect::Brightness { value: 0.0 }),
        1 => Some(QiCutEffect::Contrast { value: 1.0 }),
        2 => Some(QiCutEffect::Saturation { value: 1.0 }),
        3 => Some(QiCutEffect::Gamma { value: 1.0 }),
        4 => Some(QiCutEffect::Hue { degrees: 0.0 }),
        5 => Some(QiCutEffect::BoxBlur { radius_px: 0.0 }),
        _ => None,
    }
}

unsafe fn qicut_handle_inspector_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if message != WM_MOUSEWHEEL
        || unsafe { GetKeyState(VK_CONTROL as i32) } < 0
        || unsafe { GetKeyState(VK_SHIFT as i32) } < 0
    {
        return false;
    }
    let mut point = POINT {
        x: (lparam as i16) as i32,
        y: ((lparam >> 16) as i16) as i32,
    };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - 280).max(390);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let mode = state.inspector_mode;
    let effects = state
        .project
        .as_ref()
        .and_then(|project| {
            let clip_id = state.selected_clip_id.as_deref()?;
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
        })
        .map_or_else(Vec::new, |clip| clip.visual.effects.clone());
    let (list_top, row_height) = match mode {
        qicut_editor::QiCutDesktopInspectorMode::Color => (
            qicut_editor::QICUT_INSPECTOR_COLOR_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_COLOR_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::Effects => (
            qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top),
            qicut_editor::QICUT_INSPECTOR_EFFECT_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::Blend => (
            qicut_editor::QICUT_INSPECTOR_BLEND_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_BLEND_ROW_HEIGHT,
        ),
        _ => return false,
    };
    drop(state);
    if point.x < left || point.x >= client.right || point.y < list_top || point.y >= timeline_top {
        return false;
    }
    let visible_rows = (timeline_top - 10 - list_top).max(0) / row_height;
    if visible_rows == 0 {
        return false;
    }
    let delta = ((wparam >> 16) as i16) as i32;
    let steps = qicut_editor::qicut_inspector_effect_wheel_steps(delta);
    if steps != 0 {
        if mode == qicut_editor::QiCutDesktopInspectorMode::Blend {
            qicut_editor::qicut_scroll_selected_clip_blend_modes(-steps, visible_rows as usize);
        } else {
            qicut_editor::qicut_scroll_selected_clip_effects(-steps, visible_rows as usize);
        }
    }
    true
}

unsafe fn qicut_handle_key(key: u32) {
    let control_down = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let canvas_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    if !control_down && !shift_down && key == u32::from(b'I') {
        if let Err(error) = qicut_editor::qicut_mark_timeline_range_in() {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && !shift_down && key == u32::from(b'O') {
        if let Err(error) = qicut_editor::qicut_mark_timeline_range_out() {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && shift_down && key == u32::from(b'X') {
        if let Err(error) = qicut_editor::qicut_mark_range_from_selected_clips() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && key == u32::from(b'0') {
        qicut_timeline::qicut_fit_timeline();
        return;
    }
    if control_down && (key == VK_OEM_PLUS as u32 || key == 0x6b) {
        qicut_timeline::qicut_adjust_timeline_zoom(1);
        return;
    }
    if control_down && (key == VK_OEM_MINUS as u32 || key == 0x6d) {
        qicut_timeline::qicut_adjust_timeline_zoom(-1);
        return;
    }
    if control_down && key == u32::from(b'Z') {
        if let Err(error) = qicut_editor::qicut_undo() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && key == u32::from(b'Y') {
        if let Err(error) = qicut_editor::qicut_redo() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && key == u32::from(b'D') {
        if let Err(error) = qicut_editor::qicut_duplicate_selected_clip() {
            qicut_set_status(error);
        }
        return;
    }
    if canvas_open && key == VK_DELETE as u32 {
        if let Err(error) = qicut_editor::qicut_delete_selected_canvas_nodes() {
            qicut_set_status(error);
        }
        return;
    }
    let result = match key {
        value if value == VK_DELETE as u32 && shift_down => {
            qicut_editor::qicut_ripple_delete_selected_clip()
        }
        value if value == VK_DELETE as u32 => qicut_editor::qicut_delete_selected_clip(),
        value if value == VK_LEFT as u32 => qicut_editor::qicut_nudge_selected_clip(-1.0, 0.0),
        value if value == VK_RIGHT as u32 => qicut_editor::qicut_nudge_selected_clip(1.0, 0.0),
        value if value == VK_UP as u32 => qicut_editor::qicut_nudge_selected_clip(0.0, -1.0),
        value if value == VK_DOWN as u32 => qicut_editor::qicut_nudge_selected_clip(0.0, 1.0),
        _ => return,
    };
    if let Err(error) = result {
        qicut_set_status(error);
    }
}

unsafe fn qicut_paint_window(hwnd: HWND) {
    qicut_editor::qicut_request_audio_waveforms(hwnd);
    let mut paint = PAINTSTRUCT::default();
    let hdc: HDC = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    if let Some(state) = qicut_editor::qicut_lock_state() {
        unsafe { qicut_paint::qicut_draw_workspace(hdc, &client, &state) };
    }
    unsafe { EndPaint(hwnd, &paint) };
}

fn qicut_set_status(status: String) {
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.status = status;
    }
}

fn qicut_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
